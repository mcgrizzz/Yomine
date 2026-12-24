//! Readings the text itself gives: ruby, or kana in brackets after a word.

use std::sync::LazyLock;

use regex::Regex;

use super::utils::is_kanji_char;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GivenReading {
    pub start: usize,
    pub end: usize,
    pub reading: String,
    /// Brackets don't say where their word starts: in 東京都練馬区（ねりまく） it is 練馬区.
    pub exact: bool,
}

impl GivenReading {
    /// The base when no word reads this way: 3 in ミミズ人間3(スリー), all of ＸＯ醤.
    pub(crate) fn unread_base(&self, text: &str) -> Self {
        let base = &text[self.start..self.end];
        let letters = letters_start(base);
        let narrow = !self.exact && letters < base.len();
        Self { start: self.start + if narrow { letters } else { 0 }, ..self.clone() }
    }
}

/// Unicode's interlinear annotation characters hold a reading in place (base, reading) while the
/// text around it is still being cleaned. Without a `BASE`, the base is the word before.
pub const BASE: char = '\u{FFF9}';
pub const READING: char = '\u{FFFA}';
pub const END: char = '\u{FFFB}';

fn is_hiragana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{309F}')
}

pub(crate) fn is_reading(text: &str) -> bool {
    let separator = |c: char| c.is_whitespace() || matches!(c, '・' | '･' | 'ー');
    text.chars().all(|c| is_hiragana(c) || matches!(c, '\u{30A1}'..='\u{30FF}') || separator(c))
        && !text.chars().all(separator)
}

pub(crate) fn is_base_kanji(c: char) -> bool {
    is_kanji_char(c) || matches!(c, '々' | '〆' | 'ヶ' | '仝')
}

pub(crate) fn is_base_letter(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '０'..='９' | 'Ａ'..='Ｚ' | 'ａ'..='ｚ')
}

fn letters_start(text: &str) -> usize {
    let joiner = |c: char| matches!(c, '\'' | '’' | '&' | '＆' | '.' | '-');
    let run = text.trim_end_matches(|c| is_base_letter(c) || joiner(c)).len();
    text.len() - text[run..].trim_start_matches(joiner).len()
}

fn implied_base(before: &str, reading: &str) -> Option<usize> {
    let stem = before.trim_end_matches(is_hiragana);
    let mut start = stem.len();
    loop {
        let wider = letters_start(stem[..start].trim_end_matches(is_base_kanji));
        if wider == start {
            break;
        }
        start = wider;
    }
    (start < stem.len() && reading.ends_with(&before[stem.len()..])).then_some(start)
}

fn ruby_base(before: &str) -> Option<usize> {
    let start = match before.chars().last() {
        Some(c) if is_base_letter(c) => letters_start(before),
        _ => before.trim_end_matches(is_base_kanji).len(),
    };
    (start < before.len()).then_some(start)
}

/// {漢字|かんじ}, {漢字|かん|じ} and [[rb:漢字 > かんじ]].
fn mark_braces(text: &str) -> String {
    static BRACED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"[{｛]([^{}｛｝|｜\\]+)[|｜]([^{}｛｝\\]+)[}｝]|\[\[rb:\s*([^\[\]>＞]+?)\s*[>＞]\s*([^\[\]]+?)\s*\]\]",
        )
        .expect("braced reading regex")
    });
    BRACED
        .replace_all(text, |found: &regex::Captures| {
            let part =
                |a: usize, b: usize| found.get(a).or(found.get(b)).map_or("", |m| m.as_str());
            let base = part(1, 3);
            let readings: Vec<&str> = part(2, 4).split(['|', '｜']).collect();
            if !readings.iter().all(|r| is_reading(r)) {
                return found[0].to_string();
            }
            if readings.len() == base.chars().count() {
                let pair = |(c, r): (char, &&str)| format!("{BASE}{c}{READING}{r}{END}");
                return base.chars().zip(&readings).map(pair).collect();
            }
            format!("{BASE}{base}{READING}{}{END}", readings.concat())
        })
        .into_owned()
}

fn mark_html(text: &str) -> String {
    static RUBY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?is)<ruby\b[^>]*>(.*?)</ruby\s*>").expect("ruby element regex")
    });
    static UNREAD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?is)<rp\b[^>]*>.*?</rp\s*>|</?rb\b[^>]*>").expect("ruby fallback regex")
    });
    static RT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?is)<rt\b[^>]*>(.*?)(?:</rt\s*>|$)").expect("rt regex"));
    RUBY.replace_all(text, |ruby: &regex::Captures| {
        let inner = UNREAD.replace_all(&ruby[1], "").into_owned();
        let mut out = String::new();
        let mut last = 0;
        for rt in RT.captures_iter(&inner) {
            let whole = rt.get(0).expect("whole match");
            out.extend([BASE]);
            out.push_str(&inner[last..whole.start()]);
            out.extend([READING]);
            out.push_str(&rt[1]);
            out.extend([END]);
            last = whole.end();
        }
        out + &inner[last..]
    })
    .into_owned()
}

pub fn mark(text: &str) -> String {
    static BRACKETED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"《([^《》]+)》|[（(]([^（()）]+)[）)]|[\[［【]([^\[［【】］\]]+)[\]］】]")
            .expect("bracketed reading regex")
    });
    let text = mark_braces(&mark_html(text));
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for found in BRACKETED.captures_iter(&text) {
        let whole = found.get(0).expect("whole match");
        out.push_str(&text[last..whole.start()]);
        last = whole.end();
        let (angle, square) = (found.get(1).is_some(), found.get(3));
        let reading: &str = found.iter().skip(1).flatten().next().map_or("", |m| m.as_str());
        let readable =
            is_reading(reading) && square.is_none_or(|m| m.as_str().chars().all(is_hiragana));
        let bar = out
            .rfind(['｜', '|'])
            .filter(|&at| square.is_none() && !out[at..].contains([' ', '\n', '　', END]));
        let after_bar = |at: usize| at + out[at..].chars().next().map_or(0, char::len_utf8);
        match (readable, bar) {
            (true, Some(at)) if after_bar(at) < out.len() => {
                let base = out.split_off(after_bar(at));
                out.pop();
                out.extend([BASE]);
                out.push_str(&base);
            }
            (true, _) if angle && ruby_base(&out).is_some() => {
                out.insert(ruby_base(&out).unwrap_or(out.len()), BASE);
            }
            (true, _) if !angle && implied_base(&out, reading).is_some() => {}
            _ => {
                out.push_str(whole.as_str());
                continue;
            }
        }
        out.extend([READING]);
        out.push_str(reading);
        out.extend([END]);
    }
    out + &text[last..]
}

/// Takes marked readings out of the text, leaving where each one applied.
pub fn take(marked: &str) -> (String, Vec<GivenReading>) {
    let mut text = String::with_capacity(marked.len());
    let mut readings: Vec<GivenReading> = Vec::new();
    let mut base = None;
    let mut open: Option<String> = None;
    for c in marked.chars() {
        match c {
            BASE => base = Some(text.len()),
            READING => open = Some(String::new()),
            END => {
                let Some(reading) = open.take() else { continue };
                let exact = base.is_some();
                let read_up_to = readings.last().map_or(0, |r| r.end);
                let start = base
                    .take()
                    .or_else(|| implied_base(&text, &reading).map(|at| at.max(read_up_to)));
                let reading: String = reading.chars().filter(|c| !c.is_whitespace()).collect();
                let (Some(start), true) = (start, is_reading(&reading)) else { continue };
                if start < text.len() {
                    readings.push(GivenReading { start, end: text.len(), reading, exact });
                } else if let Some(group) = readings.last_mut().filter(|r| r.end == start) {
                    group.reading.push_str(&reading);
                }
            }
            c => open.as_mut().unwrap_or(&mut text).push(c),
        }
    }
    (text, readings)
}

/// The line as it reads now, for one saved when readings were left in it.
pub fn without_readings(text: &str) -> String {
    take(&mark(text)).0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> (String, Vec<String>) {
        let (text, readings) = take(&mark(text));
        let shown =
            readings.iter().map(|r| format!("{}={}", &text[r.start..r.end], r.reading)).collect();
        (text, shown)
    }

    #[test]
    fn every_way_of_writing_a_reading() {
        for (written, text, readings) in [
            ("私《わたくし》は", "私は", vec!["私=わたくし"]),
            ("その｜宇宙船《ふね》で", "その宇宙船で", vec!["宇宙船=ふね"]),
            ("|お兄様《おにいさま》", "お兄様", vec!["お兄様=おにいさま"]),
            ("高順（ガオシュン）様", "高順様", vec!["高順=ガオシュン"]),
            ("食べる(たべる)人", "食べる人", vec!["食べる=たべる"]),
            ("０(ゼロ)とSHINO'S(シノズ)", "０とSHINO'S", vec!["０=ゼロ", "SHINO'S=シノズ"]),
            (
                "人間3(スリー)のＵＭＡ《ユーマ》",
                "人間3のＵＭＡ",
                vec!["人間3=スリー", "ＵＭＡ=ユーマ"],
            ),
            ("ＸＯ醤(エックスオージャン)", "ＸＯ醤", vec!["ＸＯ醤=エックスオージャン"]),
            ("{漢字|かんじ}と{仮名|か|な}", "漢字と仮名", vec!["漢字=かんじ", "仮=か", "名=な"]),
            ("[[rb:宇宙 > そら]]へ", "宇宙へ", vec!["宇宙=そら"]),
            ("身（か）体（らだ）", "身体", vec!["身=か", "体=らだ"]),
            ("漢字[かんじ]と仮名【かな】", "漢字と仮名", vec!["漢字=かんじ", "仮名=かな"]),
            (
                "<ruby>漢<rp>(</rp><rt>かん</rt><rp>)</rp>字<rt>じ</rt></ruby>だ",
                "漢字だ",
                vec!["漢=かん", "字=じ"],
            ),
            (
                "<ruby><rb>漢</rb><rb>字</rb><rt>かん</rt><rt>じ</rt></ruby>",
                "漢字",
                vec!["漢字=かんじ"],
            ),
        ] {
            let readings = readings.into_iter().map(String::from).collect();
            assert_eq!(read(written), (text.to_string(), readings), "{written}");
        }
    }

    #[test]
    fn brackets_that_give_no_reading_stay() {
        for text in [
            "《あっ…》",
            "それは《すごい》",
            "強調《・・・》",
            "（フェルン）はい",
            "はい（ジョン）",
            "次回[予告]",
            "資料【ア】",
            "{\\i1}斜体",
            "{選択|choice}",
            "東京 （トウキョウ）",
        ] {
            assert_eq!(read(text), (text.to_string(), vec![]), "{text}");
        }
    }
}
