import { derived, get, writable } from 'svelte/store';
import * as ipc from '$lib/ipc';
import { autoPick, type AutoPick, type NextInLine } from '$lib/autopick';
import { sameSource } from '$lib/batch';
import { applyControls, termKey } from '$lib/table';
import { autoLedger, lastBatch, mineQueue } from './batches';
import { freqFilter, jlptEnabled, posEnabled } from './controls';
import { fileResult } from './file';
import { showPossibleKnownMatches } from './knowledgeView';
import {
	defaultEntry,
	isMinedTerm,
	minedSentences,
	minedTerms,
	miningTerm,
	normalizeSentence,
	partOnlyTerms,
	playerBusy,
	poolRunning,
	refreshMinedState,
	sessionMinedSentences,
	yomitanReachable,
	type QueueItem
} from './mining';
import { reviewDialogOpen } from './modals';
import { asbContext, isPlaying, loadBrowserVideo, playerStatus } from './player';
import { queuedCount, selectedTerms, setSelected } from './selection';
import { horizon } from './scoring';
import { ankiStatus } from './status';
import { miningMode, setAutoReview, settings } from './settings';
import { activeView, reportError, showMessage } from './ui';

export type AutoMode = 'off' | 'review' | 'mine';

export const autoMode = writable<AutoMode>('off');

export const autoAvailable = derived(
	[yomitanReachable, ankiStatus, playerStatus],
	([$yomitan, $anki, $player]) => $yomitan && $anki.connected && $player.ws_clients > 0
);

export const autoCountdown = writable<number | null>(null);

export const autoSkipped = writable<string | null>(null);

export const autoMinedBefore = writable<string | null>(null);

const minedBeforeChoice = writable<'ask' | 'mine' | 'skip'>('ask');

export interface AutoReview {
	fingerprint: string;
	title: string;
	keys: string[];
	next: NextInLine[];
}

const review = writable<AutoReview | null>(null);

export const autoReview = derived([review, fileResult], ([$review, $file]) =>
	$review && $review.fingerprint === $file?.batch_source.fingerprint ? $review : null
);

let picking = false;
let loadedWhilePicking = false;
let countdownTimer: ReturnType<typeof setInterval> | null = null;

function cancelAutoCountdown(): void {
	if (!countdownTimer) return;
	clearInterval(countdownTimer);
	countdownTimer = null;
	autoCountdown.set(null);
}

poolRunning.subscribe((running) => {
	if (running) cancelAutoCountdown();
});

export function minedWarning(file: ipc.FileLoadResult): ipc.MinedBefore | null {
	const at = get(settings)?.auto_mine.warn_mined_cards;
	const found = file.mined_before;
	return found && at != null && found.notes >= at ? found : null;
}

function heldMinedBefore(file: ipc.FileLoadResult): boolean {
	const choice = get(minedBeforeChoice);
	if (!minedWarning(file) || choice === 'mine') return false;
	if (choice === 'skip')
		showMessage({
			kind: 'info',
			title: 'Already mined',
			text: `Auto mode skipped ${file.source_file.title}.`
		});
	else autoMinedBefore.set(file.batch_source.fingerprint);
	return true;
}

/** The open file's browser video while it's in the active tab with the subtitles the file is.
 * Nothing is mined without being asked from a video that isn't. */
const openAndPlaying = derived([asbContext, fileResult], ([$browser, $file]) => {
	const { active_media_id, active_subtitles, loaded_is_active } = $browser;
	const name = $file?.asbplayer_subtitle_file;
	return loaded_is_active && (!name || active_subtitles.includes(name)) ? active_media_id : null;
});

export const autoMineBlocked = derived([autoMode, openAndPlaying], ([$mode, $playing]) =>
	$mode === 'mine' && !$playing ? 'Switch the browser back to this video and its subtitles.' : null
);

const findPlaying = async (id: string): Promise<ipc.BoundMedia | undefined> =>
	(await ipc.getAsbplayerMedia().catch(() => [])).find((m) => m.id === id && isPlaying(m));

async function countDownCurrent(): Promise<void> {
	const file = get(fileResult);
	const video = get(openAndPlaying);
	if (!video || !file?.sentences.some((s) => s.timestamp)) return;
	const { fingerprint } = file.batch_source;
	try {
		if (await ipc.isMediaProcessed(fingerprint)) {
			autoSkipped.set(fingerprint);
			return;
		}
	} catch (err) {
		reportError('Auto mode couldn’t start', err);
		return;
	}
	if (get(autoMode) !== 'mine' || get(fileResult)?.batch_source.fingerprint !== fingerprint) return;
	if (get(openAndPlaying) !== video || heldMinedBefore(file)) return;
	cancelAutoCountdown();
	let secs = 3;
	autoCountdown.set(secs);
	countdownTimer = setInterval(() => {
		if (get(autoMode) !== 'mine' || get(fileResult)?.batch_source.fingerprint !== fingerprint) {
			cancelAutoCountdown();
		} else if (get(openAndPlaying) !== video) {
			cancelAutoCountdown();
			showMessage({
				kind: 'warning',
				title: 'Auto mode stopped',
				text: `${file.source_file.title} is no longer in the active tab with the same subtitles.`
			});
		} else if (secs > 1) {
			autoCountdown.set(--secs);
		} else {
			cancelAutoCountdown();
			void autoMine();
		}
	}, 1000);
}

export async function setAutoMode(mode: AutoMode, shownVideo: string | null = null): Promise<void> {
	const previous = get(autoMode);
	if (mode === previous) return;
	autoMode.set(mode);
	autoSkipped.set(null);
	autoMinedBefore.set(null);
	cancelAutoCountdown();
	review.set(null);
	reviewDialogOpen.set(false);
	try {
		await ipc.setAutoMode(mode !== 'off');
	} catch (err) {
		autoMode.set(previous);
		reportError('Couldn’t change auto mode', err);
		return;
	}
	void setAutoReview(mode !== 'off');
	if (mode !== 'off' && shownVideo && !(await openShown(shownVideo))) return;
	if (get(autoMode) === mode) onNewVideo();
}

async function openShown(id: string): Promise<boolean> {
	if (get(openAndPlaying) === id) return true;
	const media = await findPlaying(id);
	if (!media || get(playerBusy) || get(queuedCount) > 0) return false;
	return loadBrowserVideo(media);
}

export function onNewVideo(): void {
	if (get(poolRunning) || get(miningMode) !== 'asbplayer') return;
	const mode = get(autoMode);
	if (mode === 'mine') void countDownCurrent();
	if (mode === 'review') void reviewVideo();
}

export function processAnyway(): Promise<void> {
	return get(autoMode) === 'review' ? reviewVideo(true) : autoMine(true);
}

export function answerMinedBefore(mine: boolean, always: boolean): Promise<void> {
	autoMinedBefore.set(null);
	if (always) minedBeforeChoice.set(mine ? 'mine' : 'skip');
	return mine ? processAnyway() : Promise.resolve();
}

function pick(file: ipc.FileLoadResult, prefs: ipc.AutoMine) {
	const terms = applyControls(file.terms, file.sentences, {
		search: '',
		showPossibleKnownMatches: get(showPossibleKnownMatches),
		sort: { field: 'frequency', dir: 'asc' },
		pos: get(posEnabled),
		freq: get(freqFilter),
		jlpt: get(jlptEnabled)
	});
	const mined = get(minedTerms);
	const partOnly = get(partOnlyTerms);
	return autoPick(terms, file.sentences, {
		prefs,
		horizon: get(horizon),
		isMined: (t) => isMinedTerm(t, mined),
		isPartOnly: (t) => partOnly.has(termKey(t)),
		minedSentences: new Set([...get(minedSentences), ...get(sessionMinedSentences)]),
		normalize: normalizeSentence
	});
}

type Picked = ReturnType<typeof pick>;

const showNothingFound = (title: string) =>
	showMessage({
		kind: 'info',
		title: 'Nothing to mine',
		text: `Auto mode found no picks in ${title}.`
	});

async function checkPicks(
	file: ipc.FileLoadResult,
	prefs: ipc.AutoMine,
	result: Picked,
	swap?: (dropped: string[], added: AutoPick[], next: NextInLine[]) => void
): Promise<Picked | null> {
	let pending = result.picks;
	for (;;) {
		const found = await Promise.all(
			pending.map((p) => defaultEntry(p.item.key, p.item.lemma, null))
		);
		if (get(fileResult) !== file) return null;
		const dropped = pending.filter((_, n) => found[n]?.index === null).map((p) => p.item.key);
		if (dropped.length === 0) return result;
		const before = new Set(result.picks.map((p) => p.item.key));
		result = pick(file, prefs);
		pending = result.picks.filter((p) => !before.has(p.item.key));
		swap?.(dropped, pending, result.next);
	}
}

function select(picks: AutoPick[]): void {
	const occIdx = new Map(picks.map((p) => [p.item.key, p.occIdx]));
	setSelected([...occIdx.keys()], true, (key) => ({
		occIdx: occIdx.get(key) ?? 0,
		userChosen: false
	}));
}

export const checkingPicks = writable(false);
let checksRunning = 0;

export async function selectPicks(): Promise<Picked | null> {
	const prefs = get(settings)?.auto_mine;
	if (!prefs || !get(fileResult)) return null;
	await refreshMinedState(true);
	const file = get(fileResult);
	if (!file) return null;
	const result = pick(file, prefs);
	select(result.picks);
	checksRunning++;
	checkingPicks.set(true);
	void checkPicks(file, prefs, result, (dropped, added, next) => {
		if (get(miningTerm) !== null) return;
		const selected = get(selectedTerms);
		const replaced = added.slice(0, dropped.filter((k) => selected.has(k)).length);
		setSelected(dropped, false);
		select(replaced);
		review.update((r) =>
			r?.fingerprint === file.batch_source.fingerprint
				? {
						...r,
						keys: [
							...r.keys.filter((k) => !dropped.includes(k)),
							...replaced.map((p) => p.item.key)
						],
						next
					}
				: r
		);
	}).finally(() => checkingPicks.set(--checksRunning > 0));
	return result;
}

async function exclusive(run: () => Promise<void>): Promise<void> {
	if (picking) {
		loadedWhilePicking = true;
		return;
	}
	picking = true;
	try {
		await run();
	} catch (err) {
		reportError('Auto mode stopped', err);
	} finally {
		picking = false;
		if (loadedWhilePicking) {
			loadedWhilePicking = false;
			onNewVideo();
		}
	}
}

function reviewVideo(force = false): Promise<void> {
	return exclusive(async () => {
		const loaded = await claimVideo('review', force);
		if (!loaded) return;
		const { fingerprint } = loaded.batch_source;
		const result = await selectPicks();
		if (!result || get(autoMode) !== 'review') return;
		if (get(fileResult)?.batch_source.fingerprint !== fingerprint) return;
		const title = loaded.source_file.title;
		if (result.picks.length === 0) {
			showNothingFound(title);
			return;
		}
		review.set({
			fingerprint,
			title,
			keys: result.picks.map((p) => p.item.key),
			next: result.next
		});
		reviewDialogOpen.set(true);
	});
}

export function addReviewPick(key: string): void {
	review.update((r) => (r && !r.keys.includes(key) ? { ...r, keys: [...r.keys, key] } : r));
}

export function skipReview(): void {
	const pending = get(autoReview);
	if (pending) setSelected(pending.keys, false);
	review.set(null);
	reviewDialogOpen.set(false);
}

async function claimVideo(mode: AutoMode, force: boolean): Promise<ipc.FileLoadResult | null> {
	const loaded = get(fileResult);
	if (get(autoMode) !== mode || !loaded || get(poolRunning)) return null;
	if (get(playerBusy) || get(miningTerm) !== null) {
		showMessage({
			kind: 'warning',
			title: 'Auto mode skipped a video',
			text: `Cards were already being mined when ${loaded.source_file.title} opened.`
		});
		return null;
	}
	const { fingerprint } = loaded.batch_source;
	autoSkipped.set(null);
	autoMinedBefore.set(null);
	if (force) return loaded;
	if (await ipc.isMediaProcessed(fingerprint)) {
		autoSkipped.set(fingerprint);
		return null;
	}
	return heldMinedBefore(loaded) ? null : loaded;
}

async function recordProcessed(fingerprint: string, title: string, batch: ipc.BatchRecord | null) {
	await ipc.markMediaProcessed(fingerprint, batch?.collection ?? null);
	const created = batch?.items.filter((i) => i.outcome.status === 'created').length ?? 0;
	autoLedger.update((l) => [...l, { title, batchId: batch?.id ?? null, created, undone: false }]);
}

export async function mineSelection(items: QueueItem[]): Promise<void> {
	const pending = get(autoReview);
	const batch = await mineQueue(items, pending !== null);
	if (!pending || !batch) return;
	review.set(null);
	await recordProcessed(pending.fingerprint, pending.title, batch).catch((err) =>
		reportError('Couldn’t mark the video as mined', err)
	);
}

export function autoMine(force = false): Promise<void> {
	return exclusive(async () => {
		const prefs = get(settings)?.auto_mine;
		const loaded = prefs ? await claimVideo('mine', force) : null;
		if (!prefs || !loaded) return;
		const { fingerprint } = loaded.batch_source;
		const title = loaded.source_file.title;
		const video = get(openAndPlaying);
		if (!video) return;
		await refreshMinedState(true);
		const file = get(fileResult);
		if (get(autoMode) !== 'mine' || file?.batch_source.fingerprint !== fingerprint) return;
		if (file.asbplayer_media_id !== video) return;
		const checked = await checkPicks(file, prefs, pick(file, prefs));
		if (!checked || get(autoMode) !== 'mine' || get(fileResult) !== file) return;
		const items = checked.picks.map((p) => p.item);
		if (items.length === 0) {
			await recordProcessed(fingerprint, title, null);
			showNothingFound(title);
			return;
		}
		let inTab = true;
		const batch = await mineQueue(items, true, null, async () => {
			inTab = await ipc.isOpenVideoPlaying().catch(() => false);
			return inTab;
		});
		if (!batch) {
			holdForReview(file, checked);
			if (!inTab && get(autoReview)) showWaitingPicks(title);
			return;
		}
		await recordProcessed(fingerprint, title, batch);
	});
}

const showWaitingPicks = (title: string) =>
	showMessage({
		kind: 'warning',
		title: 'Picks waiting for review',
		text: `${title} is no longer in the active tab with the same subtitles.`,
		action: {
			label: 'Review',
			run: () => {
				activeView.set('file');
				reviewDialogOpen.set(true);
			}
		},
		validWhile: derived(autoReview, (pending) => pending !== null)
	});

function holdForReview(file: ipc.FileLoadResult, result: Picked): void {
	const { fingerprint } = file.batch_source;
	if (get(autoMode) === 'off' || get(fileResult)?.batch_source.fingerprint !== fingerprint) return;
	const last = get(lastBatch);
	const done = new Set(
		last && sameSource(last, file)
			? last.items
					.filter((i) => i.outcome.status === 'created' || i.outcome.status === 'duplicate')
					.map((i) => i.key)
			: []
	);
	const picks = result.picks.filter((p) => !done.has(p.item.key));
	if (picks.length === 0) return;
	select(picks);
	review.set({
		fingerprint,
		title: file.source_file.title,
		keys: picks.map((p) => p.item.key),
		next: result.next
	});
}
