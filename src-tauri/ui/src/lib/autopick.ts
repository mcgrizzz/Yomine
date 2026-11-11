import type { AutoMine, SentenceDto, Term } from '$lib/ipc';
import { harmonic, occurrencesOf, termKey } from '$lib/table';
import { termHighlightText } from '$lib/components/SentenceView.svelte';
import type { QueueItem } from '$lib/stores/mining';

/** The horizon before the user's Anki coverage is known, about where a beginner's is. */
export const DEFAULT_HORIZON = 1000;
const FULL_FREQUENCY_POINTS = 40;
/** `HORIZON_PER_FRONTIER` in knowledge_summary.rs: the frontier is where coverage falls off. */
const HORIZON_PER_FRONTIER = 3;

/** Full points up to the horizon, where the user's knowledge reaches (`KnowledgeSummary`),
 * then 20 fewer per tenfold step past it. */
export const frequencyPoints = (rank: number, horizon: number): number =>
	FULL_FREQUENCY_POINTS - 20 * Math.max(0, Math.log10(rank / horizon));

/** Word types the UI shows under another's name (both read "Compound Noun"), scored as it. */
export const POS_ALIASES: Record<string, string> = { NounExpression: 'CompoundNoun' };

export interface ScoreParts {
	frequency: number;
	wordType: number;
	jlpt: number;
}

export function scoreParts(
	rank: number,
	pos: string,
	jlpt: string | null,
	horizon: number,
	prefs: Pick<AutoMine, 'pos_points' | 'jlpt_points'>
): ScoreParts {
	return {
		frequency: frequencyPoints(rank, horizon),
		wordType: prefs.pos_points[POS_ALIASES[pos] ?? pos] ?? 0,
		jlpt: prefs.jlpt_points[jlpt ?? ''] ?? 0
	};
}

export function pickPoints(
	rank: number,
	pos: string,
	jlpt: string | null,
	horizon: number,
	prefs: Pick<AutoMine, 'pos_points' | 'jlpt_points'>
): number {
	const parts = scoreParts(rank, pos, jlpt, horizon, prefs);
	return parts.frequency + parts.wordType + parts.jlpt;
}

export interface PickOptions {
	prefs: AutoMine;
	horizon: number;
	isMined: (term: Term) => boolean;
	/** Yomitan has no entry for all of it, so mining it would fail. */
	isPartOnly: (term: Term) => boolean;
	minedSentences: Set<string>;
	normalize: (sentence: string) => string;
	/** Most cards to pick, in place of the prefs' limit or cap. */
	cards?: number;
}

const SINGLE_KANA = /^[ぁ-ゖァ-ヺーｦ-ﾟ]$/;

/** Terms auto mode never picks; the table still lists them. */
function skipped(t: Term, opts: PickOptions): boolean {
	return (
		// No frequency list ranks it, so it's likely a misparse or a name.
		harmonic(t) === Infinity ||
		opts.isMined(t) ||
		opts.isPartOnly(t) ||
		// A one-kana "word" is nearly always a misparse fragment (け in ぱんけぇき) or a
		// mislabeled particle, yet frequency lists rank that kana highly (で at 8).
		SINGLE_KANA.test(t.lemma_form) ||
		// Anki refuses a second note with the same first field.
		t.auto_skip?.spelling_in_anki ||
		(Object.keys(opts.prefs.skip) as (keyof AutoMine['skip'])[]).some(
			(reason) => opts.prefs.skip[reason] && t.auto_skip?.[reason]
		)
	);
}

export interface AutoPick {
	item: QueueItem;
	/** The chosen sentence, as an index into the term's occurrences. */
	occIdx: number;
}

export type MissReason = 'limit' | 'min_score' | 'sentence_used';

export interface NextInLine {
	term: Term;
	reason: MissReason;
}

const NEXT_IN_LINE = 5;

/** Best terms to mine from `terms`, at most one per sentence, and the few ranked after them. */
export function autoPick(
	terms: Term[],
	sentences: SentenceDto[],
	opts: PickOptions
): { picks: AutoPick[]; next: NextInLine[] } {
	const ranked = terms
		.filter((t) => !skipped(t, opts))
		.map((term) => ({
			term,
			points: pickPoints(
				harmonic(term),
				term.part_of_speech,
				term.jlpt_level,
				opts.horizon,
				opts.prefs
			),
			fromFrontier: Math.abs(Math.log((harmonic(term) * HORIZON_PER_FRONTIER) / opts.horizon)),
			first: Math.min(...term.sentence_references.map(([i]) => i))
		}))
		// Words inside the horizon tie on frequency points. Users mine most near their
		// frontier; the commonest words without a card are mostly grammar they already know.
		.sort(
			(a, b) =>
				b.points - a.points ||
				a.fromFrontier - b.fromFrontier ||
				b.term.sentence_references.length - a.term.sentence_references.length ||
				a.first - b.first
		);

	const used = new Set(opts.minedSentences);
	const chosen: {
		term: Term;
		occs: ReturnType<typeof occurrencesOf>;
		keys: string[];
		/** Occurrence indices, best comprehension first. */
		order: number[];
		occIdx: number;
	}[] = [];
	/** The chosen term each sentence went to. */
	const holder = new Map<string, number>();
	// A pick can move to another of its sentences to free one for a later term with no
	// other (混沌 for 交わる), so every term that can have a sentence of its own gets one.
	const place = (c: number, visited: Set<string>): boolean => {
		const { keys, order } = chosen[c];
		const open = order.filter((i) => !used.has(keys[i]) && !visited.has(keys[i]));
		const take = (i: number) => {
			holder.set(keys[i], c);
			chosen[c].occIdx = i;
			return true;
		};
		const free = open.find((i) => !holder.has(keys[i]));
		if (free !== undefined) return take(free);
		for (const i of open) {
			visited.add(keys[i]);
			if (place(holder.get(keys[i])!, visited)) return take(i);
		}
		return false;
	};
	const next: NextInLine[] = [];
	const { stop, limit, min_score, max_cards } = opts.prefs;
	const cap = opts.cards ?? (stop === 'count' ? limit : (max_cards ?? Infinity));
	for (const { term, points } of ranked) {
		// Ranked best first: once one is under the minimum, the rest are too.
		const low = stop === 'min_score' && points < min_score;
		if (low || chosen.length >= cap) {
			if (next.length >= NEXT_IN_LINE) break;
			next.push({ term, reason: low ? 'min_score' : 'limit' });
			continue;
		}
		const occs = occurrencesOf(term, sentences);
		const order = [...occs.keys()].sort(
			(a, b) => occs[b].sentence.comprehension - occs[a].sentence.comprehension
		);
		const keys = occs.map((o) => opts.normalize(o.sentence.text));
		chosen.push({ term, occs, keys, order, occIdx: -1 });
		if (!place(chosen.length - 1, new Set())) {
			chosen.pop();
			if (next.length < NEXT_IN_LINE) next.push({ term, reason: 'sentence_used' });
		}
	}
	const picks = chosen.map(({ term, occs, occIdx }): AutoPick => {
		const occ = occs[occIdx];
		return {
			item: {
				lemma: term.lemma_form,
				key: termKey(term),
				surface: termHighlightText(term, occ),
				sentence: occ.sentence.text,
				timestamp: occ.sentence.timestamp
			},
			occIdx
		};
	});
	return { picks, next };
}
