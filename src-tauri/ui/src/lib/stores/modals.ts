import { derived, get, writable, type Writable } from 'svelte/store';
import * as ipc from '$lib/ipc';
import { languageToolsStatus } from './status';
import { lastError } from './ui';

export const ignoreModalOpen = writable(false);
export const websocketModalOpen = writable(false);
export const ankiModalOpen = writable(false);
export const localMediaModalOpen = writable(false);
export const frequencyModalOpen = writable(false);
export const posModalOpen = writable(false);
export const analyzerModalOpen = writable(false);
export const setupModalOpen = writable(false);
export const asbplayerModalOpen = writable(false);
export const appearanceModalOpen = writable(false);
export const aboutModalOpen = writable(false);
export const textFiltersModalOpen = writable(false);
export const epubChapterModalOpen = writable(false);
export const profilesModalOpen = writable(false);
export const autoModalOpen = writable(false);
export const matchingModalOpen = writable(false);
export const miningModalOpen = writable(false);

export type SettingsPage =
	| 'appearance'
	| 'anki'
	| 'local-media'
	| 'websocket'
	| 'mining'
	| 'scoring'
	| 'frequency'
	| 'pos'
	| 'text'
	| 'ignore'
	| 'matching';
const PAGE_OPEN: Record<SettingsPage, Writable<boolean>> = {
	appearance: appearanceModalOpen,
	anki: ankiModalOpen,
	'local-media': localMediaModalOpen,
	websocket: websocketModalOpen,
	mining: miningModalOpen,
	scoring: autoModalOpen,
	frequency: frequencyModalOpen,
	pos: posModalOpen,
	text: textFiltersModalOpen,
	ignore: ignoreModalOpen,
	matching: matchingModalOpen
};
const PAGES = Object.keys(PAGE_OPEN) as SettingsPage[];
const PAGE_KEY = 'yomine:settings-page';

export const settingsPage = derived(
	PAGES.map((page) => PAGE_OPEN[page]),
	(open) => PAGES.find((_, i) => open[i]) ?? null
);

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
		if (get(PAGE_OPEN[current])) return;
	}
	try {
		localStorage.setItem(PAGE_KEY, next);
	} catch {}
	PAGE_OPEN[next].set(true);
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
		if (saved && saved in PAGE_OPEN && usable) return saved;
	} catch {}
	return 'appearance';
}

export const openWebsocketModal = (): void => openSettings('websocket');
export const openAnkiModal = (): void => openSettings('anki');
export const ankiFocus = writable<string | null>(null);
export const openAnkiModalAt = (noteType: string): void => {
	ankiFocus.set(noteType);
	openSettings('anki');
};
export const openLocalMediaModal = (): void => openSettings('local-media');
export const openFrequencyModal = (): void => openSettings('frequency');
export const openPosModal = (): void => openSettings('pos');
export const openAnalyzerModal = (): void => analyzerModalOpen.set(true);
export const openSetupModal = (): void => setupModalOpen.set(true);
export const openAsbplayerModal = (): void => asbplayerModalOpen.set(true);
export const openAboutModal = (): void => aboutModalOpen.set(true);
export const openEpubChapterModal = (): void => epubChapterModalOpen.set(true);
export const openProfilesModal = (): void => profilesModalOpen.set(true);
export const openAutoModal = (): void => openSettings('scoring');

export const reviewDialogOpen = writable(false);

export const batchSummaryOpen = writable(false);
export const batchHistoryOpen = writable(false);
export const openBatchHistory = (): void => batchHistoryOpen.set(true);
