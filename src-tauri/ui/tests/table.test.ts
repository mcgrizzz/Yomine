import { expect, test } from 'vitest';
import type { Term } from '$lib/ipc';
import { normalizeSentence } from '$lib/stores/mining';
import { applyControls, normalizeJapaneseText, type TableControlState } from '$lib/table';
// Rust runs the same cases, in src/anki/mined.rs and src/core/utils.rs.
import cases from '../../../tests/fixtures/normalize.json';

test('sentences and searches are normalized the way Rust does it', () => {
	for (const [raw, normal] of cases.sentence) expect(normalizeSentence(raw)).toBe(normal);
	for (const [raw, normal] of cases.japanese) expect(normalizeJapaneseText(raw)).toBe(normal);
});

test('possible matches are listed by default, and hiding them changes nothing else', () => {
	const term = (lemma_form: string, possible_known_match: string | null) =>
		({ lemma_form, possible_known_match, frequencies: {}, sentence_references: [] }) as unknown;
	const terms = [term('はし', '橋'), term('猫', null)] as Term[];
	const before = structuredClone(terms);
	const listed = (showPossibleKnownMatches?: boolean) =>
		applyControls(terms, [], {
			search: '',
			sort: { field: 'frequency', dir: 'asc' },
			pos: {},
			freq: null,
			jlpt: {},
			showPossibleKnownMatches
		} as TableControlState).map((t) => t.lemma_form);
	expect(listed()).toEqual(['はし', '猫']);
	expect(listed(true)).toEqual(['はし', '猫']);
	expect(listed(false)).toEqual(['猫']);
	expect(terms).toEqual(before);
});
