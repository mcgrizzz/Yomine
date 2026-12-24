import { autoSkipKinds, showAutoSkipped, showPossibleKnownMatches } from './knowledgeView';
import { derived, get, writable } from 'svelte/store';
import type * as ipc from '$lib/ipc';
import { applyControls, freqBounds, skippedKind, type SortDir, type SortField } from '$lib/table';
import { fileResult } from './file';
import { saveFreqFilter, saveJlptFilters, settings } from './settings';

export const posCatalog = writable<ipc.PosInfo[]>([]);

export const tableSearch = writable('');

export const tableSort = writable<{ field: SortField; dir: SortDir }>({
	field: 'frequency',
	dir: 'asc'
});

export const posEnabled = writable<Record<string, boolean>>({});

export const jlptEnabled = writable<Record<string, boolean>>({});

export interface FreqFilterState {
	lo: number;
	hi: number;
	min: number;
	max: number;
	includeUnknown: boolean;
}
export const freqFilter = writable<FreqFilterState | null>(null);

fileResult.subscribe((r) => {
	if (!r) {
		freqFilter.set(null);
		return;
	}
	const { min: lo, max: hi } = freqBounds(r.terms);
	const s = get(settings);
	const clamp = (v: number) => Math.min(Math.max(v, lo), hi);
	const min = s?.freq_filter_min != null ? clamp(s.freq_filter_min) : lo;
	const max = s?.freq_filter_max != null ? clamp(s.freq_filter_max) : hi;
	freqFilter.set({
		lo,
		hi,
		min,
		max: Math.max(max, min),
		includeUnknown: s?.freq_include_unknown ?? false
	});
});

const filteredTerms = derived(
	[
		fileResult,
		tableSearch,
		tableSort,
		posEnabled,
		freqFilter,
		jlptEnabled,
		showPossibleKnownMatches
	],
	([$file, $search, $sort, $pos, $freq, $jlpt, $showPossible]) =>
		$file
			? applyControls($file.terms, $file.sentences, {
					search: $search,
					showPossibleKnownMatches: $showPossible,
					sort: $sort,
					pos: $pos,
					freq: $freq,
					jlpt: $jlpt
				})
			: []
);

export const autoSkippedCount = derived(
	[filteredTerms, autoSkipKinds],
	([$terms, $kinds]) => $terms.filter((t) => skippedKind(t, $kinds)).length
);

export const visibleTerms = derived(
	[filteredTerms, autoSkipKinds, showAutoSkipped],
	([$terms, $kinds, $show]) => ($show ? $terms : $terms.filter((t) => !skippedKind(t, $kinds)))
);

export function clearTableFilters(): void {
	tableSearch.set('');
	jlptEnabled.set({});
	void saveJlptFilters({});
	freqFilter.update((f) => {
		if (!f) return f;
		const next = { ...f, min: f.lo, max: f.hi, includeUnknown: true };
		void saveFreqFilter(next);
		return next;
	});
}
