import { get, writable } from 'svelte/store';
import * as ipc from '$lib/ipc';
import { languageToolsStatus } from './status';
import { lastError } from './ui';

export const analyzerModalOpen = writable(false);
export const setupModalOpen = writable(false);
export const asbplayerModalOpen = writable(false);
export const aboutModalOpen = writable(false);
export const epubChapterModalOpen = writable(false);
export const profilesModalOpen = writable(false);

const PAGES = [
	'appearance',
	'anki',
	'local-media',
	'websocket',
	'mining',
	'scoring',
	'frequency',
	'pos',
	'text',
	'ignore',
	'matching'
] as const;
export type SettingsPage = (typeof PAGES)[number];
const PAGE_KEY = 'yomine:settings-page';

export const settingsPage = writable<SettingsPage | null>(null);

let closePage: (() => void) | null = null;
export function setSettingsClose(close: () => void): () => void {
	closePage = close;
	return () => {
		if (closePage === close) closePage = null;
	};
}

export const closeSettings = (): void => closePage?.();

export function openSettings(page: SettingsPage | null = null): void {
	settingsHidden.set(false);
	const next = page ?? lastPage();
	const current = get(settingsPage);
	if (current === next) return;
	if (current) {
		closePage?.();
		if (get(settingsPage)) return;
	}
	try {
		localStorage.setItem(PAGE_KEY, next);
	} catch {}
	settingsPage.set(next);
}

export const settingsHidden = writable(false);

export async function openThemes(): Promise<void> {
	if (get(settingsPage)) settingsHidden.set(true);
	try {
		await ipc.openThemesWindow();
	} catch (err) {
		settingsHidden.set(false);
		lastError.set({
			title: 'Themes',
			message: 'Failed to open the Themes window',
			detail: String(err)
		});
	}
}

function lastPage(): SettingsPage {
	try {
		const saved = localStorage.getItem(PAGE_KEY) as SettingsPage | null;
		const usable = saved !== 'ignore' || get(languageToolsStatus) === 'ready';
		if (saved && PAGES.includes(saved) && usable) return saved;
	} catch {}
	return 'appearance';
}

export const ankiFocus = writable<string | null>(null);
export const openAnkiModalAt = (noteType: string): void => {
	ankiFocus.set(noteType);
	openSettings('anki');
};
export const openAnalyzerModal = (): void => analyzerModalOpen.set(true);
export const openSetupModal = (): void => setupModalOpen.set(true);
export const openAsbplayerModal = (): void => asbplayerModalOpen.set(true);
export const openAboutModal = (): void => aboutModalOpen.set(true);
export const openEpubChapterModal = (): void => epubChapterModalOpen.set(true);
export const openProfilesModal = (): void => profilesModalOpen.set(true);

export const reviewDialogOpen = writable(false);

export const batchSummaryOpen = writable(false);
