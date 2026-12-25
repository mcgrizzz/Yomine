import { expect, test } from 'vitest';
import type { AutoMine, BatchItem, BatchRecord, FileLoadResult, SentenceDto, Term } from '$lib/ipc';
import { autoPick } from '$lib/autopick';
import { findOccurrence, needsReview } from '$lib/batch';
import { poolCards } from '$lib/pool';

test('auto mode leaves out a word Anki already has a note for', () => {
	const term = (lemma: string, spelling_in_anki: boolean) => ({
		lemma_form: lemma,
		surface_form: lemma,
		full_segment: lemma,
		lemma_reading: lemma,
		part_of_speech: 'Noun',
		jlpt_level: null,
		frequencies: { HARMONIC: 500 },
		sentence_references: [[lemma === '猫' ? 0 : 1, 0]],
		auto_skip: { spelling_in_anki }
	});
	const terms = [term('猫', false), term('犬', true)] as unknown as Term[];
	const sentences = ['猫だ', '犬だ'].map((text) => ({
		text,
		comprehension: 1,
		timestamp: null,
		segments: []
	})) as unknown as SentenceDto[];
	const prefs = { stop: 'count', limit: 10, pos_points: {}, jlpt_points: {}, skip: {} };
	const { picks } = autoPick(terms, sentences, {
		prefs: prefs as unknown as AutoMine,
		horizon: 1000,
		isMined: () => false,
		isPartOnly: () => false,
		minedSentences: new Set(),
		normalize: (s) => s
	});
	expect(picks.map((p) => p.item.lemma)).toEqual(['猫']);
});

test('a batch with a note that may or may not exist is reviewed before it is replaced', () => {
	const batch = (status: string, finished_at: number | null) =>
		({ finished_at, items: [{ outcome: { status } }] }) as unknown as BatchRecord;
	expect(needsReview(batch('attempting', 1))).toBe(true);
	expect(needsReview(batch('created', null))).toBe(true);
	expect(needsReview(batch('created', 1))).toBe(false);
});

test('a pool makes no more cards than either limit allows', () => {
	expect(poolCards(3, 5, 10)).toBe(10);
	expect(poolCards(3, 5, 100)).toBe(15);
	expect(poolCards(3, 5, null)).toBe(15);
	expect(poolCards(3, null, 10)).toBe(10);
});

test('a line saved with its readings in is still the same line', () => {
	const saved = '私（わたくし）は私だ';
	const sentences = [
		{ text: '私は私だ', text_with_readings: saved, timestamp: null, segments: [], comprehension: 1 }
	] as unknown as SentenceDto[];
	const term = (lemma_reading: string) =>
		({
			lemma_form: '私',
			surface_form: '私',
			full_segment: '私',
			lemma_reading,
			frequencies: { HARMONIC: 500 },
			sentence_references: [[0, 0]],
			auto_skip: {}
		}) as unknown as Term;
	const item = { lemma: '私', key: '私 わたし', sentence: saved, timestamp: null } as BatchItem;
	const found = (...readings: string[]) =>
		findOccurrence(item, { sentences, terms: readings.map(term) } as unknown as FileLoadResult);
	expect(found('わたくし')).toEqual({ key: '私 わたくし', index: 0 });
	expect(found('わたくし', 'わたし')).toEqual({ key: '私 わたし', index: 0 });
	expect(found('わたくし', 'わし')).toBeNull();

	const { picks, next } = autoPick([term('わたくし')], sentences, {
		prefs: {
			stop: 'count',
			limit: 10,
			pos_points: {},
			jlpt_points: {},
			skip: {}
		} as unknown as AutoMine,
		horizon: 1000,
		isMined: () => false,
		isPartOnly: () => false,
		minedSentences: new Set([saved]),
		normalize: (s) => s
	});
	expect(picks).toEqual([]);
	expect(next.map((n) => n.reason)).toEqual(['sentence_used']);
});
