//! Expected-vs-actual segmentation regression suite.
//!
//! Cases live in `tests/fixtures/segmentation/*.toml` — one file per theme, each
//! optionally carrying its own synthetic frequency dictionary so the
//! frequency-dependent stages (deinflection ranking, phrase promotion) are
//! deterministic and independent of whatever dictionaries a machine has
//! installed. Fixture schema:
//!
//! ```toml
//! # Synthetic dictionary for this file (optional). Lower rank = more frequent.
//! frequencies = [{ term = "行く", reading = "いく", rank = 100 }]
//!
//! [[case]]
//! name = "what this pins"
//! text = "the sentence"
//! # Optional: the FULL ordered segment list (surface required; reading/pos
//! # asserted only when present; pos uses POS::as_key names).
//! segments = [{ surface = "8月", reading = "はちがつ", pos = "Counter" }]
//! # Optional: per-term expectations, matched by surface (full_segment or the
//! # main word's surface_form). Only the fields you write are asserted.
//! terms = [{ surface = "食べた", lemma = "食べる", pos = "Verb" }]
//! # Optional: surfaces/lemmas that must NOT appear as terms.
//! absent = ["がつ"]
//! ```
//!
//! Runs the REAL UniDic tokenizer (auto-downloads on first run). If it can't
//! load, the suite skips with a loud warning — set
//! `YOMINE_REQUIRE_UNIDIC=1` (CI) to turn that into a failure. All failing
//! cases are reported in one run. Interactive companion:
//! `cargo run --example segment -- "<sentence>"`.

use std::{
    fmt::Write as _,
    fs,
    path::PathBuf,
    sync::OnceLock,
};

use serde::Deserialize;
use yomine::{
    core::{
        given_readings,
        models::Sentence,
        TermOptions,
    },
    dictionary::{
        frequency_dict::FrequencyDictionary,
        frequency_manager::FrequencyManager,
        token_dictionary::DictType,
        JsonFrequency,
        JsonFrequencyData,
        TermMetaBankV3,
    },
    segmentation::tokenizer::{
        extract_words,
        extract_words_with,
        init_vibrato,
    },
    vibrato::Tokenizer,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FixtureFile {
    #[serde(default)]
    frequencies: Vec<FreqEntry>,
    #[serde(default, rename = "case")]
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FreqEntry {
    term: String,
    reading: String,
    rank: u32,
    /// Kana-form entry (rendered with the ㋕ marker, like real dictionaries).
    #[serde(default)]
    kana: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    text: String,
    #[serde(default)]
    segments: Option<Vec<SegmentExpectation>>,
    #[serde(default)]
    terms: Vec<TermExpectation>,
    #[serde(default)]
    absent: Vec<String>,
    #[serde(default)]
    options: TermOptions,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SegmentExpectation {
    surface: String,
    reading: Option<String>,
    pos: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TermExpectation {
    surface: String,
    lemma: Option<String>,
    reading: Option<String>,
    surface_reading: Option<String>,
    pos: Option<String>,
}

#[test]
fn citations_survive_dictionary_backed_rescue_and_keep_their_highlights() {
    let tok = tokenizer().expect("production citation regressions require UniDic");
    let entries = [
        ("形態", "けいたい", 2000),
        ("化", "か", 100),
        ("化する", "かする", 4000),
        ("知る", "しる", 100),
        ("要る", "いる", 700),
        ("巣", "す", 3000),
        ("食べる", "たべる", 200),
        ("行く", "いく", 100),
        ("分かる", "わかる", 200),
        ("つまる", "つまる", 100),
        ("つまらない", "つまらない", 1000),
        ("詰まる", "つまる", 100),
        ("詰まらない", "つまらない", 1000),
        ("おば", "おば", 100),
        ("おばさん", "おばさん", 2000),
    ]
    .map(|(term, reading, rank)| FreqEntry {
        term: term.into(),
        reading: reading.into(),
        rank,
        kana: false,
    });
    let manager = build_manager(&entries);
    for (text, surface, lemma, reading) in [
        ("形態化させて", "化させて", "化する", "かする"),
        ("知らなかったです", "知らなかったです", "知る", "しる"),
        ("要らないです", "要らないです", "要る", "いる"),
        ("食べないです", "食べないです", "食べる", "たべる"),
        ("行かないです", "行かないです", "行く", "いく"),
        ("分からないです", "分からないです", "分かる", "わかる"),
        ("つまらなかった", "つまらなかった", "つまらない", "つまらない"),
        ("詰まらなかった", "詰まらなかった", "詰まる", "つまる"),
        ("おばさん", "おばさん", "おばさん", "おばさん"),
    ] {
        let mut sentences = vec![Sentence {
            id: 0,
            source_id: 0,
            text: text.into(),
            readings: Vec::new(),
            text_with_readings: None,
            segments: Vec::new(),
            timestamp: None,
            comprehension: 0.0,
        }];
        let terms = extract_words(tok.new_worker(), &mut sentences, &manager);
        let term = terms
            .iter()
            .find(|term| {
                term.full_segment == surface
                    || (text == "知らなかったです" && term.full_segment == "知らなかった")
            })
            .unwrap_or_else(|| {
                panic!(
                    "missing {surface:?} in {text:?}: {:?}",
                    terms.iter().map(|t| (&t.full_segment, &t.lemma_form)).collect::<Vec<_>>()
                )
            });
        assert_eq!(term.lemma_form, lemma, "{text}");
        assert_eq!(term.lemma_reading, reading, "{text}");
        let start = term.sentence_references[0].1;
        assert_eq!(
            &text[start..start + term.surface_form.len()],
            term.full_segment,
            "highlight for {text}"
        );
        assert!(terms.iter().all(|term| term.surface_form != "す"), "bogus す in {text}");
        if text == "形態化させて" {
            let segments: Vec<_> = sentences[0]
                .segments
                .iter()
                .map(|(_, _, start, end)| &text[*start..*end])
                .collect();
            assert_eq!(segments, ["形態", "化させて"]);
            assert!(terms.iter().any(|term| term.lemma_form == "形態"));
        }
    }
}

fn tokenizer() -> Option<&'static Tokenizer> {
    static TOKENIZER: OnceLock<Option<Tokenizer>> = OnceLock::new();
    TOKENIZER
        .get_or_init(|| match init_vibrato(&DictType::Unidic, None) {
            Ok(t) => Some(t),
            Err(e) => {
                eprintln!("!!! UniDic tokenizer unavailable ({e}); allow the download.");
                None
            }
        })
        .as_ref()
}

fn build_manager(entries: &[FreqEntry]) -> FrequencyManager {
    if entries.is_empty() {
        return FrequencyManager::from_dictionaries(Vec::new());
    }
    let metas = entries
        .iter()
        .map(|e| {
            let frequency = if e.kana {
                JsonFrequency::Complex {
                    value: e.rank,
                    display_value: Some(format!("{}㋕", e.rank)),
                }
            } else {
                JsonFrequency::Number(e.rank)
            };
            TermMetaBankV3 {
                term: e.term.clone(),
                data_type: "freq".to_string(),
                data: Some(JsonFrequencyData::Nested { reading: e.reading.clone(), frequency }),
            }
        })
        .collect();
    FrequencyManager::from_dictionaries(vec![FrequencyDictionary::new(
        "TEST".to_string(),
        "test".to_string(),
        metas,
    )])
}

fn run_case(tok: &Tokenizer, manager: &FrequencyManager, case: &Case) -> Vec<String> {
    let mut failures = Vec::new();
    let (text, readings) = given_readings::take(&given_readings::mark(&case.text));
    let mut sentences = vec![Sentence {
        id: 0,
        source_id: 0,
        text,
        readings,
        text_with_readings: None,
        segments: Vec::new(),
        timestamp: None,
        comprehension: 0.0,
    }];
    let terms = extract_words_with(tok.new_worker(), &mut sentences, manager, &case.options);

    let actual_segments: Vec<(String, String, String)> = sentences[0]
        .segments
        .iter()
        .map(|(reading, pos, start, end)| {
            (sentences[0].text[*start..*end].to_string(), reading.clone(), pos.as_key().to_string())
        })
        .collect();

    if let Some(expected) = &case.segments {
        if expected.len() != actual_segments.len() {
            failures.push(format!(
                "segment count: expected {}, got {}",
                expected.len(),
                actual_segments.len()
            ));
        }
        for (i, exp) in expected.iter().enumerate() {
            let Some((surface, reading, pos)) = actual_segments.get(i) else { break };
            if &exp.surface != surface {
                failures.push(format!(
                    "segment[{i}] surface: expected {:?}, got {:?}",
                    exp.surface, surface
                ));
                continue;
            }
            if let Some(r) = &exp.reading {
                if r != reading {
                    failures.push(format!(
                        "segment[{i}] {:?} reading: expected {:?}, got {:?}",
                        exp.surface, r, reading
                    ));
                }
            }
            if let Some(p) = &exp.pos {
                if p != pos {
                    failures.push(format!(
                        "segment[{i}] {:?} pos: expected {:?}, got {:?}",
                        exp.surface, p, pos
                    ));
                }
            }
        }
    }

    for exp in &case.terms {
        let Some(term) =
            terms.iter().find(|t| t.full_segment == exp.surface || t.surface_form == exp.surface)
        else {
            failures.push(format!("term {:?}: not found", exp.surface));
            continue;
        };
        if let Some(lemma) = &exp.lemma {
            if lemma != &term.lemma_form {
                failures.push(format!(
                    "term {:?} lemma: expected {:?}, got {:?}",
                    exp.surface, lemma, term.lemma_form
                ));
            }
        }
        if let Some(reading) = &exp.reading {
            if reading != &term.lemma_reading {
                failures.push(format!(
                    "term {:?} reading: expected {:?}, got {:?}",
                    exp.surface, reading, term.lemma_reading
                ));
            }
        }
        if let Some(surface_reading) = &exp.surface_reading {
            if surface_reading != &term.surface_reading {
                failures.push(format!(
                    "term {:?} surface_reading: expected {:?}, got {:?}",
                    exp.surface, surface_reading, term.surface_reading
                ));
            }
        }
        if let Some(pos) = &exp.pos {
            if pos != term.part_of_speech.as_key() {
                failures.push(format!(
                    "term {:?} pos: expected {:?}, got {:?}",
                    exp.surface,
                    pos,
                    term.part_of_speech.as_key()
                ));
            }
        }
    }

    for surface in &case.absent {
        if terms.iter().any(|t| {
            &t.full_segment == surface || &t.surface_form == surface || &t.lemma_form == surface
        }) {
            failures.push(format!("term {surface:?}: expected ABSENT, but was extracted"));
        }
    }

    if !failures.is_empty() {
        let mut dump = String::from("  actual segments:");
        for (surface, reading, pos) in &actual_segments {
            let _ = write!(dump, " [{surface}|{reading}|{pos}]");
        }
        dump.push_str("\n  actual terms:");
        for t in &terms {
            let _ = write!(
                dump,
                " [{}|lemma {} ({})|{}]",
                t.full_segment,
                t.lemma_form,
                t.lemma_reading,
                t.part_of_speech.as_key()
            );
        }
        failures.push(dump);
    }
    failures
}

#[test]
fn segmentation_fixtures() {
    let Some(tok) = tokenizer() else {
        if std::env::var("YOMINE_REQUIRE_UNIDIC").is_ok() {
            panic!("UniDic unavailable and YOMINE_REQUIRE_UNIDIC is set");
        }
        eprintln!("!!! SKIPPING segmentation fixtures: no UniDic dictionary.");
        return;
    };

    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/segmentation");
    let mut fixture_paths: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("tests/fixtures/segmentation missing")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "toml"))
        .collect();
    fixture_paths.sort();
    assert!(!fixture_paths.is_empty(), "no fixture files found in {dir:?}");

    let mut report = String::new();
    let mut case_count = 0;
    for path in &fixture_paths {
        let file_name = path.file_name().unwrap().to_string_lossy().into_owned();
        let fixture: FixtureFile = toml::from_str(&fs::read_to_string(path).expect("read fixture"))
            .unwrap_or_else(|e| panic!("{file_name}: bad fixture TOML: {e}"));
        assert!(!fixture.cases.is_empty(), "{file_name} has no [[case]]");
        let manager = build_manager(&fixture.frequencies);
        for case in &fixture.cases {
            case_count += 1;
            let failures = run_case(tok, &manager, case);
            if !failures.is_empty() {
                let _ = writeln!(report, "\n[{file_name} / {}] {:?}", case.name, case.text);
                for f in failures {
                    let _ = writeln!(report, "  - {f}");
                }
            }
        }
    }

    assert!(report.is_empty(), "segmentation regressions ({case_count} cases run):{report}");
    println!("segmentation fixtures: {case_count} cases passed");
}

#[test]
fn numbers_fit_their_counters() {
    let tok = tokenizer().expect("number readings require UniDic");
    let manager = build_manager(&[]);
    for (number, rest, reading) in [
        ("20分", "待った", "にじゅっぷん"),
        ("15分", "待った", "じゅうごふん"),
        ("5分", "待った", "ごふん"),
        ("0時", "に寝る", "れいじ"),
        ("7時", "に寝る", "しちじ"),
        ("9時", "に寝る", "くじ"),
        ("19時", "に寝る", "じゅうくじ"),
        ("4月", "から行く", "しがつ"),
        ("9月", "10日", "くがつ"),
        ("10月", "に行く", "じゅうがつ"),
        ("3日", "に行く", "みっか"),
        ("20日", "に行く", "はつか"),
        ("24日", "に行く", "にじゅうよっか"),
        ("30日", "に行く", "さんじゅうにち"),
        ("5日間", "休む", "いつかかん"),
        ("4人", "で行く", "よにん"),
        ("14人", "で行く", "じゅうよにん"),
        ("4年生", "の妹", "よねんせい"),
        ("7階", "に住む", "ななかい"),
        ("10冊", "ある", "じゅっさつ"),
        ("3本", "ある", "さんぼん"),
        ("3分", "待った", "さんぷん"),
        ("4本", "ある", "よんほん"),
        ("8分", "目まで食べる", "はちぶん"),
        ("11本", "ある", "じゅういっぽん"),
        ("100本", "ある", "ひゃっぽん"),
        ("１位", "になった", "いちい"),
        ("10分", "の１", "じゅうぶん"),
        ("0", "から始める", "ぜろ"),
        ("1皿", "ある", "ひとさら"),
        ("三杯", "飲む", "さんばい"),
        ("八十本", "ある", "はちじゅっぽん"),
        ("一つ一つ", "見る", "ひとつひとつ"),
        ("1次", "試験", "いちじ"),
        ("3部屋", "借りる", "さんへや"),
        ("1対", "の翼", "いっつい"),
        ("1", "対1で勝負", "いち"),
        ("何位", "だ", "なんい"),
    ] {
        let text = format!("今度{number}{rest}");
        let mut sentences = vec![Sentence {
            id: 0,
            source_id: 0,
            text: text.clone(),
            readings: Vec::new(),
            text_with_readings: None,
            segments: Vec::new(),
            timestamp: None,
            comprehension: 0.0,
        }];
        let terms = extract_words(tok.new_worker(), &mut sentences, &manager);
        let read: Vec<(&str, &str)> = sentences[0]
            .segments
            .iter()
            .map(|(reading, _, start, end)| (&text[*start..*end], reading.as_str()))
            .collect();
        assert!(read.contains(&(number, reading)), "{number} in {read:?}");
        for term in &terms {
            if term.lemma_form == "分" && reading != "じゅうぶん" {
                assert_eq!(term.lemma_reading, "ふん", "{text}");
            }
            let start = term.sentence_references[0].1;
            assert!(
                text[start..].starts_with(&term.surface_form),
                "{} in {text}",
                term.surface_form
            );
        }
    }
}
