import { derived, get } from 'svelte/store';
import { followMatches, homesOf, resolveGroup, withItems, withoutItems } from '$lib/groups';
import type { LibraryGroup } from '$lib/ipc';
import { library, onLibrarySettled, openedGroup } from './library';
import { setLibraryGroups, settings } from './settings';

const libraryGroups = derived(settings, ($s) => $s?.library_groups ?? []);
export const groups = derived([libraryGroups, library], ([$groups, $library]) =>
	$groups.map((g) => resolveGroup(g, $library))
);

export function createGroup(name: string, keys: string[] = []): Promise<boolean> {
	const id = crypto.randomUUID();
	return setLibraryGroups((groups) => [
		...groups,
		{ id, name: name.trim(), items: keys, excluded: [] }
	]);
}

export const renameGroup = (id: string, name: string): Promise<boolean> =>
	setLibraryGroups((groups) => groups.map((g) => (g.id === id ? { ...g, name: name.trim() } : g)));

export const setInGroup = (id: string, keys: string[], on: boolean): Promise<boolean> =>
	setLibraryGroups((groups) =>
		on ? withItems(groups, id, keys) : withoutItems(groups, id, keys, get(library))
	);

export async function deleteGroup(id: string): Promise<void> {
	if (!(await setLibraryGroups((groups) => groups.filter((g) => g.id !== id)))) return;
	openedGroup.update((opened) => (opened === id ? null : opened));
}

export function followLibraryMatches(): void {
	// Keeps where a file was while its drive is away, to follow it when it returns matched.
	let homes = new Map<string, string>();
	onLibrarySettled(() => {
		const all = get(library);
		const from = homes;
		homes = new Map([...from, ...homesOf(all)]);
		const follow = (groups: LibraryGroup[]) => followMatches(groups, from, all);
		if (follow(get(libraryGroups)) === get(libraryGroups)) return;
		void setLibraryGroups(follow).then((saved) => {
			if (!saved) homes = from;
		});
	});
}
