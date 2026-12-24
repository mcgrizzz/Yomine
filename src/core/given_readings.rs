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

/// Unicode's interlinear annotation characters hold a reading in place (base, reading) while the
/// text around it is still being cleaned. Without a `BASE`, the base is the word before.
pub const BASE: char = '\u{FFF9}';
pub const READING: char = '\u{FFFA}';
pub const END: char = '\u{FFFB}';

fn is_hiragana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{309F}')
}

fn is_reading(text: &str) -> bool {
    let separator = |c: char| c.is_whitespace() || matches!(c, '・' | '･' | 'ー');
    text.chars().all(|c| is_hiragana(c) || matches!(c, '\u{30A1}'..='\u{30FF}') || separator(c))
        && !text.chars().all(separator)
}

fn is_base_kanji(c: char) -> bool {
    is_kanji_char(c) || matches!(c, '々' | '〆' | 'ヶ' | '仝')
}

fn implied_base(before: &str, reading: &str) -> Option<usize> {
    let stem = before.trim_end_matches(is_hiragana);
    let start = stem.trim_end_matches(is_base_kanji).len();
    (start < stem.len() && reading.ends_with(&before[stem.len()..])).then_some(start)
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
    let text = mark_html(text);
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
            (true, _) if angle && out.ends_with(is_base_kanji) => {
                out.insert(out.trim_end_matches(is_base_kanji).len(), BASE);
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
            "東京 （トウキョウ）",
        ] {
            assert_eq!(read(text), (text.to_string(), vec![]), "{text}");
        }
    }
}
