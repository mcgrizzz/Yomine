import { get, writable } from 'svelte/store';
import * as ipc from '$lib/ipc';
import { reportError } from './ui';
import { languageToolsStatus } from './status';
import { fileResult } from './file';

export const ignoredLemmas = writable<Set<string>>(new Set());

export async function refreshIgnoredLemmas(): Promise<void> {
	if (get(languageToolsStatus) !== 'ready') return;
	try {
		ignoredLemmas.set(new Set(await ipc.getIgnoreList()));
	} catch (err) {
		reportError('Couldn’t load the ignore list', err);
	}
}

export async function toggleIgnore(lemma: string): Promise<void> {
	const ignored = get(ignoredLemmas).has(lemma);
	try {
		if (ignored) await ipc.removeFromIgnoreList(lemma);
		else await ipc.addToIgnoreList(lemma);
		ignoredLemmas.update((s) => {
			const next = new Set(s);
			if (ignored) next.delete(lemma);
			else next.add(lemma);
			return next;
		});
	} catch (err) {
		reportError('Couldn’t change the ignore list', err);
	}
}

export async function saveIgnore(terms: string[], files: ipc.IgnoreFile[]): Promise<boolean> {
	try {
		const result = await ipc.saveIgnoreList(terms, files);
		if (result) fileResult.set(result);
		void refreshIgnoredLemmas();
		return true;
	} catch (err) {
		reportError('Couldn’t save the ignore list', err);
		return false;
	}
}
