import { derived, get, writable } from 'svelte/store';
import * as ipc from '$lib/ipc';
import { DEFAULT_HORIZON } from '$lib/autopick';
import {
	choicesFrom,
	harvestLabel,
	rulesFrom,
	savedChoices,
	untouched,
	withRules,
	type FeedCard,
	type HarvestRules,
	type RuleChoices
} from '$lib/harvest';
import { isSkipped, rowsOf, type HarvestVideo } from '$lib/library';
import { forgetLineMedia } from '$lib/lineMedia';
import {
	noChoices,
	pickAt,
	poolPick,
	preparePool,
	sentencesFor,
	termIn,
	type PoolChoices,
	type PoolNext,
	type PoolPick,
	type PreparedPool
} from '$lib/pool';
import { applyControls, termKey } from '$lib/table';
import {
	batchHistory,
	cancelQueue,
	lastBatch,
	mayReplaceLastBatch,
	mineQueue,
	type PoolBatch
} from './batches';
import { jlptEnabled, posEnabled } from './controls';
import { showPossibleKnownMatches } from './knowledgeView';
import { keepReadCards, library, pickedVideos, refreshLibrary } from './library';
import {
	collectionGeneration,
	defaultEntry,
	minedSentences,
	miningTerm,
	normalizeSentence,
	partOnlyTerms,
	playerBusy,
	poolRunning,
	refreshMinedState,
	sessionMinedSentences,
	wasMinedThisSession,
	yomitanReachable
} from './mining';
import { ankiStatus, ensureToolsReady, knowledge } from './status';
import { setPoolMine, settings } from './settings';
import { activeView, lastError, showNotice } from './ui';

export type PoolEntry = { video: HarvestVideo } & (
	| { status: 'waiting' }
	| { status: 'read'; file: ipc.PoolFile }
	| { status: 'failed'; message: string; noSubtitles: boolean }
);

const nextPerVideo = writable<number | null | undefined>(undefined);
export const nextRules = derived(
	[settings, nextPerVideo],
	([s, perVideo]) => s && rulesFrom({ ...savedChoices(s.pool), perVideo }, s.auto_mine)
);
export function setNextRules(rules: HarvestRules): void {
	const pool = get(settings)?.pool;
	const shown = get(nextRules);
	if (!pool || !shown) return;
	nextPerVideo.update((perVideo) => choicesFrom(rules, shown, perVideo).perVideo);
	void setPoolMine((pool) => withRules(pool, rules));
}

/** Set when a harvest starts, so changing the saved ones for the next leaves it alone. */
const ruleChoices = writable<RuleChoices | null>(null);
export const harvestRules = derived(
	[settings, ruleChoices],
	([s, choices]) => s && choices && rulesFrom(choices, s.auto_mine)
);
export const poolEntries = writable<PoolEntry[]>([]);
export const poolReading = writable(false);

export interface PoolPicks {
	files: ipc.PoolFile[];
	picks: PoolPick[];
	next: PoolNext[];
	counts: Map<string, number>;
}
export const poolPicks = writable<PoolPicks | null>(null);
export const poolPicking = writable(false);
export const poolChecking = writable(false);
export const poolCheckProgress = writable<{ done: number; total: number } | null>(null);
export const poolStopping = writable(false);
export const poolChoices = writable<PoolChoices>(noChoices());
export const poolChosen = derived([poolPicks, poolChoices], ([$picks, $choices]) =>
	($picks?.picks ?? []).filter((p) => !$choices.unticked.has(p.item.key))
);

export const poolMinesNext = writable(false);
/** Whether the picks are what a stopped run left, which aren't picked again. */
export const poolRemainder = writable(false);

export interface PoolRun {
	files: ipc.PoolFile[];
	picks: PoolPick[];
	session: { id: string; label: string };
	startedAt: number;
	finishedAt: number | null;
	problems: Map<string, string>;
}
export const poolRun = writable<PoolRun | null>(null);
export const poolFeed = writable<FeedCard[]>([]);
export const poolCurrent = writable<string | null>(null);

const cardId = (file: ipc.PoolFile, item: ipc.BatchItem) => `${file.path}\n${item.key}`;

function feed(file: ipc.PoolFile, item: ipc.BatchItem): void {
	if (item.outcome.status === 'unattempted') return;
	const id = cardId(file, item);
	poolFeed.update((cards) =>
		cards.some((c) => c.id === id)
			? cards.map((c) => (c.id === id ? { ...c, item } : c))
			: [{ id, path: file.path, item, at: Date.now(), preview: null }, ...cards]
	);
}

// Retrying or undoing a finished run's cards from History changes what the run shows of them.
batchHistory.subscribe((batches) => {
	const run = get(poolRun);
	if (!run || !batches || get(poolRunning)) return;
	for (const batch of batches.filter((b) => b.session_id === run.session.id)) {
		const file = run.files.find((f) => f.path === batch.video);
		if (file) for (const item of batch.items) feed(file, item);
	}
});

export type HarvestStage = 'idle' | 'read' | 'review' | 'mine' | 'done';
export const harvestStage = derived(
	[poolRunning, poolRun, poolReading, poolPicking, poolPicks],
	([$running, $run, $reading, $picking, $picks]): HarvestStage => {
		if ($running) return 'mine';
		if ($run) return 'done';
		if ($reading) return 'read';
		if ($picks) return 'review';
		return $picking ? 'read' : 'idle';
	}
);

export const poolUntouched = derived([poolRun, poolFeed], ([$run, $feed]) =>
	$run ? untouched($run.picks, $feed) : []
);

export const harvestUnmined = derived(
	[poolRun, poolUntouched, poolChosen],
	([$run, $untouched, $chosen]) => ($run ? $untouched.length : $chosen.length)
);

export const harvestFree = derived(
	[harvestStage, poolUntouched],
	([$stage, $untouched]) => $stage === 'idle' || ($stage === 'done' && $untouched.length === 0)
);

export interface HarvestFilter {
	id: string;
	label: string;
	paths: Set<string>;
}
export const harvestFilter = writable<HarvestFilter | null>(null);

/** The number of cards a video has, when it's enough to leave it out of the pool. The Library can
 * know of cards the file itself doesn't match, as from another release of the episode. */
export function skippedFor(entry: PoolEntry, skip: number | null): number | null {
	if (entry.status !== 'read') return null;
	const cards = Math.max(entry.video.cards, entry.file.mined_before?.notes ?? 0);
	return isSkipped(cards, skip) ? cards : null;
}

export const poolUnread = derived(poolEntries, ($entries) =>
	$entries.flatMap((e) => (e.status === 'failed' && !e.noSubtitles ? [e] : []))
);

let readRun = 0;
/** The Anki profile the harvest started in, or was first mined in when Anki was closed then. */
let collection: string | null = null;

function resetHarvest(): void {
	if (get(poolRunning)) return;
	readRun++;
	pickRun++;
	collection = null;
	if (get(poolReading)) void ipc.stopPoolAnalysis();
	prepared = null;
	forgetLineMedia();
	poolReading.set(false);
	poolStopping.set(false);
	poolPicking.set(false);
	poolChecking.set(false);
	poolCheckProgress.set(null);
	poolMinesNext.set(false);
	poolRemainder.set(false);
	poolEntries.set([]);
	poolPicks.set(null);
	poolChoices.set(noChoices());
	poolRun.set(null);
	poolFeed.set([]);
	harvestFilter.set(null);
}

/** `videos` as the Library has them now: how many cards each has can have changed since. */
function asListed(videos: HarvestVideo[]): HarvestVideo[] {
	const listed = new Map(
		get(library)
			.items.flatMap(rowsOf)
			.flatMap(({ video }) => (video ? [[video.path, video]] : []))
	);
	return videos.map((video) => listed.get(video.path) ?? video);
}

export async function startHarvest(
	videos: HarvestVideo[],
	mineAfter: boolean,
	rules: RuleChoices | null = null
): Promise<void> {
	const pool = get(settings)?.pool;
	if (!pool || videos.length === 0) return;
	if (!(await ensureToolsReady()) || !get(harvestFree)) return;
	resetHarvest();
	ruleChoices.set(rules ?? { ...savedChoices(pool), perVideo: get(nextPerVideo) });
	filters = {
		showPossibleKnownMatches: get(showPossibleKnownMatches),
		jlpt: get(jlptEnabled)
	};
	poolEntries.set(
		asListed(videos).map((video) =>
			video.subtitles === 'none'
				? { video, status: 'failed', message: 'No Japanese subtitles', noSubtitles: true }
				: { video, status: 'waiting' }
		)
	);
	poolMinesNext.set(mineAfter);
	poolReading.set(true);
	activeView.set('harvest');
	const run = readRun;
	const profile = await ipc.getAnkiProfile().catch(() => null);
	if (run !== readRun) return;
	collection = profile;
	if (!(await readWaiting()) || !get(poolMinesNext)) return;
	poolMinesNext.set(false);
	await mineHarvest();
}

/** Reads the waiting videos and picks from all that are read. False when the harvest was dropped
 * meanwhile. One it stops before is `unread` again. */
async function readWaiting(unread: Map<string, PoolEntry> = new Map()): Promise<boolean> {
	const run = readRun;
	const generation = collectionGeneration();
	const update = (path: string, entry: (video: HarvestVideo) => PoolEntry) =>
		poolEntries.update((all) => all.map((e) => (e.video.path === path ? entry(e.video) : e)));
	try {
		await ipc.analyzePool(
			inReadingOrder(get(poolEntries))
				.filter((e) => e.status === 'waiting')
				.map((e) => e.video.path),
			(event) => {
				if (run !== readRun) return;
				if (event.kind === 'failed') {
					const { message, no_subtitles: noSubtitles } = event;
					update(event.path, (video) => ({ video, status: 'failed', message, noSubtitles }));
					return;
				}
				update(event.path, (video) => ({ video, status: 'read', file: event }));
				const { batch_source, mined_before } = event;
				keepReadCards(event.path, batch_source.fingerprint, mined_before?.notes ?? 0, generation);
			}
		);
	} catch (err) {
		if (run !== readRun) return false;
		poolMinesNext.set(false);
		lastError.set({ title: 'Harvest', message: String(err), detail: null });
	}
	if (run !== readRun) return false;
	poolEntries.update((all) =>
		all.map((e) => (e.status === 'waiting' && unread.get(e.video.path)) || e)
	);
	poolReading.set(false);
	poolStopping.set(false);
	void repickPool();
	for (let picked = null; picked !== latestPick;) {
		picked = latestPick;
		await picked;
	}
	return run === readRun;
}

/** Reads again what couldn't be read. A review keeps its picks and choices and gains theirs; a run
 * that's over, or the rest of one, gives way to a new harvest of them. */
export async function retryUnread(): Promise<void> {
	const unread = get(poolUnread);
	if (get(poolRunning) || get(poolReading) || unread.length === 0) return;
	if (get(harvestStage) !== 'review' || get(poolRemainder)) {
		const rules = get(ruleChoices);
		resetHarvest();
		return startHarvest(
			unread.map((e) => e.video),
			false,
			rules
		);
	}
	if (!(await ensureToolsReady())) return;
	const before = new Map(unread.map((e) => [e.video.path, e]));
	poolEntries.update((all) =>
		all.map((e) => (before.has(e.video.path) ? { video: e.video, status: 'waiting' } : e))
	);
	poolReading.set(true);
	await readWaiting(before);
}

/** Subtitles beside a video read at once; those inside it take reading the whole file. */
export const QUICKEST: HarvestVideo['subtitles'][] = ['beside', 'somewhere'];

export const inReadingOrder = (entries: PoolEntry[]): PoolEntry[] =>
	[...entries].sort(
		(a, b) =>
			Number(QUICKEST.includes(b.video.subtitles)) - Number(QUICKEST.includes(a.video.subtitles))
	);

export function reviewReadSoFar(): void {
	poolMinesNext.set(false);
	poolStopping.set(true);
	void ipc.stopPoolAnalysis();
}

export function discardHarvest(): void {
	resetHarvest();
	activeView.set('library');
}

export function setHarvestRules(rules: HarvestRules): void {
	const shown = get(harvestRules);
	if (shown) ruleChoices.update((c) => choicesFrom(rules, shown, c?.perVideo));
	repickInReview();
}

function pick(pool: PreparedPool, s: ipc.SettingsData, rules: HarvestRules): PoolPicks {
	const prefs = s.auto_mine;
	const partOnly = get(partOnlyTerms);
	const picked = poolPick(
		pool,
		{
			prefs,
			horizon: get(knowledge)?.horizon ?? DEFAULT_HORIZON,
			isMined: (t) => wasMinedThisSession(termKey(t)),
			isPartOnly: (t) => partOnly.has(termKey(t)),
			minedSentences: new Set([...get(minedSentences), ...get(sessionMinedSentences)]),
			normalize: normalizeSentence
		},
		rules,
		get(poolChoices)
	);
	return { files: pool.files, counts: pool.counts, ...picked };
}

/** The File view's filters when the harvest started. */
let filters: { showPossibleKnownMatches: boolean; jlpt: Record<string, boolean> } = {
	showPossibleKnownMatches: true,
	jlpt: {}
};

/** Merging the videos is the slow part, so picking again with other limits reuses it. */
let prepared: { entries: PoolEntry[]; rules: string; pool: PreparedPool } | null = null;

function prepare(skip: number | null): PreparedPool {
	const entries = get(poolEntries);
	const pos = get(posEnabled);
	const rules = JSON.stringify([pos, skip]);
	if (prepared?.entries === entries && prepared.rules === rules) return prepared.pool;
	const read = entries.flatMap((e) => (e.status === 'read' ? [e] : []));
	const shows = new Map(read.map((e) => [e.file.path, e.video.show]));
	const pool = preparePool(
		read.filter((e) => skippedFor(e, skip) === null).map((e) => e.file),
		read.filter((e) => skippedFor(e, skip) !== null).map((e) => e.file),
		(file) => shows.get(file.path) ?? file.path,
		(terms, sentences) =>
			applyControls(terms, sentences, {
				search: '',
				sort: { field: 'frequency', dir: 'asc' },
				freq: null,
				pos,
				...filters
			}),
		normalizeSentence
	);
	prepared = { entries, rules, pool };
	return pool;
}

export const pickSentences = (key: string): PoolPick[] =>
	prepared ? sentencesFor(prepared.pool, key) : [];

let pickTimings = { pick_ms: 0, check_ms: 0 };

const paint = () => new Promise((resolve) => requestAnimationFrame(() => setTimeout(resolve)));

let pickRun = 0;
let latestPick: Promise<void> = Promise.resolve();

function repickPool(): Promise<void> {
	latestPick = pickPool().catch((err) => {
		poolMinesNext.set(false);
		lastError.set({ title: 'Harvest', message: String(err), detail: null });
	});
	return latestPick;
}

async function pickPool(): Promise<void> {
	const run = ++pickRun;
	const s = get(settings);
	const choices = get(ruleChoices);
	if (!s || !choices) return;
	const rules = rulesFrom(choices, s.auto_mine);
	poolPicking.set(true);
	try {
		await paint();
		if (run !== pickRun) return;
		const pickStarted = performance.now();
		const pool = prepare(rules.skip);
		let picks = pick(pool, s, rules);
		poolPicks.set(picks);
		poolPicking.set(false);
		const checkStarted = performance.now();
		pickTimings = { pick_ms: Math.round(checkStarted - pickStarted), check_ms: 0 };
		poolChecking.set(true);
		let pending = picks.picks;
		while (pending.length > 0) {
			let done = 0;
			poolCheckProgress.set({ done, total: pending.length });
			const found = await Promise.all(
				pending.map((p) =>
					pickEntry(pool.files[p.file], p).then((entry) => {
						done++;
						if (run === pickRun) poolCheckProgress.set({ done, total: pending.length });
						return entry;
					})
				)
			);
			if (run !== pickRun) return;
			if (found.every((f) => f?.index !== null)) break;
			const before = new Set(picks.picks.map((p) => p.item.key));
			await paint();
			if (run !== pickRun) return;
			picks = pick(pool, s, rules);
			poolPicks.set(picks);
			pending = picks.picks.filter((p) => !before.has(p.item.key));
		}
		pickTimings.check_ms = Math.round(performance.now() - checkStarted);
	} finally {
		if (run === pickRun) {
			poolPicking.set(false);
			poolChecking.set(false);
			poolCheckProgress.set(null);
		}
	}
}

const repickInReview = (): void => {
	if (get(harvestStage) === 'review' && !get(poolRemainder)) void repickPool();
};

derived([settings, posEnabled], ([s, pos]) => JSON.stringify([s?.auto_mine, pos])).subscribe(
	repickInReview
);

function pickEntry(file: ipc.PoolFile, pick: PoolPick): Promise<ipc.DefaultEntry | null> {
	const { key, lemma } = pick.item;
	return defaultEntry(key, lemma, null, termIn(file, key)?.lexeme ?? null);
}

function choose(change: (choices: PoolChoices) => void): void {
	poolChoices.update((c) => {
		const next = {
			unticked: new Set(c.unticked),
			added: new Set(c.added),
			entries: new Map(c.entries),
			sentences: new Map(c.sentences)
		};
		change(next);
		return next;
	});
}

const replacePick = (key: string, change: (pick: PoolPick, files: ipc.PoolFile[]) => PoolPick) =>
	poolPicks.update(
		(p) => p && { ...p, picks: p.picks.map((x) => (x.item.key === key ? change(x, p.files) : x)) }
	);

export const tickPicks = (keys: string[], on: boolean): void =>
	choose(({ unticked }) => {
		for (const key of keys) {
			if (on) unticked.delete(key);
			else unticked.add(key);
		}
	});

export function choosePickEntry(key: string, entryIndex: number): void {
	choose(({ entries }) => entries.set(key, entryIndex));
	replacePick(key, (pick) => ({ ...pick, entryIndex }));
}

export const choosePickSentence = (key: string, { file, occIdx }: PoolPick): void =>
	replacePick(key, (pick, files) => {
		choose(({ sentences }) => sentences.set(key, { path: files[file].path, occIdx }));
		return { ...pickAt(files, file, key, occIdx), entryIndex: pick.entryIndex };
	});

export function addPick({ pick }: PoolNext): void {
	const { key } = pick.item;
	choose(({ added, unticked }) => {
		added.add(key);
		unticked.delete(key);
	});
	poolPicks.update(
		(p) =>
			p && {
				...p,
				picks: [...p.picks, pick],
				next: p.next.filter((n) => n.pick.item.key !== key)
			}
	);
}

export async function mineHarvest(): Promise<void> {
	const picks = get(poolPicks);
	const chosen = get(poolChosen);
	if (!picks || chosen.length === 0) return;
	if (get(playerBusy) || get(miningTerm) !== null) {
		showNotice('Wait for the cards being mined to finish, then mine the Harvest picks');
		return;
	}
	if (!get(ankiStatus).connected || !get(yomitanReachable)) {
		showNotice('Connect Anki and Yomitan, then mine the Harvest picks');
		return;
	}
	if (await mayReplaceLastBatch()) await minePool(picks.files, chosen);
}

export function reviewUntouched(): void {
	const run = get(poolRun);
	const picks = get(poolUntouched);
	if (get(poolRunning) || !run || picks.length === 0) return;
	poolPicks.update((p) => p && { ...p, picks, next: [] });
	poolChoices.set(noChoices());
	poolRemainder.set(true);
	poolRun.set(null);
	poolFeed.set([]);
	harvestFilter.set(null);
}

async function minePool(files: ipc.PoolFile[], picks: PoolPick[]): Promise<void> {
	const byFile = files
		.map((file, f) => ({ file, picks: picks.filter((p) => p.file === f) }))
		.filter((g) => g.picks.length > 0);
	if (get(playerBusy)) return;
	const mined = new Set(byFile.map(({ file }) => file.path));
	const videosOf = get(poolEntries).flatMap((e) => (mined.has(e.video.path) ? [e.video] : []));
	const startedAt = Date.now();
	const run: PoolRun = {
		files,
		picks,
		session: { id: `harvest-${startedAt}`, label: harvestLabel(videosOf) },
		startedAt,
		finishedAt: null,
		problems: new Map()
	};
	poolFeed.set([]);
	poolRun.set(run);
	poolStopping.set(false);
	const handled = new Set(
		get(poolEntries)
			.filter((e) => e.status === 'read' || (e.status === 'failed' && e.noSubtitles))
			.map((e) => e.video.path)
	);
	pickedVideos.update((picked) => new Set([...picked].filter((path) => !handled.has(path))));
	// Held between videos too, so nothing else can mine or switch modes in the gaps.
	playerBusy.set(true);
	poolRunning.set(true);
	void ipc
		.prefetchPoolMedia(
			byFile.map(({ file, picks }) => [file.path, picks.flatMap((p) => p.item.timestamp ?? [])])
		)
		.catch(() => {});
	const runStarted = performance.now();
	const videos: VideoTimings[] = [];
	try {
		collection ??= await ipc.getAnkiProfile();
		for (const { file, picks } of byFile) {
			if (get(poolStopping)) break;
			poolCurrent.set(file.path);
			const timings: VideoTimings = { title: file.title, read: file.steps, batch_ms: 0, items: [] };
			videos.push(timings);
			const before = get(lastBatch);
			const source: PoolBatch = {
				source: file.batch_source,
				video: file.path,
				collection,
				session: run.session,
				onStep: (phase, item, ms, steps) => {
					timings.items.push({ lemma: item.lemma, phase, ms: Math.round(ms), steps });
					feed(file, item);
				},
				onPreview: (item, preview) =>
					poolFeed.update((cards) =>
						cards.map((c) => (c.id === cardId(file, item) ? { ...c, preview } : c))
					)
			};
			const batchStarted = performance.now();
			const items = await Promise.all(
				picks.map(async (p) => ({
					...p.item,
					entryIndex: p.entryIndex ?? (await pickEntry(file, p))?.index ?? undefined
				}))
			);
			if (get(poolStopping)) break;
			const finished = await mineQueue(items, true, source);
			timings.batch_ms = Math.round(performance.now() - batchStarted);
			const batch = get(lastBatch);
			const ran = batch && batch !== before ? batch : null;
			collection ??= ran?.collection ?? null;
			for (const item of ran?.items ?? []) feed(file, item);
			if (!ran) run.problems.set(file.path, 'Mining didn’t start');
			if (!finished) break;
		}
	} catch (err) {
		lastError.set({ title: 'Harvest', message: String(err), detail: null });
	} finally {
		void ipc.stopPoolMedia().catch(() => {});
		void refreshMinedState(true);
		void refreshLibrary();
		poolRun.set({ ...run, finishedAt: Date.now() });
		playerBusy.set(false);
		poolRunning.set(false);
		poolStopping.set(false);
		poolCurrent.set(null);
		const report = {
			total_ms: Math.round(performance.now() - runStarted),
			...pickTimings,
			totals: stepTotals(videos),
			videos
		};
		void ipc.savePoolTimings(run.startedAt, report).catch(() => {});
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
	poolStopping.set(true);
	cancelQueue();
}
