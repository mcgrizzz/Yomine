import { derived, get, writable } from 'svelte/store';
import * as ipc from '$lib/ipc';
import { DEFAULT_HORIZON, type NextInLine } from '$lib/autopick';
import { poolCards, poolPick, preparePool, type PoolPick, type PreparedPool } from '$lib/pool';
import { applyControls, termKey } from '$lib/table';
import { termHighlightText } from '$lib/components/SentenceView.svelte';
import { lastBatch, mineQueue, type OnStep } from './batches';
import { jlptEnabled, posEnabled } from './controls';
import { fileResult, openPoolVideo } from './file';
import { showPossibleKnownMatches } from './knowledgeView';
import {
	defaultEntry,
	minedSentences,
	normalizeSentence,
	partOnlyTerms,
	poolRunning,
	sessionMinedSentences,
	type QueueItem
} from './mining';
import { knowledge } from './status';
import { settings } from './settings';
import { lastError } from './ui';

/** The folders under the pool's roots that hold videos, as scanned. */
export const poolFolders = writable<ipc.PoolFolder[]>([]);
export const poolScanning = writable(false);
/** Set while videos without subtitle files are probed for embedded ones, after the scan. */
export const poolProbing = writable(false);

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

/** The videos being read for the pool, in pool order. */
export const poolEntries = writable<PoolEntry[]>([]);
export const poolReading = writable(false);

export interface PoolPicks {
	/** The files picked from, by index in `picks`. */
	files: ipc.PoolFile[];
	picks: PoolPick[];
	next: NextInLine[];
}
export const poolPicks = writable<PoolPicks | null>(null);
/** Set while the picks are worked out from the videos read. */
export const poolPicking = writable(false);
export const poolChecking = writable(false);
/** How many picks Yomitan has answered for, while they're checked. */
export const poolCheckProgress = writable<{ done: number; total: number } | null>(null);
/** Set once reading was asked to stop, until the video being read is done. */
export const poolStopping = writable(false);

export interface PoolResult {
	title: string;
	picked: number;
	batch: ipc.BatchRecord | null;
	/** Why nothing was mined from it. */
	problem: string | null;
}
export const poolResults = writable<PoolResult[]>([]);
/** The video a pool is mining, counted from 1, while it runs. */
export const poolProgress = writable<{
	video: number;
	videos: number;
	title: string;
	/** The pool's cards in the videos before this one, and in all. */
	cardsBefore: number;
	cards: number;
} | null>(null);
let stopping = false;
/** Terms pools mined this session, by `termKey`. */
const minedThisSession = new Set<string>();

/** Whether `path` is `folder` or inside it. */
export function within(path: string, folder: string): boolean {
	return path === folder || path.startsWith(folder.replace(/[\\/]$/, '') + sepOf(folder));
}

const sepOf = (path: string) => (path.includes('\\') ? '\\' : '/');

/** The scanned videos left in once excluded folders are taken out. */
export const poolVideos = derived([poolFolders, settings], ([$folders, $settings]): PoolVideo[] => {
	const excluded = $settings?.pool.excluded ?? [];
	return $folders
		.filter((f) => !excluded.some((e) => within(f.path, e)))
		.flatMap((f) => f.videos.map((video) => ({ folder: f.path, video })));
});

/** Whether a scanned video can give subtitles: a file beside it, or a track inside it that
 * the probe found or hasn't ruled out. */
export const readable = (v: ipc.PoolVideo): boolean =>
	v.subtitles_beside || v.subtitles_inside !== false;

/** Scans `roots`, by default all of the pool's afresh. */
export async function scanPool(roots?: string[]): Promise<void> {
	if (!roots) {
		roots = get(settings)?.pool.roots ?? [];
		poolFolders.set([]);
	}
	poolScanning.set(true);
	poolProbing.set(true);
	try {
		await ipc.scanPoolFolders(roots, get(settings)?.pool.excluded ?? [], (event) => {
			if (event.kind === 'folder') {
				poolFolders.update((f) => (f.some((o) => o.path === event.path) ? f : [...f, event]));
			} else if (event.kind === 'listed') {
				poolScanning.set(false);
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
		poolScanning.set(false);
		poolProbing.set(false);
	}
}

/** The number of cards a file has, when it's enough to leave it out of the pool. */
export function skippedFor(file: ipc.PoolFile, pool: ipc.PoolMine): number | null {
	const cards = file.mined_before?.notes ?? 0;
	return pool.skip_mined_cards !== null && cards >= pool.skip_mined_cards ? cards : null;
}

/** Reads each video, then picks across those not left out, unless `cancelled` by then. */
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
			// A video without a subtitle file beside it is read whole to extract its own, so the
			// quick ones go first and stopping early still has them.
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

/** Stops after the video being read. */
export function stopReading(): void {
	if (get(poolReading)) poolStopping.set(true);
	void ipc.stopPoolAnalysis();
}

/** The files the pool picks from: read, and not left out for their cards in Anki. */
export function poolFiles(entries: PoolEntry[], pool: ipc.PoolMine): ipc.PoolFile[] {
	return entries.flatMap((e) =>
		e.status === 'read' && skippedFor(e.file, pool) === null ? [e.file] : []
	);
}

/** The pool's added folder a video is under: its show, for spreading the cards. */
function showOf(file: ipc.PoolFile, roots: string[]): string {
	return roots.find((r) => within(file.path, r)) ?? file.path;
}

function pick(pool: PreparedPool, s: ipc.SettingsData) {
	const prefs = s.auto_mine;
	const partOnly = get(partOnlyTerms);
	return poolPick(pool, {
		prefs,
		horizon: get(knowledge)?.horizon ?? DEFAULT_HORIZON,
		// Anki's cards are filtered out when a file is read, but that snapshot can predate
		// what this session mined.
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

/** How long the last picking and its Yomitan check took, for the run's timings. */
let pickTimings = { pick_ms: 0, check_ms: 0 };

/** Lets the dialog show what's next before work holds the window. */
const paint = () => new Promise((resolve) => requestAnimationFrame(() => setTimeout(resolve)));

/** Picks across the pool. Picks Yomitan can't define whole give way to the next in line. */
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
			// The table's frequency bounds are the open file's, so only its type and JLPT
			// filters apply.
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
				pending.map((p) => {
					const term = files[p.file].terms.find((t) => termKey(t) === p.item.key);
					return defaultEntry(p.item.key, p.item.lemma, null, term?.lexeme ?? null).then(
						(entry) => {
							poolCheckProgress.set({ done: ++done, total: pending.length });
							return entry;
						}
					);
				})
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

/** The queue item a pick mines, from its own file's occurrence. */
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

/** Mines `picks` file by file: opens each, runs an ordinary batch for its picks, and marks
 * it processed once a card was made from it. */
export async function minePool(files: ipc.PoolFile[], picks: PoolPick[]): Promise<void> {
	const byFile = files
		.map((file, f) => ({ file, picks: picks.filter((p) => p.file === f) }))
		.filter((g) => g.picks.length > 0);
	const cards = picks.length;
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
			const timings: VideoTimings = {
				title: file.title,
				read: file.steps,
				open_ms: 0,
				batch_ms: 0,
				items: []
			};
			videos.push(timings);
			const openStarted = performance.now();
			const opened = await openPoolVideo(file.path);
			timings.open_ms = Math.round(performance.now() - openStarted);
			if (!opened) {
				record({ ...base, batch: null, problem: 'It couldn’t be opened' });
				continue;
			}
			const loaded = get(fileResult)?.batch_source;
			if (
				loaded?.fingerprint !== file.batch_source.fingerprint ||
				loaded.locator !== file.batch_source.locator
			) {
				record({ ...base, batch: null, problem: 'Its subtitles changed since it was read' });
				continue;
			}
			const before = get(lastBatch);
			const onStep: OnStep = (phase, item, ms, steps) =>
				timings.items.push({ lemma: item.lemma, phase, ms: Math.round(ms), steps });
			const batchStarted = performance.now();
			const finished = await mineQueue(
				picks.map((p) => queueItem(file, p)),
				true,
				true,
				onStep
			);
			timings.batch_ms = Math.round(performance.now() - batchStarted);
			const batch = get(lastBatch);
			const ran = batch && batch !== before ? batch : null;
			const made = ran?.items.filter((i) => i.outcome.status === 'created') ?? [];
			for (const item of made) minedThisSession.add(item.key);
			if (made.length > 0) await ipc.markMediaProcessed(file.batch_source.fingerprint);
			record({ ...base, batch: ran, problem: ran ? null : 'Mining didn’t start' });
			// Stopped, or failed in a way the next video would too (Anki closed).
			if (!finished) break;
		}
	} catch (err) {
		lastError.set({ title: 'Pool mining', message: String(err), detail: null });
	} finally {
		void ipc.stopPoolMedia().catch(() => {});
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
	/** Reading it for the pool, before the run. */
	read: ipc.Steps;
	open_ms: number;
	batch_ms: number;
	items: { lemma: string; phase: string; ms: number; steps: ipc.Steps }[];
}

/** Each step's time summed across the run, with opening and the rest of each batch. */
function stepTotals(videos: VideoTimings[]): Record<string, number> {
	const totals: Record<string, number> = {};
	const add = (step: string, ms: number) => (totals[step] = (totals[step] ?? 0) + ms);
	for (const video of videos) {
		for (const [step, ms] of video.read) add(`read.${step}`, ms);
		add('open', video.open_ms);
		add('batch', video.batch_ms);
		for (const item of video.items) {
			add(`${item.phase}.attempt`, item.ms);
			for (const [step, ms] of item.steps) add(`${item.phase}.${step}`, ms);
		}
	}
	return totals;
}

/** Stops the pool once the batch running stops. */
export function stopPool(): void {
	stopping = true;
}
