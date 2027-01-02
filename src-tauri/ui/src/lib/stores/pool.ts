import { derived, get, writable, type Readable } from 'svelte/store';
import * as ipc from '$lib/ipc';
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
	normalizeSentence,
	partOnlyTerms,
	playerBusy,
	poolRunning,
	refreshMinedState,
	sessionMinedSentences,
	wasMinedThisSession,
	yomitanReachable
} from './mining';
import { horizon } from './scoring';
import { ankiStatus, ensureToolsReady } from './status';
import { setPoolMine, settings } from './settings';
import { activeView, reportError, showMessage } from './ui';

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

export interface PoolPicks {
	files: ipc.PoolFile[];
	picks: PoolPick[];
	next: PoolNext[];
	counts: Map<string, number>;
}

export interface PoolRun extends Omit<PoolPicks, 'next'> {
	session: { id: string; label: string };
	startedAt: number;
}

export interface HarvestFilter {
	id: string;
	label: string;
	paths: Set<string>;
}

interface Shared {
	id: symbol;
	entries: PoolEntry[];
	/** Set when a harvest starts, so changing the saved ones for the next leaves it alone. */
	rules: RuleChoices;
	fileFilters: { showPossibleKnownMatches: boolean; jlpt: Record<string, boolean> };
	/** The Anki profile the harvest started in, or was first mined in when Anki was closed then. */
	collection: string | null;
	filter: HarvestFilter | null;
}

interface PickRun {
	id: symbol;
	picking: boolean;
	checking: { done: number; total: number } | null;
}

interface Picking {
	shared: Shared;
	choices: PoolChoices;
	minesNext: boolean;
	pickRun: PickRun | null;
}

interface Mining {
	shared: Shared;
	run: PoolRun;
	feed: FeedCard[];
}

type Harvest =
	| { stage: 'idle' }
	| (Picking & { stage: 'read'; picks: PoolPicks | null; stopping: boolean })
	| (Picking & { stage: 'review'; picks: PoolPicks; remainder: boolean })
	| (Mining & { stage: 'mine'; current: string | null; stopping: boolean })
	| (Mining & { stage: 'done'; problems: Map<string, string> });
export type HarvestStage = Harvest['stage'];
type At<S extends HarvestStage> = Extract<Harvest, { stage: S }>;

export const harvest = writable<Harvest>({ stage: 'idle' });

function at<S extends HarvestStage>(...stages: S[]): At<S> | null {
	const h = get(harvest);
	return stages.some((stage) => stage === h.stage) ? (h as At<S>) : null;
}

function change<H extends Harvest>(h: H | null, to: (h: H) => Partial<H>): void {
	if (h) harvest.set({ ...h, ...to(h) });
}

const changeShared = (to: (shared: Shared) => Partial<Shared>): void =>
	change(at('read', 'review', 'mine', 'done'), ({ shared }) => ({
		shared: { ...shared, ...to(shared) }
	}));

/** One part of the harvest. `derived` alone would notify when any other part changes. */
function part<T>(of: (h: Harvest) => T): Readable<T> {
	let last: T;
	return derived(harvest, (h, set: (value: T) => void) => {
		if (of(h) !== last) set((last = of(h)));
	});
}

const NONE: never[] = [];
const NO_CHOICES = noChoices();

export const harvestStage = part((h) => h.stage);
harvestStage.subscribe((stage) => poolRunning.set(stage === 'mine'));
export const poolEntries = part((h) => ('shared' in h ? h.shared.entries : NONE));
export const harvestFilter = part((h) => ('shared' in h ? h.shared.filter : null));
const ruleChoices = part((h) => ('shared' in h ? h.shared.rules : null));
export const poolPicks = part((h) => ('picks' in h ? h.picks : null));
export const poolChoices = part((h) => ('choices' in h ? h.choices : NO_CHOICES));
export const poolMinesNext = part((h) => 'minesNext' in h && h.minesNext);
export const poolPicking = part((h) => 'pickRun' in h && !!h.pickRun?.picking);
export const poolRemainder = part((h) => 'remainder' in h && h.remainder);
export const poolStopping = part((h) => 'stopping' in h && h.stopping);
export const poolRun = part((h) => ('run' in h ? h.run : null));
export const poolFeed = part((h) => ('feed' in h ? h.feed : NONE));

export const harvestRules = derived(
	[settings, ruleChoices],
	([s, choices]) => s && choices && rulesFrom(choices, s.auto_mine)
);
export const poolChosen = derived([poolPicks, poolChoices], ([$picks, $choices]) =>
	($picks?.picks ?? []).filter((p) => !$choices.unticked.has(p.item.key))
);

const cardId = (file: ipc.PoolFile, item: ipc.BatchItem) => `${file.path}\n${item.key}`;

function feed(file: ipc.PoolFile, item: ipc.BatchItem): void {
	if (item.outcome.status === 'unattempted') return;
	const id = cardId(file, item);
	change(at('mine', 'done'), ({ feed }) => ({
		feed: feed.some((c) => c.id === id)
			? feed.map((c) => (c.id === id ? { ...c, item } : c))
			: [{ id, path: file.path, item, at: Date.now(), preview: null }, ...feed]
	}));
}

// Retrying or undoing a finished run's cards from History changes what the run shows of them.
batchHistory.subscribe((batches) => {
	const run = at('done')?.run;
	if (!run || !batches) return;
	for (const batch of batches.filter((b) => b.session_id === run.session.id)) {
		const file = run.files.find((f) => f.path === batch.video);
		if (file) for (const item of batch.items) feed(file, item);
	}
});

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

export const harvestProgress = derived(
	[poolEntries, poolRun, poolFeed],
	([$entries, $run, $feed]) =>
		$run
			? { done: $feed.length, total: $run.picks.length }
			: { done: $entries.filter((e) => e.status !== 'waiting').length, total: $entries.length }
);

export const filterHarvest = (filter: HarvestFilter | null): void =>
	changeShared(() => ({ filter }));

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

function resetHarvest(): void {
	if (at('mine')) return;
	if (at('read')) void ipc.stopPoolAnalysis();
	prepared = null;
	forgetLineMedia();
	harvest.set({ stage: 'idle' });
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
	const id = Symbol();
	harvest.set({
		stage: 'read',
		shared: {
			id,
			entries: asListed(videos).map((video) =>
				video.subtitles === 'none'
					? { video, status: 'failed', message: 'No Japanese subtitles', noSubtitles: true }
					: { video, status: 'waiting' }
			),
			rules: rules ?? { ...savedChoices(pool), perVideo: get(nextPerVideo) },
			fileFilters: {
				showPossibleKnownMatches: get(showPossibleKnownMatches),
				jlpt: get(jlptEnabled)
			},
			collection: null,
			filter: null
		},
		picks: null,
		choices: noChoices(),
		minesNext: mineAfter,
		pickRun: null,
		stopping: false
	});
	activeView.set('harvest');
	const collection = await ipc.getAnkiProfile().catch(() => null);
	if (at('read')?.shared.id !== id) return;
	changeShared(() => ({ collection }));
	await readWaiting();
}

/** Reads the waiting videos and picks from all that are read. One it stops before is `unread`
 * again. */
async function readWaiting(unread: Map<string, PoolEntry> = new Map()): Promise<void> {
	const { id, entries } = at('read')!.shared;
	const late = () => at('read')?.shared.id !== id;
	const generation = collectionGeneration();
	const update = (path: string, entry: (video: HarvestVideo) => PoolEntry) =>
		changeShared(({ entries }) => ({
			entries: entries.map((e) => (e.video.path === path ? entry(e.video) : e))
		}));
	try {
		await ipc.analyzePool(
			inReadingOrder(entries)
				.filter((e) => e.status === 'waiting')
				.map((e) => e.video.path),
			(event) => {
				if (late()) return;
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
		if (late()) return;
		change(at('read'), () => ({ minesNext: false }));
		reportError('Couldn’t read the videos', err);
	}
	if (late()) return;
	changeShared(({ entries }) => ({
		entries: entries.map((e) => (e.status === 'waiting' && unread.get(e.video.path)) || e)
	}));
	change(at('read'), () => ({ stopping: false }));
	const read = at('read')!;
	if (read.picks) showPicks(read, read.picks);
	await pickPool();
}

/** Reads again what couldn't be read. A review keeps its picks and choices and gains theirs; a run
 * that's over, or the rest of one, gives way to a new harvest of them. */
export async function retryUnread(): Promise<void> {
	const unread = get(poolUnread);
	const h = at('review', 'done');
	if (!h || unread.length === 0) return;
	if (h.stage === 'done' || h.remainder) {
		resetHarvest();
		return startHarvest(
			unread.map((e) => e.video),
			false,
			h.shared.rules
		);
	}
	if (!(await ensureToolsReady())) return;
	const review = at('review');
	if (review?.shared.id !== h.shared.id) return;
	const before = new Map(unread.map((e) => [e.video.path, e]));
	const { shared, picks, choices, minesNext } = review;
	const entries = shared.entries.map((e): PoolEntry =>
		before.has(e.video.path) ? { video: e.video, status: 'waiting' } : e
	);
	harvest.set({
		stage: 'read',
		shared: { ...shared, entries },
		picks,
		choices,
		minesNext,
		pickRun: null,
		stopping: false
	});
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
	change(at('read'), () => ({ minesNext: false, stopping: true }));
	void ipc.stopPoolAnalysis();
}

export const reviewFirst = (): void => change(at('review'), () => ({ minesNext: false }));

export function discardHarvest(): void {
	resetHarvest();
	activeView.set('library');
}

export function setHarvestRules(rules: HarvestRules): void {
	const shown = get(harvestRules);
	if (shown) changeShared((h) => ({ rules: choicesFrom(rules, shown, h.rules.perVideo) }));
	repickInReview();
}

function pick(pool: PreparedPool, s: ipc.SettingsData, rules: HarvestRules): PoolPicks {
	const prefs = s.auto_mine;
	const partOnly = get(partOnlyTerms);
	const picked = poolPick(
		pool,
		{
			prefs,
			horizon: get(horizon),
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

/** Merging the videos is the slow part, so picking again with other limits reuses it. */
let prepared: { entries: PoolEntry[]; rules: string; pool: PreparedPool } | null = null;

function prepare({ entries, fileFilters }: Shared, skip: number | null): PreparedPool {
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
				...fileFilters
			}),
		normalizeSentence
	);
	prepared = { entries, rules, pool };
	return pool;
}

export const pickSentences = (key: string): PoolPick[] =>
	prepared ? sentencesFor(prepared.pool, key) : [];

const paint = () => new Promise((resolve) => requestAnimationFrame(() => setTimeout(resolve)));

const showPicks = (from: At<'read' | 'review'>, picks: PoolPicks): void => {
	const { shared, choices, minesNext, pickRun } = from;
	harvest.set({ stage: 'review', shared, picks, choices, minesNext, pickRun, remainder: false });
};

async function pickPool(): Promise<void> {
	const s = get(settings);
	const h = at('read', 'review');
	if (!s || !h) return;
	const id = Symbol();
	const late = () => at('read', 'review')?.pickRun?.id !== id;
	const progress = (picking: boolean, checking: PickRun['checking']) =>
		change(at('read', 'review'), () => ({ pickRun: { id, picking, checking } }));
	const rules = rulesFrom(h.shared.rules, s.auto_mine);
	progress(true, h.pickRun?.checking ?? null);
	try {
		const checked = new Set<string>();
		for (;;) {
			await paint();
			if (late()) return;
			const pool = prepare(h.shared, rules.skip);
			const picks = pick(pool, s, rules);
			showPicks(at('read', 'review')!, picks);
			const pending = picks.picks.filter((p) => !checked.has(p.item.key));
			let done = 0;
			progress(false, { done, total: pending.length });
			const found = await Promise.all(
				pending.map(async (p) => {
					checked.add(p.item.key);
					const entry = await pickEntry(pool.files[p.file], p);
					done++;
					if (!late()) progress(false, { done, total: pending.length });
					return entry;
				})
			);
			if (late()) return;
			if (found.every((f) => f?.index !== null)) break;
		}
	} catch (err) {
		if (late()) return;
		reportError('Couldn’t pick terms', err);
		if (at('read')) return resetHarvest();
		reviewFirst();
	}
	const { minesNext } = at('review')!;
	change(at('review'), () => ({ minesNext: false, pickRun: null }));
	if (!minesNext) return;
	const blocked = get(harvestBlocked);
	if (blocked) showMessage({ kind: 'warning', title: 'Harvest not mined yet', text: blocked });
	else await mineHarvest();
}

const repickInReview = (): void => {
	if (at('review')?.remainder === false) void pickPool();
};

derived([settings, posEnabled], ([s, pos]) => JSON.stringify([s?.auto_mine, pos])).subscribe(
	repickInReview
);

function pickEntry(file: ipc.PoolFile, pick: PoolPick): Promise<ipc.DefaultEntry | null> {
	const { key, lemma } = pick.item;
	return defaultEntry(key, lemma, null, termIn(file, key)?.lexeme ?? null);
}

function choose(
	to: (choices: PoolChoices, files: ipc.PoolFile[]) => void,
	picks: (picks: PoolPicks) => PoolPicks = (p) => p
): void {
	change(at('review'), (h) => {
		const choices = {
			unticked: new Set(h.choices.unticked),
			added: new Set(h.choices.added),
			entries: new Map(h.choices.entries),
			sentences: new Map(h.choices.sentences)
		};
		to(choices, h.picks.files);
		return { choices, picks: picks(h.picks) };
	});
}

const replacePick =
	(key: string, to: (pick: PoolPick, files: ipc.PoolFile[]) => PoolPick) => (p: PoolPicks) => ({
		...p,
		picks: p.picks.map((x) => (x.item.key === key ? to(x, p.files) : x))
	});

export const tickPicks = (keys: string[], on: boolean): void =>
	choose(({ unticked }) => {
		for (const key of keys) {
			if (on) unticked.delete(key);
			else unticked.add(key);
		}
	});

export const choosePickEntry = (key: string, entryIndex: number): void =>
	choose(
		({ entries }) => entries.set(key, entryIndex),
		replacePick(key, (pick) => ({ ...pick, entryIndex }))
	);

export const choosePickSentence = (key: string, { file, occIdx }: PoolPick): void =>
	choose(
		({ sentences }, files) => sentences.set(key, { path: files[file].path, occIdx }),
		replacePick(key, (pick, files) => ({
			...pickAt(files, file, key, occIdx),
			entryIndex: pick.entryIndex
		}))
	);

export function addPick({ pick }: PoolNext): void {
	const { key } = pick.item;
	choose(
		({ added, unticked }) => {
			added.add(key);
			unticked.delete(key);
		},
		(p) => ({
			...p,
			picks: [...p.picks, pick],
			next: p.next.filter((n) => n.pick.item.key !== key)
		})
	);
}

export const harvestBlocked = derived(
	[playerBusy, ankiStatus, yomitanReachable],
	([$busy, $anki, $yomitan]) => {
		if ($busy) return 'Wait for the cards being mined to finish.';
		if (!$anki.connected)
			return $yomitan ? 'Anki isn’t connected.' : 'Anki and Yomitan aren’t connected.';
		return $yomitan ? null : 'Yomitan isn’t connected.';
	}
);

export async function mineHarvest(): Promise<void> {
	const h = at('review');
	const chosen = get(poolChosen);
	if (!h || chosen.length === 0 || get(harvestBlocked)) return;
	if ((await mayReplaceLastBatch()) && at('review')?.shared.id === h.shared.id)
		await minePool(h, chosen);
}

export function reviewUntouched(): void {
	const h = at('done');
	const picks = get(poolUntouched);
	if (!h || picks.length === 0) return;
	const { files, counts } = h.run;
	harvest.set({
		stage: 'review',
		shared: { ...h.shared, filter: null },
		picks: { files, counts, picks, next: [] },
		choices: noChoices(),
		minesNext: false,
		pickRun: null,
		remainder: true
	});
}

async function minePool(h: At<'review'>, picks: PoolPick[]): Promise<void> {
	const { files, counts } = h.picks;
	const { entries } = h.shared;
	const byFile = files
		.map((file, f) => ({ file, picks: picks.filter((p) => p.file === f) }))
		.filter((g) => g.picks.length > 0);
	if (get(playerBusy)) return;
	const mined = new Set(byFile.map(({ file }) => file.path));
	const videosOf = entries.flatMap((e) => (mined.has(e.video.path) ? [e.video] : []));
	const startedAt = Date.now();
	const run: PoolRun = {
		files,
		picks,
		counts,
		session: { id: `harvest-${startedAt}`, label: harvestLabel(videosOf) },
		startedAt
	};
	const handled = new Set(
		entries
			.filter((e) => e.status === 'read' || (e.status === 'failed' && e.noSubtitles))
			.map((e) => e.video.path)
	);
	pickedVideos.update((picked) => new Set([...picked].filter((path) => !handled.has(path))));
	// Held between videos too, so nothing else can mine or switch modes in the gaps.
	playerBusy.set(true);
	harvest.set({ stage: 'mine', shared: h.shared, run, feed: [], current: null, stopping: false });
	void ipc
		.prefetchPoolMedia(
			byFile.map(({ file, picks }) => [file.path, picks.flatMap((p) => p.item.timestamp ?? [])])
		)
		.catch(() => {});
	let { collection } = h.shared;
	const problems = new Map<string, string>();
	try {
		collection ??= await ipc.getAnkiProfile();
		for (const { file, picks } of byFile) {
			if (at('mine')?.stopping) break;
			change(at('mine'), () => ({ current: file.path }));
			const before = get(lastBatch);
			const source: PoolBatch = {
				source: file.batch_source,
				video: file.path,
				collection,
				session: run.session,
				onStep: (item) => feed(file, item),
				onPreview: (item, preview) =>
					change(at('mine', 'done'), ({ feed }) => ({
						feed: feed.map((c) => (c.id === cardId(file, item) ? { ...c, preview } : c))
					}))
			};
			const items = await Promise.all(
				picks.map(async (p) => ({
					...p.item,
					entryIndex: p.entryIndex ?? (await pickEntry(file, p))?.index ?? undefined
				}))
			);
			if (at('mine')?.stopping) break;
			const finished = await mineQueue(items, true, source);
			const batch = get(lastBatch);
			const ran = batch && batch !== before ? batch : null;
			collection ??= ran?.collection ?? null;
			for (const item of ran?.items ?? []) feed(file, item);
			if (!ran) problems.set(file.path, 'Mining didn’t start');
			if (!finished) break;
		}
	} catch (err) {
		reportError('The harvest stopped', err);
	} finally {
		void ipc.stopPoolMedia().catch(() => {});
		void refreshMinedState(true);
		void refreshLibrary();
		playerBusy.set(false);
		const { shared, feed } = at('mine')!;
		harvest.set({ stage: 'done', shared: { ...shared, collection }, run, feed, problems });
	}
}

export function stopPool(): void {
	change(at('mine'), () => ({ stopping: true }));
	cancelQueue();
}
