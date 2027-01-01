import { get, writable } from 'svelte/store';
import { inTurn } from '$lib/definitions';
import * as ipc from '$lib/ipc';
import { lastError } from './ui';

export const minedTerms = writable<Set<string>>(new Set());
export const minedSentences = writable<Set<string>>(new Set());
export const sessionMinedSentences = writable<Set<string>>(new Set());
/** Keys of the terms mined from the pool, whose files are read before mining and not again, with
 * the Anki profile each is in. */
export const minedThisSession = new Map<string, string | null>();
/** The Anki profile the mined words and card counts are from; '' before the first sync. */
export const syncedCollection = writable('');

let generation = 0;
/** Goes up when Anki switches profile. An answer asked for in an earlier one is about another. */
export const collectionGeneration = (): number => generation;

export function isSyncedCollection(collection: string | null): boolean {
	const synced = get(syncedCollection);
	return !collection || !synced || collection === synced;
}

export function keepMined(key: string, collection: string | null): void {
	if (isSyncedCollection(collection)) minedThisSession.set(key, collection);
}

export function wasMinedThisSession(key: string): boolean {
	return minedThisSession.has(key) && isSyncedCollection(minedThisSession.get(key) ?? null);
}

export const miningTerm = writable<string | null>(null);
export const minedNoteIds = writable<Record<string, number>>({});
export const partOnlyTerms = writable<Map<string, string | null>>(new Map());

export function markPartOnly(key: string, matched: string | null): void {
	partOnlyTerms.update((m) => (m.get(key) ? m : new Map(m).set(key, matched)));
}

const defaultEntries = new Map<string, Promise<ipc.DefaultEntry | null>>();

export function defaultEntry(
	key: string,
	lemma: string,
	scanText: string | null,
	lexeme: string | null = null
): Promise<ipc.DefaultEntry | null> {
	const id = `${key}\n${scanText ?? ''}\n${lexeme ?? ''}`;
	const cached = defaultEntries.get(id);
	if (cached) return cached;
	const entry = inTurn(() => ipc.getDefaultEntry(key, lemma, scanText, lexeme)).then(
		(d) => {
			if (d.index === null) markPartOnly(key, d.matched);
			return d;
		},
		() => {
			defaultEntries.delete(id);
			return null;
		}
	);
	defaultEntries.set(id, entry);
	return entry;
}
export const yomitanReachable = writable(false);
export const cardFormats = writable<ipc.CardFormat[]>([]);
export const playerBusy = writable(false);

export const normalizeSentence = (s: string): string => s.replace(/\s+/g, '');

export const isMinedTerm = (t: ipc.Term, mined: Set<string>): boolean => mined.has(t.lemma_form);

export function applyMinedState(state: ipc.MinedState): void {
	minedTerms.set(new Set(state.mined_terms));
	minedSentences.set(new Set(state.mined_sentences));
	sessionMinedSentences.set(new Set());
	const { collection } = state;
	if (!collection) return;
	const previous = get(syncedCollection);
	if (previous && previous !== collection) {
		generation++;
		for (const [key, minedIn] of minedThisSession)
			if (minedIn !== collection) minedThisSession.delete(key);
	}
	syncedCollection.set(collection);
}

const REFRESH_DEBOUNCE_MS = 5000;
let lastRefresh = 0;

export async function refreshMinedState(force = false): Promise<void> {
	const now = Date.now();
	if (!force && now - lastRefresh < REFRESH_DEBOUNCE_MS) return;
	lastRefresh = now;
	ipc.getYomitanStatus().then(
		(s) => {
			yomitanReachable.set(s.reachable);
			if (s.reachable) {
				ipc.getCardFormats().then(cardFormats.set, () => cardFormats.set([]));
			} else {
				cardFormats.set([]);
			}
		},
		() => {
			yomitanReachable.set(false);
			cardFormats.set([]);
		}
	);
	void ipc.syncAnki();
	try {
		applyMinedState(await ipc.getMinedState());
	} catch {}
}

export const poolRunning = writable(false);

export interface QueueItem {
	lemma: string;
	key: string;
	surface: string;
	sentence: string;
	timestamp: ipc.TimeStampDto | null;
	entryIndex?: number;
	formatName?: string;
	scanText?: string;
}

export async function openInAnki(noteId: number): Promise<void> {
	try {
		await ipc.openInAnki(noteId);
	} catch (err) {
		lastError.set({ title: 'Failed to open Anki', message: String(err), detail: null });
	}
}

export async function openAllInAnki(noteIds: number[]): Promise<void> {
	try {
		await ipc.openNotesInAnki(noteIds);
	} catch (err) {
		lastError.set({ title: 'Open in Anki', message: String(err), detail: null });
	}
}
