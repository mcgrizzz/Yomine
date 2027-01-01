import type { LibraryGroup, RecentFileEntry } from './ipc';
import { harvestable, rowsOf, type HarvestVideo, type Library, type LibraryItem } from './library';
import { pathKey } from './paths';

export const bookKey = (entry: Pick<RecentFileEntry, 'file_path'>): string =>
	`book:${pathKey(entry.file_path)}`;

const isFolder = (key: string) => key.startsWith('folder:');
const isBook = (key: string) => key.startsWith('book:');

export interface ResolvedGroup {
	id: string;
	name: string;
	items: LibraryItem[];
	books: RecentFileEntry[];
	/** Keys the Library has nothing for now, such as those on an unplugged drive. */
	missing: string[];
	videos: HarvestVideo[];
	/** Video files, including those with nothing to harvest. */
	files: number;
	mined: number;
}

export function resolveGroup(group: LibraryGroup, library: Library): ResolvedGroup {
	const keys = new Set(group.items);
	const items = library.items.filter((i) => keys.has(i.key));
	const books = library.books.filter((b) => keys.has(bookKey(b)));
	const present = new Set([
		...items.map((i) => i.key),
		...library.items.flatMap((i) => i.unmatchedKeys),
		...books.map(bookKey)
	]);
	const files = items.flatMap(rowsOf).filter((r) => r.video);
	return {
		id: group.id,
		name: group.name,
		items,
		books,
		missing: group.items.filter((key) => !present.has(key)),
		videos: harvestable(files),
		files: files.length,
		mined: files.filter((r) => r.cards > 0).length
	};
}

const change = (
	groups: LibraryGroup[],
	id: string,
	to: (group: LibraryGroup) => Partial<LibraryGroup>
): LibraryGroup[] => groups.map((g) => (g.id === id ? { ...g, ...to(g) } : g));

export const withItems = (groups: LibraryGroup[], id: string, keys: string[]): LibraryGroup[] =>
	change(groups, id, ({ items, excluded }) => ({
		items: [...new Set([...items, ...keys])],
		excluded: excluded.filter((key) => !keys.includes(key))
	}));

/** Takes only `keys` out. The folder a show's or film's files were in stays, as it can hold others
 * that are out of reach now, so what was taken out is kept from following it back in. */
export const withoutItems = (
	groups: LibraryGroup[],
	id: string,
	keys: string[],
	library: Library
): LibraryGroup[] =>
	change(groups, id, ({ items, excluded }) => {
		const kept = items.filter((key) => !keys.includes(key));
		const folders = new Set(kept.filter(isFolder));
		const isFromKept = (key: string) => {
			const item = library.items.find((i) => i.key === key);
			return item ? item.unmatchedKeys.some((k) => folders.has(k)) : folders.size > 0;
		};
		const following = keys.filter((key) => !isFolder(key) && !isBook(key) && isFromKept(key));
		return { items: kept, excluded: [...new Set([...excluded, ...following])] };
	});

export const homesOf = (library: Library): Map<string, string> =>
	new Map(
		library.items.flatMap((item) =>
			rowsOf(item).flatMap((row): [string, string][] => {
				const path = row.video?.path ?? row.open?.path;
				return path ? [[pathKey(path), item.key]] : [];
			})
		)
	);

/** Follows files that were matched, matched again or unmatched into the items they are in now,
 * given the item each was in `before`. A folder keeps its place beside what its files became, as
 * others of its files may be out of reach. One matched before this session is known only by its
 * key. Returns `groups` itself when none changes. */
export function followMatches(
	groups: LibraryGroup[],
	before: Map<string, string>,
	library: Library
): LibraryGroup[] {
	const known = new Set(before.values());
	const live = new Set(library.items.map((i) => i.key));
	const moved = new Map<string, Set<string>>();
	const matchedEarlier = new Map<string, Set<string>>();
	const add = (moves: Map<string, Set<string>>, from: string, to: string) =>
		moves.set(from, (moves.get(from) ?? new Set()).add(to));
	for (const [path, key] of homesOf(library)) {
		const from = before.get(path);
		// One file leaving a show that's still there was a wrong match, and never belonged.
		if (from && from !== key && (isFolder(from) || !library.works.has(from))) add(moved, from, key);
	}
	for (const item of library.items)
		for (const key of item.unmatchedKeys)
			if (!live.has(key) && !known.has(key)) add(matchedEarlier, key, item.key);

	let changed = false;
	const after = groups.map((group) => {
		const excluded = new Set(
			group.excluded.flatMap((key) => [
				key,
				...[...(moved.get(key) ?? [])].filter((to) => !isFolder(to))
			])
		);
		const items = new Set(
			group.items.flatMap((key) => {
				const earlier = [...(matchedEarlier.get(key) ?? [])];
				const missed = earlier.some((to) => group.items.includes(to)) ? [] : earlier;
				const to = [...(moved.get(key) ?? []), ...missed];
				if (isFolder(key)) return [key, ...to.filter((k) => !excluded.has(k))];
				return to.length === 0 ? [key] : to;
			})
		);
		const same =
			items.size === group.items.length &&
			group.items.every((key) => items.has(key)) &&
			excluded.size === group.excluded.length;
		changed ||= !same;
		return same ? group : { ...group, items: [...items], excluded: [...excluded] };
	});
	return changed ? after : groups;
}
