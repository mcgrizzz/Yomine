import { expect, test } from 'vitest';
import { furiganaText } from '$lib/furigana';

test.each([
	['食べ物', 'たべもの', '食(た)べ物(もの)'],
	['人々', 'ひとびと', '人々(ひとびと)'],
	['〆切', 'しめきり', '〆切(しめきり)'],
	['𠮟る', 'しかる', '𠮟(しか)る'],
	['猫😀', 'ねこ😀', '猫(ねこ)😀'],
	['韓国한국', 'かんこく한국', '韓国(かんこく)한국']
])('only the kanji in %s get a reading', (surface, reading, expected) => {
	expect(furiganaText(surface, reading)).toBe(expected);
});

test('a reading the text gives shows over kana too', () => {
	expect(furiganaText('ここ', 'ふるさと', true)).toBe('ここ(ふるさと)');
	expect(furiganaText('ダメ', 'だめ', true)).toBe('ダメ');
});
