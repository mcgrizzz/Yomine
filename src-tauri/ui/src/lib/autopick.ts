import type { AutoMine, SentenceDto, Term } from '$lib/ipc';
import { harmonic, occurrencesOf, skippedKind, termKey } from '$lib/table';
import { termHighlightText } from '$lib/highlight';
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

export const shownPoints = (score: ScoreParts | null): number =>
	score ? Math.floor(score.frequency + score.wordType + score.jlpt) : -Infinity;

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
	/** The occurrence chosen by hand for a term, as an index into its sentence references. */
	pinned?: (term: Term) => number | null;
	videoCap?: { videoOf: (sentence: number) => number; cards: number };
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

export type MissReason = 'limit' | 'min_score' | 'sentence_used' | 'video_limit';

export const MISSED: Record<MissReason, string> = {
	limit: 'Past the card limit',
	min_score: 'Under the minimum score',
	sentence_used: 'Its sentences are taken by other picks',
	video_limit: 'Its videos have all their cards'
};

export interface NextInLine {
	term: Term;
	reason: MissReason;
}

export const NEXT_IN_LINE = 5;

/** The mined sentences, including the current text of those saved with their readings in. */
export function minedTexts(
	sentences: SentenceDto[],
	{ minedSentences, normalize }: Pick<PickOptions, 'minedSentences' | 'normalize'>
): Set<string> {
	const mined = new Set(minedSentences);
	for (const { text, text_with_readings } of sentences) {
		if (text_with_readings && mined.has(normalize(text_with_readings))) mined.add(normalize(text));
	}
	return mined;
}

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

	const used = minedTexts(sentences, opts);
	const chosen: {
		term: Term;
		occs: ReturnType<typeof occurrencesOf>;
		keys: string[];
		order: number[];
		occIdx: number;
	}[] = [];
	const holder = new Map<string, number>();
	const { videoCap } = opts;
	const inVideo = new Map<number, number>();
	const videoOf = (c: number, occIdx = chosen[c].occIdx) =>
		videoCap?.videoOf(chosen[c].term.sentence_references[occIdx][0]) ?? 0;
	const full = (video: number) => !!videoCap && (inVideo.get(video) ?? 0) >= videoCap.cards;
	const place = (c: number, visited: Set<string>, emptied = new Set<number>()): boolean => {
		const { keys, order } = chosen[c];
		const open = order.filter((i) => !used.has(keys[i]) && !visited.has(keys[i]));
		const take = (i: number) => {
			holder.set(keys[i], c);
			chosen[c].occIdx = i;
			return true;
		};
		const free = open.find((i) => !holder.has(keys[i]) && !full(videoOf(c, i)));
		if (free !== undefined) return take(free);
		for (const i of open) {
			const held = holder.get(keys[i]);
			if (held === undefined || (videoCap && videoOf(held) !== videoOf(c, i))) continue;
			visited.add(keys[i]);
			if (place(held, visited, emptied)) return take(i);
		}
		for (const i of open) {
			const video = videoOf(c, i);
			if (holder.has(keys[i]) || emptied.has(video)) continue;
			emptied.add(video);
			visited.add(keys[i]);
			for (const [key, other] of [...holder]) {
				if (visited.has(key) || videoOf(other) !== video) continue;
				visited.add(key);
				if (!place(other, visited, emptied)) continue;
				holder.delete(key);
				return take(i);
			}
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
		const pinned = opts.pinned?.(term) ?? null;
		const order =
			pinned !== null
				? [pinned]
				: [...occs.keys()].sort(
						(a, b) => occs[b].sentence.comprehension - occs[a].sentence.comprehension
					);
		const keys = occs.map((o) => opts.normalize(o.sentence.text));
		const c = chosen.length;
		chosen.push({ term, occs, keys, order, occIdx: -1 });
		if (!place(c, new Set())) {
			const videoFull = order.some((i) => !used.has(keys[i]) && full(videoOf(c, i)));
			if (pinned !== null && !videoFull) chosen[c].occIdx = pinned;
			else {
				chosen.pop();
				if (next.length < NEXT_IN_LINE)
					next.push({ term, reason: videoFull ? 'video_limit' : 'sentence_used' });
				continue;
			}
		}
		if (opts.balance) {
			taken.clear();
			for (const { term, occIdx } of chosen) {
				const group = groupOf(term, occIdx);
				taken.set(group, (taken.get(group) ?? 0) + 1);
			}
		}
		if (videoCap) {
			inVideo.clear();
			for (const i of chosen.keys()) inVideo.set(videoOf(i), (inVideo.get(videoOf(i)) ?? 0) + 1);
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
