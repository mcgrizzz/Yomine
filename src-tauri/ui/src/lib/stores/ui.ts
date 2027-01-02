import { openUrl } from '@tauri-apps/plugin-opener';
import { derived, writable, type Readable } from 'svelte/store';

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
	validWhile?: Readable<boolean>;
}

export type QueuedMessage = Message & { id: number };

const PLACES = 3;
let lastId = 0;

export const messages = writable<QueuedMessage[]>([]);

export const shownMessages = derived(messages, ($messages) => {
	const shown: QueuedMessage[] = [];
	let errorPlaces = PLACES - 1;
	for (const message of $messages) {
		if (shown.length === PLACES) break;
		if (message.kind !== 'danger' || errorPlaces-- > 0) shown.push(message);
	}
	return shown;
});

export function showMessage(next: Message): void {
	messages.update((queue) =>
		queue.some(
			({ kind, title, text, detail }) =>
				kind === next.kind && title === next.title && text === next.text && detail === next.detail
		)
			? queue
			: [...queue, { ...next, id: ++lastId }]
	);
}

export const dismissMessage = (id: number): void =>
	messages.update((queue) => queue.filter((m) => m.id !== id));

export function reportError(title: string, text: unknown, detail?: unknown): void {
	showMessage({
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
