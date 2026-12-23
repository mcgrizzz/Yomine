import { get, writable } from 'svelte/store';
import * as ipc from '$lib/ipc';
import { lastError } from './ui';

export const userThemes = writable<ipc.UserTheme[] | null>(null);

export async function saveUserThemes(themes: ipc.UserTheme[]): Promise<boolean> {
	const previous = get(userThemes);
	userThemes.set(themes);
	try {
		await ipc.saveUserThemes(themes);
		return true;
	} catch (err) {
		userThemes.set(previous);
		lastError.set({ title: 'Themes', message: 'Failed to save themes', detail: String(err) });
		return false;
	}
}
