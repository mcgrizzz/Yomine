use std::collections::HashSet;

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
    core::GivenReading,
    dictionary::{
        frequency_manager::{
            fold_katakana,
            FrequencyManager,
        },
        jmdict_lexicon,
    },
};

/// The whole of `start..end` as written when `given` holds, if only kana surrounds it there.
fn written(text: &str, start: usize, end: usize, given: &GivenReading) -> Option<String> {
    let (before, after) = (text.get(start..given.start)?, text.get(given.end..end)?);
    let kana = |s: &str| s.is_empty() || s.is_kana();
    (kana(before) && kana(after)).then(|| format!("{before}{}{after}", given.reading))
}

fn expected(text: &str, start: usize, end: usize, given: &GivenReading) -> Option<String> {
    Some(fold_katakana(&written(text, start, end, given)?.replace(['・', '･'], "")))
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
                .unwrap_or(given)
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
    let Some(reading) = expected(text, start, end, given) else {
        return joined(&tokens[i..=j]).contains(&fold_katakana(&given.reading));
    };
    if joined(&tokens[i..=j]) == reading {
        return true;
    }
    // UniDic lists 宇宙 as そら only as a person's name.
    let names = tokens[i..=j].iter().any(|t| t.pos2 == UnidicTag::Koyuumeishi);
    let entries: Vec<(i64, UnidicToken)> = nodes
        .iter()
        .filter(|node| node.range_byte.start >= start && node.range_byte.end <= end)
        .map(|node| {
            let span = node.range_byte.clone();
            (node.delta, UnidicToken::from_parts(&text[span.clone()], &node.feature, span))
        })
        .filter(|(_, t)| names || t.pos2 != UnidicTag::Koyuumeishi)
        .collect();
    let Some(entries) = entries_reading(&entries, start, end, &reading, &mut HashSet::new()) else {
        return false;
    };
    tokens.splice(i..=j, entries);
    let Ok(mut reread) = parse_into_words(tokens) else {
        return false;
    };
    for word in &mut reread {
        resolve_citation(word, manager);
    }
    words.splice(a..=b, reread);
    true
}

fn entries_reading(
    entries: &[(i64, UnidicToken)],
    start: usize,
    end: usize,
    reading: &str,
    dead_ends: &mut HashSet<(usize, usize)>,
) -> Option<Vec<UnidicToken>> {
    if start == end {
        return reading.is_empty().then(Vec::new);
    }
    if dead_ends.contains(&(start, reading.len())) {
        return None;
    }
    let mut next: Vec<_> = entries.iter().filter(|(_, t)| t.start_byte == start).collect();
    next.sort_by_key(|(cost, _)| *cost);
    for (_, entry) in next {
        let read = fold_katakana(&entry.surface_hatsuon);
        let Some(rest) = reading.strip_prefix(&read).filter(|_| !read.is_empty()) else {
            continue;
        };
        if let Some(mut found) = entries_reading(entries, entry.end_byte, end, rest, dead_ends) {
            found.insert(0, entry.clone());
            return Some(found);
        }
    }
    dead_ends.insert((start, reading.len()));
    None
}

/// Shows the given reading over its word whatever UniDic knows. The word itself is only taken to
/// be read that way when a dictionary lists it so (主人 as あるじ, not 宇宙 as そら): its card,
/// frequency and known status all look the pair up.
pub(super) fn show_given(
    text: &str,
    words: &mut [Word],
    given: &[GivenReading],
    manager: &FrequencyManager,
) {
    let listed = |form: &str, reading: &str| {
        jmdict_lexicon::readings(form).iter().any(|r| fold_katakana(r) == reading)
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
            let (Some(reading), Some(written)) =
                (expected(text, start, end, given), written(text, start, end, given))
            else {
                continue;
            };
            if joined(&word.tokens[i..=j]) == reading
                && fold_katakana(&word.surface_hatsuon).contains(&reading)
            {
                continue;
            }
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
        let (start, end) = (segments[i].2, segments[j].3);
        let (Some(reading), Some(written)) =
            (expected(text, start, end, given), written(text, start, end, given))
        else {
            continue;
        };
        let reads_from = |k: usize| {
            fold_katakana(&segments[k..=j].iter().map(|s| s.0.as_str()).collect::<String>())
                == reading
        };
        if i == j || reads_from(i) || (!given.exact && (i..=j).any(reads_from)) {
            continue;
        }
        segments[i] = (written, segments[j].1, start, end);
        segments.drain(i + 1..=j);
    }
}
