const KANJI = /[\p{Script=Han}〆]/u;
const LETTER = /[\p{Script=Latin}\p{Nd}]/u;

export type FuriganaPart = { text: string; rt: string | null };

function toHiragana(s: string): string {
	let out = '';
	for (const c of s) {
		const code = c.codePointAt(0)!;
		out += code >= 0x30a1 && code <= 0x30f6 ? String.fromCodePoint(code - 0x60) : c;
	}
	return out;
}

export function furiganaParts(surface: string, reading: string, given = false): FuriganaPart[] {
	const plain: FuriganaPart[] = [{ text: surface, rt: null }];
	const whole: FuriganaPart[] = [{ text: surface, rt: reading }];
	if (!reading || reading === surface) return plain;
	if (!KANJI.test(surface)) return given && LETTER.test(surface) ? whole : plain;

	const runs: { text: string; kanji: boolean }[] = [];
	for (const c of surface) {
		const kanji = KANJI.test(c);
		const last = runs[runs.length - 1];
		if (last && last.kanji === kanji) last.text += c;
		else runs.push({ text: c, kanji });
	}

	const rNorm = toHiragana(reading);
	const parts: FuriganaPart[] = [];
	let r = 0;

	for (let i = 0; i < runs.length; i++) {
		const run = runs[i];
		if (!run.kanji) {
			const kana = toHiragana(run.text);
			if (!rNorm.startsWith(kana, r)) return whole;
			r += kana.length;
			parts.push({ text: run.text, rt: null });
		} else {
			const next = runs[i + 1];
			const end = next ? rNorm.indexOf(toHiragana(next.text), r + 1) : reading.length;
			if (end <= r) return whole;
			parts.push({ text: run.text, rt: reading.slice(r, end) });
			r = end;
		}
	}
	return r === reading.length ? parts : whole;
}

export function furiganaText(surface: string, reading: string, given = false): string {
	return furiganaParts(surface, reading, given)
		.map((p) => (p.rt ? `${p.text}(${p.rt})` : p.text))
		.join('');
}
