import { writable } from 'svelte/store';
import type { AutoMine } from '$lib/ipc';

export const showPossibleKnownMatches = writable(true);

export const autoSkipKinds = writable<AutoMine['skip'] | undefined>();
export const showAutoSkipped = writable(false);
