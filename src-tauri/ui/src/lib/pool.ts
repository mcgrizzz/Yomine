import type { PoolFile, SentenceDto, Term } from '$lib/ipc';
import { autoPick, type AutoPick, type NextInLine, type PickOptions } from '$lib/autopick';
import { termKey } from '$lib/table';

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
}

export function poolCards(files: number, perFile: number | null, max: number | null): number {
	return Math.min(perFile === null ? Infinity : perFile * files, max ?? Infinity);
}

export interface PreparedPool {
	files: PoolFile[];
	merged: MergedPool;
	terms: Term[];
	counts: Map<string, number>;
	showOf: (file: PoolFile) => string;
}

export function preparePool(
	files: PoolFile[],
	leftOut: PoolFile[],
	showOf: (file: PoolFile) => string,
	pickTerms: (merged: MergedPool) => Term[],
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
	return { files, merged, terms: pickTerms(merged), counts, showOf };
}

export function poolPick(
	pool: PreparedPool,
	opts: PickOptions
): { picks: PoolPick[]; next: NextInLine[] } {
	const { files, merged, counts, showOf } = pool;
	const videos = new Map<string, number>();
	for (const file of files) videos.set(showOf(file), (videos.get(showOf(file)) ?? 0) + 1);
	const cards = opts.cards ?? Infinity;
	const { picks, next } = autoPick(pool.terms, merged.sentences, {
		...opts,
		occurrences: (t) => counts.get(termKey(t)) ?? t.sentence_references.length,
		balance: {
			groupOf: (sentence) => showOf(files[merged.origin[sentence].file]),
			share: (show) => (cards * (videos.get(show) ?? 0)) / files.length
		}
	});
	const byKey = new Map(merged.terms.map((t) => [termKey(t), t]));
	return {
		picks: picks.map((p) => {
			const [index] = byKey.get(p.item.key)!.sentence_references[p.occIdx];
			const { file, sentence } = merged.origin[index];
			const own = files[file].terms.find((t) => termKey(t) === p.item.key)!;
			return {
				...p,
				file,
				occIdx: own.sentence_references.findIndex(([i]) => i === sentence)
			};
		}),
		next
	};
}
