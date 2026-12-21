use super::{
    grammar,
    tokenizer::{
        phrase_candidate,
        phrase_endpoint_ok,
        PhraseMode,
    },
    unidic_tags::UnidicTag,
    word::{
        Word,
        POS,
    },
};
use crate::{
    core::{
        utils::is_kanji_char,
        Term,
        TermOptions,
    },
    dictionary::{
        frequency_manager::FrequencyManager,
        jmdict_lexicon,
    },
};

const MIN_CHARS: usize = 4;
const MIN_CHARS_WORD: usize = 3;
const MIN_CHARS_KANJI_WORD: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rejected {
    Endpoint,
    Unranked,
    TooShort,
    PoliteVerb,
    PhraseInside,
    VerbChain,
    /// JMdict doesn't list it: frequency lists carry n-grams of words that only happen to sit
    /// together (どうする, 探し続ける, 戦闘経験).
    Unlisted,
    /// Opens with the そう of appearance (できそうです), which belongs to the word before it;
    /// JMdict's そうです and そうですね are the adverb そう.
    AppearanceSou,
    Expression,
}

pub(super) struct Phrase {
    pub term: Term,
    pub hides_parts: bool,
}

pub(super) struct Context<'a> {
    pub terms: &'a [Term],
    pub facts: &'a [WordFacts],
    pub manager: &'a FrequencyManager,
    pub options: &'a TermOptions,
}

pub(super) struct WordFacts {
    ending_type: Option<POS>,
    grammatical: bool,
    rule_citation: bool,
    pub(super) te_form: bool,
    pub(super) subsidiary: bool,
    pub(super) te_link: bool,
    appearance_sou: bool,
}

impl WordFacts {
    pub(super) fn of(word: &Word) -> Self {
        let last = word.tokens.last();
        Self {
            ending_type: type_as_last_piece(word),
            grammatical: grammar::is_grammatical(word),
            rule_citation: word.has_rule_citation(),
            te_form: last.is_some_and(|t| {
                t.pos2 == UnidicTag::Setsuzokujoshi && matches!(t.surface.as_str(), "て" | "で")
            }),
            subsidiary: grammar::is_subsidiary(word),
            te_link: matches!(word.tokens.as_slice(), [t] if t.pos2 == UnidicTag::Kakarijoshi
                && matches!(t.surface.as_str(), "は" | "も")),
            appearance_sou: word.tokens.first().is_some_and(|t| t.lexeme == "そう-様態"),
        }
    }
}

pub(super) fn judge(ctx: &Context, start: usize, end: usize) -> Result<Phrase, Rejected> {
    let subrange = &ctx.terms[start..=end];
    let first = &subrange[0];
    let last = &subrange[end - start];
    // Frequency lists carry particle n-grams (あなたに); JMdict lists only real
    // phrases that begin or end in one (ついでに, にとって), and words (何でもない).
    let listed_particle_phrase = || {
        let text: String = subrange.iter().map(|t| t.full_segment.as_str()).collect();
        (subrange.iter().any(phrase_endpoint_ok) && jmdict_lexicon::is_phrase(&text))
            || jmdict_lexicon::is_word(&text)
    };
    if (!phrase_endpoint_ok(first) || !phrase_endpoint_ok(last)) && !listed_particle_phrase() {
        return Err(Rejected::Endpoint);
    }
    if ctx.facts[start].appearance_sou {
        return Err(Rejected::AppearanceSou);
    }
    let (mut phrase, frequency) = phrase_candidate(subrange, ctx.manager, PhraseMode::Production);
    if frequency.is_none() {
        return Err(Rejected::Unranked);
    }

    let all_nouns = subrange
        .iter()
        .all(|t| matches!(t.part_of_speech, POS::Noun | POS::CompoundNoun | POS::ProperNoun));
    let all_content_words = subrange.iter().all(phrase_endpoint_ok);
    let kanji_noun_compound = all_nouns && phrase.lemma_form.chars().all(is_kanji_char);
    let listed_phrase = jmdict_lexicon::is_phrase(&phrase.surface_form)
        || jmdict_lexicon::is_phrase(&phrase.lemma_form);
    let jmdict_word = jmdict_lexicon::is_word(&phrase.surface_form)
        || jmdict_lexicon::is_word(&phrase.lemma_form);
    let word = !listed_phrase && jmdict_word;
    let listed = listed_phrase || word;

    // With a demonstrative or particle in them (あの人, 森の奥), three characters are two words.
    // The lexicon also lists adverbs as phrases (こたび). An adverb UniDic splits from its と is
    // one word (ピンと).
    let adverb_with_to = matches!(subrange, [adverb, to]
        if adverb.part_of_speech == POS::Adverb && to.surface_form == "と");
    let short_word = ((jmdict_word && all_content_words) || (listed && adverb_with_to))
        && first.part_of_speech != POS::Determiner;
    // In kana, three characters spell some JMdict expression too often (それに, これは).
    let short_phrase = listed_phrase && phrase.surface_form.chars().any(is_kanji_char);
    let min_chars = if word && phrase.lemma_form.chars().all(is_kanji_char) {
        MIN_CHARS_KANJI_WORD
    } else if kanji_noun_compound || short_word || short_phrase {
        MIN_CHARS_WORD
    } else {
        MIN_CHARS
    };
    if phrase.lemma_form.chars().count() < min_chars {
        return Err(Rejected::TooShort);
    }

    if first.part_of_speech == POS::Postposition
        && ctx.facts[end].te_form
        && ctx.facts.get(end + 1).is_some_and(|f| f.subsidiary)
    {
        return Err(Rejected::VerbChain);
    }
    // お + a verb stem before ください or になる is that verb said politely
    // (お通りください, お帰りになる), not the noun they spell.
    let after = |k: usize| ctx.terms.get(end + k);
    let lemma_after = |k: usize, lemmas: &[&str]| {
        after(k).is_some_and(|t| lemmas.contains(&t.lemma_form.as_str()))
    };
    let polite_verb = first.part_of_speech == POS::Prefix
        && last.part_of_speech == POS::Verb
        && (lemma_after(1, &["ください", "くださる", "下さる", "なさる"])
            || (after(1).is_some_and(|t| t.surface_form == "に")
                && lemma_after(2, &["なる", "成る"])));
    if polite_verb {
        return Err(Rejected::PoliteVerb);
    }
    let phrase_from_stem = || (end + 1..ctx.terms.len()).any(|e| judge(ctx, start + 1, e).is_ok());
    if first.part_of_speech == POS::Prefix && last.part_of_speech == POS::Verb && phrase_from_stem()
    {
        return Err(Rejected::PhraseInside);
    }
    if !listed {
        return Err(Rejected::Unlisted);
    }

    let jmdict_type = jmdict_lexicon::word_type(&phrase.lemma_form)
        .or_else(|| jmdict_lexicon::word_type(&phrase.surface_form));
    if jmdict_type == Some(POS::Expression) {
        let verb_phrase = jmdict_lexicon::is_verb_expression(&phrase.lemma_form)
            || jmdict_lexicon::is_verb_expression(&phrase.surface_form);
        let wanted = if verb_phrase { ctx.options.verb_phrases } else { ctx.options.other_phrases };
        if !wanted {
            return Err(Rejected::Expression);
        }
    }
    phrase.part_of_speech =
        phrase_type(all_nouns, word, last, &ctx.facts[end].ending_type, jmdict_type);
    phrase.auto_skip.grammar = ctx.facts[start..=end].iter().all(|f| f.grammatical)
        && !matches!(phrase.part_of_speech, POS::Verb | POS::Adjective | POS::Adverb);
    let parts: Option<Vec<_>> = subrange.iter().map(|t| t.auto_skip.loan_source()).collect();
    if let Some(source) = parts.and_then(|parts| parts.into_iter().max()) {
        phrase
            .auto_skip
            .set_loan_source(source.max(jmdict_lexicon::loan_source(&phrase.surface_form)));
    }
    phrase.frequencies =
        ctx.manager.build_freq_map(&phrase.lemma_form, &phrase.lemma_reading, phrase.is_kana);
    let hides_parts =
        (all_content_words || listed) && !ctx.facts[start..=end].iter().any(|f| f.rule_citation);
    Ok(Phrase { term: phrase, hides_parts })
}

fn phrase_type(
    all_nouns: bool,
    word: bool,
    last: &Term,
    ending: &Option<POS>,
    jmdict: Option<POS>,
) -> POS {
    match (ending, jmdict) {
        _ if all_nouns => POS::NounExpression,
        // JMdict lists the noun of a suru verb (親孝行 in 親孝行して).
        (_, Some(jmdict)) if last.part_of_speech != POS::SuruVerb => jmdict,
        (Some(ending), _) if word => *ending,
        (None, _) if word && last.part_of_speech != POS::Suffix => last.part_of_speech,
        _ => POS::Expression,
    }
}

fn type_as_last_piece(word: &Word) -> Option<POS> {
    let first = word.tokens.first()?;
    if first.pos1 == UnidicTag::Setsubiji {
        return match first.pos2 {
            // UniDic files すぎ with the na-adjective suffixes, but 飲みすぎ is a noun.
            UnidicTag::Keijoushiteki if first.lexeme == "過ぎ" => Some(POS::Noun),
            UnidicTag::Meishiteki => Some(POS::Noun),
            UnidicTag::Doushiteki => Some(POS::Verb),
            UnidicTag::Keiyoushiteki => Some(POS::Adjective),
            UnidicTag::Keijoushiteki => Some(POS::AdjectivalNoun),
            _ => None,
        };
    }
    let bare_stem = word.tokens.len() == 1
        && first.pos1 == UnidicTag::Doushi
        && first.conjugation_form == UnidicTag::Renyoukei;
    (bare_stem || word.part_of_speech == POS::Number).then_some(POS::Noun)
}
