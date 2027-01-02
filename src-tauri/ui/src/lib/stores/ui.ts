import { openUrl } from '@tauri-apps/plugin-opener';
import { writable } from 'svelte/store';

export type View = 'library' | 'file' | 'harvest' | 'history';
/** The view asked for; `shownView` falls back to the Library when it has nothing to show. */
export const activeView = writable<View>('library');

export const overlay = writable<string | null>(null);

export const initProgress = writable<string | null>(null);

export interface Message {
	kind: 'success' | 'info' | 'warning' | 'danger';
	title: string;
	text: string;
	detail?: string;
	action?: { label: string; confirm?: string; run: () => unknown };
}

export const message = writable<Message | null>(null);

export function showMessage(next: Message & { kind: 'success' | 'info' | 'warning' }): void {
	message.update((shown) => (shown?.kind === 'danger' ? shown : next));
}

export function reportError(title: string, text: unknown, detail?: unknown): void {
	message.set({
		kind: 'danger',
		title,
		text: String(text),
		detail: detail == null ? undefined : String(detail)
	});
}

export const dragHovering = writable(false);

export async function openExternal(url: string): Promise<void> {
	try {
		await openUrl(url);
	} catch (err) {
		reportError('Couldn’t open the link', url, err);
	}
}

export const zoomPreview = writable<number | null>(null);
