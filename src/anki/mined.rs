use std::collections::{
    HashMap,
    HashSet,
};

use rusqlite::Connection;
use wana_kana::IsJapaneseStr;

use crate::{
    core::{
        given_readings::without_readings,
        utils::{
            normalize_japanese_text,
            FilterKana,
        },
        Sentence,
    },
    persistence::db,
};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct MinedSentence {
    pub note_id: u64,
    pub sentence: String,
}

pub fn entry_key(expression: &str, reading: &str) -> String {
    let expression = normalize_japanese_text(strip_html(expression).trim());
    // Anki reading fields carry furigana markup that Yomitan's readings never do.
    let mut reading = normalize_japanese_text(&strip_html(reading).filter_kana());
    if reading.is_empty() && expression.as_str().is_kana() {
        reading = expression.clone();
    }
    format!("{expression}\u{0}{reading}")
}

pub fn known_entry_keys() -> HashSet<String> {
    let vocab = db::with(|conn| db::anki::live_cards(conn, &db::anki::active_collection(conn)?))
        .unwrap_or_else(|e| {
            eprintln!("{e}");
            Vec::new()
        });
    vocab.iter().map(|v| entry_key(&v.term, &v.reading)).collect()
}

pub fn record_note(
    note_id: u64,
    raw_sentence: &str,
    term: &str,
    fingerprint: &str,
    batch_id: Option<&str>,
    collection: Option<&str>,
) {
    let result = db::with(|conn| {
        let source = Some(db::sources::id(conn, fingerprint)?);
        let note = db::notes::NewNote {
            note_id,
            sentence: &normalize_sentence(raw_sentence),
            term: Some(term),
            source,
            batch_id,
            collection,
            deleted_at: None,
        };
        db::notes::insert(conn, &note)
    });
    if let Err(e) = result {
        eprintln!("Failed to record mined note: {e}");
    }
}

pub fn mark_notes_deleted(collection: Option<&str>, note_ids: &[u64]) -> Result<(), String> {
    db::with(|conn| db::notes::mark_deleted(conn, collection, note_ids, db::now_ms()))
}

pub fn mined_sentences() -> Vec<String> {
    let loaded = db::with(|conn| {
        let collection = db::anki::active_collection(conn)?;
        let mut sentences = db::anki::live_sentences(conn, &collection)?;
        sentences.extend(db::notes::live_sentences(conn, &collection)?);
        Ok(sentences)
    });
    let sentences: HashSet<String> = loaded
        .unwrap_or_else(|e| {
            eprintln!("{e}");
            Vec::new()
        })
        .into_iter()
        .map(|entry| without_readings(&entry.sentence))
        .collect();
    sentences.into_iter().collect()
}

/// How a card mined before the line's furigana was taken out has it.
pub fn saved_before(line: &Sentence) -> Option<String> {
    let before = normalize_sentence(&without_readings(line.read_before.as_ref()?));
    (before != normalize_sentence(&line.text)).then_some(before)
}

const MINED_BEFORE_LINES: usize = 3;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct MinedBefore {
    pub notes: usize,
    /// The newest note's id, which Anki makes its creation time in ms.
    pub last_note: u64,
}

pub struct Unrecorded(HashMap<String, Vec<u64>>);

impl Unrecorded {
    pub fn load() -> Self {
        db::with(|conn| Self::load_in(conn, &db::anki::active_collection(conn)?)).unwrap_or_else(
            |e| {
                eprintln!("{e}");
                Self(HashMap::new())
            },
        )
    }

    fn load_in(conn: &Connection, collection: &str) -> rusqlite::Result<Self> {
        let recorded: HashSet<u64> = db::notes::ids(conn)?.into_iter().collect();
        let mut notes: HashMap<String, Vec<u64>> = HashMap::new();
        for note in db::anki::live_sentences(conn, collection)? {
            if !recorded.contains(&note.note_id) {
                notes.entry(without_readings(&note.sentence)).or_default().push(note.note_id);
            }
        }
        Ok(Self(notes))
    }

    pub fn mined_from<'a>(&'a self, lines: &[&str]) -> Vec<(&'a str, u64)> {
        let lines: HashSet<String> =
            lines.iter().map(|s| normalize_sentence(s)).filter(|s| !s.is_empty()).collect();
        let found: Vec<(&str, &Vec<u64>)> = self
            .0
            .iter()
            .filter(|(sentence, _)| lines.contains(*sentence))
            .map(|(sentence, ids)| (sentence.as_str(), ids))
            .collect();
        if found.len() < MINED_BEFORE_LINES {
            return Vec::new();
        }
        found
            .into_iter()
            .flat_map(|(sentence, ids)| ids.iter().map(move |&id| (sentence, id)))
            .collect()
    }
}

pub fn mined_before(fingerprint: &str, lines: &[&str]) -> Option<MinedBefore> {
    let found = db::with(|conn| {
        let collection = db::anki::active_collection(conn)?;
        let unrecorded = Unrecorded::load_in(conn, &collection)?;
        let tx = conn.transaction()?;
        let source = db::sources::id(&tx, fingerprint)?;
        for (sentence, note_id) in unrecorded.mined_from(lines) {
            db::notes::insert(
                &tx,
                &db::notes::NewNote {
                    note_id,
                    sentence,
                    term: None,
                    source: Some(source),
                    batch_id: None,
                    collection: Some(&collection),
                    deleted_at: None,
                },
            )?;
        }
        let found = db::notes::live_from_source(&tx, &collection, source)?;
        tx.commit()?;
        Ok(found.map(|(notes, last_note)| MinedBefore { notes, last_note }))
    });
    found.unwrap_or_else(|e| {
        eprintln!("Failed to check for notes mined before: {e}");
        None
    })
}

pub fn count_mined_before(fingerprint: &str, lines: &[&str]) -> Option<MinedBefore> {
    let found = db::with(|conn| {
        let collection = db::anki::active_collection(conn)?;
        let unrecorded = Unrecorded::load_in(conn, &collection)?;
        let outside = unrecorded.mined_from(lines);
        let recorded = match db::sources::find(conn, fingerprint)? {
            Some(source) => db::notes::live_from_source(conn, &collection, source)?,
            None => None,
        };
        let notes = recorded.map_or(0, |(n, _)| n) + outside.len();
        let last_note =
            outside.iter().map(|&(_, id)| id).chain(recorded.map(|(_, last)| last)).max();
        Ok(last_note.map(|last_note| MinedBefore { notes, last_note }))
    });
    found.unwrap_or_else(|e| {
        eprintln!("Failed to check for notes mined before: {e}");
        None
    })
}

pub fn mined_terms(fingerprint: &str) -> Vec<String> {
    db::with(|conn| db::notes::live_terms(conn, &db::anki::active_collection(conn)?, fingerprint))
        .unwrap_or_else(|e| {
            eprintln!("{e}");
            Vec::new()
        })
}

pub fn normalize_sentence(raw: &str) -> String {
    strip_html(raw).chars().filter(|c| !c.is_whitespace()).collect()
}

pub fn strip_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for c in raw.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::read_subtitle_text;

    #[test]
    fn strips_tags_and_nbsp() {
        assert_eq!(strip_html("毎日<b>パン</b>を&nbsp;食べる"), "毎日パンを 食べる");
        assert_eq!(strip_html("no tags"), "no tags");
    }

    #[test]
    fn normalizes_whitespace_including_fullwidth() {
        assert_eq!(
            normalize_sentence("毎日\u{3000}パンを <b>食べる</b>。\n"),
            "毎日パンを食べる。"
        );
    }

    /// The UI runs the same cases, in `src-tauri/ui/tests/table.test.ts`.
    #[test]
    fn sentences_normalize_like_the_ui() {
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/normalize.json")).unwrap();
        for case in cases["sentence"].as_array().unwrap() {
            assert_eq!(normalize_sentence(case[0].as_str().unwrap()), case[1].as_str().unwrap());
        }
    }

    #[test]
    fn entries_sharing_an_expression_key_apart() {
        assert_ne!(entry_key("期", "き"), entry_key("期", "ご"));
    }

    #[test]
    fn note_markup_keys_like_a_clean_entry() {
        assert_eq!(entry_key("<b>期</b>", "期[き]"), entry_key("期", "き"));
    }

    #[test]
    fn katakana_and_hiragana_readings_agree() {
        assert_eq!(entry_key("チャンス", "チャンス"), entry_key("ちゃんす", "ちゃんす"));
    }

    #[test]
    fn long_vowel_spellings_fold_together() {
        assert_eq!(entry_key("遠い", "とおい"), entry_key("遠い", "とうい"));
    }

    #[test]
    fn kana_note_without_a_reading_keys_like_the_entry() {
        assert_eq!(entry_key("チャンス", ""), entry_key("チャンス", "チャンス"));
    }

    #[test]
    fn ruby_furigana_readings_survive() {
        assert_eq!(normalize_sentence("<ruby>食<rt>た</rt></ruby>べる"), "食たべる");
    }

    #[test]
    fn a_note_saved_with_readings_left_in_matches_the_line_without_them() {
        let saved = normalize_sentence("(男) 高順(ガオシュン)様だ");
        let line = read_subtitle_text("(男) 高順(ガオシュン)様だ");
        assert_ne!(saved, normalize_sentence(&line.text));
        assert_eq!(without_readings(&saved), normalize_sentence(&line.text));
    }

    #[test]
    fn a_note_saved_with_bare_furigana_matches_the_line_without_it() {
        let line = |text: &str, before: &str| Sentence {
            id: 0,
            source_id: 0,
            text: text.into(),
            readings: Vec::new(),
            read_before: Some(before.into()),
            segments: Vec::new(),
            timestamp: None,
            comprehension: 0.0,
        };
        let saved = normalize_sentence("高順様と狐きつねだ");
        assert_eq!(
            saved_before(&line("高順様と狐だ", "高順(ガオシュン)様と狐きつねだ")),
            Some(saved)
        );
        assert_eq!(saved_before(&line("高順様だ", "高順(ガオシュン)様だ")), None);
    }

    #[test]
    fn a_source_is_mined_before_from_three_lines_in_notes() {
        let unrecorded = Unrecorded(HashMap::from([
            ("猫だ".to_string(), vec![1]),
            ("犬だ".to_string(), vec![2, 3]),
            ("鳥だ".to_string(), vec![4]),
        ]));
        assert!(unrecorded.mined_from(&["猫だ", "犬 だ", "魚だ"]).is_empty());
        let mut notes: Vec<u64> =
            unrecorded.mined_from(&["猫だ", "犬 だ", "<b>鳥</b>だ"]).iter().map(|n| n.1).collect();
        notes.sort();
        assert_eq!(notes, [1, 2, 3, 4]);
    }
}
