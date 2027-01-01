import type { SentenceDto, Term } from '$lib/ipc';

export type Occurrence = { sentence: SentenceDto; start: number };

const encoder = new TextEncoder();
export const byteLen = (s: string): number => encoder.encode(s).length;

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

export function termHighlightText(term: Term, occ: Occurrence): string {
	return occ.sentence.segments
		.filter((seg) => termCoversSegment(term, occ.start, seg))
		.map((seg) => seg.surface)
		.join('');
}
