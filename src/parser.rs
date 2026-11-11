use std::{
    collections::{
        hash_map::Entry,
        HashMap,
        HashSet,
    },
    fs,
    sync::LazyLock,
};

use regex::Regex;
use rsubs_lib::{
    SSAEvent,
    SRT,
    SSA,
};
use time::Time;

use crate::core::{
    models::{
        SourceFileType,
        TimeStamp,
    },
    utils::is_kanji_char,
    Sentence,
    SourceFile,
    YomineError,
};

// Regex now handles any parathesis (full or half width) that contains only hiragana. Not sure if we should include Katakana
// but that would easy to add, just add '\p{scx=Katakana}'
static KANA_READING_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:\(|（)[\p{scx=Hiragana}・･\s]+(?:\)|）)")
        .expect("Failed to compile kana-reading regex")
});

static STRIP_INLINE_TAGS: LazyLock<Regex> = LazyLock::new(|| {
    // Any HTML/WebVTT-style tag (a whitelist kept leaking) + ASS {\...} overrides.
    Regex::new(r"(?i)</?[a-z][^<>]*>|\{\\[^}]*\}")
        .expect("Failed to compile inline_strip_tags regex")
});

// Single pass so &amp;lt; yields the literal &lt; instead of double-decoding.
fn decode_html_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        rest = &rest[pos..];
        let decoded = rest[1..].find(';').filter(|&i| i <= 8).and_then(|i| {
            let name = &rest[1..1 + i];
            let c = match name {
                "lt" => Some('<'),
                "gt" => Some('>'),
                "amp" => Some('&'),
                "quot" => Some('"'),
                "apos" | "#39" => Some('\''),
                "nbsp" => Some(' '),
                _ if name.starts_with("#x") || name.starts_with("#X") => {
                    u32::from_str_radix(&name[2..], 16).ok().and_then(char::from_u32)
                }
                _ if name.starts_with('#') => {
                    name[1..].parse::<u32>().ok().and_then(char::from_u32)
                }
                _ => None,
            };
            c.map(|c| (c, 1 + i + 1))
        });
        match decoded {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Shared subtitle-text cleanup: decode HTML entities, collapse whitespace,
/// strip kana-reading parentheses and inline styling tags. Used by the
/// subtitle parsers and the asbplayer subtitle importer (issue #105).
pub fn clean_subtitle_text(raw: &str) -> String {
    // Entity-encoded tags (&lt;i&gt; from asbplayer/YouTube) must decode before the tag strip sees them.
    let text = decode_html_entities(raw);
    let text = join_wrapped_lines(&text);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = KANA_READING_REGEX.replace_all(&text, "");
    STRIP_INLINE_TAGS.replace_all(&text, "").trim().to_string()
}

/// Joins a cue's lines with no space between Japanese letters: some subtitles wrap at a width,
/// mid-word (引っか / かる).
fn join_wrapped_lines(text: &str) -> String {
    let letter = |c: char| is_kanji_char(c) || matches!(c, '\u{3040}'..='\u{30FF}');
    let mut joined = String::with_capacity(text.len());
    for line in text.lines().map(str::trim) {
        let wrapped =
            joined.chars().last().is_some_and(letter) && line.chars().next().is_some_and(letter);
        if !joined.is_empty() && !wrapped {
            joined.push(' ');
        }
        joined.push_str(line);
    }
    joined
}

/// Consecutive same-text cues this close are one line split in two, often at a scene cut.
const SPLIT_CUE_GAP: time::Duration = time::Duration::milliseconds(100);

fn parse_srt(srt: SRT, source_file: &SourceFile) -> Result<Vec<Sentence>, YomineError> {
    let sentences: Vec<Sentence> = srt
        .lines
        .iter()
        .filter(|s| !s.text.is_empty())
        .enumerate()
        .filter_map(|(id, entry)| {
            let text = clean_subtitle_text(&entry.text);

            if text.is_empty() {
                return None;
            }

            let timestamp = TimeStamp { start: entry.start, end: entry.end };

            Some(Ok(Sentence {
                id: id,
                source_id: source_file.id, // Reference to the SourceFile ID
                segments: vec![],          // segments are generated after tokenization
                text: text,
                timestamp: Some(timestamp),
                comprehension: 0.0, // Will be calculated after term matching
            }))
        })
        .collect::<Result<Vec<_>, YomineError>>()?;
    let sentences = merge_split_cues(sentences);

    if sentences.is_empty() {
        return Err(YomineError::Custom("No subtitles found in the file.".to_string()));
    }

    Ok(sentences)
}

/// Joins such cues, then numbers sentences by position, which terms refer to them by.
fn merge_split_cues(sentences: Vec<Sentence>) -> Vec<Sentence> {
    let mut merged: Vec<Sentence> = Vec::with_capacity(sentences.len());
    for sentence in sentences {
        if let Some(last) = merged.last_mut() {
            if let (Some(prev), Some(next)) = (&mut last.timestamp, &sentence.timestamp) {
                if last.text == sentence.text && next.start - prev.end <= SPLIT_CUE_GAP {
                    prev.end = prev.end.max(next.end);
                    continue;
                }
            }
        }
        merged.push(sentence);
    }
    for (id, sentence) in merged.iter_mut().enumerate() {
        sentence.id = id;
    }
    merged
}

pub fn read_srt(source_file: &SourceFile) -> Result<Vec<Sentence>, YomineError> {
    //So far we only know netflix uses this formatting as per (https://partnerhelp.netflixstudios.com/hc/en-us/articles/215767517-Japanese-Timed-Text-Style-Guide)
    // let delete_readings = source_file.creator.as_deref() == Some("Netflix");

    let raw_srt = fs::read_to_string(&source_file.original_file)?;
    //new rsubs doesn't like utf-8 BOM at the beginning of the file:
    let raw_srt = raw_srt.trim_start_matches('\u{feff}');
    let srt = SRT::parse(raw_srt)
        .map_err(|err| YomineError::Custom(format!("Error Parsing SRT File: {}", err)))?;

    parse_srt(srt, source_file)
}

fn read_ssa(source_file: &SourceFile) -> Result<Vec<Sentence>, YomineError> {
    let raw_file = fs::read_to_string(&source_file.original_file)?;
    let raw_file = raw_file.trim_start_matches('\u{feff}');

    let mut ssa = SSA::parse_lenient(raw_file)
        .map_err(|err| YomineError::Custom(format!("Error Parsing SSA/ASS File: {}", err)))?;
    prepare_ssa(&mut ssa);

    let srt = ssa.to_srt();

    parse_srt(srt, source_file)
}

fn prepare_ssa(ssa: &mut SSA) {
    drop_ruby_styles(ssa);
    keep_japanese_styles(ssa);
    join_positioned_pieces(ssa);
    for event in &mut ssa.events {
        // ASS's hard space.
        event.text = event.text.replace("\\h", " ");
    }
}

/// Drops the style a file sets readings above kanji in: named so (Furigana, Ruby), or kana
/// alone in every line, each shown at the same moment as another style's line.
fn drop_ruby_styles(ssa: &mut SSA) {
    static RUBY_NAME: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)furigana|ruby|rubi|ルビ").expect("ruby style regex"));
    let kana = |c: char| matches!(c, '\u{3040}'..='\u{30FF}');
    let mut styles_at: HashMap<(Time, Time), HashSet<&str>> = HashMap::new();
    for event in &ssa.events {
        styles_at.entry((event.start, event.end)).or_default().insert(&event.style);
    }
    let reading = |event: &SSAEvent| {
        let text = clean_subtitle_text(&event.text);
        !text.is_empty()
            && text.chars().all(kana)
            && styles_at[&(event.start, event.end)].iter().any(|s| *s != event.style)
    };
    let mut ruby: HashSet<String> = HashSet::new();
    for style in ssa.events.iter().map(|e| e.style.as_str()).collect::<HashSet<_>>() {
        let mut lines = ssa.events.iter().filter(|e| e.style == style);
        if RUBY_NAME.is_match(style) || lines.all(reading) {
            ruby.insert(style.to_string());
        }
    }
    ssa.events.retain(|e| !ruby.contains(&e.style));
}

/// Joins the pieces a file places one by one (`\pos`), all of a style with the same times,
/// into the line they spell: rows from the top, each from the left.
fn join_positioned_pieces(ssa: &mut SSA) {
    static POS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\\pos\(\s*(-?[\d.]+)\s*,\s*(-?[\d.]+)\s*\)").expect("pos regex")
    });
    let pos = |text: &str| {
        let found = POS.captures(text)?;
        Some((found[1].parse::<f32>().ok()?, found[2].parse::<f32>().ok()?))
    };
    let mut events: Vec<SSAEvent> = Vec::with_capacity(ssa.events.len());
    // Each kept event's pieces as (row, x, text).
    let mut pieces: Vec<Vec<(i64, f32, String)>> = Vec::new();
    let mut line_of: HashMap<(String, Time, Time), usize> = HashMap::new();
    for event in ssa.events.drain(..) {
        let Some((x, y)) = pos(&event.text) else {
            events.push(event);
            pieces.push(Vec::new());
            continue;
        };
        let piece = (y.round() as i64, x, event.text.clone());
        match line_of.entry((event.style.clone(), event.start, event.end)) {
            Entry::Occupied(line) => pieces[*line.get()].push(piece),
            Entry::Vacant(line) => {
                line.insert(events.len());
                events.push(event);
                pieces.push(vec![piece]);
            }
        }
    }
    for (event, mut parts) in events.iter_mut().zip(pieces) {
        if parts.len() < 2 {
            continue;
        }
        parts.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut text = String::new();
        for (i, (row, _, piece)) in parts.iter().enumerate() {
            if i > 0 && parts[i - 1].0 != *row {
                text.push_str("\\N");
            }
            text.push_str(piece);
        }
        event.text = text;
    }
    ssa.events = events;
}

/// Drops each style with no kana or kanji in any of its lines: the English half of a merged
/// ja-en file, or English signs. A Japanese style keeps its occasional romaji line.
fn keep_japanese_styles(ssa: &mut SSA) {
    let japanese = |c: char| is_kanji_char(c) || matches!(c, '\u{3040}'..='\u{30FF}');
    let styles: HashSet<String> = ssa
        .events
        .iter()
        .filter(|e| clean_subtitle_text(&e.text).chars().any(japanese))
        .map(|e| e.style.clone())
        .collect();
    ssa.events.retain(|e| styles.contains(&e.style));
}

fn sentences_from_lines<'a>(
    lines: impl Iterator<Item = &'a str>,
    source_file: &SourceFile,
) -> Vec<Sentence> {
    static SENTENCE_SPLIT_REGEX: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"([。！？｡!?.]+)").expect("Failed to compile sentence split regex")
    });

    let mut sentences = Vec::new();
    let mut sentence_id = 0;

    for line in lines {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }

        let parts: Vec<&str> = SENTENCE_SPLIT_REGEX.split(line).collect();

        for part in parts {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }

            // Remove kana-reading parentheses and styling tags.
            let part = decode_html_entities(part);
            let text = KANA_READING_REGEX.replace_all(&part, "");
            let text = STRIP_INLINE_TAGS.replace_all(&text, "");
            let text = text.trim().to_string();

            if !text.is_empty() {
                sentences.push(Sentence {
                    id: sentence_id,
                    source_id: source_file.id,
                    segments: vec![],
                    text,
                    timestamp: None,
                    comprehension: 0.0,
                });
                sentence_id += 1;
            }
        }
    }

    sentences
}

pub fn read_txt(source_file: &SourceFile) -> Result<Vec<Sentence>, YomineError> {
    let raw_text = fs::read_to_string(&source_file.original_file)?;
    let raw_text = raw_text.trim_start_matches('\u{feff}');

    let sentences = sentences_from_lines(raw_text.lines(), source_file);

    if sentences.is_empty() {
        return Err(YomineError::Custom("No text found in the file.".to_string()));
    }

    Ok(sentences)
}

pub fn read_epub(source_file: &SourceFile) -> Result<Vec<Sentence>, YomineError> {
    let lines = crate::epub::chapter_lines(
        &source_file.original_file,
        source_file.epub_chapters.as_deref(),
    )?;

    let sentences = sentences_from_lines(lines.iter().map(String::as_str), source_file);

    if sentences.is_empty() {
        return Err(YomineError::Custom("No text found in the file.".to_string()));
    }

    Ok(sentences)
}

pub fn read(source_file: &SourceFile) -> Result<Vec<Sentence>, YomineError> {
    match source_file.file_type {
        SourceFileType::SRT => read_srt(source_file),
        SourceFileType::SSA => read_ssa(source_file),
        SourceFileType::TXT => read_txt(source_file),
        SourceFileType::EPUB => read_epub(source_file),
        SourceFileType::Other(ref format) => Err(YomineError::UnsupportedFileType(format.clone())),
    }
}

#[cfg(test)]
mod tests {
    use rsubs_lib::{
        SRT,
        SSA,
    };

    use super::{
        clean_subtitle_text,
        keep_japanese_styles,
        parse_srt,
        prepare_ssa,
        read_txt,
        sentences_from_lines,
    };
    use crate::core::SourceFile;

    #[test]
    fn sentences_from_lines_matches_read_txt() {
        let content = "今日は良い天気。散歩に行く！\n次の行(つぎのぎょう)です。";
        let path = std::env::temp_dir().join(format!("yomine_parity_{}.txt", std::process::id()));
        std::fs::write(&path, content).unwrap();
        let source_file =
            SourceFile { original_file: path.display().to_string(), ..Default::default() };

        let from_file = read_txt(&source_file).unwrap();
        let from_lines = sentences_from_lines(content.lines(), &source_file);
        let _ = std::fs::remove_file(&path);

        let texts: Vec<&str> = from_lines.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, vec!["今日は良い天気", "散歩に行く", "次の行です"]);
        assert_eq!(from_file.len(), from_lines.len());
        for (a, b) in from_file.iter().zip(&from_lines) {
            assert_eq!((a.id, &a.text), (b.id, &b.text));
        }
    }

    #[test]
    fn merges_a_line_split_into_touching_cues() {
        // Frieren S01E01: one spoken line split at a scene cut, then said again later.
        let srt = "146\n00:10:37,721 --> 00:10:38,096\n放り込んでおいてくれて\nよかったのに\n\n\
                   147\n00:10:38,096 --> 00:10:40,307\n放り込んでおいてくれて\nよかったのに\n\n\
                   148\n00:10:40,400 --> 00:10:41,000\n次の台詞\n\n\
                   149\n00:10:45,000 --> 00:10:46,000\n次の台詞\n";
        let sentences = parse_srt(SRT::parse(srt).unwrap(), &SourceFile::default()).unwrap();

        let spans: Vec<(usize, (f32, f32))> =
            sentences.iter().map(|s| (s.id, s.timestamp.as_ref().unwrap().to_secs())).collect();
        assert_eq!(sentences.len(), 3);
        assert_eq!(spans[0].0, 0);
        assert!((spans[0].1 .0 - 637.721).abs() < 0.01 && (spans[0].1 .1 - 640.307).abs() < 0.01);
        // A repeat after a real pause is its own line.
        assert_eq!((spans[1].0, spans[2].0), (1, 2));
    }

    #[test]
    fn ass_files_we_have_hit_parse() {
        // A track ffmpeg extracted from an mkv, ending in a blank line, then the shape of
        // Frieren S01E02's merged ja-en file from Jimaku: an embedded font whose data lines can
        // start with `[`, and one time rounded up to `.100`.
        let ass = include_str!("../tests/fixtures/ass/trailing_blank_line.ass").to_string()
            + "Dialogue: 0,0:10:42.100,0:10:45.41,JPN TOP,,0,0,0,,（鐘の音）\n\n\
               [Fonts]\nfontname: notosans_0.ttf\n!!%!!!!2!1!!\n[B-=1$]Y&B!J#AEK%\n";
        let srt = SSA::parse_lenient(&ass).unwrap().to_srt();
        let last = srt.lines.last().unwrap();
        let clock = |t: time::Time| (t.minute(), t.second(), t.millisecond());
        assert_eq!((clock(last.start), clock(last.end)), ((10, 43, 0), (10, 45, 410)));
    }

    #[test]
    fn joins_lines_placed_word_by_word_and_drops_their_furigana() {
        // [ASW] Mushoku Tensei S3: each word is its own event, placed with \pos in two rows,
        // and its reading another event in a Furigana style. Some pieces are out of order here.
        let mut ssa =
            SSA::parse_lenient(include_str!("../tests/fixtures/ass/positioned_furigana.ass"))
                .unwrap();
        prepare_ssa(&mut ssa);
        let lines: Vec<String> =
            ssa.to_srt().lines.iter().map(|l| clean_subtitle_text(&l.text)).collect();
        assert_eq!(lines, ["（剣聖）ねえねえ あの子", "我が輩に勝てれば勇者の称号をやろうぞ"]);
    }

    #[test]
    fn drops_styles_without_japanese() {
        let ass =
            include_str!("../tests/fixtures/ass/trailing_blank_line.ass").trim_end().to_string()
                + "\nDialogue: 0,0:02:11.00,0:02:12.00,JPN TOP,,0,0,0,,王都が見えてきた\n\
               Dialogue: 0,0:02:13.00,0:02:14.00,JPN TOP,,0,0,0,,{\\i1}Frieren-sama{\\i0}";
        let mut ssa = SSA::parse_lenient(&ass).unwrap();
        keep_japanese_styles(&mut ssa);
        let texts: Vec<&str> = ssa.events.iter().map(|e| e.text.as_str()).collect();
        assert_eq!(texts, ["王都が見えてきた", "{\\i1}Frieren-sama{\\i0}"]);
    }

    #[test]
    fn strips_basic_styling_tags() {
        assert_eq!(clean_subtitle_text("自分の強さを<b>誇りなさい</b>"), "自分の強さを誇りなさい");
        assert_eq!(clean_subtitle_text("<b>全力</b>で走れ。"), "全力で走れ。");
        assert_eq!(clean_subtitle_text("<i>心の声</i>"), "心の声");
        assert_eq!(clean_subtitle_text(r##"<font color="#fff">台詞</font>"##), "台詞");
    }

    #[test]
    fn strips_arbitrary_tags_not_just_the_old_whitelist() {
        assert_eq!(clean_subtitle_text("<c.japanese>字幕</c>"), "字幕");
        assert_eq!(clean_subtitle_text("<span style=\"x\">言葉</span>"), "言葉");
        assert_eq!(clean_subtitle_text("<em>強調</em>と<strong>太字</strong>"), "強調と太字");
    }

    #[test]
    fn rejoins_a_word_wrapped_across_lines() {
        // Frieren S01E15's broadcast subtitles wrap at a width, mid-word.
        assert_eq!(clean_subtitle_text("ミミックに引っか\nかるので｡"), "ミミックに引っかかるので｡");
        assert_eq!(clean_subtitle_text("２か月も経\r\nっていない"), "２か月も経っていない");
        assert_eq!(clean_subtitle_text("行くぞ。\n（フェルン）はい"), "行くぞ。 （フェルン）はい");
        assert_eq!(clean_subtitle_text("Hello\nworld"), "Hello world");
    }

    #[test]
    fn strips_ass_overrides_and_keeps_plain_text() {
        assert_eq!(clean_subtitle_text(r"{\i1}斜体{\i0}のまま"), "斜体のまま");
        assert_eq!(clean_subtitle_text("タグなしの文。"), "タグなしの文。");
    }

    #[test]
    fn decodes_entities_then_strips_the_revealed_tags() {
        assert_eq!(clean_subtitle_text("&lt;i&gt;心の声&lt;/i&gt;"), "心の声");
        assert_eq!(clean_subtitle_text("&lt;紅茶はかろうじて…&gt;"), "<紅茶はかろうじて…>");
    }

    #[test]
    fn decodes_named_and_numeric_entities() {
        assert_eq!(clean_subtitle_text("A&amp;B"), "A&B");
        assert_eq!(clean_subtitle_text("&quot;引用&quot;と&#39;引用&#39;"), "\"引用\"と'引用'");
        assert_eq!(clean_subtitle_text("&#12354;と&#x3042;"), "あとあ");
        assert_eq!(clean_subtitle_text("残り&nbsp;3日"), "残り 3日");
    }

    #[test]
    fn does_not_double_decode_or_touch_bare_ampersands() {
        assert_eq!(clean_subtitle_text("&amp;lt;"), "&lt;");
        assert_eq!(clean_subtitle_text("パンケーキ&エッグ"), "パンケーキ&エッグ");
        assert_eq!(clean_subtitle_text("値段は3&lt;5"), "値段は3<5");
    }
}
