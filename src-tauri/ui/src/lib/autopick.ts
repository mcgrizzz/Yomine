import type { AutoMine, SentenceDto, Term } from '$lib/ipc';
import { harmonic, occurrencesOf, skippedKind, termKey } from '$lib/table';
import { termHighlightText } from '$lib/components/SentenceView.svelte';
import type { QueueItem } from '$lib/stores/mining';

export const DEFAULT_HORIZON = 1000;
const FULL_FREQUENCY_POINTS = 40;
const HORIZON_PER_FRONTIER = 3;

export const frequencyPoints = (rank: number, horizon: number): number =>
	FULL_FREQUENCY_POINTS - 20 * Math.max(0, Math.log10(rank / horizon));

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
	isPartOnly: (term: Term) => boolean;
	minedSentences: Set<string>;
	normalize: (sentence: string) => string;
	cards?: number;
	occurrences?: (term: Term) => number;
	balance?: {
		groupOf: (sentence: number) => string;
		share: (group: string) => number;
	};
}

const BALANCE_POINTS = 5;

const SINGLE_KANA = /^[ぁ-ゖァ-ヺーｦ-ﾟ]$/;

function skipped(t: Term, opts: PickOptions): boolean {
	return (
		harmonic(t) === Infinity ||
		opts.isMined(t) ||
		opts.isPartOnly(t) ||
		SINGLE_KANA.test(t.lemma_form) ||
		// Anki refuses a second note with the same first field.
		t.auto_skip?.spelling_in_anki ||
		skippedKind(t, opts.prefs.skip)
	);
}

export interface AutoPick {
	item: QueueItem;
	occIdx: number;
}

export type MissReason = 'limit' | 'min_score' | 'sentence_used';

export interface NextInLine {
	term: Term;
	reason: MissReason;
}

const NEXT_IN_LINE = 5;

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
		.sort(
			(a, b) =>
				b.points - a.points ||
				a.fromFrontier - b.fromFrontier ||
				occurrences(b.term) - occurrences(a.term) ||
				a.first - b.first
		);

	const used = new Set(opts.minedSentences);
	for (const { text, text_with_readings } of sentences) {
		if (text_with_readings && used.has(opts.normalize(text_with_readings)))
			used.add(opts.normalize(text));
	}
	const chosen: {
		term: Term;
		occs: ReturnType<typeof occurrencesOf>;
		keys: string[];
		order: number[];
		occIdx: number;
	}[] = [];
	const holder = new Map<string, number>();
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
