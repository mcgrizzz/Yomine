use std::collections::HashMap;

use vibrato::tokenizer::worker::{
    LatticeCandidate,
    Worker,
};
use wana_kana::IsJapaneseStr;

use super::{
    rule_matcher::parse_into_words,
    token_models::UnidicToken,
    tokenizer::resolve_citation,
    unidic_tags::UnidicTag,
    word::{
        Word,
        POS,
    },
};
use crate::{
    core::{
        given_readings::is_base_letter,
        GivenReading,
    },
    dictionary::{
        frequency_manager::{
            fold_katakana,
            FrequencyManager,
        },
        jmdict_lexicon,
    },
};

#[derive(Clone, Copy, PartialEq)]
enum Sound {
    Is(char),
    /// Kanji nothing is given for: one sound or more.
    Unknown,
}

/// What a stretch of text sounds like, as far as a given reading and its kana say.
struct Sounds(Vec<Sound>);

/// The points in a `Sounds` that may come next.
type Heard = u64;

impl Sounds {
    fn of(text: &str, start: usize, end: usize, given: &GivenReading) -> Option<Self> {
        let mut sounds = spelled(text.get(start..given.start)?);
        sounds.extend(sound(&given.reading).chars().map(Sound::Is));
        sounds.extend(spelled(text.get(given.end..end)?));
        (sounds.len() < Heard::BITS as usize).then_some(Self(sounds))
    }

    fn hear(&self, from: Heard, reading: &str) -> Heard {
        sound(reading).chars().fold(from, |at, c| {
            let next = |i: usize| match self.0.get(i) {
                Some(Sound::Is(is)) if *is == c => 2 << i,
                Some(Sound::Unknown) => 3 << i,
                _ => 0,
            };
            (0..=self.0.len()).filter(|i| at >> i & 1 == 1).fold(0, |heard, i| heard | next(i))
        })
    }

    fn heard_all(&self, at: Heard) -> bool {
        at >> self.0.len() & 1 == 1
    }

    fn match_all(&self, reading: &str) -> bool {
        self.heard_all(self.hear(1, reading))
    }
}

fn spelled(text: &str) -> Vec<Sound> {
    let mut sounds: Vec<Sound> = Vec::new();
    for c in sound(text).chars() {
        if matches!(c, 'ぁ'..='ゖ' | 'ー') {
            sounds.push(Sound::Is(c));
        } else if sounds.last() != Some(&Sound::Unknown) {
            sounds.push(Sound::Unknown);
        }
    }
    sounds
}

/// Hiragana with long vowels written out, so that ビー is びい.
fn sound(reading: &str) -> String {
    const ROWS: [(char, &str); 5] = [
        ('あ', "あかさたなはまやらわがざだばぱぁゃゎ"),
        ('い', "いきしちにひみりぎじぢびぴぃ"),
        ('う', "うくすつぬふむゆるぐずづぶぷぅゅゔ"),
        ('え', "えけせてねへめれげぜでべぺぇ"),
        ('お', "おこそとのほもよろごぞどぼぽぉょを"),
    ];
    let mut out = String::with_capacity(reading.len());
    for c in fold_katakana(reading).chars().filter(|c| !matches!(c, '・' | '･')) {
        let drawn = out.chars().last().filter(|_| c == 'ー');
        let vowel = drawn.and_then(|last| ROWS.iter().find(|(_, row)| row.contains(last)));
        out.push(vowel.map_or(c, |(vowel, _)| *vowel));
    }
    out
}

fn read_aloud(worker: &mut Worker, text: &str) -> String {
    if text.is_empty() || text.is_kana() {
        return text.to_string();
    }
    worker.reset_sentence(text);
    worker.tokenize();
    let tokens: Vec<_> = worker
        .token_iter()
        .map(|t| UnidicToken::from_parts(t.surface(), t.feature(), t.range_byte()))
        .collect();
    joined(&tokens)
}

/// The given reading with the rest of its word as it was read, or read alone when the kana don't
/// show which part of `read` that is.
fn written(
    worker: &mut Worker,
    text: &str,
    (start, end): (usize, usize),
    given: &GivenReading,
    read: &str,
) -> Option<String> {
    let kana = |c: char| matches!(c, 'ぁ'..='ゖ' | 'ァ'..='ヶ' | 'ー');
    let (before, after) = (text.get(start..given.start)?, text.get(given.end..end)?);
    let cuts: Vec<usize> = read.char_indices().map(|(at, _)| at).skip(1).collect();
    let rest = |part: &str| Sounds(spelled(part));
    let before = if before.is_kana() {
        before.to_string()
    } else {
        cuts.iter()
            .map(|&at| &read[..at])
            .find(|read| before.ends_with(kana) && rest(before).match_all(read))
            .map_or_else(|| read_aloud(worker, before), str::to_string)
    };
    let after = if after.is_kana() {
        after.to_string()
    } else {
        cuts.iter()
            .rev()
            .map(|&at| &read[at..])
            .find(|read| after.starts_with(kana) && rest(after).match_all(read))
            .map_or_else(|| read_aloud(worker, after), str::to_string)
    };
    Some(format!("{before}{}{after}", given.reading))
}

fn joined(tokens: &[UnidicToken]) -> String {
    fold_katakana(&tokens.iter().map(|t| t.surface_hatsuon.as_str()).collect::<String>())
}

pub(super) fn covers(given: &[GivenReading], start: usize, end: usize) -> bool {
    given.iter().any(|g| g.start < end && g.end > start)
}

fn joined_within_tokens(text: &str, words: &[Word], given: &[GivenReading]) -> Vec<GivenReading> {
    let mut out: Vec<GivenReading> = Vec::with_capacity(given.len());
    for next in given {
        if let Some(last) = out.last_mut() {
            let share_token = words
                .iter()
                .flat_map(|w| &w.tokens)
                .any(|t| t.start_byte < last.end && t.end_byte > next.start);
            let between = text.get(last.end..next.start);
            if let Some(between) = between.filter(|s| share_token && (s.is_empty() || s.is_kana()))
            {
                last.reading.push_str(between);
                last.reading.push_str(&next.reading);
                last.end = next.end;
                continue;
            }
        }
        out.push(next.clone());
    }
    out
}

/// Rereads the words a reading is given for with the dictionary entries that read that way.
/// UniDic considered every entry that fits the line, so this only picks another of those, and
/// only where the reading is written. Returns the readings with the start of their word found.
pub(super) fn read_as_given(
    worker: &mut Worker,
    text: &str,
    words: &mut Vec<Word>,
    given: &[GivenReading],
    manager: &FrequencyManager,
) -> Vec<GivenReading> {
    if given.is_empty() {
        return Vec::new();
    }
    worker.reset_sentence(text);
    worker.tokenize();
    let nodes = worker.lattice_snapshot().map(|s| s.nodes).unwrap_or_default();
    joined_within_tokens(text, words, given)
        .into_iter()
        .map(|given| {
            let mut starts = vec![given.start];
            if !given.exact {
                let boundaries = words.iter().flat_map(|w| &w.tokens).map(|t| t.start_byte);
                starts.extend(boundaries.filter(|&at| at > given.start && at < given.end));
            }
            starts
                .into_iter()
                .map(|start| GivenReading { start, ..given.clone() })
                .find(|given| reread(text, words, given, &nodes, manager))
                .unwrap_or_else(|| given.unread_base(text))
        })
        .collect()
}

fn reread(
    text: &str,
    words: &mut Vec<Word>,
    given: &GivenReading,
    nodes: &[LatticeCandidate],
    manager: &FrequencyManager,
) -> bool {
    let overlaps = |start: usize, end: usize| start < given.end && end > given.start;
    let covering = |w: &Word| overlaps(w.byte_span().0, w.byte_span().1);
    let (Some(a), Some(b)) = (words.iter().position(covering), words.iter().rposition(covering))
    else {
        return false;
    };
    let mut tokens: Vec<UnidicToken> =
        words[a..=b].iter().flat_map(|w| w.tokens.iter().cloned()).collect();
    let covering = |t: &UnidicToken| overlaps(t.start_byte, t.end_byte);
    let (Some(i), Some(j)) = (tokens.iter().position(covering), tokens.iter().rposition(covering))
    else {
        return false;
    };
    let (start, end) = (tokens[i].start_byte, tokens[j].end_byte);
    let Some(sounds) = Sounds::of(text, start, end, given) else {
        return false;
    };
    if sounds.match_all(&joined(&tokens[i..=j])) {
        return true;
    }
    let entries: Vec<(i64, UnidicToken)> = nodes
        .iter()
        .filter(|node| node.range_byte.start >= start && node.range_byte.end <= end)
        .map(|node| {
            let span = node.range_byte.clone();
            (node.delta, UnidicToken::from_parts(&text[span.clone()], &node.feature, span))
        })
        .collect();
    // UniDic lists 宇宙 as そら only as a person's name.
    let named = tokens[i..=j].iter().any(is_name);
    let entries: Vec<_> = entries.into_iter().filter(|(_, t)| named || !is_name(t)).collect();
    let Some(entries) = entries_reading(&entries, start, end, &sounds, 1, &mut HashMap::new())
    else {
        return false;
    };
    if entries.tokens.len() > j - i + 1 && text[start..end].chars().all(is_base_letter) {
        return false;
    }
    tokens.splice(i..=j, entries.tokens);
    let Ok(mut reread) = parse_into_words(tokens) else {
        return false;
    };
    for word in &mut reread {
        resolve_citation(word, manager);
    }
    words.splice(a..=b, reread);
    true
}

fn is_name(token: &UnidicToken) -> bool {
    token.pos2 == UnidicTag::Koyuumeishi
}

#[derive(Clone, Default)]
struct Fit {
    tokens: Vec<UnidicToken>,
    names: usize,
    cost: i64,
}

impl Fit {
    fn rank(&self) -> (usize, usize, i64) {
        (self.tokens.len(), self.names, self.cost)
    }
}

/// The fewest entries that read as the text says, then the fewest names, then the likeliest.
fn entries_reading(
    entries: &[(i64, UnidicToken)],
    start: usize,
    end: usize,
    sounds: &Sounds,
    heard: Heard,
    seen: &mut HashMap<(usize, Heard), Option<Fit>>,
) -> Option<Fit> {
    if start == end {
        return sounds.heard_all(heard).then(Fit::default);
    }
    if heard == 0 {
        return None;
    }
    if let Some(fit) = seen.get(&(start, heard)) {
        return fit.clone();
    }
    let mut best: Option<Fit> = None;
    for (cost, entry) in entries.iter().filter(|(_, t)| t.start_byte == start) {
        if entry.surface_hatsuon.is_empty() {
            continue;
        }
        let heard = sounds.hear(heard, &entry.surface_hatsuon);
        let Some(mut fit) = entries_reading(entries, entry.end_byte, end, sounds, heard, seen)
        else {
            continue;
        };
        fit.tokens.insert(0, entry.clone());
        fit.names += usize::from(is_name(entry));
        fit.cost = fit.cost.max(*cost);
        if best.as_ref().is_none_or(|b| fit.rank() < b.rank()) {
            best = Some(fit);
        }
    }
    seen.insert((start, heard), best.clone());
    best
}

/// Shows the given reading over its word whatever UniDic knows. The word itself is only taken to
/// be read that way when a dictionary lists it so (主人 as あるじ, not 宇宙 as そら): its card,
/// frequency and known status all look the pair up.
pub(super) fn show_given(
    worker: &mut Worker,
    text: &str,
    words: &mut [Word],
    given: &[GivenReading],
    manager: &FrequencyManager,
) {
    let listed = |form: &str, reading: &str| {
        jmdict_lexicon::readings(form).iter().any(|r| fold_katakana(r) == *reading)
            || manager
                .get_frequency_data_by_term(form)
                .iter()
                .any(|entry| entry.reading().is_some_and(|r| fold_katakana(r) == reading))
    };
    for word in words {
        let (from, to) = word.byte_span();
        let mut shown: Vec<String> =
            word.tokens.iter().map(|t| fold_katakana(&t.surface_hatsuon)).collect();
        let mut differs = false;
        for given in given.iter().filter(|g| from <= g.start && g.end <= to) {
            let covering = |t: &UnidicToken| t.start_byte < given.end && t.end_byte > given.start;
            let (Some(i), Some(j)) =
                (word.tokens.iter().position(covering), word.tokens.iter().rposition(covering))
            else {
                continue;
            };
            let (start, end) = (word.tokens[i].start_byte, word.tokens[j].end_byte);
            let read = joined(&word.tokens[i..=j]);
            if Sounds::of(text, start, end, given).is_some_and(|sounds| sounds.match_all(&read))
                && fold_katakana(&word.surface_hatsuon).contains(&read)
            {
                if (start, end) == (given.start, given.end)
                    && fold_katakana(&given.reading) != given.reading
                {
                    differs = true;
                    shown[i] = given.reading.clone();
                    shown[i + 1..=j].fill(String::new());
                }
                continue;
            }
            let Some(written) = written(worker, text, (start, end), given, &read) else {
                continue;
            };
            let reading = fold_katakana(&written).replace(['・', '･'], "");
            differs = true;
            shown[i] = written;
            shown[i + 1..=j].fill(String::new());
            if let Some(main) = &mut word.main_word {
                if (main.start_byte, main.end_byte) == (start, end)
                    && main.lemma_form == main.surface
                    && listed(&main.surface, &reading)
                {
                    main.surface_hatsuon = reading.clone();
                    main.lemma_hatsuon = reading;
                }
            }
        }
        if !differs {
            continue;
        }
        word.surface_hatsuon = shown.concat();
        let whole = fold_katakana(&word.surface_hatsuon).replace(['・', '･'], "");
        if word.main_word.is_none()
            && word.lemma_form == word.surface_form
            && word.part_of_speech != POS::Expression
            && listed(&word.surface_form, &whole)
        {
            if let Some(citation) = &mut word.citation {
                citation.reading = whole.clone();
            }
            word.lemma_hatsuon = whole;
        }
    }
}

pub(super) fn show_over_segments(
    worker: &mut Worker,
    text: &str,
    segments: &mut Vec<(String, POS, usize, usize)>,
    given: &[GivenReading],
) {
    for given in given {
        let covering = |s: &(String, POS, usize, usize)| s.2 < given.end && s.3 > given.start;
        let (Some(i), Some(j)) =
            (segments.iter().position(covering), segments.iter().rposition(covering))
        else {
            continue;
        };
        if i == j {
            continue;
        }
        let (start, end) = (segments[i].2, segments[j].3);
        let reads_from = |k: usize| {
            let read: String = segments[k..=j].iter().map(|s| s.0.as_str()).collect();
            let given = GivenReading { start: given.start.max(segments[k].2), ..given.clone() };
            Sounds::of(text, segments[k].2, end, &given).is_some_and(|s| s.match_all(&read))
        };
        if reads_from(i) || (!given.exact && (i..=j).any(reads_from)) {
            continue;
        }
        let read: String = segments[i..=j].iter().map(|s| s.0.as_str()).collect();
        let Some(written) = written(worker, text, (start, end), given, &read) else { continue };
        segments[i] = (written, segments[j].1, start, end);
        segments.drain(i + 1..=j);
    }
}
