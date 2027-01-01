import type { SentenceDto, Term } from '$lib/ipc';

export type Occurrence = { sentence: SentenceDto; start: number };

const encoder = new TextEncoder();
const byteLen = (s: string): number => encoder.encode(s).length;

export function termCoversSegment(
	term: Term,
	start: number,
	seg: { start: number; end: number }
): boolean {
	const isExpression =
		term.part_of_speech === 'Expression' || term.part_of_speech === 'NounExpression';
	const end = start + byteLen(isExpression ? term.full_segment : term.surface_form);
	return seg.start < end && seg.end > start;
}

export interface TextPart {
	text: string;
	hit: boolean;
}

export const termParts = (term: Term, { sentence, start }: Occurrence): TextPart[] =>
	sentence.segments.map((seg) => ({
		text: seg.surface,
		hit: termCoversSegment(term, start, seg)
	}));

export const termHighlightText = (term: Term, occ: Occurrence): string =>
	termParts(term, occ)
		.filter((part) => part.hit)
		.map((part) => part.text)
		.join('');
