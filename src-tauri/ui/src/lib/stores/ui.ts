import { openUrl } from '@tauri-apps/plugin-opener';
import { writable } from 'svelte/store';
import type * as ipc from '$lib/ipc';

export type View = 'library' | 'file' | 'harvest' | 'history';
/** The view asked for; `shownView` falls back to the Library when it has nothing to show. */
export const activeView = writable<View>('library');

export const overlay = writable<string | null>(null);

export const initProgress = writable<string | null>(null);

export const lastError = writable<ipc.ErrorPayload | null>(null);

export const dragHovering = writable(false);

export const notice = writable<string | null>(null);
let noticeTimer: ReturnType<typeof setTimeout> | undefined;

export function showNotice(text: string): void {
	notice.set(text);
	clearTimeout(noticeTimer);
	noticeTimer = setTimeout(() => notice.set(null), 4000);
}

export async function openExternal(url: string): Promise<void> {
	try {
		await openUrl(url);
	} catch (err) {
		lastError.set({ title: 'Failed to open link', message: url, detail: String(err) });
	}
}

export const zoomPreview = writable<number | null>(null);
