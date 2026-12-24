import { isHiragana, toHiragana } from 'wanakana';
import type { AutoMine, SentenceDto, Term } from '$lib/ipc';

export const NO_FREQ = 4294967295;

export function harmonic(term: Term): number {
	const v = term.frequencies.HARMONIC;
	return v === undefined || v === NO_FREQ ? Infinity : v;
}

export type ColumnId = 'term' | 'jlpt' | 'sentence' | 'frequency' | 'pos';
export interface TableColumnSetting {
	id: string;
	visible: boolean;
}
export const DEFAULT_COLUMNS: ColumnId[] = ['term', 'jlpt', 'sentence', 'frequency', 'pos'];

export function normalizeColumns(
	saved: TableColumnSetting[] | undefined,
	jlptDefault: boolean
): { id: ColumnId; visible: boolean }[] {
	const out: { id: ColumnId; visible: boolean }[] = [];
	for (const c of saved ?? []) {
		if ((DEFAULT_COLUMNS as string[]).includes(c.id) && !out.some((o) => o.id === c.id)) {
			out.push({ id: c.id as ColumnId, visible: c.visible });
		}
	}
	for (const id of DEFAULT_COLUMNS) {
		if (!out.some((o) => o.id === id)) {
			out.push({ id, visible: id === 'jlpt' ? jlptDefault : true });
		}
	}
	for (const col of out) if (col.id === 'term') col.visible = true;
	return out;
}

export type SortField = 'frequency' | 'chronological' | 'sentenceCount' | 'comprehension' | 'jlpt';
export type SortDir = 'asc' | 'desc';

export function defaultDir(field: SortField): SortDir {
	return field === 'frequency' || field === 'chronological' ? 'asc' : 'desc';
}

function jlptLevel(term: Term): number {
	const n = Number(term.jlpt_level?.slice(1));
	return Number.isFinite(n) ? n : 0;
}

function chronoIndex(term: Term): number {
	let min = Infinity;
	for (const [idx] of term.sentence_references) if (idx < min) min = idx;
	return min;
}

function comprehensionOf(term: Term, sentences: SentenceDto[]): number {
	for (const [idx] of term.sentence_references) {
		const s = sentences[idx];
		if (s) return s.comprehension;
	}
	return 0;
}

export interface FreqRange {
	min: number;
	max: number;
	includeUnknown: boolean;
}

export interface TableControlState {
	showPossibleKnownMatches?: boolean;
	search: string;
	sort: { field: SortField; dir: SortDir };
	pos: Record<string, boolean>;
	freq: FreqRange | null;
	jlpt: Record<string, boolean>;
}

export const JLPT_CHIPS = ['N5', 'N4', 'N3', 'N2', 'N1', 'none'] as const;
export type JlptChip = (typeof JLPT_CHIPS)[number];

export const termKey = (t: Term): string => `${t.lemma_form} ${t.lemma_reading}`;

export function occurrencesOf(
	term: Term,
	sentences: SentenceDto[]
): { sentence: SentenceDto; start: number }[] {
	const out: { sentence: SentenceDto; start: number }[] = [];
	for (const [i, start] of term.sentence_references) {
		const sentence = sentences[i];
		if (sentence) out.push({ sentence, start });
	}
	return out;
}

export function freqBounds(terms: Term[]): { min: number; max: number } {
	let min = Infinity;
	let max = 0;
	for (const t of terms) {
		const f = harmonic(t);
		if (f === Infinity) continue;
		if (f < min) min = f;
		if (f > max) max = f;
	}
	if (min === Infinity) min = 0;
	const lo = Math.max(min, 1);
	const hi = Math.max(max, lo);
	return { min: lo, max: hi };
}

const LONG_VOWEL_RE = /([おこそとのほもよろごぞどぼぽ])お|([えけせてねへめれげぜでべぺ])え/g;

function normalizeLongVowel(s: string): string {
	if (!isHiragana(s)) return s;
	return s.replace(LONG_VOWEL_RE, (_m, oRow, eRow) => (oRow ? oRow + 'う' : eRow + 'い'));
}

export function normalizeJapaneseText(text: string): string {
	return normalizeLongVowel(toHiragana(text));
}

export function textMatches(text: string, query: string): boolean {
	if (normalizeJapaneseText(text).includes(normalizeJapaneseText(query))) return true;
	return text.toLowerCase().includes(query.toLowerCase());
}

export function matchesSearch(term: Term, sentences: SentenceDto[], query: string): boolean {
	const q = query.trim();
	if (q === '') return true;
	if (
		textMatches(term.lemma_form, q) ||
		textMatches(term.surface_form, q) ||
		textMatches(term.full_segment, q) ||
		textMatches(term.lemma_reading, q) ||
		textMatches(term.surface_reading, q) ||
		textMatches(term.part_of_speech, q)
	) {
		return true;
	}
	for (const [idx] of term.sentence_references) {
		const s = sentences[idx];
		if (s && textMatches(s.text, q)) return true;
	}
	return false;
}

export function skippedKind(t: Term, skip: AutoMine['skip'] | undefined): boolean {
	if (!skip) return false;
	return (Object.keys(skip) as (keyof typeof skip)[]).some(
		(reason) => skip[reason] && t.auto_skip?.[reason]
	);
}

export function applyControls(
	terms: Term[],
	sentences: SentenceDto[],
	c: TableControlState
): Term[] {
	const out = terms.filter((t) => {
		if (c.showPossibleKnownMatches === false && t.possible_known_match) return false;
		if (c.freq) {
			const f = harmonic(t);
			if (f === Infinity) {
				if (!c.freq.includeUnknown) return false;
			} else if (f < c.freq.min || f > c.freq.max) {
				return false;
			}
		}
		if (c.pos[t.part_of_speech] === false) return false;
		if (c.jlpt[t.jlpt_level ?? 'none'] === false) return false;
		return matchesSearch(t, sentences, c.search);
	});

	const { field, dir } = c.sort;
	const keyOf = (t: Term): number => {
		switch (field) {
			case 'frequency':
				return harmonic(t);
			case 'chronological':
				return chronoIndex(t);
			case 'sentenceCount':
				return t.sentence_references.length;
			case 'comprehension':
				return comprehensionOf(t, sentences);
			case 'jlpt':
				return jlptLevel(t);
		}
	};
	out.sort((a, b) => {
		const ka = keyOf(a);
		const kb = keyOf(b);
		const d = ka === kb ? 0 : ka - kb;
		return dir === 'asc' ? d : -d;
	});
	return out;
}
