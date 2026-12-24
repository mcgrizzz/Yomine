//! Characters' names, found by how a file's own lines use them: 桜ちゃん, （雫）.
use std::collections::{
    HashMap,
    HashSet,
};

use vibrato::{
    dictionary::LexType,
    tokenizer::worker::Worker,
};

use crate::{
    core::{
        models::{
            Sentence,
            Term,
        },
        utils::is_kanji_char,
    },
    dictionary::jmdict_lexicon,
    segmentation::{
        speaker_labels::bracket_labels,
        token_models::UnidicToken,
        unidic_tags::UnidicTag,
    },
};

const HONORIFICS: [&str; 10] =
    ["さん", "くん", "君", "ちゃん", "様", "さま", "殿", "先輩", "先生", "氏"];

#[derive(Default)]
struct Seen {
    called: usize,
    labelled: usize,
}

#[derive(PartialEq)]
enum Kind {
    Person,
    Word,
    Unlisted,
}

/// Ordinary words take さん and speak in labels too (お医者さん, （店員）), so a word the
/// dictionaries know counts only if UniDic reads it as a person.
pub fn find<'a>(worker: &mut Worker, lines: impl Iterator<Item = &'a str>) -> HashSet<String> {
    let mut seen = HashMap::<&str, Seen>::new();
    let mut phrases = HashMap::<&str, bool>::new();
    for line in lines {
        for (name, phrase, honorific_at) in called(line) {
            if line[honorific_at..].starts_with('君') && means_you(worker, line, honorific_at) {
                continue;
            }
            if !*phrases.entry(phrase).or_insert_with(|| kind(worker, phrase) == Kind::Word) {
                seen.entry(name).or_default().called += 1;
            }
        }
        for name in labelled(line) {
            seen.entry(name).or_default().labelled += 1;
        }
    }
    seen.into_iter()
        .filter(|(name, seen)| match kind(worker, name) {
            Kind::Person => true,
            Kind::Word => false,
            Kind::Unlisted => {
                seen.called >= 2 || (seen.labelled >= 2 && name.chars().all(is_katakana))
            }
        })
        .map(|(name, _)| name.to_string())
        .collect()
}

/// Marks the terms that are only ever a name, a piece of one (秘書 in 秘書子) or one with its
/// honorific (四宮先生).
pub fn mark(terms: &mut [Term], sentences: &[Sentence], names: &HashSet<String>) {
    let spans: Vec<Vec<Span>> = sentences
        .iter()
        .map(|s| names.iter().flat_map(|name| spans_of(name, &s.text)).collect())
        .collect();
    for term in terms {
        let word = jmdict_lexicon::is_word(&term.surface_form);
        term.auto_skip.speaker_name |= !term.sentence_references.is_empty()
            && term.sentence_references.iter().all(|&(ord, start)| {
                let end = start + term.surface_form.len();
                spans[ord].iter().any(|span| {
                    (span.start..span.end).contains(&start)
                        && end <= if word { span.end } else { span.honorific_end }
                })
            });
    }
}

struct Span {
    start: usize,
    end: usize,
    honorific_end: usize,
}

fn spans_of<'a>(name: &'a str, text: &'a str) -> impl Iterator<Item = Span> + 'a {
    // おじちゃん and たくさん aren't a name with an honorific.
    let kana = name.chars().all(is_hiragana);
    text.match_indices(name).map(move |(start, _)| {
        let end = start + name.len();
        let honorific = HONORIFICS.iter().find(|h| !kana && text[end..].starts_with(**h));
        Span { start, end, honorific_end: end + honorific.map_or(0, |h| h.len()) }
    })
}

fn kind(worker: &mut Worker, name: &str) -> Kind {
    worker.reset_sentence(format!("{name}さんが"));
    worker.tokenize();
    let first = worker.token(0);
    let whole = first.range_byte().end == name.len();
    let token = UnidicToken::from_parts(first.surface(), first.feature(), first.range_byte());
    if whole && token.pos3 == UnidicTag::Jinmei {
        Kind::Person
    } else if jmdict_lexicon::is_word(name) || (whole && first.lex_type() != LexType::Unknown) {
        Kind::Word
    } else {
        Kind::Unlisted
    }
}

/// UniDic often reads the 君 of あの時君が as an honorific, but still reads 時 as a time word there.
fn means_you(worker: &mut Worker, line: &str, at: usize) -> bool {
    worker.reset_sentence(line);
    worker.tokenize();
    let mut before = None;
    for token in worker.token_iter() {
        let range = token.range_byte();
        let token = UnidicToken::from_parts(token.surface(), token.feature(), range.clone());
        if range.start == at {
            return token.pos1 == UnidicTag::Daimeshi || before == Some(UnidicTag::Fukushikanou);
        }
        before = Some(token.pos3);
    }
    false
}

/// Each run of one script before an honorific, alone and with it, and where the honorific starts:
/// (桜, 桜ちゃん, 3).
fn called(line: &str) -> Vec<(&str, &str, usize)> {
    let mut found = Vec::new();
    for honorific in HONORIFICS {
        for (at, _) in line.match_indices(honorific) {
            let before = &line[..at];
            let run = |script: fn(char) -> bool| {
                before.char_indices().rev().take_while(|&(_, c)| script(c)).collect::<Vec<_>>()
            };
            let (katakana, kanji, hiragana) =
                (run(|c| is_katakana(c) || c == '・'), run(is_kanji_char), run(is_hiragana));
            let start = if katakana.len() >= 2 {
                katakana.last()
            } else if !kanji.is_empty() {
                kanji.iter().take(4).last()
            } else if (2..=4).contains(&hiragana.len()) {
                hiragana.last()
            } else {
                None
            };
            if let Some(&(start, _)) = start {
                found.push((&before[start..], &line[start..at + honorific.len()], at));
            }
        }
    }
    found
}

/// Two speakers can share a label: （りん･松浦）.
fn labelled(line: &str) -> impl Iterator<Item = &str> {
    bracket_labels(line)
        .into_iter()
        .map(|(_, (start, end))| &line[start..end])
        .filter(|label| label.chars().count() <= 12 && !label.contains(char::is_whitespace))
        .flat_map(|label| label.split(['･', '・', '、', '&', '＆']))
        .filter(|name| !name.is_empty())
}

fn is_katakana(c: char) -> bool {
    matches!(c, 'ァ'..='ヺ' | 'ー')
}

fn is_hiragana(c: char) -> bool {
    matches!(c, 'ぁ'..='ゖ')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_a_name_only_if_unidic_reads_it_as_a_person() {
        let Some(tokenizer) = crate::segmentation::lexeme_resolver::test_tokenizer() else {
            return;
        };
        let lines = [
            "桜ちゃん、お医者さんを呼んで",
            "（雫）患者さんはどこ？",
            "（ノック）",
            "（ノック）",
            "（エミリコ）はい",
            "（エミリコ）たくさんあるよ",
        ];
        let mut names: Vec<_> =
            find(&mut tokenizer.new_worker(), lines.into_iter()).into_iter().collect();
        names.sort();
        assert_eq!(names, ["エミリコ", "桜", "雫"]);
    }

    #[test]
    fn kimi_meaning_you_names_nobody() {
        let Some(tokenizer) = crate::segmentation::lexeme_resolver::test_tokenizer() else {
            return;
        };
        let lines =
            ["あの時君がいた", "この夏君と会った", "俺はまだ君を認めてない", "桜君とアキ君だ"];
        let mut names: Vec<_> =
            find(&mut tokenizer.new_worker(), lines.into_iter()).into_iter().collect();
        names.sort();
        assert_eq!(names, ["アキ", "桜"]);
    }
}
