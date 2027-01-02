import { derived, get, writable, type Writable } from 'svelte/store';
import * as ipc from '$lib/ipc';
import {
	buildLibrary,
	rowsOf,
	workKey,
	type HarvestVideo,
	type LibrarySort,
	type Suggestion,
	type TitleLanguage
} from '$lib/library';
import { baseName, folderOf, pathKey, within } from '$lib/paths';
import { fileResult, matchProblem, mediaMatch, recentFiles } from './file';
import { collectionGeneration, isSyncedCollection, syncedCollection } from './mining';
import { setPoolMine, settings } from './settings';
import { activeView, reportError, showMessage } from './ui';

const works = writable<ipc.LibraryWork[]>([]);
const found = writable<Map<string, ipc.FoundEpisode>>(new Map());
const folders = writable<ipc.PoolFolder[]>([]);
export const temporaryRoots = writable<string[]>([]);

/** What each video read this session has in Anki. Two can share their subtitles, and so cards. */
const read = writable<Map<string, { fingerprint: string; cards: number }>>(new Map());

/** `generation` is the `collectionGeneration` the video was asked to be read in. */
export function keepReadCards(
	path: string,
	fingerprint: string,
	cards: number,
	generation: number
): void {
	if (generation !== collectionGeneration()) return;
	read.update((all) => new Map(all).set(path, { fingerprint, cards }));
}

/** `collection` is the Anki profile the cards changed in, which may not be the one shown. */
export function changeReadCards(fingerprint: string, by: number, collection: string | null): void {
	if (!isSyncedCollection(collection)) return;
	read.update(
		(all) =>
			new Map(
				[...all].map(([path, r]) => [
					path,
					r.fingerprint === fingerprint ? { ...r, cards: Math.max(0, r.cards + by) } : r
				])
			)
	);
}

const count = (store: typeof listing, by: number) => store.update((n) => n + by);
// Counts as listing until `openLibrary` has the saved folders to list.
const listing = writable(1);
const checking = writable(0);
const finding = writable(0);
export const libraryLoading = writable(true);
export const libraryListing = derived(listing, (n) => n > 0);
export const libraryChecking = derived([listing, checking], ([l, c]) => l === 0 && c > 0);
export const libraryFinding = derived(finding, (n) => n > 0);
const refreshed = writable(false);
/** Whether everything in the Library is listed, so a key it lacks has no files here now. */
export const librarySettled = derived(
	[refreshed, listing, finding],
	([done, l, f]) => done && l + f === 0
);

const savedRoots = derived(settings, ($s) => $s?.pool.roots ?? []);

function saved<T extends string>(name: string, choices: readonly [T, ...T[]]): Writable<T> {
	const key = `yomine:${name}`;
	let initial: T | undefined;
	try {
		initial = choices.find((c) => c === localStorage.getItem(key));
	} catch {}
	const store = writable<T>(initial ?? choices[0]);
	store.subscribe((value) => {
		try {
			localStorage.setItem(key, value);
		} catch {}
	});
	return store;
}
export const libraryLayout = saved('library-layout', ['grid', 'list']);
export const libraryTileSize = saved('library-tile-size', ['medium', 'small', 'large']);
export const librarySort: Writable<LibrarySort> = saved('library-sort', [
	'opened',
	'title',
	'mined'
]);
export const titleLanguage: Writable<TitleLanguage> = saved('library-titles', ['ja', 'en']);

export const library = derived(
	[works, found, recentFiles, folders, temporaryRoots, savedRoots, read, titleLanguage],
	([$works, $found, $recents, $folders, $temporary, $roots, $read, $language]) =>
		buildLibrary({
			works: $works,
			found: [...$found.values()],
			recents: $recents,
			folders: $folders,
			roots: [...$roots, ...$temporary],
			readCards: new Map([...$read].map(([path, { cards }]) => [path, cards])),
			titleLanguage: $language
		})
);

export const onLibrarySettled = (run: () => void): (() => void) =>
	derived([works, folders, librarySettled], (all) => all).subscribe(() => {
		// `library` may not have caught up with the change until the stores are done.
		queueMicrotask(() => get(librarySettled) && run());
	});

export type LibraryFilter = 'all' | 'show' | 'film' | 'book' | 'group';
export const libraryFilter = writable<LibraryFilter>('all');
export const librarySearch = writable('');
export const openedItem = writable<string | null>(null);
export const openedGroup = writable<string | null>(null);

export const pickedVideos = writable<Set<string>>(new Set());

export const tray = derived([library, pickedVideos], ([$library, $picked]): HarvestVideo[] => {
	if ($picked.size === 0) return [];
	const videos = new Map<string, HarvestVideo>();
	for (const item of $library.items)
		for (const { video } of rowsOf(item))
			if (video && $picked.has(video.path)) videos.set(video.path, video);
	return [...videos.values()];
});

export const pickVideos = (videos: HarvestVideo[], on: boolean): void =>
	pickedVideos.update((picked) => {
		const next = new Set(picked);
		for (const { path } of videos) {
			if (on) next.add(path);
			else next.delete(path);
		}
		return next;
	});

export const mediaSuggestions = writable<Record<string, ipc.Media>>({});

let refreshes = 0;
let missing = new Set<string>();

const filesOf = (list: ipc.LibraryWork[]) =>
	list.flatMap((work) => work.episodes.flatMap((e) => e.files));

const withoutMissing = (list: ipc.LibraryWork[]): ipc.LibraryWork[] =>
	list.map((work) => ({
		...work,
		episodes: work.episodes.map((episode) => ({
			...episode,
			files: episode.files
				.filter((f) => !missing.has(f.path))
				.map((f) => (f.video && missing.has(f.video) ? { ...f, video: null } : f))
		}))
	}));

export async function refreshLibrary({ rescan = false } = {}): Promise<void> {
	const run = ++refreshes;
	const isLatest = () => run === refreshes;
	rescanDue ||= rescan;
	refreshed.set(false);
	void ipc.getMediaSuggestions().then(
		(guesses) => isLatest() && mediaSuggestions.set(guesses),
		() => {}
	);
	const listed = await Promise.all([listWorks(isLatest), listRecents(isLatest)]);
	if (isLatest() && listed.every(Boolean)) refreshed.set(true);
}

async function listWorks(isLatest: () => boolean): Promise<boolean> {
	try {
		const stored = await ipc.getLibraryWorks(false);
		if (!isLatest()) return false;
		works.set(withoutMissing(stored));
		libraryLoading.set(false);
		const verified = await ipc.getLibraryWorks(true);
		if (!isLatest()) return false;
		const present = new Map(filesOf(verified).map((f) => [f.path, f.video]));
		missing = new Set(
			filesOf(stored).flatMap(({ path, video }) =>
				!present.has(path) ? path : video && !present.get(path) ? video : []
			)
		);
		works.set(verified);
		return true;
	} catch (err) {
		if (isLatest()) reportError('Couldn’t load the Library', err);
		return false;
	} finally {
		if (isLatest()) {
			libraryLoading.set(false);
			void findUnopened();
		}
	}
}

async function listRecents(isLatest: () => boolean): Promise<boolean> {
	try {
		const recents = await ipc.getRecentFiles();
		if (!isLatest()) return false;
		recentFiles.set(recents);
		return true;
	} catch (err) {
		if (isLatest()) reportError('Couldn’t load the Library', err);
		return false;
	}
}

let searched = '';
let searches = 0;
let rescanDue = false;

async function findUnopened(): Promise<void> {
	const opened = get(works).flatMap((work) =>
		work.kind !== 'tv'
			? []
			: work.episodes.flatMap((e) =>
					e.episode === null
						? []
						: e.files
								.filter((f) => f.mode === 'local')
								.map((f): [string, number] => [f.path, work.tmdb_id])
				)
	);
	const search = JSON.stringify(
		[...new Set(opened.map(([path, show]) => `${show}:${folderOf(path)}`))].sort()
	);
	if (search === searched && !rescanDue) return;
	const rescan = rescanDue;
	searched = search;
	rescanDue = false;
	const run = ++searches;
	if (opened.length === 0) return found.set(new Map());
	count(finding, 1);
	const results = new Map<string, ipc.FoundEpisode>();
	const flush = batched(() => {
		if (run === searches) found.update((all) => new Map([...all, ...results]));
	});
	try {
		await ipc.findEpisodes(opened, rescan, (episode) => {
			results.set(episode.path, episode);
			flush.soon();
		});
		if (run === searches) found.set(new Map(results));
	} catch (err) {
		if (run === searches) {
			searched = '';
			reportError('Couldn’t look for more episodes', err);
		}
	} finally {
		flush.now();
		count(finding, -1);
	}
}

/** Events come one per file, and the whole Library is rebuilt for each change. */
function batched(run: () => void) {
	let timer: ReturnType<typeof setTimeout> | undefined;
	const now = () => {
		clearTimeout(timer);
		timer = undefined;
		run();
	};
	return { now, soon: () => (timer ??= setTimeout(now, 150)) };
}

let scans = 0;
/** The last scan started of each folder. An earlier one still listing it says what was there. */
const lastScans = new Map<string, number>();

async function scan(
	roots: string[],
	{ rescan = false, temporary = false } = {}
): Promise<ipc.PoolFolder[]> {
	if (roots.length === 0) return [];
	const run = ++scans;
	for (const root of roots) lastScans.set(root, run);
	const isOutdated = (path: string) =>
		[...lastScans].some(([root, last]) => last > run && within(path, root));
	const seen = new Map<string, ipc.PoolFolder>();
	let fresh: ipc.PoolFolder[] = [];
	let probed = new Map<string, boolean | null>();
	const flush = batched(() => {
		const added = fresh.filter((f) => !isOutdated(f.path));
		const inside = new Map([...probed].filter(([path]) => !isOutdated(path)));
		[fresh, probed] = [[], new Map()];
		if (added.length + inside.size === 0) return;
		folders.update((all) =>
			[...new Map([...all, ...added].map((f) => [f.path, f])).values()].map((f) =>
				f.videos.some((v) => inside.has(v.path))
					? {
							...f,
							videos: f.videos.map((v) =>
								inside.has(v.path) ? { ...v, subtitles_inside: inside.get(v.path) } : v
							)
						}
					: f
			)
		);
	});
	let isListing = true;
	const listed = () => {
		if (isListing) count(listing, -1);
		isListing = false;
	};
	count(listing, 1);
	count(checking, 1);
	try {
		await ipc.scanPoolFolders(roots, { rescan, temporary }, (event) => {
			if (event.kind === 'folder') {
				seen.set(event.path, event);
				fresh.push(event);
				flush.soon();
			} else if (event.kind === 'probed') {
				probed.set(event.path, event.inside);
				flush.soon();
			} else {
				folders.update((all) =>
					all.filter(
						(f) => seen.has(f.path) || isOutdated(f.path) || !roots.some((r) => within(f.path, r))
					)
				);
				flush.now();
				listed();
			}
		});
	} catch (err) {
		reportError('Couldn’t read the folders', err);
	} finally {
		flush.now();
		listed();
		count(checking, -1);
	}
	return [...seen.values()];
}

export async function rescanLibrary(): Promise<void> {
	const temporary = get(temporaryRoots);
	await Promise.all([
		scan(get(savedRoots), { rescan: true }).then(() => scan(temporary, { temporary: true })),
		refreshLibrary({ rescan: true })
	]);
}

let opened = false;

export function openLibrary(): void {
	if (opened) return;
	opened = true;
	void scan(get(savedRoots));
	count(listing, -1);
}

/** Shows folders, and the folders of dropped videos with those videos picked, without saving
 * them. False when they hold no videos. */
export async function openTemporary(dropped: string[], videos: string[]): Promise<boolean> {
	const roots = [...new Set([...dropped, ...videos.map(folderOf)])];
	const known = [...get(savedRoots), ...get(temporaryRoots)];
	const added = roots.filter((root) => !known.some((k) => within(root, k)));
	temporaryRoots.update((all) => [...all, ...added]);
	activeView.set('library');
	libraryFilter.set('all');
	librarySearch.set('');
	openedItem.set(null);
	openedGroup.set(null);
	const listed = await scan(roots, { temporary: true });
	if (listed.length === 0) {
		temporaryRoots.update((all) => all.filter((r) => !added.includes(r)));
		return false;
	}
	pickedVideos.update((picked) => new Set([...picked, ...videos]));
	const holding = get(library).items.filter((item) =>
		rowsOf(item).some((r) => r.video && roots.some((root) => within(r.video!.path, root)))
	);
	if (holding.length === 1) openedItem.set(holding[0].key);
	return true;
}

export const closeTemporary = (root: string): void =>
	temporaryRoots.update((all) => all.filter((r) => r !== root));

export async function saveFolder(root: string): Promise<void> {
	const pool = get(settings)?.pool;
	if (!pool) return;
	const scanned = [...pool.roots, ...get(temporaryRoots)].some((r) => within(root, r));
	const saved = await setPoolMine((pool) => ({
		...pool,
		roots: [...pool.roots.filter((r) => !within(r, root)), root]
	}));
	if (!saved) return;
	closeTemporary(root);
	if (!scanned) await scan([root]);
}

export async function addFolder(): Promise<void> {
	const root = await ipc
		.openFolderDialog()
		.catch((err) => (reportError('Couldn’t open the folder', err), null));
	if (!root) return;
	const over = get(savedRoots).find((r) => within(root, r));
	if (over)
		return showMessage({
			kind: 'info',
			title: 'Already in the Library',
			text:
				pathKey(over) === pathKey(root)
					? `${baseName(root)} is one of its folders.`
					: `${baseName(root)} is inside ${baseName(over)}.`
		});
	await saveFolder(root);
}

export const removeFolder = (root: string): Promise<boolean> =>
	setPoolMine((pool) => ({ ...pool, roots: pool.roots.filter((r) => r !== root) }));

export const matching = writable<ipc.MatchProgress | null>(null);
export const matchingResult = writable<string | null>(null);

export async function matchUnmatched(): Promise<void> {
	if (get(matching)) return;
	matching.set({ done: 0, total: 0, matched: 0, unsure: 0, problem: null });
	try {
		const result = await ipc.matchUnmatchedSources((progress) => matching.set(progress));
		const { matched, total, unsure, problem } = result;
		const guesses =
			unsure > 0 ? ` · ${unsure} ${unsure === 1 ? 'guess' : 'guesses'} to confirm` : '';
		matchingResult.set(`Matched ${matched} of ${total} files${guesses}`);
		if (problem) reportError('Some files weren’t matched', problem);
		await refreshLibrary();
	} catch (err) {
		reportError('Couldn’t match the files', err);
	} finally {
		matching.set(null);
	}
}

export const confirming = writable<{ done: number; total: number } | null>(null);

export async function confirmSuggestions(suggested: Suggestion[]): Promise<void> {
	if (get(confirming)) return;
	const guesses = new Map(suggested.flatMap((s) => s.files.map((f) => [f.fingerprint, f.guess])));
	const total = guesses.size;
	const problems: unknown[] = [];
	let done = 0;
	confirming.set({ done, total });
	try {
		for (const [fingerprint, { work, season, episode }] of guesses) {
			try {
				const { kind, tmdb_id } = work;
				const saved = await ipc.setMediaMatch(fingerprint, { kind, tmdb_id, season, episode });
				if (get(fileResult)?.batch_source.fingerprint === fingerprint) {
					mediaMatch.set(saved);
					matchProblem.set(null);
				}
			} catch (err) {
				problems.push(err);
			}
			confirming.set({ done: ++done, total });
		}
		matchingResult.set(`Confirmed ${total - problems.length} of ${total} files`);
		if (problems.length > 0) reportError('Some files weren’t confirmed', problems[0]);
		await refreshLibrary();
	} catch (err) {
		reportError('Couldn’t confirm the files', err);
	} finally {
		confirming.set(null);
	}
}

const posters = new Map<string, Promise<string | null>>();
const choices = new Map<string, Promise<string | null>>();

/** The artwork the work has once saved: a later choice's, when there was one meanwhile. */
export async function setArtwork(
	work: ipc.Media['work'],
	artwork: ipc.Artwork | null
): Promise<string | null> {
	const key = workKey(work);
	const choice = ipc.setWorkArtwork(work.kind, work.tmdb_id, artwork);
	choices.set(key, choice);
	const image = await choice;
	const latest = choices.get(key)!;
	if (latest !== choice) return latest;
	posters.set(key, choice);
	return image;
}

export function posterOf(work: ipc.Media['work']): Promise<string | null> {
	const key = workKey(work);
	const kept = posters.get(key);
	if (kept) return kept;
	const poster: Promise<string | null> = ipc
		.getWorkPoster(work.kind, work.tmdb_id)
		.catch(() => null)
		.then((image) => {
			const now = posters.get(key);
			if (now && now !== poster) return now;
			if (!image) posters.delete(key);
			return image;
		});
	posters.set(key, poster);
	return poster;
}

let countedIn = '';
syncedCollection.subscribe((collection) => {
	const switched = countedIn !== '' && collection !== countedIn;
	countedIn = collection;
	if (!switched) return;
	read.set(new Map());
	found.update(
		(all) => new Map([...all].map(([path, f]) => [path, { ...f, mined_before: false }]))
	);
	searched = '';
	void refreshLibrary();
});
