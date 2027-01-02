import { openUrl } from '@tauri-apps/plugin-opener';
import { writable } from 'svelte/store';
import type * as ipc from '$lib/ipc';

export type View = 'library' | 'file' | 'harvest' | 'history';
/** The view asked for; `shownView` falls back to the Library when it has nothing to show. */
export const activeView = writable<View>('library');

export const overlay = writable<string | null>(null);

export const initProgress = writable<string | null>(null);

export const lastError = writable<ipc.ErrorPayload | null>(null);

export function reportError(title: string, message: unknown, detail?: unknown): void {
	lastError.set({
		title,
		message: String(message),
		detail: detail === undefined ? null : String(detail)
	});
}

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
		reportError('Failed to open link', url, err);
	}
}

export const zoomPreview = writable<number | null>(null);
