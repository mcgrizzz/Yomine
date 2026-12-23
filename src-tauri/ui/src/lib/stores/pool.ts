import { derived, get, writable } from 'svelte/store';
import * as ipc from '$lib/ipc';
import { DEFAULT_HORIZON, type NextInLine } from '$lib/autopick';
import { poolCards, poolPick, preparePool, type PoolPick, type PreparedPool } from '$lib/pool';
import { applyControls, termKey } from '$lib/table';
import { termHighlightText } from '$lib/components/SentenceView.svelte';
import { lastBatch, mineQueue, type OnStep } from './batches';
import { jlptEnabled, posEnabled } from './controls';
import { useLocalMode } from './file';
import { showPossibleKnownMatches } from './knowledgeView';
import {
	defaultEntry,
	minedSentences,
	normalizeSentence,
	partOnlyTerms,
	poolRunning,
	refreshMinedState,
	sessionMinedSentences,
	type QueueItem
} from './mining';
import { knowledge } from './status';
import { settings } from './settings';
import { lastError } from './ui';

/** The folders under the pool's roots that hold videos, as scanned. */
export const poolFolders = writable<ipc.PoolFolder[]>([]);
const scansListing = writable(0);
const scansRunning = writable(0);
export const poolScanning = derived(scansListing, (n) => n > 0);
export const poolProbing = derived(scansRunning, (n) => n > 0);

/** A video of the pool, with the scanned folder it's in. */
export interface PoolVideo {
	folder: string;
	video: ipc.PoolVideo;
}

export type PoolEntry = PoolVideo &
	(
		| { status: 'waiting' }
		| { status: 'read'; file: ipc.PoolFile }
		| { status: 'failed'; message: string; noSubtitles: boolean }
	);

export const poolEntries = writable<PoolEntry[]>([]);
export const poolReading = writable(false);

export interface PoolPicks {
	files: ipc.PoolFile[];
	picks: PoolPick[];
	next: NextInLine[];
}
export const poolPicks = writable<PoolPicks | null>(null);
export const poolPicking = writable(false);
export const poolChecking = writable(false);
export const poolCheckProgress = writable<{ done: number; total: number } | null>(null);
export const poolStopping = writable(false);

export interface PoolResult {
	title: string;
	picked: number;
	batch: ipc.BatchRecord | null;
	problem: string | null;
}
export const poolResults = writable<PoolResult[]>([]);
export const poolProgress = writable<{
	video: number;
	videos: number;
	title: string;
	cardsBefore: number;
	cards: number;
} | null>(null);
let stopping = false;
const minedThisSession = new Set<string>();

export function within(path: string, folder: string): boolean {
	return path === folder || path.startsWith(folder.replace(/[\\/]$/, '') + sepOf(folder));
}

const sepOf = (path: string) => (path.includes('\\') ? '\\' : '/');

export const poolVideos = derived([poolFolders, settings], ([$folders, $settings]): PoolVideo[] => {
	const { roots, excluded } = $settings?.pool ?? { roots: [], excluded: [] };
	return $folders
		.filter((f) => roots.some((r) => within(f.path, r)))
		.filter((f) => !excluded.some((e) => within(f.path, e)))
		.flatMap((f) => f.videos.map((video) => ({ folder: f.path, video })));
});

export const readable = (v: ipc.PoolVideo): boolean =>
	v.subtitles_beside || v.subtitles_inside !== false;

export async function scanPool(roots?: string[]): Promise<void> {
	const rescan = !roots;
	if (!roots) {
		roots = get(settings)?.pool.roots ?? [];
		poolFolders.set([]);
	}
	let listing = true;
	const listed = () => {
		if (listing) scansListing.update((n) => n - 1);
		listing = false;
	};
	scansListing.update((n) => n + 1);
	scansRunning.update((n) => n + 1);
	try {
		await ipc.scanPoolFolders(roots, get(settings)?.pool.excluded ?? [], rescan, (event) => {
			if (event.kind === 'folder') {
				poolFolders.update((f) => (f.some((o) => o.path === event.path) ? f : [...f, event]));
			} else if (event.kind === 'listed') {
				listed();
			} else {
				poolFolders.update((all) =>
					all.map((f) =>
						within(event.path, f.path)
							? {
									...f,
									videos: f.videos.map((v) =>
										v.path === event.path ? { ...v, subtitles_inside: event.inside } : v
									)
								}
							: f
					)
				);
			}
		});
	} catch (err) {
		lastError.set({ title: 'Pool mining', message: String(err), detail: null });
	} finally {
		listed();
		scansRunning.update((n) => n - 1);
	}
}

/** The number of cards a file has, when it's enough to leave it out of the pool. */
export function skippedFor(file: ipc.PoolFile, pool: ipc.PoolMine): number | null {
	const cards = file.mined_before?.notes ?? 0;
	return pool.skip_mined_cards !== null && cards >= pool.skip_mined_cards ? cards : null;
}

export async function readPool(cancelled: () => boolean): Promise<void> {
	const pooled = get(poolVideos);
	poolEntries.set(
		pooled.map((v) =>
			readable(v.video)
				? { ...v, status: 'waiting' }
				: { ...v, status: 'failed', message: 'No Japanese subtitles', noSubtitles: true }
		)
	);
	const videos = pooled.filter((v) => readable(v.video));
	poolPicks.set(null);
	poolReading.set(true);
	const index = new Map(pooled.map((v, i) => [v.video.path, i]));
	const update = (path: string, entry: (video: PoolVideo) => PoolEntry) =>
		poolEntries.update((all) => {
			const i = index.get(path);
			return i === undefined ? all : all.map((e, j) => (j === i ? entry(e) : e));
		});
	try {
		await ipc.analyzePool(
			[...videos]
				.sort((a, b) => Number(b.video.subtitles_beside) - Number(a.video.subtitles_beside))
				.map((v) => v.video.path),
			(event) => {
				if (event.kind === 'failed') {
					update(event.path, ({ folder, video }) => ({
						folder,
						video,
						status: 'failed',
						message: event.message,
						noSubtitles: event.no_subtitles
					}));
					return;
				}
				update(event.path, ({ folder, video }) => ({ folder, video, status: 'read', file: event }));
			}
		);
	} catch (err) {
		lastError.set({ title: 'Pool mining', message: String(err), detail: null });
	} finally {
		poolReading.set(false);
		poolStopping.set(false);
	}
	if (!cancelled()) await pickPool();
}

export function stopReading(): void {
	if (get(poolReading)) poolStopping.set(true);
	void ipc.stopPoolAnalysis();
}

export function poolFiles(entries: PoolEntry[], pool: ipc.PoolMine): ipc.PoolFile[] {
	return entries.flatMap((e) =>
		e.status === 'read' && skippedFor(e.file, pool) === null ? [e.file] : []
	);
}

function showOf(file: ipc.PoolFile, roots: string[]): string {
	return roots.find((r) => within(file.path, r)) ?? file.path;
}

function pick(pool: PreparedPool, s: ipc.SettingsData) {
	const prefs = s.auto_mine;
	const partOnly = get(partOnlyTerms);
	return poolPick(pool, {
		prefs,
		horizon: get(knowledge)?.horizon ?? DEFAULT_HORIZON,
		isMined: (t) => minedThisSession.has(termKey(t)),
		isPartOnly: (t) => partOnly.has(termKey(t)),
		minedSentences: new Set([...get(minedSentences), ...get(sessionMinedSentences)]),
		normalize: normalizeSentence,
		cards: poolCards(
			pool.files.length,
			prefs.stop === 'count' ? prefs.limit : prefs.max_cards,
			s.pool.max_cards
		)
	});
}

let pickTimings = { pick_ms: 0, check_ms: 0 };

const paint = () => new Promise((resolve) => requestAnimationFrame(() => setTimeout(resolve)));

export async function pickPool(): Promise<void> {
	const s = get(settings);
	if (!s) return;
	const entries = get(poolEntries);
	const files = poolFiles(entries, s.pool);
	const leftOut = entries.flatMap((e) =>
		e.status === 'read' && skippedFor(e.file, s.pool) !== null ? [e.file] : []
	);
	poolPicking.set(true);
	const pickStarted = performance.now();
	let prepared: PreparedPool;
	let result: ReturnType<typeof pick>;
	try {
		await paint();
		prepared = preparePool(
			files,
			leftOut,
			(file) => showOf(file, s.pool.roots),
			(merged) =>
				applyControls(merged.terms, merged.sentences, {
					search: '',
					showPossibleKnownMatches: get(showPossibleKnownMatches),
					sort: { field: 'frequency', dir: 'asc' },
					pos: get(posEnabled),
					freq: null,
					jlpt: get(jlptEnabled)
				}),
			normalizeSentence
		);
		result = pick(prepared, s);
		poolPicks.set({ files, ...result });
	} finally {
		poolPicking.set(false);
	}
	const checkStarted = performance.now();
	pickTimings = { pick_ms: Math.round(checkStarted - pickStarted), check_ms: 0 };
	poolChecking.set(true);
	try {
		let pending = result.picks;
		while (pending.length > 0) {
			let done = 0;
			poolCheckProgress.set({ done, total: pending.length });
			const found = await Promise.all(
				pending.map((p) =>
					pickEntry(files[p.file], p).then((entry) => {
						poolCheckProgress.set({ done: ++done, total: pending.length });
						return entry;
					})
				)
			);
			if (found.every((f) => f?.index !== null)) break;
			const before = new Set(result.picks.map((p) => p.item.key));
			await paint();
			result = pick(prepared, s);
			poolPicks.set({ files, ...result });
			pending = result.picks.filter((p) => !before.has(p.item.key));
		}
	} finally {
		pickTimings.check_ms = Math.round(performance.now() - checkStarted);
		poolChecking.set(false);
		poolCheckProgress.set(null);
	}
}

function pickEntry(file: ipc.PoolFile, pick: PoolPick): Promise<ipc.DefaultEntry | null> {
	const term = file.terms.find((t) => termKey(t) === pick.item.key);
	return defaultEntry(pick.item.key, pick.item.lemma, null, term?.lexeme ?? null);
}

function queueItem(file: ipc.PoolFile, pick: PoolPick): QueueItem {
	const term = file.terms.find((t) => termKey(t) === pick.item.key)!;
	const [index, start] = term.sentence_references[pick.occIdx];
	const sentence = file.sentences[index];
	return {
		lemma: term.lemma_form,
		key: pick.item.key,
		surface: termHighlightText(term, { sentence, start }),
		sentence: sentence.text,
		timestamp: sentence.timestamp
	};
}

export async function minePool(files: ipc.PoolFile[], picks: PoolPick[]): Promise<void> {
	const byFile = files
		.map((file, f) => ({ file, picks: picks.filter((p) => p.file === f) }))
		.filter((g) => g.picks.length > 0);
	const cards = picks.length;
	if (!(await useLocalMode())) return;
	poolResults.set([]);
	poolRunning.set(true);
	stopping = false;
	void ipc
		.prefetchPoolMedia(
			byFile.map(({ file, picks }) => [
				file.path,
				picks.flatMap((p) => queueItem(file, p).timestamp ?? [])
			])
		)
		.catch(() => {});
	const record = (result: PoolResult) => poolResults.update((r) => [...r, result]);
	const started = Date.now();
	const runStarted = performance.now();
	const videos: VideoTimings[] = [];
	try {
		for (const [n, { file, picks }] of byFile.entries()) {
			if (stopping) break;
			poolProgress.set({
				video: n + 1,
				videos: byFile.length,
				title: file.title,
				cardsBefore: byFile.slice(0, n).reduce((sum, g) => sum + g.picks.length, 0),
				cards
			});
			const base = { title: file.title, picked: picks.length };
			const timings: VideoTimings = { title: file.title, read: file.steps, batch_ms: 0, items: [] };
			videos.push(timings);
			const before = get(lastBatch);
			const onStep: OnStep = (phase, item, ms, steps) =>
				timings.items.push({ lemma: item.lemma, phase, ms: Math.round(ms), steps });
			const batchStarted = performance.now();
			const items = await Promise.all(
				picks.map(async (p) => ({
					...queueItem(file, p),
					entryIndex: (await pickEntry(file, p))?.index ?? undefined
				}))
			);
			const finished = await mineQueue(items, true, { source: file.batch_source, onStep });
			timings.batch_ms = Math.round(performance.now() - batchStarted);
			const batch = get(lastBatch);
			const ran = batch && batch !== before ? batch : null;
			const made = ran?.items.filter((i) => i.outcome.status === 'created') ?? [];
			for (const item of made) minedThisSession.add(item.key);
			if (made.length > 0) await ipc.markMediaProcessed(file.batch_source.fingerprint);
			record({ ...base, batch: ran, problem: ran ? null : 'Mining didn’t start' });
			if (!finished) break;
		}
	} catch (err) {
		lastError.set({ title: 'Pool mining', message: String(err), detail: null });
	} finally {
		void ipc.stopPoolMedia().catch(() => {});
		void refreshMinedState(true);
		poolRunning.set(false);
		poolProgress.set(null);
		const report = {
			total_ms: Math.round(performance.now() - runStarted),
			...pickTimings,
			totals: stepTotals(videos),
			videos
		};
		void ipc.savePoolTimings(started, report).catch(() => {});
	}
}

interface VideoTimings {
	title: string;
	read: ipc.Steps;
	batch_ms: number;
	items: { lemma: string; phase: string; ms: number; steps: ipc.Steps }[];
}

function stepTotals(videos: VideoTimings[]): Record<string, number> {
	const totals: Record<string, number> = {};
	const add = (step: string, ms: number) => (totals[step] = (totals[step] ?? 0) + ms);
	for (const video of videos) {
		for (const [step, ms] of video.read) add(`read.${step}`, ms);
		add('batch', video.batch_ms);
		for (const item of video.items) {
			add(`${item.phase}.attempt`, item.ms);
			for (const [step, ms] of item.steps) add(`${item.phase}.${step}`, ms);
		}
	}
	return totals;
}

export function stopPool(): void {
	stopping = true;
}
