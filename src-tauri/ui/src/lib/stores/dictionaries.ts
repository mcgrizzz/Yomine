import { get, writable } from 'svelte/store';
import * as ipc from '$lib/ipc';
import { lastError } from './ui';
import { languageToolsStatus } from './status';
import { settings } from './settings';

export type DictionaryRow = ipc.DictionaryState & { hidden: boolean };

export async function saveDictionaryStates(entries: DictionaryRow[]): Promise<boolean> {
	try {
		await ipc.setDictionaryStates(
			Object.fromEntries(entries.map(({ name, ...setting }) => [name, setting]))
		);
		settings.update((s) => {
			if (!s) return s;
			const frequency_weights = { ...s.frequency_weights };
			for (const e of entries) {
				frequency_weights[e.name] = {
					weight: e.weight,
					enabled: e.enabled && !e.hidden,
					hidden: e.hidden
				};
			}
			return { ...s, frequency_weights };
		});
		return true;
	} catch (err) {
		lastError.set({
			title: 'Frequency Weights',
			message: 'Failed to save dictionary settings',
			detail: String(err)
		});
		return false;
	}
}

export const recommendedDicts = writable<ipc.RecommendedDictionary[] | null>(null);

export async function refreshRecommendedDicts(): Promise<void> {
	if (get(languageToolsStatus) !== 'ready') return;
	try {
		recommendedDicts.set(await ipc.getRecommendedDictionaries());
	} catch (err) {
		console.error('[yomine] recommended-dictionaries check failed', err);
	}
}
