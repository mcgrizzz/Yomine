//! UniDic tokenizes multi-digit Arabic numerals one digit at a time (22 → 「2」ニ + 「2」ニ), so
//! naive pron concatenation reads 22 as ニニ.

use std::borrow::Cow;

use super::{
    token_models::UnidicToken,
    unidic_tags::UnidicTag,
    word::Word,
};

/// UniDic knows a half-width 0 only as the English "zero" and 10 only as "ten", so it misreads
/// the counter after them (20分 as わけ). It reads full-width digits as numerals. Digits before
/// ASCII or nothing have no counter and stay (10:30), and so does a 0 alone, mostly said "zero".
pub fn full_width_digits(text: &str) -> Cow<'_, str> {
    if !text.contains(|c: char| c.is_ascii_digit()) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
        let (before, run) = rest.split_at(start);
        let (run, after) = run.split_at(run.find(|c| !is_digit(c)).unwrap_or(run.len()));
        let counted = after.starts_with(|c: char| !c.is_ascii());
        out.push_str(before);
        if counted && run != "0" {
            out.extend(run.chars().map(|c| match c {
                '0'..='9' => char::from_u32(c as u32 - '0' as u32 + '０' as u32).unwrap(),
                _ => c,
            }));
        } else {
            out.push_str(run);
        }
        rest = after;
    }
    out.push_str(rest);
    Cow::Owned(out)
}

pub(super) fn restore_digits(words: &mut [Word], written: &str, read: &str) {
    if written.len() == read.len() {
        return;
    }
    let mut written_at = vec![0; read.len() + 1];
    let mut end = 0;
    for ((at, c), w) in read.char_indices().zip(written.chars()) {
        end += w.len_utf8();
        written_at[at + c.len_utf8()] = end;
    }
    let as_written = |surface: &mut String, start: usize, end: usize| {
        if read.get(start..end) == Some(surface.as_str()) {
            *surface = written[written_at[start]..written_at[end]].to_string();
        }
    };
    let restore = |token: &mut UnidicToken| {
        let own_lemma = is_digit_token(token) && token.lemma_form == token.surface;
        as_written(&mut token.surface, token.start_byte, token.end_byte);
        token.start_byte = written_at[token.start_byte];
        token.end_byte = written_at[token.end_byte];
        if own_lemma {
            token.lemma_form = token.surface.clone();
        }
    };
    for word in words {
        let (start, end) = word.byte_span();
        as_written(&mut word.surface_form, start, end);
        for token in &mut word.tokens {
            let lemma = token.lemma_form.clone();
            restore(token);
            word.lemma_form = word.lemma_form.replacen(&lemma, &token.lemma_form, 1);
        }
        if let Some(main) = &mut word.main_word {
            restore(main);
        }
    }
}

pub fn merge_digit_runs(mut tokens: Vec<UnidicToken>) -> Vec<UnidicToken> {
    let mut i = 0;
    while i < tokens.len() {
        let run = tokens[i..].iter().take_while(|t| is_digit_token(t)).count();
        if let Some(mut number) = merged(&tokens[i..i + run]) {
            // 18発 in 10:18発 is a departure time, not a count.
            let clock = i > 0 && matches!(tokens[i - 1].surface.as_str(), ":" | "：");
            if !clock {
                fit(&mut number, &mut tokens[i + run..]);
            }
            tokens.splice(i..i + run, [number]);
            i += 1;
        } else {
            i += run.max(1);
        }
    }
    tokens
}

fn merged(run: &[UnidicToken]) -> Option<UnidicToken> {
    let (first, last) = (run.first()?, run.last()?);
    let surface: String = run.iter().map(|t| t.surface.as_str()).collect();
    // One digit keeps its token, whose reading can be native (1つ). Everything else needs
    // synthesis: multi-token runs read digit-by-digit (22 → ニニ), and a single multi-digit
    // OOV token's "reading" is just its surface digits (3000 → "3000").
    if is_one_digit(&surface) && first.pos2 == UnidicTag::Suushi {
        return Some(first.clone());
    }
    let reading = number_to_katakana(&ascii_digits(&surface))?;
    Some(UnidicToken {
        lexeme: String::new(),
        lexeme_reading: String::new(),
        foreign: false,
        surface: surface.clone(),
        pos1: UnidicTag::Meishi,
        pos2: UnidicTag::Suushi,
        pos3: UnidicTag::Unset,
        pos4: UnidicTag::Unset,
        conjugation_type: first.conjugation_type.clone(),
        conjugation_form: first.conjugation_form.clone(),
        surface_hatsuon: reading.clone(),
        // UniDic lemmatizes digits to kanji numerals (2 → 二); for a merged
        // number the Arabic surface is the sensible dictionary form.
        lemma_form: surface,
        lemma_hatsuon: reading,
        start_byte: first.start_byte,
        end_byte: last.end_byte,
    })
}

/// UniDic reads a longer number digit by digit, and its reading of one digit depends on the
/// sentence (7階 as しちかい), so a number starts from its plain reading and is fitted to the
/// counter after it. Only native readings are UniDic's own (1つ, 2組).
fn fit(number: &mut UnidicToken, rest: &mut [UnidicToken]) {
    let digits = ascii_digits(&number.surface);
    let one_digit = digits.len() == 1;
    let Some(plain) = number_to_katakana(&digits) else {
        return;
    };
    let gap = rest.iter().take_while(|t| t.surface.trim().is_empty()).count();
    let rest = &mut rest[gap..];
    if (digits.starts_with('0') && !one_digit) || is_fraction(rest) {
        return;
    }
    let Some(counter) = rest.first_mut() else {
        if digits != "0" {
            set_reading(number, plain);
        }
        return;
    };
    let misread = read_as_counter(counter, one_digit);
    let native = counter.surface == "つ" || number.surface_hatsuon.starts_with(['ヒ', 'フ']);
    let reading = if let Some(day) = day(&digits, &plain, counter) {
        day
    } else if let Some(irregular) = irregular(&digits, &plain, &counter.surface) {
        irregular
    } else if digits == "0" || (one_digit && native && !misread) {
        return;
    } else {
        geminated(&plain, number.surface_hatsuon.ends_with('ッ'), counter)
    };
    set_reading(number, reading);
    if counter.pos3 == UnidicTag::Josuushikanou && is_h_word(counter) {
        begin_with(H, &mut counter.lemma_hatsuon);
    }
}

fn set_reading(token: &mut UnidicToken, reading: String) {
    token.surface_hatsuon = reading.clone();
    token.lemma_hatsuon = reading;
}

/// 分 is a share, not minutes, in 腹8分目 and 10分の1.
fn is_fraction(rest: &[UnidicToken]) -> bool {
    match rest {
        [part, next, rest @ ..] if part.surface == "分" => {
            next.surface == "目"
                || next.surface == "の" && rest.first().is_some_and(|n| n.pos2 == UnidicTag::Suushi)
        }
        _ => false,
    }
}

/// UniDic can take a counter for another word (分け, 話す, くらい, あたま). One digit before 分
/// can mean tenths (腹8分).
fn read_as_counter(counter: &mut UnidicToken, one_digit: bool) -> bool {
    let (reading, suffix) = match (counter.surface.as_str(), counter.lexeme_reading.as_str()) {
        ("分", "フン") => return false,
        ("分", "ブ") if one_digit => return false,
        ("分", _) => ("フン", false),
        ("話", "ハナシ") => ("ワ", true),
        ("位", "クライ") => ("イ", true),
        ("頭", "アタマ") => ("トウ", true),
        ("本", _) if counter.pos1 == UnidicTag::Meishi => ("ホン", true),
        _ => return false,
    };
    set_counter(counter, reading, suffix);
    counter.lexeme = counter.surface.clone();
    counter.lexeme_reading = reading.into();
    true
}

/// UniDic tags some counters as suffixes and others as nouns.
fn set_counter(counter: &mut UnidicToken, reading: &str, suffix: bool) {
    (counter.pos1, counter.pos2, counter.pos3) = if suffix {
        (UnidicTag::Setsubiji, UnidicTag::Meishiteki, UnidicTag::Josuushi)
    } else {
        (UnidicTag::Meishi, UnidicTag::Futsuumeishi, UnidicTag::Josuushikanou)
    };
    set_reading(counter, reading.into());
}

fn day(digits: &str, plain: &str, counter: &mut UnidicToken) -> Option<String> {
    let (after_native, after_sino) = match counter.surface.as_str() {
        "日" => ("カ", "ニチ"),
        "日間" => ("カカン", "ニチカン"),
        _ => return None,
    };
    const TWO_TO_TEN: [&str; 9] =
        ["フツ", "ミッ", "ヨッ", "イツ", "ムイ", "ナノ", "ヨウ", "ココノ", "トオ"];
    let native = match digits.parse::<usize>().ok()? {
        n @ 2..=10 => Some(TWO_TO_TEN[n - 2].to_string()),
        20 => Some("ハツ".to_string()),
        _ => plain.strip_suffix("ヨン").map(|tens| format!("{tens}ヨッ")),
    };
    if native.is_some() {
        set_counter(counter, after_native, after_native == "カ");
        return native;
    }
    set_counter(counter, after_sino, false);
    Some(plain.strip_suffix("キュウ").map_or(plain.into(), |tens| format!("{tens}ク")))
}

fn irregular(digits: &str, plain: &str, counter: &str) -> Option<String> {
    let (ending, fitted) = match (counter.chars().next()?, digits.chars().last()?) {
        ('時', '0') | ('月', _) | ('人', '7') if digits.len() > 1 => return None,
        ('時', '0') => ("ゼロ", "レイ"),
        ('月', '4') => ("ヨン", "シ"),
        ('人' | '年' | '時', '4') => ("ヨン", "ヨ"),
        ('月' | '人' | '時', '7') => ("ナナ", "シチ"),
        ('月' | '時', '9') => ("キュウ", "ク"),
        _ => return None,
    };
    Some(format!("{}{fitted}", plain.strip_suffix(ending)?))
}

const K_S_T: &str = "カキクケコサシスセソタチツテト";
const H: &str = "ハヒフヘホ";
const B: &str = "バビブベボ";
const P: &str = "パピプペポ";

/// 一, 八 and 十 end in ッ before k, s, t and h, and 六 and 百 before k and h, which turns h into p.
/// UniDic's own ッ shows that a word it doesn't tag as a counter is one (1種類).
fn geminated(number: &str, geminates: bool, counter: &mut UnidicToken) -> String {
    let tagged = counter.pos1 == UnidicTag::Setsubiji
        || matches!(counter.pos3, UnidicTag::Josuushikanou | UnidicTag::Josuushi);
    if !geminates && (counter.foreign || !tagged) {
        return number.into();
    }
    let Some(first) = counter.surface_hatsuon.chars().next() else {
        return number.into();
    };
    let h = tagged && is_h_word(counter);
    let k = h || "カキクケコ".contains(first);
    let any = h || K_S_T.contains(first) || P.contains(first);
    let native = matches!(counter.surface.as_str(), "組" | "振り");
    let fitted = [
        ("イチ", "イッ", any && !(native && number == "イチ")),
        ("ハチ", "ハッ", any),
        ("ジュウ", "ジュッ", any),
        ("ロク", "ロッ", k),
        ("ヒャク", "ヒャッ", k),
    ]
    .iter()
    .filter(|(_, _, takes)| *takes)
    .find_map(|(from, to, _)| Some(format!("{}{to}", number.strip_suffix(from)?)));
    // After ン it depends on the counter (三本 さんぼん, 三分 さんぷん, 四本 よんほん).
    let row = match (&fitted, number.ends_with('ン')) {
        (Some(_), _) => Some(P),
        (None, true) => counter.surface.starts_with('分').then_some(P),
        (None, false) => Some(H),
    };
    if let Some(row) = row.filter(|_| h) {
        begin_with(row, &mut counter.surface_hatsuon);
        begin_with(row, &mut counter.lemma_hatsuon);
    }
    fitted.unwrap_or_else(|| number.into())
}

fn is_h_word(counter: &UnidicToken) -> bool {
    counter.lexeme_reading.starts_with(|c| H.contains(c))
}

fn begin_with(row: &str, reading: &mut String) {
    let mut chars = reading.chars();
    let first = chars.next();
    let vowel = [H, B, P].iter().find_map(|row| row.chars().position(|c| Some(c) == first));
    if let Some(sound) = vowel.and_then(|vowel| row.chars().nth(vowel)) {
        *reading = std::iter::once(sound).chain(chars).collect();
    }
}

fn is_one_digit(surface: &str) -> bool {
    surface.chars().count() == 1
}

fn ascii_digits(surface: &str) -> String {
    surface.chars().map(normalize_digit).collect()
}

/// A token that is purely Arabic digits (ASCII or fullwidth): a 数詞, or a noun UniDic keeps
/// as a word of its own with an English reading (50 as フィフティー).
fn is_digit_token(token: &UnidicToken) -> bool {
    (token.pos2 == UnidicTag::Suushi || token.pos1 == UnidicTag::Meishi)
        && !token.surface.is_empty()
        && token.surface.chars().all(is_digit)
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit() || ('０'..='９').contains(&c)
}

fn normalize_digit(c: char) -> char {
    if ('０'..='９').contains(&c) {
        char::from_u32(c as u32 - '０' as u32 + '0' as u32).unwrap()
    } else {
        c
    }
}

const DIGITS: [&str; 10] =
    ["", "イチ", "ニ", "サン", "ヨン", "ゴ", "ロク", "ナナ", "ハチ", "キュウ"];
const ZERO_DIGITS: [&str; 10] =
    ["ゼロ", "イチ", "ニ", "サン", "ヨン", "ゴ", "ロク", "ナナ", "ハチ", "キュウ"];

pub fn number_to_katakana(digits: &str) -> Option<String> {
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) || digits.len() > 16 {
        return None;
    }
    if digits.len() > 1 && digits.starts_with('0') {
        return Some(digits.bytes().map(|b| ZERO_DIGITS[(b - b'0') as usize]).collect::<String>());
    }
    let n: u64 = digits.parse().ok()?;
    if n == 0 {
        return Some("ゼロ".to_string());
    }

    let mut out = String::new();
    let groups: [(u64, &str); 3] =
        [(1_0000_0000_0000, "チョウ"), (1_0000_0000, "オク"), (1_0000, "マン")];
    let mut rest = n;
    for (unit, name) in groups {
        let g = rest / unit;
        if g > 0 {
            out.push_str(&small_group(g as u16));
            out.push_str(name);
        }
        rest %= unit;
    }
    if rest > 0 {
        out.push_str(&small_group(rest as u16));
    }
    Some(out)
}

fn small_group(n: u16) -> String {
    let mut out = String::new();
    let (thousands, rest) = (n / 1000, n % 1000);
    let (hundreds, rest) = (rest / 100, rest % 100);
    let (tens, units) = (rest / 10, rest % 10);

    match thousands {
        0 => {}
        1 => out.push_str("セン"),
        3 => out.push_str("サンゼン"),
        8 => out.push_str("ハッセン"),
        d => {
            out.push_str(DIGITS[d as usize]);
            out.push_str("セン");
        }
    }
    match hundreds {
        0 => {}
        1 => out.push_str("ヒャク"),
        3 => out.push_str("サンビャク"),
        6 => out.push_str("ロッピャク"),
        8 => out.push_str("ハッピャク"),
        d => {
            out.push_str(DIGITS[d as usize]);
            out.push_str("ヒャク");
        }
    }
    match tens {
        0 => {}
        1 => out.push_str("ジュウ"),
        d => {
            out.push_str(DIGITS[d as usize]);
            out.push_str("ジュウ");
        }
    }
    out.push_str(DIGITS[units as usize]);
    out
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
