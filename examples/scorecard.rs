//! Scores the text engine on words somebody judged. docs/SCORECARD.md explains the numbers.
//!
//!   cargo run --release --example scorecard -- --save before.json
//!   cargo run --release --example scorecard -- --against before.json

use std::{
    collections::{
        BTreeMap,
        BTreeSet,
        HashMap,
    },
    fs,
    path::PathBuf,
};

use serde::{
    Deserialize,
    Serialize,
};
use wana_kana::ConvertJapanese;
use yomine::{
    core::{
        models::{
            AutoSkip,
            Sentence,
        },
        settings::{
            SettingsData,
            SkipReasons,
        },
        utils::NormalizeLongVowel,
    },
    dictionary::{
        frequency_manager::{
            process_frequency_dictionaries,
            DictionaryState,
        },
        token_dictionary::DictType,
    },
    persistence::get_app_data_dir,
    segmentation::{
        names,
        tokenizer::{
            extract_words_with,
            init_vibrato,
        },
    },
};

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Label {
    Good,
    Noise,
    Wrong,
}

#[derive(Deserialize)]
struct Want {
    words: Vec<String>,
    #[serde(default)]
    readings: Vec<String>,
}

/// A word the engine once showed (`lemma`, `reading`, `label`), a word it should show (`want`), or
/// both.
#[derive(Deserialize)]
struct Judged {
    set: String,
    sentence: String,
    #[serde(default)]
    lemma: String,
    #[serde(default)]
    reading: String,
    label: Option<Label>,
    #[serde(default)]
    note: String,
    want: Option<Want>,
    /// The subtitle's lines, in `files` beside the labels, to find characters' names in.
    #[serde(default)]
    file: String,
}

#[derive(Serialize, Deserialize, Clone)]
struct Shown {
    lemma: String,
    reading: String,
    lexeme: Option<String>,
    skipped: bool,
}

type Run = BTreeMap<String, Vec<Shown>>;

#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum State {
    Gone,
    Skipped,
    Offered,
}

impl Judged {
    fn state(&self, run: &Run) -> State {
        best(run[&self.sentence].iter().filter(|t| {
            t.lemma == self.lemma && (self.reading.is_empty() || t.reading == self.reading)
        }))
    }
}

impl Want {
    fn state(&self, terms: &[Shown]) -> State {
        best(terms.iter().filter(|t| self.accepts(t)))
    }

    fn inside_another(&self, terms: &[Shown]) -> bool {
        self.words.iter().any(|w| terms.iter().any(|t| t.lemma != *w && t.lemma.contains(w)))
    }

    /// 勉強 and 勉強する are the user's choice, so either is right.
    fn accepts(&self, term: &Shown) -> bool {
        let bare = |s: &str| s.strip_suffix("する").unwrap_or(s).to_string();
        let lexeme = term.lexeme.as_deref().and_then(|l| l.split('-').next()).unwrap_or_default();
        let reads = self.readings.is_empty()
            || self.readings.iter().any(|r| bare(r) == bare(&term.reading));
        let written = self.words.iter().any(|w| bare(w) == bare(&term.lemma) || w == lexeme);
        let in_kana = self.readings.contains(&comparable(&term.lemma));
        reads && (written || in_kana)
    }
}

/// Yomine saves the readings of Anki cards this way too.
fn comparable(reading: &str) -> String {
    reading.to_hiragana().normalize_long_vowel().into_owned()
}

fn best<'a>(terms: impl Iterator<Item = &'a Shown>) -> State {
    terms.fold(State::Gone, |state, t| match (state, t.skipped) {
        (_, false) => State::Offered,
        (State::Gone, true) => State::Skipped,
        (state, true) => state,
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let option = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].clone());
    let folder = get_app_data_dir().join("scorecard");
    let file = |name: &str, default: &str| {
        option(name).map(PathBuf::from).unwrap_or_else(|| folder.join(default))
    };
    let read = |path: PathBuf| {
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    };
    let judged: Vec<Judged> = read(file("--labels", "labels.jsonl"))
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|e| panic!("{e} in {line}")))
        .map(|mut judged: Judged| {
            judged.reading = comparable(&judged.reading);
            if let Some(want) = &mut judged.want {
                want.readings = want.readings.iter().map(|r| comparable(r)).collect();
            }
            judged
        })
        .collect();
    let settings: SettingsData =
        serde_json::from_str(&read(file("--settings", "settings.json"))).expect("settings");

    let now = run(&judged, &settings, |name| {
        read(file("--labels", "labels.jsonl").with_file_name("files").join(name))
    });
    let before: Option<Run> = option("--against")
        .map(|path| serde_json::from_str(&read(path.into())).expect("a file --save wrote"));

    let sets: BTreeSet<&str> = judged.iter().map(|j| j.set.as_str()).collect();
    for set in sets {
        let judged: Vec<&Judged> = judged.iter().filter(|j| j.set == set).collect();
        println!("\n{set}");
        if let Some(before) = &before {
            println!("  before\n{}  now", score(&judged, before));
        }
        print!("{}", score(&judged, &now));
    }
    if let Some(before) = &before {
        compare(&judged, before, &now);
    }
    if let Some(path) = option("--save") {
        fs::write(&path, serde_json::to_string(&now).unwrap()).expect("write --save");
        println!("\nSaved {path}");
    }
}

fn run(judged: &[Judged], settings: &SettingsData, lines: impl Fn(&str) -> String) -> Run {
    let manager = process_frequency_dictionaries(None).expect("frequency dictionaries");
    let states: HashMap<String, DictionaryState> = settings
        .frequency_weights
        .iter()
        .filter(|(name, _)| manager.get_dictionary_state(name).is_some())
        .map(|(name, s)| (name.clone(), DictionaryState { weight: s.weight, enabled: s.enabled }))
        .collect();
    manager.set_dictionary_states(&states).expect("dictionary weights");
    println!("Frequency dictionaries: {}", manager.get_enabled_dictionaries().len());
    let tokenizer = init_vibrato(&DictType::Unidic, None).expect("UniDic");

    let mut names = HashMap::new();
    let mut texts = BTreeMap::<&str, &str>::new();
    for j in judged {
        let file = texts.entry(&j.sentence).or_default();
        if file.is_empty() {
            *file = &j.file;
        }
    }
    texts
        .into_iter()
        .map(|(text, file)| {
            let mut sentences = vec![Sentence {
                id: 0,
                source_id: 0,
                text: text.to_string(),
                readings: Vec::new(),
                text_with_readings: None,
                segments: Vec::new(),
                timestamp: None,
                comprehension: 0.0,
            }];
            let mut terms = extract_words_with(
                tokenizer.new_worker(),
                &mut sentences,
                &manager,
                &settings.term_options,
            );
            if !file.is_empty() {
                let names = names.entry(file).or_insert_with(|| {
                    names::find(&mut tokenizer.new_worker(), lines(file).lines())
                });
                names::mark(&mut terms, &sentences, names);
            }
            let shown = terms.into_iter().map(|t| Shown {
                skipped: skipped(&t.auto_skip, &settings.auto_mine.skip)
                    || settings.pos_filters.get(t.part_of_speech.as_key()) == Some(&false),
                lemma: t.lemma_form,
                reading: comparable(&t.lemma_reading),
                lexeme: t.lexeme,
            });
            (text.to_string(), shown.collect())
        })
        .collect()
}

fn skipped(term: &AutoSkip, skip: &SkipReasons) -> bool {
    term.speaker_name && skip.speaker_name
        || term.grammar && skip.grammar
        || term.kanji_fragment && skip.kanji_fragment
        || term.english_loanword && skip.english_loanword
        || term.made_in_japan_loanword && skip.made_in_japan_loanword
        || term.other_loanword && skip.other_loanword
}

fn score(judged: &[&Judged], run: &Run) -> String {
    let mut out = String::new();
    let count = |label: Label, wanted: fn(State) -> bool| {
        judged.iter().filter(|j| j.label == Some(label) && wanted(j.state(run))).count()
    };
    for (name, shown) in [
        ("everything shown", (|s| s != State::Gone) as fn(State) -> bool),
        ("auto mode would take", |s| s == State::Offered),
    ] {
        let [good, noise, wrong] =
            [Label::Good, Label::Noise, Label::Wrong].map(|l| count(l, shown));
        let all = good + noise + wrong;
        if all > 0 {
            let share = |n: usize| 100.0 * n as f64 / all as f64;
            out += &format!(
                "    {name:<22}{good:>5} good ({:.1}%) {noise:>4} noise ({:.1}%) {wrong:>4} wrong ({:.1}%)\n",
                share(good), share(noise), share(wrong)
            );
        }
    }
    let wants: Vec<(&Want, &[Shown])> = judged
        .iter()
        .filter_map(|j| j.want.as_ref().map(|w| (w, run[&j.sentence].as_slice())))
        .collect();
    if !wants.is_empty() {
        let missing: Vec<_> =
            wants.iter().filter(|(w, terms)| w.state(terms) != State::Offered).collect();
        let offered = wants.len() - missing.len();
        let inside = missing.iter().filter(|(w, terms)| w.inside_another(terms)).count();
        out += &format!(
            "    {:<22}{offered:>5} of {} ({:.1}%), {inside} more only inside a longer word\n",
            "right word offered",
            wants.len(),
            100.0 * offered as f64 / wants.len() as f64
        );
    }
    out
}

fn compare(judged: &[Judged], before: &Run, now: &Run) {
    let (mut better, mut worse) = (Vec::new(), Vec::new());
    for j in judged {
        if let Some(label) = j.label {
            let (was, is) = (j.state(before), j.state(now));
            if was != is {
                let better_now = (is > was) == (label == Label::Good);
                let what = match (is, label) {
                    (State::Gone, _) => "gone",
                    (State::Skipped, _) => "skipped",
                    (State::Offered, _) => "offered",
                };
                let line =
                    format!("{} {} ({}) | {} | {}", what, j.lemma, j.reading, j.sentence, j.note);
                if better_now { &mut better } else { &mut worse }.push(line);
            }
        }
        if let Some(want) = &j.want {
            let (was, is) = (want.state(&before[&j.sentence]), want.state(&now[&j.sentence]));
            if was != is {
                let line = format!("right word {} | {}", want.words.join("/"), j.sentence);
                if is > was { &mut better } else { &mut worse }.push(line);
            }
        }
    }
    let known =
        |j: &Judged, t: &Shown| j.lemma == t.lemma || j.want.as_ref().is_some_and(|w| w.accepts(t));
    let mut unjudged = BTreeSet::new();
    for j in judged {
        for t in now[&j.sentence].iter().filter(|t| !t.skipped && !known(j, t)) {
            let old = &before[&j.sentence];
            if !old.iter().any(|o| !o.skipped && o.lemma == t.lemma && o.reading == t.reading) {
                unjudged.insert(format!("{} ({}) | {}", t.lemma, t.reading, j.sentence));
            }
        }
    }
    let unjudged: Vec<String> = unjudged.into_iter().collect();
    for (name, lines) in
        [("Better", better), ("Worse", worse), ("New words nobody judged", unjudged)]
    {
        println!("\n{name}: {}", lines.len());
        for line in lines {
            println!("  {line}");
        }
    }
}
