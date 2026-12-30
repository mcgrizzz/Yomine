//! Counts words with UniDic and JMdict alone: how common other frequency lists say a word is must
//! not sway its count.
//!
//! Each distinct word is settled once, however often it comes up.
use std::{
    borrow::Cow,
    collections::HashMap,
};

use vibrato::{
    dictionary::LexType,
    tokenizer::worker::Worker,
};
use wana_kana::IsJapaneseStr;

use crate::{
    core::utils::{
        is_invisible_mark,
        normalize_reading,
        NormalizeLongVowel,
    },
    dictionary::{
        frequency_manager::fold_katakana,
        jmdict_lexicon,
    },
    segmentation::{
        token_models::UnidicToken,
        tokenizer::{
            plain_sound,
            stretched_as_long_vowels,
        },
        unidic_tags::UnidicTag,
        word::{
            get_default_pos,
            POS,
        },
    },
};

/// In UniDic tokens.
const LONGEST_JOIN: usize = 8;

type Id = usize;
/// A spelling and its reading.
type Form = (String, String);

struct Token {
    unidic: UnidicToken,
    pos: POS,
    count: u32,
    with_suru: u32,
    /// Set when a JMdict entry starts with this token.
    prefix: Option<Id>,
}

/// Tokens side by side that a JMdict entry starts with.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Prefix {
    form: Form,
    kind: PrefixKind,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum PrefixKind {
    Noun,
    /// A verb or adjective and its endings, nothing else.
    Inflected,
    /// Starts with a particle or auxiliary.
    Ending,
    Other,
}

/// What a prefix becomes with one more token.
#[derive(Clone, Copy)]
struct Step {
    prefix: Option<Id>,
    join: Option<Join>,
}

/// Tokens that make a listed word or phrase together.
#[derive(Clone, Copy)]
struct Join {
    id: Id,
    /// Its pieces aren't words of their own there (奥 in 奥さん), unlike a phrase's.
    one_word: bool,
    noun: bool,
}

struct Joined {
    form: Form,
    count: u32,
    with_suru: u32,
}

#[derive(Default)]
pub struct WordCounter {
    tokens: Vec<Token>,
    token_ids: HashMap<(LexType, u32), HashMap<String, Id>>,
    prefixes: Vec<Prefix>,
    prefix_ids: HashMap<Prefix, Id>,
    steps: HashMap<(Id, Id), Step>,
    joined: Vec<Joined>,
    joined_ids: HashMap<Form, Id>,
}

impl WordCounter {
    pub fn add(&mut self, worker: &mut Worker, text: &str) {
        let visible: Cow<str> = if text.contains(is_invisible_mark) {
            text.chars().filter(|&c| !is_invisible_mark(c)).collect()
        } else {
            text.into()
        };
        worker.reset_sentence(stretched_as_long_vowels(&visible));
        worker.tokenize();
        let known = self.tokens.len();
        let line: Vec<Id> = worker
            .token_iter()
            .map(|t| self.token_id((t.lex_type(), t.word_idx().word_id), t.surface(), t.feature()))
            .collect();
        for id in known..self.tokens.len() {
            self.settle(worker, id);
        }

        let mut start = 0;
        while start < line.len() {
            let join = self.longest_join(&line[start..]);
            let end = start + join.map_or(1, |(tokens, _)| tokens);
            if let Some((_, join)) = join {
                let with_suru = join.noun && self.is_suru(line.get(end));
                let joined = &mut self.joined[join.id];
                joined.count += 1;
                joined.with_suru += u32::from(with_suru);
                if join.one_word {
                    start = end;
                    continue;
                }
            }
            let with_suru = self.is_suru(line.get(start + 1));
            let token = &mut self.tokens[line[start]];
            token.count += 1;
            token.with_suru += u32::from(with_suru && token.pos == POS::Noun);
            start += 1;
        }
    }

    pub fn finish(self) -> HashMap<Form, u32> {
        let mut counts: HashMap<Form, u32> = HashMap::new();
        let mut add = |(form, reading): Form, count: u32, with_suru: u32| {
            let reading = listed_reading(&form, reading);
            if with_suru > 0 {
                *counts.entry((format!("{form}する"), format!("{reading}する"))).or_default() +=
                    with_suru;
            }
            if count > 0 {
                *counts.entry((form, reading)).or_default() += count;
            }
        };
        for Token { unidic, pos, count, with_suru, .. } in self.tokens {
            if !matches!(pos, POS::Symbol | POS::Number) && !should_exclude_token(&unidic.surface) {
                add(dictionary_form(unidic), count, with_suru);
            }
        }
        for Joined { form, count, with_suru } in self.joined {
            add(form, count, with_suru);
        }
        counts
    }

    fn token_id(&mut self, word: (LexType, u32), surface: &str, features: &str) -> Id {
        let ids = self.token_ids.entry(word).or_default();
        if let Some(&id) = ids.get(surface) {
            return id;
        }
        let id = self.tokens.len();
        ids.insert(surface.to_string(), id);
        let unidic = UnidicToken::from_parts(surface, features, 0..surface.len());
        let pos = get_default_pos(&unidic);
        self.tokens.push(Token { unidic, pos, count: 0, with_suru: 0, prefix: None });
        id
    }

    /// Everything about a token that doesn't depend on its sentence, worked out once.
    fn settle(&mut self, worker: &mut Worker, id: Id) {
        let Token { unidic, pos, .. } = &mut self.tokens[id];
        if let Some(usual) = usual_reading(worker, unidic) {
            *unidic = usual;
        }
        let kind = match pos {
            POS::Noun | POS::Pronoun => PrefixKind::Noun,
            POS::Verb | POS::Adjective => PrefixKind::Inflected,
            _ if is_ending(unidic) => PrefixKind::Ending,
            _ => PrefixKind::Other,
        };
        if *pos != POS::Symbol && jmdict_lexicon::starts_any(&unidic.surface) {
            let reading = normalize_reading(&unidic.surface, &unidic.surface_hatsuon);
            let prefix = Prefix { form: (unidic.surface.clone(), reading), kind };
            self.tokens[id].prefix = Some(self.prefix_id(prefix));
        }
    }

    fn prefix_id(&mut self, prefix: Prefix) -> Id {
        *self.prefix_ids.entry(prefix).or_insert_with_key(|prefix| {
            self.prefixes.push(prefix.clone());
            self.prefixes.len() - 1
        })
    }

    fn joined_id(&mut self, form: Form) -> Id {
        *self.joined_ids.entry(form).or_insert_with_key(|form| {
            self.joined.push(Joined { form: form.clone(), count: 0, with_suru: 0 });
            self.joined.len() - 1
        })
    }

    fn is_suru(&self, token: Option<&Id>) -> bool {
        token.is_some_and(|&id| self.tokens[id].unidic.lemma_form == "する")
    }

    /// The longest join `tokens` starts with, and how many of them it covers.
    fn longest_join(&mut self, tokens: &[Id]) -> Option<(usize, Join)> {
        // UniDic cuts katakana it doesn't know into pieces (クレジット + カード).
        let katakana = tokens
            .iter()
            .map(|&id| &self.tokens[id])
            .take_while(|t| t.pos != POS::Symbol && t.unidic.surface.as_str().is_katakana());
        let (pieces, run) = katakana.fold((0, String::new()), |(pieces, run), token| {
            (pieces + 1, run + &token.unidic.surface)
        });
        if pieces > 1 {
            let id = self.joined_id((run.clone(), run));
            return Some((pieces, Join { id, one_word: true, noun: true }));
        }

        let mut prefix = self.tokens[*tokens.first()?].prefix?;
        let mut longest = None;
        for (at, &token) in tokens.iter().enumerate().take(LONGEST_JOIN).skip(1) {
            let step = match self.steps.get(&(prefix, token)) {
                Some(&step) => step,
                None => {
                    let step = self.step(prefix, token);
                    self.steps.insert((prefix, token), step);
                    step
                }
            };
            longest = step.join.map(|join| (at + 1, join)).or(longest);
            let Some(next) = step.prefix else { break };
            prefix = next;
        }
        longest
    }

    fn step(&mut self, prefix: Id, token: Id) -> Step {
        let prefix = &self.prefixes[prefix];
        let Token { unidic, pos, .. } = &self.tokens[token];
        let with = |form: &str, reading: &str| {
            let reading = normalize_reading(&unidic.surface, reading);
            (format!("{}{form}", prefix.form.0), format!("{}{reading}", prefix.form.1))
        };
        let written = with(&unidic.surface, &unidic.surface_hatsuon);
        let dictionary = with(&unidic.lemma_form, &unidic.lemma_hatsuon);
        let next = Prefix {
            form: written.clone(),
            kind: match prefix.kind {
                PrefixKind::Inflected if is_ending(unidic) => PrefixKind::Inflected,
                PrefixKind::Ending => PrefixKind::Ending,
                _ => PrefixKind::Other,
            },
        };

        let particle = unidic.pos1 == UnidicTag::Joshi;
        // JMdict lists それは and 彼の, but they are nearly always a word and its particle.
        let case_marked = prefix.kind == PrefixKind::Noun
            && particle
            && matches!(unidic.surface.as_str(), "は" | "を" | "の" | "が");
        let polite = unidic.conjugation_type == UnidicTag::JodoushiMasu
            || (unidic.conjugation_type == UnidicTag::JodoushiNu
                && prefix.form.0.ends_with("ませ"));
        let listed = |form: &str| {
            let kind = jmdict_lexicon::word_type(form);
            if case_marked || *pos == POS::Symbol {
                return false;
            }
            // JMdict also lists plain inflections (来た, できた) and words that endings only
            // happen to spell (いる + か, the dolphin).
            jmdict_lexicon::is_nai_adjective(form)
                || match next.kind {
                    PrefixKind::Inflected => {
                        matches!(kind, Some(POS::Verb | POS::Adverb | POS::Conjunction))
                            || (polite && kind.is_some())
                    }
                    PrefixKind::Ending => kind == Some(POS::Conjunction),
                    _ => jmdict_lexicon::is_word(form) || jmdict_lexicon::is_phrase(form),
                }
        };
        let forms = match pos {
            POS::Verb | POS::Adjective => [dictionary, written],
            _ => [written, dictionary],
        };
        let join = forms.into_iter().find(|(form, _)| listed(form)).map(|form| {
            let kind = jmdict_lexicon::word_type(&form.0);
            let one_word = jmdict_lexicon::is_nai_adjective(&form.0)
                || (!particle
                    && matches!(
                        kind,
                        Some(
                            POS::Noun
                                | POS::Pronoun
                                | POS::Verb
                                | POS::Adjective
                                | POS::AdjectivalNoun
                        )
                    ));
            (form, one_word, kind == Some(POS::Noun))
        });
        Step {
            prefix: jmdict_lexicon::starts_any(&next.form.0).then(|| self.prefix_id(next)),
            join: join.map(|(form, one_word, noun)| Join {
                id: self.joined_id(form),
                one_word,
                noun,
            }),
        }
    }
}

fn should_exclude_token(text: &str) -> bool {
    if text.trim().is_empty() {
        return true;
    }

    if !text.is_japanese() {
        return true;
    }

    const EXCLUDED_TOKENS: &[&str] = &[
        "。", "｡", "、", "！", "？", "‼", "⁉", "・", "･", "…", "～", "〜", "ー", "「", "」", "『",
        "』", "【", "】", "（", "）", "｟", "｠", "《", "》", "(", ")", "[", "]", "{", "}", ",",
        ".", "!", "?", ";", ":", "\"", "'", "`", "´", "“", "”", "-", "–", "—", "―", "_", "＿", "/",
        "\\", "|", "｜", "*", "＊", "※", "☆", "★", "♪", "♬", "♫", "♩", "→", "←", "↑", "↓", "➡",
        "⇒", "○", "●", "◯", "◎", "□", "■", "◆", "◇", "△", "▲", "▽", "▼", "　", "＃", "#", "&",
        "＆", "@", "＠", "+", "＋", "=", "＝", "<", ">", "＜", "＞", "≪", "≫", "%", "％", "$",
        "￥", "¥", "°", "℃", "℉", "〒", "§",
    ];

    EXCLUDED_TOKENS.contains(&text)
}

fn is_ending(token: &UnidicToken) -> bool {
    matches!(token.pos1, UnidicTag::Joshi | UnidicTag::Jodoushi)
}

fn plain(reading: &str) -> String {
    fold_katakana(reading).normalize_long_vowel().into_owned()
}

/// UniDic reads each piece of a compound on its own (お兄さん as おあにさん).
fn listed_reading(form: &str, reading: String) -> String {
    let listed = jmdict_lexicon::readings(form);
    match listed.first() {
        Some(first) if !listed.iter().any(|r| plain(r) == plain(&reading)) => first.to_string(),
        _ => reading,
    }
}

fn dictionary_form(token: UnidicToken) -> Form {
    // ください and なさい are words of their own, not forms of くださる and なさる.
    let honorific_imperative = token.pos1 == UnidicTag::Doushi
        && token
            .surface_hatsuon
            .strip_suffix('イ')
            .is_some_and(|stem| token.lemma_hatsuon.strip_suffix('ル') == Some(stem));
    let (form, reading) = if honorific_imperative {
        (token.surface.clone(), &token.surface_hatsuon)
    } else {
        (token.lemma_form, &token.lemma_hatsuon)
    };
    // Inside a compound UniDic keeps the voiced sound (その通り as どおり).
    let mut sounds = reading.chars();
    let unvoiced = sounds.next().and_then(plain_sound).map(|c| format!("{c}{}", sounds.as_str()));
    let reading = unvoiced.filter(|r| *r == token.lexeme_reading).unwrap_or(reading.clone());
    (form, normalize_reading(&token.surface, &reading))
}

/// UniDic can't tell apart entries that share connection ids, so it reads 私 as わたくし in every
/// sentence. JMdict lists the usual reading first.
fn usual_reading(worker: &mut Worker, token: &UnidicToken) -> Option<UnidicToken> {
    if token.pos2 == UnidicTag::Koyuumeishi
        || matches!(token.pos1, UnidicTag::Settouji | UnidicTag::Setsubiji)
    {
        return None;
    }
    let listed: Vec<String> =
        jmdict_lexicon::readings(&token.lemma_form).into_iter().map(plain).collect();
    let place = |t: &UnidicToken| listed.iter().position(|r| *r == plain(&t.lemma_hatsuon));
    let ours = place(token).filter(|&at| at > 0)?;
    worker.reset_sentence(&token.surface);
    worker.tokenize();
    let whole = 0..token.surface.len();
    let entries: Vec<_> = worker
        .lattice_snapshot()?
        .nodes
        .into_iter()
        .filter(|node| node.range_byte == whole)
        .map(|node| {
            let entry = UnidicToken::from_parts(&token.surface, &node.feature, whole.clone());
            ((node.left_id, node.right_id), entry)
        })
        .collect();
    let (connection_ids, _) = entries.iter().find(|(_, entry)| entry == token)?;
    entries
        .iter()
        .filter(|(ids, entry)| ids == connection_ids && entry.lemma_form == token.lemma_form)
        .filter_map(|(_, entry)| Some((place(entry).filter(|&at| at < ours)?, entry)))
        .min_by_key(|(at, _)| *at)
        .map(|(_, entry)| entry.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(lines: &[&str]) -> Option<HashMap<Form, u32>> {
        let tokenizer = crate::segmentation::lexeme_resolver::test_tokenizer()?;
        let (mut counter, mut worker) = (WordCounter::default(), tokenizer.new_worker());
        for line in lines {
            counter.add(&mut worker, line);
        }
        Some(counter.finish())
    }

    #[track_caller]
    fn assert_counts(line: &str, words: &[(&str, &str)], not: &[&str]) {
        let Some(counts) = count(&[line]) else { return };
        for &(form, reading) in words {
            assert_eq!(counts.get(&(form.into(), reading.into())), Some(&1), "{form}: {counts:?}");
        }
        for form in not {
            assert!(!counts.keys().any(|(f, _)| f == form), "{form}: {counts:?}");
        }
    }

    #[test]
    fn a_word_in_pieces_counts_whole() {
        assert_counts("奥さんがいた", &[("奥さん", "おくさん")], &["奥"]);
        assert_counts("つまらなかった", &[("つまらない", "つまらない")], &["つまる"]);
        assert_counts("いつも本を読む", &[("いつも", "いつも"), ("読む", "よむ")], &[]);
        assert_counts(
            "クレジットカードで払う",
            &[("クレジットカード", "クレジットカード")],
            &["カード"],
        );
    }

    #[test]
    fn a_noun_with_suru_counts_as_both() {
        assert_counts("予定を確認した", &[("確認", "かくにん"), ("確認する", "かくにんする")], &[]);
    }

    #[test]
    fn endings_that_happen_to_spell_a_word_are_not_that_word() {
        assert_counts("誰かいるか", &[("いる", "いる")], &["いるか"]);
        assert_counts("それは私のです", &[("それ", "それ"), ("私", "わたし")], &["それは"]);
    }

    #[test]
    fn the_order_of_lines_does_not_change_counts() {
        assert_eq!(count(&["ええ そうです", "ええ"]), count(&["ええ", "ええ そうです"]));
    }
}
