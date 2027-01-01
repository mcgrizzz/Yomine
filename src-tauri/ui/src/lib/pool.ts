import type { PoolFile, PoolPickMode, SentenceDto, Term } from '$lib/ipc';
import {
	autoPick,
	minedTexts,
	NEXT_IN_LINE,
	pickPoints,
	type AutoPick,
	type NextInLine,
	type PickOptions
} from '$lib/autopick';
import { termHighlightText } from '$lib/highlight';
import { harmonic, termKey } from '$lib/table';

export interface MergedPool {
	terms: Term[];
	sentences: SentenceDto[];
	origin: { file: number; sentence: number }[];
}

export function mergePool(files: PoolFile[], normalize: (s: string) => string): MergedPool {
	const sentences: SentenceDto[] = [];
	const origin: MergedPool['origin'] = [];
	const offsets = files.map((file, f) => {
		const offset = sentences.length;
		file.sentences.forEach((s, i) => {
			sentences.push(s);
			origin.push({ file: f, sentence: i });
		});
		return offset;
	});
	const merged = new Map<string, { term: Term; most: number; seen: Set<string> }>();
	files.forEach((file, f) => {
		for (const term of file.terms) {
			const refs = term.sentence_references.map(([i, start]): [number, number] => [
				i + offsets[f],
				start
			]);
			const key = termKey(term);
			let entry = merged.get(key);
			if (!entry) {
				entry = { term: { ...term, sentence_references: [] }, most: 0, seen: new Set() };
				merged.set(key, entry);
			}
			if (term.sentence_references.length > entry.most) {
				entry.term = { ...term, sentence_references: entry.term.sentence_references };
				entry.most = term.sentence_references.length;
			}
			for (const ref of refs) {
				const text = normalize(sentences[ref[0]].text);
				if (entry.seen.has(text)) continue;
				entry.seen.add(text);
				entry.term.sentence_references.push(ref);
			}
		}
	});
	return { terms: [...merged.values()].map((e) => e.term), sentences, origin };
}

export interface PoolPick extends AutoPick {
	file: number;
	entryIndex?: number;
}

export interface PoolNext extends NextInLine {
	pick: PoolPick;
}

export interface PoolRules {
	mode: PoolPickMode;
	perVideo: number | null;
	max: number | null;
}

export interface PoolChoices {
	unticked: Set<string>;
	added: Set<string>;
	entries: Map<string, number>;
	sentences: Map<string, { path: string; occIdx: number }>;
}

export const noChoices = (): PoolChoices => ({
	unticked: new Set(),
	added: new Set(),
	entries: new Map(),
	sentences: new Map()
});

export function poolCards(files: number, perVideo: number | null, max: number | null): number {
	return Math.min(perVideo === null ? Infinity : perVideo * files, max ?? Infinity);
}

export interface PreparedPool {
	files: PoolFile[];
	merged: MergedPool;
	terms: Term[];
	byKey: Map<string, Term>;
	counts: Map<string, number>;
	showOf: (file: PoolFile) => string;
	pickTerms: (terms: Term[], sentences: SentenceDto[]) => Term[];
}

export function preparePool(
	files: PoolFile[],
	leftOut: PoolFile[],
	showOf: (file: PoolFile) => string,
	pickTerms: PreparedPool['pickTerms'],
	normalize: (s: string) => string
): PreparedPool {
	const all = mergePool([...files, ...leftOut], normalize);
	const counts = new Map(all.terms.map((t) => [termKey(t), t.sentence_references.length]));
	const merged: MergedPool = {
		...all,
		terms: all.terms.flatMap((t) => {
			const refs = t.sentence_references.filter(([i]) => all.origin[i].file < files.length);
			return refs.length > 0 ? [{ ...t, sentence_references: refs }] : [];
		})
	};
	const terms = pickTerms(merged.terms, merged.sentences);
	const byKey = new Map(merged.terms.map((t) => [termKey(t), t]));
	return { files, merged, terms, byKey, counts, showOf, pickTerms };
}

const termsByKey = new WeakMap<PoolFile, Map<string, Term>>();

export function termIn(file: PoolFile, key: string): Term | undefined {
	let terms = termsByKey.get(file);
	if (!terms) {
		terms = new Map();
		for (const t of file.terms) if (!terms.has(termKey(t))) terms.set(termKey(t), t);
		termsByKey.set(file, terms);
	}
	return terms.get(key);
}

export function pickAt(files: PoolFile[], file: number, key: string, occIdx: number): PoolPick {
	const term = termIn(files[file], key)!;
	const [index, start] = term.sentence_references[occIdx];
	const sentence = files[file].sentences[index];
	return {
		item: {
			lemma: term.lemma_form,
			key,
			surface: termHighlightText(term, { sentence, start }),
			sentence: sentence.text,
			timestamp: sentence.timestamp
		},
		file,
		occIdx
	};
}

type Picked = { picks: PoolPick[]; next: PoolNext[] };

export function poolPick(
	pool: PreparedPool,
	opts: PickOptions,
	rules: PoolRules,
	choices: PoolChoices = noChoices()
): Picked {
	const { files, byKey } = pool;
	const fileAt = new Map(files.map((f, i) => [f.path, i]));
	const chosenAt = (key: string) => {
		const choice = choices.sentences.get(key);
		const file = choice && fileAt.get(choice.path);
		return choice && file !== undefined ? { file, occIdx: choice.occIdx } : null;
	};
	const options = {
		...opts,
		minedSentences: minedTexts(pool.merged.sentences, opts),
		occurrences: (t: Term) => pool.counts.get(termKey(t)) ?? t.sentence_references.length
	};
	const { picks, next } =
		rules.mode === 'pool'
			? pickAcross(pool, options, rules, chosenAt)
			: pickEach(pool, options, rules, chosenAt);

	const picked = new Set(picks.map((p) => p.item.key));
	const used = new Set([
		...options.minedSentences,
		...picks.map((p) => opts.normalize(p.item.sentence))
	]);
	for (const key of choices.added) {
		const term = byKey.get(key);
		if (!term || picked.has(key) || opts.isMined(term) || opts.isPartOnly(term)) continue;
		const at = chosenAt(key);
		const pick = at
			? pickAt(files, at.file, key, at.occIdx)
			: bestOf(pool, term, used, opts.normalize);
		used.add(opts.normalize(pick.item.sentence));
		picks.push(pick);
		picked.add(key);
	}
	return {
		picks: picks.map((p) => ({ ...p, entryIndex: choices.entries.get(p.item.key) })),
		next: next.filter((n) => !picked.has(n.pick.item.key))
	};
}

function fromMerged({ files, merged }: PreparedPool, term: Term, ref: number): PoolPick {
	const { file, sentence } = merged.origin[term.sentence_references[ref][0]];
	const key = termKey(term);
	const own = termIn(files[file], key)!;
	const occIdx = own.sentence_references.findIndex(([i]) => i === sentence);
	return pickAt(files, file, key, occIdx);
}

export function sentencesFor(pool: PreparedPool, key: string): PoolPick[] {
	const term = pool.byKey.get(key);
	return term ? term.sentence_references.map((_, ref) => fromMerged(pool, term, ref)) : [];
}

function bestOf(
	pool: PreparedPool,
	term: Term,
	used: Set<string>,
	normalize: (s: string) => string
): PoolPick {
	const { sentences } = pool.merged;
	const refs = term.sentence_references.map(([i], ref) => ({ ref, sentence: sentences[i] }));
	const free = refs.filter(({ sentence }) => !used.has(normalize(sentence.text)));
	const best = (free.length > 0 ? free : refs).reduce((a, b) =>
		b.sentence.comprehension > a.sentence.comprehension ? b : a
	);
	return fromMerged(pool, term, best.ref);
}

type ChosenAt = (key: string) => { file: number; occIdx: number } | null;

function pickAcross(
	pool: PreparedPool,
	opts: PickOptions,
	{ perVideo, max }: PoolRules,
	chosenAt: ChosenAt
): Picked {
	const { files, merged, byKey, showOf } = pool;
	const videos = new Map<string, number>();
	for (const file of files) videos.set(showOf(file), (videos.get(showOf(file)) ?? 0) + 1);
	const cards = poolCards(files.length, perVideo, max);
	const pinned = (term: Term) => {
		const at = chosenAt(termKey(term));
		if (!at) return null;
		const [chosen] = termIn(files[at.file], termKey(term))!.sentence_references[at.occIdx];
		const text = opts.normalize(files[at.file].sentences[chosen].text);
		const ref = term.sentence_references.findIndex(
			([i]) => opts.normalize(merged.sentences[i].text) === text
		);
		return ref < 0 ? null : ref;
	};
	const { picks, next } = autoPick(pool.terms, merged.sentences, {
		...opts,
		cards,
		pinned,
		videoCap:
			perVideo === null
				? undefined
				: { cards: perVideo, videoOf: (sentence) => merged.origin[sentence].file },
		balance: {
			groupOf: (sentence) => showOf(files[merged.origin[sentence].file]),
			share: (show) => (cards * (videos.get(show) ?? 0)) / files.length
		}
	});
	const used = new Set([
		...opts.minedSentences,
		...picks.map((p) => opts.normalize(p.item.sentence))
	]);
	return {
		picks: picks.map((p) => {
			const at = chosenAt(p.item.key);
			return at
				? pickAt(files, at.file, p.item.key, at.occIdx)
				: fromMerged(pool, byKey.get(p.item.key)!, p.occIdx);
		}),
		next: next.map((n) => ({ ...n, pick: bestOf(pool, n.term, used, opts.normalize) }))
	};
}

function pickEach(
	pool: PreparedPool,
	opts: PickOptions,
	{ perVideo, max }: PoolRules,
	chosenAt: ChosenAt
): Picked {
	const { files } = pool;
	const picks: PoolPick[] = [];
	const next: PoolNext[] = [];
	const lemmas = new Set<string>();
	const used = new Set(opts.minedSentences);
	for (const [f, file] of files.entries()) {
		const cards = Math.min(perVideo ?? Infinity, (max ?? Infinity) - picks.length);
		const found = autoPick(pool.pickTerms(file.terms, file.sentences), file.sentences, {
			...opts,
			cards,
			minedSentences: used,
			isMined: (t) =>
				opts.isMined(t) ||
				lemmas.has(t.lemma_form) ||
				(chosenAt(termKey(t)) ?? { file: f }).file !== f,
			pinned: (t) => chosenAt(termKey(t))?.occIdx ?? null
		});
		for (const p of found.picks) {
			picks.push(pickAt(files, f, p.item.key, p.occIdx));
			lemmas.add(p.item.lemma);
			used.add(opts.normalize(p.item.sentence));
		}
		for (const n of found.next) {
			const refs = n.term.sentence_references;
			const best = refs.reduce(
				(b, [i], at) =>
					file.sentences[i].comprehension > file.sentences[refs[b][0]].comprehension ? at : b,
				0
			);
			next.push({ ...n, pick: pickAt(files, f, termKey(n.term), best) });
		}
	}
	const points = ({ term: t }: NextInLine) =>
		pickPoints(harmonic(t), t.part_of_speech, t.jlpt_level, opts.horizon, opts.prefs);
	const waiting = new Map<string, PoolNext>();
	for (const n of next.sort((a, b) => points(b) - points(a)))
		if (!lemmas.has(n.pick.item.lemma) && !waiting.has(n.pick.item.lemma))
			waiting.set(n.pick.item.lemma, n);
	return { picks, next: [...waiting.values()].slice(0, NEXT_IN_LINE) };
}
