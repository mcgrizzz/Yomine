import type {
	FoundEpisode,
	LibraryWork,
	Media,
	MiningMode,
	PoolFolder,
	PoolVideo,
	RecentFileEntry
} from './ipc';
import { baseName, folderOf, isBookPath, isVideoPath, pathKey, within } from './paths';
import { plural } from './plural';
import { seasonLabel, seasonOrder } from './shows';

/** Where a video's Japanese subtitles are. `somewhere` is beside or inside it, and `unknown`
 * isn't checked yet or couldn't be. */
export type Subtitles = 'beside' | 'inside' | 'somewhere' | 'none' | 'unknown';

export interface HarvestVideo {
	path: string;
	label: string;
	show: string;
	showTitle: string;
	subtitles: Subtitles;
	/** Cards in Anki known without reading it. */
	cards: number;
}

export interface LibraryRow {
	key: string;
	season: number | null;
	number: number | null;
	label: string;
	name: string | null;
	twin: boolean;
	open: { path: string; mode: MiningMode } | null;
	video: HarvestVideo | null;
	/** Epoch ms. */
	openedAt: number | null;
	cards: number;
	unmatched: RecentFileEntry | null;
}

export interface LibrarySection {
	key: string;
	label: string;
	season: number | null;
	rows: LibraryRow[];
}

export interface LibraryItem {
	key: string;
	kind: 'show' | 'film' | 'folder';
	title: string;
	secondary: string | null;
	work: Media['work'] | null;
	sections: LibrarySection[];
	openedAt: number | null;
	/** Whether every video of it is under a scanned folder. */
	scanned: boolean;
	/** The keys its scanned files would have if they weren't matched to it. */
	unmatchedKeys: string[];
}

export interface Library {
	items: LibraryItem[];
	books: RecentFileEntry[];
	/** Opened files that aren't books and aren't in any item. */
	others: RecentFileEntry[];
	/** Every opened or harvested file that isn't a book and has no match, in an item or not. */
	unmatched: RecentFileEntry[];
	/** The keys of every show and film with a matched file or a card, found on this computer or not. */
	works: Set<string>;
}

export type TitleLanguage = 'ja' | 'en';

export function titlesOf(
	{ title, original_title: original }: Pick<Media['work'], 'title' | 'original_title'>,
	language: TitleLanguage
): { title: string; secondary: string | null } {
	const [first, other] = language === 'ja' ? [original, title] : [title, original];
	const shown = first || other;
	return { title: shown, secondary: other && other !== shown ? other : null };
}

export interface LibrarySources {
	works: LibraryWork[];
	found: FoundEpisode[];
	recents: RecentFileEntry[];
	folders: PoolFolder[];
	roots: string[];
	readCards: Map<string, number>;
	titleLanguage: TitleLanguage;
}

export const rowsOf = (item: LibraryItem): LibraryRow[] => item.sections.flatMap((s) => s.rows);

export const minedRows = (item: LibraryItem): number =>
	rowsOf(item).filter((r) => r.cards > 0).length;

export function describeProgress(mined: number, total: number, noun: string): string {
	const files = plural(total, noun);
	if (mined === 0) return files;
	return total === 1 ? `${files} · mined` : `${mined} of ${files} mined`;
}

export const describeMined = (item: LibraryItem): string =>
	describeProgress(minedRows(item), rowsOf(item).length, item.kind === 'show' ? 'episode' : 'file');

export const lacksSubtitles = (row: LibraryRow): boolean => row.video?.subtitles === 'none';

export const isSkipped = (cards: number, skip: number | null): boolean =>
	skip !== null && cards >= skip;

export const eligible = (videos: HarvestVideo[], skip: number | null): HarvestVideo[] =>
	videos.filter((v) => v.subtitles !== 'none' && !isSkipped(v.cards, skip));

export const harvestable = (rows: LibraryRow[]): HarvestVideo[] =>
	rows.flatMap((r) => (r.video && !lacksSubtitles(r) ? [r.video] : []));

export type LibrarySort = 'opened' | 'title' | 'mined';

const AFTER_FULLY_MINED = 2;
const minedShare = (videos: HarvestVideo[]): number =>
	videos.length === 0
		? AFTER_FULLY_MINED
		: videos.filter((v) => v.cards > 0).length / videos.length;

export function sortEntries<T>(
	entries: T[],
	sort: LibrarySort,
	language: TitleLanguage,
	titleOf: (entry: T) => string,
	videosOf: (entry: T) => HarvestVideo[]
): T[] {
	if (sort === 'opened') return entries;
	if (sort === 'title') {
		const { compare } = new Intl.Collator(language, { numeric: true });
		return [...entries].sort((a, b) => compare(titleOf(a), titleOf(b)));
	}
	const shares = new Map(entries.map((e) => [e, minedShare(videosOf(e))]));
	return [...entries].sort((a, b) => shares.get(a)! - shares.get(b)!);
}

export const sortItems = (
	items: LibraryItem[],
	sort: LibrarySort,
	language: TitleLanguage
): LibraryItem[] =>
	sortEntries(
		items,
		sort,
		language,
		(i) => i.title,
		(i) => harvestable(rowsOf(i))
	);

export const sortBooks = (
	books: RecentFileEntry[],
	sort: LibrarySort,
	language: TitleLanguage
): RecentFileEntry[] =>
	sortEntries(
		books,
		sort,
		language,
		(b) => b.title || baseName(b.file_path),
		() => []
	);

/** What a click on an item with these videos does; null while its files are still to come. */
export function clickAction(
	videos: number,
	picked: number,
	pending: boolean
): 'select' | 'unselect' | 'open' | null {
	if (videos === 0) return pending ? null : 'open';
	return picked < videos ? 'select' : 'unselect';
}

/** Whether nothing in `item` can be selected yet because its files are still being found. What's
 * already listed stays selectable while more is looked for. */
export const isPending = (item: LibraryItem, isListing: boolean, isFinding: boolean): boolean =>
	harvestable(rowsOf(item)).length === 0 && (isListing || (isFinding && !item.scanned));

const canContinue = (row: LibraryRow) =>
	row.open !== null && row.number !== null && row.cards === 0 && !lacksSubtitles(row);

export const firstUnmined = (item: LibraryItem): LibraryRow | null =>
	rowsOf(item).find(canContinue) ?? null;

export function nextUnmined(item: LibraryItem): LibraryRow | null {
	const rows = rowsOf(item);
	const last = rows.findLastIndex((r) => r.number !== null && r.cards > 0);
	return rows.slice(last + 1).find(canContinue) ?? firstUnmined(item);
}

export function rowsBetween(rows: LibraryRow[], from: string, to: string): LibraryRow[] {
	const ends = [from, to].map((key) => rows.findIndex((r) => r.key === key));
	return ends.includes(-1) ? [] : rows.slice(Math.min(...ends), Math.max(...ends) + 1);
}

const episodeLabel = (season: number | null, number: number): string =>
	season === null ? `E${number}` : `S${season}E${number}`;

export const workKey = (work: Media['work']): string => `${work.kind}:${work.tmdb_id}`;

function parseEpisode(label: string | null): { season: number | null; number: number } | null {
	const both = label?.match(/^S(\d+)E(\d+)$/);
	if (both) return { season: Number(both[1]), number: Number(both[2]) };
	const alone = label?.match(/^Episode ([\d.]+)$/);
	return alone ? { season: null, number: Number(alone[1]) } : null;
}

const SEASON_FOLDER =
	/^(?:(?:season|series|s|シーズン)[\s._-]*\d{1,2}|第\s*\d+\s*(?:期|シーズン|シリーズ)|specials?|ovas?|extras?)$/i;

/** The folder a video's show has under `root`: the one it's in, or the one its season's in. */
function showFolder(path: string, root: string): string {
	let folder = folderOf(path);
	while (folder !== pathKey(root) && SEASON_FOLDER.test(baseName(folder)))
		folder = folderOf(folder);
	return folder;
}

const titleKey = (title: string): string =>
	title
		.normalize('NFKC')
		.toLowerCase()
		.replace(/[\s._-]+/g, ' ')
		.trim();

function scannedSubtitles(video: PoolVideo): Subtitles {
	if (video.subtitles_beside) return 'beside';
	if (video.subtitles_inside == null) return 'unknown';
	return video.subtitles_inside ? 'inside' : 'none';
}

interface Slot {
	season: number | null;
	number: number | null;
	name: string | null;
}

interface Draft extends Slot {
	path: string;
	isVideo: boolean;
	subtitles: Subtitles;
	minedBefore: boolean;
	opens: { path: string; mode: MiningMode; at: number }[];
	unmatched: RecentFileEntry | null;
}

interface Group {
	key: string;
	kind: LibraryItem['kind'];
	title: string;
	secondary: string | null;
	work: LibraryWork | null;
	root: string | null;
	drafts: Map<string, Draft>;
	unmatchedKeys: Set<string>;
}

const slotKey = (slot: { season: number | null; number: number | null }) =>
	`${slot.season}:${slot.number}`;

/** A file's own path when it's a video. Its `video` is one that shares its subtitles then. */
const videoPathOf = (file: { path: string; video: string | null }): string | null =>
	isVideoPath(file.path) ? file.path : file.video;

const stemOf = (path: string) => pathKey(path).replace(/\.[^./]+$/, '');

/** The names a video beside a subtitle file can have: `Show 01.ja.srt` goes with `Show 01`. */
function videoStems(subtitle: string): string[] {
	const stems = [stemOf(subtitle)];
	for (let last = ''; last !== stems.at(-1);) {
		last = stems.at(-1)!;
		const shorter = last.replace(/\.[a-z]{2,8}(-[a-z\d]+)?$/i, '');
		if (shorter !== last) stems.push(shorter);
	}
	return stems;
}

export function buildLibrary(sources: LibrarySources): Library {
	const { works, found, recents, folders, roots, readCards, titleLanguage } = sources;
	const groups = new Map<string, Group>();
	const placed = new Map<string, { group: Group; slot: Slot }>();
	const besideStem = new Map<string, { group: Group; slot: Slot }>();
	const videosAt = new Map<string, Draft>();
	const byStem = new Map<string, Draft[]>();

	const draftIn = (group: Group, slot: Slot, path: string): Draft => {
		const key = pathKey(path);
		let draft = group.drafts.get(key);
		if (!draft) {
			draft = {
				...slot,
				path,
				isVideo: isVideoPath(path),
				subtitles: 'unknown',
				minedBefore: false,
				opens: [],
				unmatched: null
			};
			group.drafts.set(key, draft);
			if (draft.isVideo) {
				videosAt.set(key, draft);
				byStem.set(stemOf(path), [...(byStem.get(stemOf(path)) ?? []), draft]);
			}
		}
		draft.name ||= slot.name;
		return draft;
	};

	const workGroup = (work: Media['work'], known: LibraryWork | null): Group => {
		const key = workKey(work);
		let group = groups.get(key);
		if (!group) {
			group = {
				key,
				kind: work.kind === 'tv' ? 'show' : 'film',
				...titlesOf(work, titleLanguage),
				work: known,
				root: null,
				drafts: new Map(),
				unmatchedKeys: new Set()
			};
			groups.set(key, group);
		}
		return group;
	};

	for (const work of works) {
		const group = workGroup(work, work);
		for (const { season, episode, title, files } of work.episodes) {
			const slot = { season, number: episode, name: title };
			for (const file of files) {
				if (file.mode === 'asbplayer') continue;
				const video = videoPathOf(file);
				placed.set(pathKey(video ?? file.path), { group, slot });
				if (!video) for (const stem of videoStems(file.path)) besideStem.set(stem, { group, slot });
				if (video) draftIn(group, slot, video);
			}
		}
	}
	const placeOf = (path: string) => placed.get(pathKey(path)) ?? besideStem.get(stemOf(path));
	for (const file of found) {
		const group = groups.get(workKey(file.work));
		if (!group) continue;
		const at = placeOf(file.path) ?? {
			group,
			slot: { season: file.season, number: file.episode, name: file.episode_title }
		};
		placed.set(pathKey(file.path), at);
		const draft = draftIn(at.group, at.slot, file.path);
		if (file.subtitles !== null) draft.subtitles = file.subtitles ? 'somewhere' : 'none';
		draft.minedBefore ||= file.mined_before;
	}

	const scanned = folders.flatMap((folder) => {
		const root = roots.find((r) => within(folder.path, r));
		return root === undefined
			? []
			: folder.videos.map((video) => ({
					video,
					root,
					folder: showFolder(video.path, root),
					title: video.show && titleKey(video.show)
				}));
	});
	// Only the same title in the same show folder says two files are one show: a folder can
	// hold several shows, and each can have an S01E01.
	const familyKey = (s: (typeof scanned)[number]) => `folder:${s.folder}\n${s.title ?? ''}`;
	const matchedAs = new Map<string, Set<Group>>();
	for (const s of scanned) {
		const at = placeOf(s.video.path);
		if (!at || !s.title) continue;
		matchedAs.set(familyKey(s), (matchedAs.get(familyKey(s)) ?? new Set()).add(at.group));
	}
	for (const s of scanned) {
		const { video, root } = s;
		const parsed = parseEpisode(video.episode);
		const family = matchedAs.get(familyKey(s));
		const only = family?.size === 1 ? [...family][0] : undefined;
		const at = placeOf(video.path);
		let group = at?.group ?? (parsed && only?.kind === 'show' ? only : undefined);
		if (!group) {
			const key = familyKey(s);
			group = groups.get(key) ?? {
				key,
				kind: video.show ? 'show' : 'folder',
				title: video.show ?? baseName(s.folder),
				secondary: [baseName(root), ...inside(s.folder, root)].join(' › '),
				work: null,
				root,
				drafts: new Map(),
				unmatchedKeys: new Set()
			};
			groups.set(key, group);
		}
		const slot = at?.slot ?? {
			season: parsed?.season ?? null,
			number: parsed?.number ?? null,
			name: null
		};
		draftIn(group, slot, video.path).subtitles = scannedSubtitles(video);
		if (group.key !== familyKey(s)) group.unmatchedKeys.add(familyKey(s));
	}

	/** The video at `path`, or the only one `path` is a subtitle file of. */
	const videoOf = (path: string): Draft | undefined => {
		if (isVideoPath(path)) return videosAt.get(pathKey(path));
		const own = videoStems(path)
			.map((stem) => byStem.get(stem))
			.find(Boolean);
		return own?.length === 1 ? own[0] : undefined;
	};
	const watched = new Map<Group, Map<string, { slot: Slot; path: string; at: number }>>();
	for (const work of works) {
		const group = groups.get(workKey(work))!;
		for (const { season, episode, title, files } of work.episodes) {
			const slot = { season, number: episode, name: title };
			for (const file of files) {
				const { path, mode, opened_at } = file;
				if (opened_at === null) continue;
				const video = videoPathOf(file);
				if (mode === 'asbplayer') {
					const seen = watched.get(group) ?? new Map();
					watched.set(group, seen);
					const last = seen.get(slotKey(slot));
					if (!last || last.at < opened_at) seen.set(slotKey(slot), { slot, path, at: opened_at });
					continue;
				}
				const draft =
					(video && group.drafts.get(pathKey(video))) ||
					videoOf(path) ||
					draftIn(group, slot, path);
				draft.opens.push({ path, mode, at: opened_at });
			}
		}
	}
	const books: RecentFileEntry[] = [];
	const others: RecentFileEntry[] = [];
	const unmatched: RecentFileEntry[] = [];
	for (const entry of recents) {
		if (isBookPath(entry.file_path)) {
			books.push(entry);
			continue;
		}
		if (entry.media) continue;
		unmatched.push(entry);
		const { file_path: path, last_opened: opened } = entry;
		const draft = entry.mode === 'local' ? videoOf(path) : undefined;
		if (draft) {
			draft.unmatched ??= entry;
			if (opened) draft.opens.push({ path, mode: 'local', at: Date.parse(opened) });
		} else if (opened) others.push(entry);
	}

	const items = [...groups.values()].map((group): LibraryItem => {
		const notes = new Map(
			group.work?.episodes.map((e) => [slotKey({ season: e.season, number: e.episode }), e.notes])
		);
		const perSlot = new Map<string, number>();
		for (const d of group.drafts.values())
			perSlot.set(slotKey(d), (perSlot.get(slotKey(d)) ?? 0) + 1);
		const rows = [...group.drafts.values()].map((draft): LibraryRow => {
			const { season, number, path } = draft;
			const opens = [...draft.opens].sort((a, b) => b.at - a.at);
			// Subtitles that two videos share don't say which of them to open.
			const isShared = draft.isVideo && byStem.get(stemOf(path))!.length > 1;
			const label = number === null ? baseName(path) : episodeLabel(season, number);
			const counted = number !== null || group.kind === 'film' ? notes.get(slotKey(draft)) : 0;
			const cards = Math.max(counted ?? 0, readCards.get(path) ?? 0, draft.minedBefore ? 1 : 0);
			return {
				key: pathKey(path),
				season,
				number,
				label,
				name: draft.name,
				twin: number !== null && perSlot.get(slotKey(draft))! > 1,
				open: { path: (!isShared && opens[0]?.path) || path, mode: 'local' },
				video: draft.isVideo
					? {
							path,
							label,
							show: group.key,
							showTitle: group.title,
							subtitles: draft.subtitles,
							cards
						}
					: null,
				openedAt: opens[0]?.at ?? null,
				cards,
				unmatched: draft.unmatched
			};
		});
		const bare = (slot: Slot, open: LibraryRow['open'], at: number | null): LibraryRow => ({
			key: `slot:${slotKey(slot)}`,
			season: slot.season,
			number: slot.number,
			label: slot.number === null ? group.title : episodeLabel(slot.season, slot.number),
			name: slot.name,
			twin: false,
			open,
			video: null,
			openedAt: at,
			cards: notes.get(slotKey(slot)) ?? 0,
			unmatched: null
		});
		for (const { slot, path, at } of watched.get(group)?.values() ?? []) {
			const own = rows.filter((r) => slotKey(r) === slotKey(slot));
			if (own.length === 0) rows.push(bare(slot, { path, mode: 'asbplayer' }, at));
			for (const row of own) row.openedAt = Math.max(row.openedAt ?? 0, at);
		}
		for (const { season, episode, title, notes: cards } of group.work?.episodes ?? []) {
			const slot = { season, number: episode, name: title };
			if (cards > 0 && episode !== null && !rows.some((r) => slotKey(r) === slotKey(slot)))
				rows.push(bare(slot, null, null));
		}
		const opened = rows.flatMap((r) => r.openedAt ?? []);
		return {
			key: group.key,
			kind: group.kind,
			title: group.title,
			secondary: group.secondary,
			work: group.work && {
				kind: group.work.kind,
				tmdb_id: group.work.tmdb_id,
				title: group.work.title,
				original_title: group.work.original_title
			},
			sections: sectionsOf(group, rows),
			openedAt: opened.length > 0 ? Math.max(...opened) : null,
			scanned: rows.every((r) => !r.video || roots.some((root) => within(r.video!.path, root))),
			unmatchedKeys: [...group.unmatchedKeys]
		};
	});
	return {
		items: items
			.filter((i) => i.sections.length > 0)
			.sort((a, b) => (b.openedAt ?? 0) - (a.openedAt ?? 0) || a.title.localeCompare(b.title)),
		books,
		others,
		unmatched,
		works: new Set(works.map(workKey))
	};
}

export function groupedBy<T>(items: T[], keyOf: (item: T) => string): Map<string, T[]> {
	const groups = new Map<string, T[]>();
	for (const item of items) {
		const own = groups.get(keyOf(item));
		if (own) own.push(item);
		else groups.set(keyOf(item), [item]);
	}
	return groups;
}

const inside = (folder: string, root: string): string[] =>
	pathKey(folder).slice(pathKey(root).length).split('/').filter(Boolean);

function sectionsOf(group: Group, rows: LibraryRow[]): LibrarySection[] {
	const numbered = rows.filter((r) => r.number !== null);
	const sections: LibrarySection[] = [...new Set(numbered.map((r) => r.season))]
		.sort((a, b) => seasonOrder(a) - seasonOrder(b))
		.map((season) => ({
			key: `season:${season}`,
			label: seasonLabel(season),
			season,
			rows: numbered
				.filter((r) => r.season === season)
				.sort((a, b) => a.number! - b.number! || a.key.localeCompare(b.key))
		}));
	const rest = groupedBy(
		rows.filter((r) => r.number === null),
		(r) => (group.root ? inside(folderOf(r.video?.path ?? r.key), group.root).join(' › ') : '')
	);
	for (const [folder, own] of rest)
		sections.push({
			key: `files:${folder}`,
			label: folder || (sections.length > 0 ? 'Other files' : 'Files'),
			season: null,
			rows: own
		});
	return sections;
}

export interface SelectedShow {
	key: string;
	title: string;
	videos: HarvestVideo[];
}

export const selectedShows = (videos: HarvestVideo[]): SelectedShow[] =>
	[...groupedBy(videos, (v) => v.show)].map(([key, own]) => ({
		key,
		title: own[0].showTitle,
		videos: own
	}));

const MOST_CHIPS = 3;

export const trayChips = (shows: SelectedShow[]): { chips: SelectedShow[]; more: number } => ({
	chips: shows.slice(0, MOST_CHIPS),
	more: Math.max(0, shows.length - MOST_CHIPS)
});

export interface Suggestion {
	work: Media['work'];
	files: { entry: RecentFileEntry; fingerprint: string; guess: Media }[];
}

export function groupSuggestions(
	entries: RecentFileEntry[],
	guesses: Record<string, Media>
): { suggested: Suggestion[]; rest: RecentFileEntry[] } {
	const suggested = new Map<string, Suggestion>();
	const rest: RecentFileEntry[] = [];
	for (const entry of entries) {
		const { fingerprint } = entry;
		const guess = fingerprint ? guesses[fingerprint] : undefined;
		if (!fingerprint || !guess) {
			rest.push(entry);
			continue;
		}
		const key = workKey(guess.work);
		const group = suggested.get(key) ?? { work: guess.work, files: [] };
		group.files.push({ entry, fingerprint, guess });
		suggested.set(key, group);
	}
	return {
		suggested: [...suggested.values()].sort((a, b) => b.files.length - a.files.length),
		rest
	};
}
