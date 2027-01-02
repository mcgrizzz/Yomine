import { derived } from 'svelte/store';
import { DEFAULT_HORIZON, POS_ALIASES, scoreParts, type ScoreParts } from '$lib/autopick';
import type { Term } from '$lib/ipc';
import { harmonic } from '$lib/table';
import { posCatalog } from './controls';
import { settings } from './settings';
import { knowledge } from './status';

export const horizon = derived(knowledge, ($knowledge) => $knowledge?.horizon ?? DEFAULT_HORIZON);

export const posName = derived(
	posCatalog,
	($posCatalog) =>
		(pos: string): string =>
			$posCatalog.find((p) => p.key === (POS_ALIASES[pos] ?? pos))?.display_name ?? pos
);

export const scoreOf = derived(
	[settings, horizon],
	([$settings, $horizon]) =>
		(term: Term): ScoreParts | null => {
			const rank = harmonic(term);
			if (!$settings || rank === Infinity) return null;
			return scoreParts(rank, term.part_of_speech, term.jlpt_level, $horizon, $settings.auto_mine);
		}
);
