//! UniDic reads 22 digit by digit, and picks a number and its counter separately (五分 as ごぷん).

use wana_kana::IsJapaneseStr;

use super::{
    reading_overrides::covers,
    token_models::UnidicToken,
    tokenizer::plain_sound,
    unidic_tags::UnidicTag,
};
use crate::{
    core::GivenReading,
    dictionary::jmdict_lexicon,
};

/// UniDic misreads the counter after half-width digits (20分 as わけ).
pub fn with_wide_digits(text: &str) -> (String, Vec<usize>) {
    let mut wide = String::with_capacity(text.len());
    let mut written_at = Vec::with_capacity(text.len() + 1);
    let digit = |c: char| c.is_ascii_digit();
    for (at, c) in text.char_indices() {
        let after = text[at..].trim_start_matches(digit);
        let counts = digit(c) && after.starts_with(|c: char| !c.is_ascii());
        let lone_zero =
            c == '0' && after.len() == text.len() - at - 1 && !text[..at].ends_with(digit);
        let read = if counts && !lone_zero { shift(c, '０' as u32 - '0' as u32) } else { c };
        wide.push(read);
        written_at.extend((0..read.len_utf8()).map(|byte| at + byte.min(c.len_utf8() - 1)));
    }
    written_at.push(text.len());
    (wide, written_at)
}

pub fn read_numbers(tokens: &mut Vec<UnidicToken>, given: &[GivenReading]) {
    merge_digits(tokens);
    let mut i = 0;
    while i < tokens.len() {
        let how_many = asks_how_many(&tokens[i..]);
        let numerals = tokens[i..].iter().take_while(|t| t.pos2 == UnidicTag::Suushi);
        let run = if how_many { 1 } else { numerals.count() };
        let ordinal = i > 0 && tokens[i - 1].surface == "第";
        let (number, after) = tokens[i..].split_at_mut(run);
        let gap = after.iter().take_while(|t| t.surface.trim().is_empty()).count();
        let after = &mut after[gap..];
        if let (Some(first), Some(counter)) = (number.first(), after.first()) {
            let own_word = gap > 0 && NOUN_COUNTERS.iter().any(|c| c.written == counter.surface);
            let is_given = covers(given, first.start_byte, counter.end_byte);
            if !is_given && !own_word && !reads_itself(number, after) {
                if how_many {
                    (number[0].pos1, number[0].pos2) = (UnidicTag::Meishi, UnidicTag::Suushi);
                    set_reading(&mut number[0], "ナン".into());
                }
                let alone = run == 1 && gap == 0 && !ordinal;
                if !read_versus(&mut number[run - 1], after)
                    && !(alone && read_person(&mut number[0], after))
                {
                    fit(number, &mut after[0]);
                }
            }
        }
        i += run.max(1);
    }
}

fn merge_digits(tokens: &mut Vec<UnidicToken>) {
    let mut i = 0;
    while i < tokens.len() {
        let run = tokens[i..].iter().take_while(|t| is_digit_token(t)).count();
        if let Some(number) = merged(&tokens[i..i + run]) {
            tokens.splice(i..i + run, [number]);
            i += 1;
        } else {
            i += run.max(1);
        }
    }
}

fn merged(run: &[UnidicToken]) -> Option<UnidicToken> {
    let (first, last) = (run.first()?, run.last()?);
    let surface: String = run.iter().map(|t| t.surface.as_str()).collect();
    if surface.chars().count() == 1 && first.pos2 == UnidicTag::Suushi {
        return Some(first.clone());
    }
    let reading = number_to_katakana(&ascii_digits(&surface))?;
    Some(UnidicToken {
        lexeme: String::new(),
        lexeme_reading: String::new(),
        foreign: false,
        pos1: UnidicTag::Meishi,
        pos2: UnidicTag::Suushi,
        pos3: UnidicTag::Unset,
        pos4: UnidicTag::Unset,
        surface_hatsuon: reading.clone(),
        // UniDic lemmatizes digits to kanji numerals (2 → 二).
        lemma_form: surface.clone(),
        lemma_hatsuon: reading,
        surface,
        end_byte: last.end_byte,
        ..first.clone()
    })
}

fn reads_itself(number: &[UnidicToken], after: &[UnidicToken]) -> bool {
    let counter = &after[0];
    let in_digits = is_digit_token(&number[0]);
    if counter.surface == "分" {
        let written: String = number.iter().map(|t| t.surface.as_str()).collect();
        return is_fraction(after)
            || !in_digits && jmdict_lexicon::is_word(&format!("{written}分"));
    }
    let in_kana = number[0].surface.as_str().is_kana() || counter.surface.as_str().is_kana();
    let native = ["ヒト", "フタ"].iter().any(|n| number[0].surface_hatsuon.starts_with(n));
    let other_day = matches!(counter.surface.as_str(), "日" | "日間")
        && !counter.lexeme_reading.starts_with("ニチ");
    in_kana && !counter.foreign || native && is_counter(counter) || !in_digits && other_day
}

fn asks_how_many(tokens: &[UnidicToken]) -> bool {
    let [what, counter, rest @ ..] = tokens else {
        return false;
    };
    // UniDic's own word 何年 (なにどし) is only replaced while 何 and 年 stay two words.
    what.surface == "何"
        && counter.surface != "年"
        && COUNTERS.iter().any(|c| c.written == counter.surface)
        && rest.first().is_none_or(|t| t.pos1 != UnidicTag::Doushi)
}

fn read_versus(number: &mut UnidicToken, after: &mut [UnidicToken]) -> bool {
    let versus =
        after[0].surface == "対" && after.get(1).is_some_and(|t| t.pos1 == UnidicTag::Meishi);
    if versus {
        set_reading(number, plain_reading(number));
        set_reading(&mut after[0], "タイ".into());
    }
    versus
}

fn read_person(number: &mut UnidicToken, after: &mut [UnidicToken]) -> bool {
    let person = after[0].surface == "人" && after.get(1).is_none_or(|t| t.surface != "前");
    let plain = plain_reading(number);
    let native = HITO_FUTA.iter().find(|(n, _)| person && *n == plain);
    if let Some((_, native)) = native {
        set_reading(number, native.to_string());
        set_reading(&mut after[0], "リ".into());
    }
    native.is_some()
}

fn is_fraction(after: &[UnidicToken]) -> bool {
    match after {
        [_, next, ..] if next.surface == "目" => true,
        [_, of, whole, ..] => of.surface == "の" && whole.pos2 == UnidicTag::Suushi,
        _ => false,
    }
}

fn is_counter(token: &UnidicToken) -> bool {
    token.pos1 == UnidicTag::Setsubiji
        || matches!(token.pos3, UnidicTag::Josuushikanou | UnidicTag::Josuushi)
}

type Endings = &'static [(&'static str, &'static str)];

const HITO_FUTA: Endings = &[("イチ", "ヒト"), ("ニ", "フタ")];

const HITO_FUTA_ONLY: Endings = &[("イチ", "ヒト"), ("ニ", "フタ"), ("ジュウ", "ジュッ"), ("", "")];

struct Counter {
    written: &'static str,
    read: &'static str,
    voiced_after_n: bool,
    endings: Endings,
}

const fn counter(written: &'static str, read: &'static str, endings: Endings) -> Counter {
    Counter { written, read, voiced_after_n: false, endings }
}

const fn voiced(written: &'static str, read: &'static str) -> Counter {
    Counter { written, read, voiced_after_n: true, endings: &[] }
}

/// Counters that break the general rule, or that UniDic takes for another word (頭 as あたま).
const COUNTERS: &[Counter] = &[
    voiced("本", "ホン"),
    voiced("匹", "ヒキ"),
    voiced("杯", "ハイ"),
    voiced("票", "ヒョウ"),
    voiced("階", "カイ"),
    voiced("軒", "ケン"),
    voiced("足", "ソク"),
    counter("人", "ニン", &[("ヨン", "ヨ"), ("ナナ", "シチ")]),
    counter("人前", "ニンマエ", &[("ヨン", "ヨ")]),
    counter("年", "ネン", &[("ヨン", "ヨ")]),
    counter("円", "エン", &[("ヨン", "ヨ")]),
    counter("時", "ジ", &[("ヨン", "ヨ"), ("ナナ", "シチ"), ("キュウ", "ク"), ("ゼロ", "レイ")]),
    counter("月", "ガツ", &[("ヨン", "シ"), ("ナナ", "シチ"), ("キュウ", "ク")]),
    counter("組", "クミ", &[("イチ", "イチ")]),
    counter("皿", "サラ", HITO_FUTA),
    counter("箱", "ハコ", HITO_FUTA),
    counter("晩", "バン", HITO_FUTA),
    counter("分", "フン", &[]),
    counter("話", "ワ", &[]),
    counter("位", "イ", &[]),
    counter("頭", "トウ", &[]),
    counter("層", "ソウ", &[]),
    counter("曲", "キョク", &[]),
    counter("巻", "カン", &[]),
    counter("世紀", "セイキ", &[]),
    counter("種類", "シュルイ", &[]),
    counter("対", "ツイ", &[]),
    counter("通", "ツウ", &[]),
    counter("章", "ショウ", &[]),
    counter("歩", "ホ", &[]),
    counter("種目", "シュモク", &[]),
];

const NOUN_COUNTERS: &[Counter] = &[
    counter("次", "ジ", &[]),
    counter("口", "クチ", HITO_FUTA),
    counter("袋", "フクロ", HITO_FUTA),
    counter("粒", "ツブ", HITO_FUTA),
    counter("玉", "タマ", HITO_FUTA),
    counter("株", "カブ", HITO_FUTA),
    counter("鉢", "ハチ", HITO_FUTA),
    counter("部屋", "ヘヤ", HITO_FUTA_ONLY),
    counter("房", "フサ", HITO_FUTA_ONLY),
];

fn fit(number: &mut [UnidicToken], counter: &mut UnidicToken) {
    let in_digits = is_digit_token(&number[0]);
    let Some((last, before)) = number.split_last_mut() else {
        return;
    };
    let plain = plain_reading(last);
    if matches!(counter.surface.as_str(), "日" | "日間") {
        let before: String = before.iter().map(|t| t.surface_hatsuon.as_str()).collect();
        return read_day(&before, last, &plain, counter);
    }
    let exception = exception(counter, in_digits);
    let clips = last.surface_hatsuon.ends_with('ッ');
    if exception.is_none() && !is_counter(counter) && !clips {
        if in_digits {
            set_reading(last, plain);
        }
        return;
    }
    let base = without_voicing(counter);
    let irregular = exception.and_then(|c| with_ending(&plain, c.endings));
    let clipped = clipped(&plain, &base, counter.foreign && !clips).filter(|_| irregular.is_none());
    let after_n = irregular.is_none()
        && plain.ends_with('ン')
        && (!plain.ends_with("ヨン") || counter.surface.starts_with('分'));
    let sound =
        if after_n && exception.is_some_and(|c| c.voiced_after_n && c.written == counter.surface) {
            shifted(&base, "カキクケコサシスセソハヒフヘホ", 1)
        } else if clipped.is_some() || after_n {
            shifted(&base, "ハヒフヘホ", 2)
        } else {
            base.clone()
        };
    set_reading(last, irregular.or(clipped).unwrap_or(plain));
    set_reading(counter, sound);
    if counter.pos3 == UnidicTag::Josuushikanou {
        counter.lemma_hatsuon = base;
    }
}

fn exception(counter: &mut UnidicToken, in_digits: bool) -> Option<&'static Counter> {
    let mut all = COUNTERS.iter().chain(NOUN_COUNTERS);
    let exception = all.find(|c| c.written == counter.surface).or_else(|| {
        let within = |c: &&Counter| {
            counter.surface.starts_with(c.written) && counter.lexeme_reading.starts_with(c.read)
        };
        COUNTERS.iter().filter(|_| is_counter(counter)).find(within)
    })?;
    let misread = !counter.lexeme_reading.starts_with(exception.read);
    if misread {
        if !in_digits && counter.pos3 == UnidicTag::Josuushikanou {
            return None;
        }
        counter.lexeme = counter.surface.clone();
        counter.lexeme_reading = exception.read.into();
        set_reading(counter, exception.read.into());
    }
    if misread || !is_counter(counter) {
        tag_counter(counter, matches!(exception.written, "分" | "月"));
    }
    Some(exception)
}

fn tag_counter(counter: &mut UnidicToken, is_a_term: bool) {
    (counter.pos1, counter.pos2, counter.pos3) = if is_a_term {
        (UnidicTag::Meishi, UnidicTag::Futsuumeishi, UnidicTag::Josuushikanou)
    } else {
        (UnidicTag::Setsubiji, UnidicTag::Meishiteki, UnidicTag::Josuushi)
    };
}

fn read_day(before: &str, last: &mut UnidicToken, plain: &str, counter: &mut UnidicToken) {
    const DAYS: [(&str, &str); 10] = [
        ("ニ", "フツ"),
        ("サン", "ミッ"),
        ("ヨン", "ヨッ"),
        ("ゴ", "イツ"),
        ("ロク", "ムイ"),
        ("ナナ", "ナノ"),
        ("ハチ", "ヨウ"),
        ("キュウ", "ココノ"),
        ("ジュウ", "トオ"),
        ("ニジュウ", "ハツ"),
    ];
    let whole = format!("{before}{plain}");
    let native = DAYS.iter().find(|(n, _)| *n == whole).map(|(_, day)| day.to_string());
    let native = native.or_else(|| with_ending(plain, &[("ヨン", "ヨッ")]));
    let day = if native.is_some() { "カ" } else { "ニチ" };
    tag_counter(counter, native.is_none() || counter.surface == "日間");
    let number = native.or_else(|| with_ending(plain, &[("キュウ", "ク")]));
    set_reading(last, number.unwrap_or_else(|| plain.into()));
    set_reading(counter, day.into());
    if counter.surface == "日間" {
        counter.surface_hatsuon.push_str("カン");
        counter.lemma_hatsuon = "ニチカン".into();
    }
}

fn clipped(number: &str, counter: &str, foreign: bool) -> Option<String> {
    let k_h = counter.starts_with(|c| "カキクケコハヒフヘホパピプペポ".contains(c));
    let any = k_h || counter.starts_with(|c| "サシスセソタチツテト".contains(c));
    let endings: Endings = match (any, k_h) {
        (false, _) => &[],
        _ if foreign => &[("ジュウ", "ジュッ")],
        (_, false) => &[("イチ", "イッ"), ("ハチ", "ハッ"), ("ジュウ", "ジュッ")],
        _ => &[
            ("イチ", "イッ"),
            ("ハチ", "ハッ"),
            ("ジュウ", "ジュッ"),
            ("ロク", "ロッ"),
            ("ャク", "ャッ"),
        ],
    };
    with_ending(number, endings)
}

fn with_ending(reading: &str, endings: &[(&str, &str)]) -> Option<String> {
    endings.iter().find_map(|(from, to)| Some(reading.strip_suffix(from)?.to_string() + to))
}

fn shifted(reading: &str, row: &str, by: u32) -> String {
    let first = reading.chars().next().filter(|c| row.contains(*c));
    first.map_or(reading.into(), |c| reading.replacen(c, &shift(c, by).to_string(), 1))
}

fn shift(c: char, by: u32) -> char {
    char::from_u32(c as u32 + by).unwrap_or(c)
}

fn without_voicing(counter: &UnidicToken) -> String {
    let mut chars = counter.surface_hatsuon.chars();
    let plain = chars.next().and_then(plain_sound);
    if plain.is_some() && plain == counter.lexeme_reading.chars().next() {
        plain.into_iter().chain(chars).collect()
    } else {
        counter.surface_hatsuon.clone()
    }
}

fn plain_reading(numeral: &UnidicToken) -> String {
    let as_read = || numeral.surface_hatsuon.replace("ジッ", "ジュウ").replace("ャッ", "ャク");
    let digit = "一二三四五六七八九".find(&numeral.surface).map(|at| (at / 3 + 1).to_string());
    match digit.unwrap_or_else(|| ascii_digits(&numeral.surface)).as_str() {
        "0" => as_read(),
        digits => number_to_katakana(digits).unwrap_or_else(as_read),
    }
}

fn set_reading(token: &mut UnidicToken, reading: String) {
    token.surface_hatsuon = reading.clone();
    token.lemma_hatsuon = reading;
}

fn ascii_digits(surface: &str) -> String {
    surface.chars().map(normalize_digit).collect()
}

/// UniDic tags some numbers as nouns with an English reading (50 as フィフティー).
fn is_digit_token(token: &UnidicToken) -> bool {
    (token.pos2 == UnidicTag::Suushi || token.pos1 == UnidicTag::Meishi)
        && !token.surface.is_empty()
        && token.surface.chars().all(|c| normalize_digit(c).is_ascii_digit())
}

fn normalize_digit(c: char) -> char {
    let digit = "０１２３４５６７８９".chars().position(|wide| wide == c);
    digit.map_or(c, |digit| char::from(b'0' + digit as u8))
}

const DIGITS: [&str; 10] =
    ["ゼロ", "イチ", "ニ", "サン", "ヨン", "ゴ", "ロク", "ナナ", "ハチ", "キュウ"];

pub fn number_to_katakana(digits: &str) -> Option<String> {
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) || digits.len() > 16 {
        return None;
    }
    if digits == "0" || digits.len() > 1 && digits.starts_with('0') {
        return Some(digits.bytes().map(|b| DIGITS[(b - b'0') as usize]).collect());
    }
    let mut rest: u64 = digits.parse().ok()?;
    let mut out = String::new();
    for (unit, name) in
        [(1_0000_0000_0000, "チョウ"), (1_0000_0000, "オク"), (1_0000, "マン"), (1, "")]
    {
        if rest >= unit {
            out.push_str(&small_group(rest / unit));
            out.push_str(name);
        }
        rest %= unit;
    }
    Some(out)
}

fn small_group(mut rest: u64) -> String {
    let mut out = String::new();
    for (unit, name) in [(1000, "セン"), (100, "ヒャク"), (10, "ジュウ"), (1, "")] {
        let digit = (rest / unit) as usize;
        if digit > 1 || digit == unit as usize {
            out.push_str(DIGITS[digit]);
        }
        if digit > 0 {
            out.push_str(name);
        }
        rest %= unit;
    }
    out.replace("サンセン", "サンゼン")
        .replace("ハチセン", "ハッセン")
        .replace("サンヒャク", "サンビャク")
        .replace("ロクヒャク", "ロッピャク")
        .replace("ハチヒャク", "ハッピャク")
}

#[cfg(test)]
mod tests {
    use super::number_to_katakana;

    #[test]
    fn place_value_readings() {
        let cases = [
            ("0", "ゼロ"),
            ("7", "ナナ"),
            ("10", "ジュウ"),
            ("22", "ニジュウニ"),
            ("100", "ヒャク"),
            ("300", "サンビャク"),
            ("600", "ロッピャク"),
            ("816", "ハッピャクジュウロク"),
            ("1000", "セン"),
            ("3000", "サンゼン"),
            ("8000", "ハッセン"),
            ("10000", "イチマン"),
            ("12500", "イチマンニセンゴヒャク"),
            ("100000000", "イチオク"),
            ("2024", "ニセンニジュウヨン"),
            ("007", "ゼロゼロナナ"),
        ];
        for (digits, expected) in cases {
            assert_eq!(number_to_katakana(digits).as_deref(), Some(expected), "for {digits}");
        }
        assert_eq!(number_to_katakana("12345678901234567"), None);
        assert_eq!(number_to_katakana("12a"), None);
    }
}
