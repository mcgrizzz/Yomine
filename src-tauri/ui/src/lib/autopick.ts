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
	/** How often a term comes up, to rank it among equals, in place of its sentence count. */
	occurrences?: (term: Term) => number;
	/** Spreads the cards over groups of sentences (a pool's shows). */
	balance?: {
		groupOf: (sentence: number) => string;
		/** Each group's fair number of cards. */
		share: (group: string) => number;
	};
}

/** Points a group's terms lose per fair share of cards it already has beyond its own: enough
 * to reorder terms that score alike, not to pass over a clearly better one. */
const BALANCE_POINTS = 5;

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
	const occurrences = opts.occurrences ?? ((t: Term) => t.sentence_references.length);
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
				occurrences(b.term) - occurrences(a.term) ||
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
	const taken = new Map<string, number>();
	const groupOf = (term: Term, occIdx: number) =>
		opts.balance?.groupOf(term.sentence_references[occIdx][0]) ?? '';
	// A term's group is where its best sentence is, which is usually where it lands.
	const homes = new Map<Term, string>();
	const home = (term: Term): string => {
		let group = homes.get(term);
		if (group === undefined) {
			const best = term.sentence_references.reduce(
				(b, [i], n) =>
					sentences[i].comprehension > sentences[term.sentence_references[b][0]].comprehension
						? n
						: b,
				0
			);
			group = groupOf(term, best);
			homes.set(term, group);
		}
		return group;
	};
	const penalty = (term: Term): number => {
		if (!opts.balance || cap === Infinity) return 0;
		const group = home(term);
		const share = Math.max(1, opts.balance.share(group));
		return (BALANCE_POINTS * Math.max(0, (taken.get(group) ?? 0) - share)) / share;
	};
	const low = (points: number) => stop === 'min_score' && points < min_score;
	const remaining = ranked.filter((r) => !low(r.points));
	while (remaining.length > 0) {
		// The best left once balanced; penalties only lower points, so the scan can stop at the
		// first term whose own points are already below it.
		let at = 0;
		let best = -Infinity;
		for (let i = 0; i < remaining.length && remaining[i].points > best; i++) {
			const balanced = remaining[i].points - penalty(remaining[i].term);
			if (balanced > best) [at, best] = [i, balanced];
		}
		const [{ term }] = remaining.splice(at, 1);
		if (chosen.length >= cap) {
			if (next.length >= NEXT_IN_LINE) break;
			next.push({ term, reason: 'limit' });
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
		} else if (opts.balance) {
			// Placing can move earlier picks to other sentences, so count afresh.
			taken.clear();
			for (const c of chosen) {
				const group = groupOf(c.term, c.occIdx);
				taken.set(group, (taken.get(group) ?? 0) + 1);
			}
		}
	}
	for (const { term, points } of ranked) {
		if (next.length >= NEXT_IN_LINE) break;
		if (low(points)) next.push({ term, reason: 'min_score' });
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
