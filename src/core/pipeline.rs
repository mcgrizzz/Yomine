use std::{
    collections::HashSet,
    sync::Arc,
    time::Instant,
};

use wana_kana::ConvertJapanese;

use super::YomineError;

#[derive(Debug, Clone)]
pub struct FilterResult {
    pub terms: Vec<Term>,
    pub anki_filtered: Vec<Term>,
    pub ignore_filtered: Vec<Term>,
}

pub enum AnkiFilter {
    Snapshot(Option<Arc<AnkiState>>),
    KnownLemmas(HashSet<String>),
}
use crate::{
    anki::{
        comprehensibility::calculate_comprehension,
        AnkiState,
    },
    core::{
        text_filter::{
            apply_to_text,
            CompiledFilter,
        },
        LanguageTools,
        Sentence,
        SourceFile,
        Term,
    },
    parser,
    segmentation::tokenizer::extract_words_with,
};

pub async fn process_source_file(
    source_file: &SourceFile,
    language_tools: &LanguageTools,
    text_filters: &[CompiledFilter],
    anki_state: Option<Arc<AnkiState>>,
) -> Result<(Vec<Term>, FilterResult, Vec<Sentence>, f32), YomineError> {
    let sentences =
        parser::read(source_file).map_err(|e| YomineError::FailedToLoadFile(e.to_string()))?;
    println!("Parsed {} sentences", sentences.len());

    process_sentences(sentences, language_tools, text_filters, anki_state).await
}

pub fn filter_text(filters: &[CompiledFilter], sentences: &mut Vec<Sentence>) {
    for sentence in sentences.iter_mut() {
        sentence.text = apply_to_text(filters, &sentence.text, &mut sentence.readings);
        let Some(before) = sentence.read_before.take() else { continue };
        let before = apply_to_text(filters, &before, &mut Vec::new());
        if sentence.text.is_empty() {
            // Without this line the file would hash as one Yomine hasn't seen.
            sentence.text = before;
        } else {
            sentence.read_before = Some(before);
        }
    }
    sentences.retain(|s| !s.text.is_empty());
}

pub async fn process_sentences(
    mut sentences: Vec<Sentence>,
    language_tools: &LanguageTools,
    text_filters: &[CompiledFilter],
    anki_state: Option<Arc<AnkiState>>,
) -> Result<(Vec<Term>, FilterResult, Vec<Sentence>, f32), YomineError> {
    let total_start = Instant::now();

    if !text_filters.is_empty() {
        filter_text(text_filters, &mut sentences);
        for (id, sentence) in sentences.iter_mut().enumerate() {
            sentence.id = id;
        }
    }

    let mut terms = extract_words_with(
        language_tools.tokenizer.new_worker(),
        &mut sentences,
        &language_tools.frequency_manager,
        &language_tools.term_options,
    );

    terms.sort_by(|a, b| {
        a.lemma_form.cmp(&b.lemma_form).then_with(|| a.lemma_reading.cmp(&b.lemma_reading))
    });
    terms.dedup_by(|a, b| {
        a.lemma_form == b.lemma_form
            && a.lemma_reading.to_hiragana() == b.lemma_reading.to_hiragana()
    });
    println!("Extracted {} unique terms", terms.len());

    for term in &mut terms {
        term.jlpt_level =
            language_tools.jlpt.level_for(&term.lemma_form, &term.lemma_reading.to_hiragana());
    }

    let filter_result =
        apply_filters(terms, language_tools, AnkiFilter::Snapshot(anki_state)).await?;

    let mut base_terms = Vec::new();
    base_terms.extend(filter_result.terms.iter().cloned());
    base_terms.extend(filter_result.anki_filtered.iter().cloned());
    base_terms.extend(filter_result.ignore_filtered.iter().cloned());

    let file_comprehension = calculate_comprehension(&mut sentences, &base_terms);

    println!("Overall comprehension: {:.1}%", file_comprehension * 100.0);
    println!("Processing completed ({:.1}s)", total_start.elapsed().as_secs_f32());

    Ok((base_terms, filter_result, sentences, file_comprehension))
}

fn apply_ignore_filter(
    base_terms: Vec<Term>,
    language_tools: &LanguageTools,
) -> Result<(Vec<Term>, Vec<Term>), YomineError> {
    let ignore_list = language_tools
        .ignore_list
        .lock()
        .map_err(|_| YomineError::Custom("Failed to lock ignore list".to_string()))?;

    let (remaining, ignored): (Vec<Term>, Vec<Term>) =
        base_terms.into_iter().partition(|t| !ignore_list.contains(&t.lemma_form));

    Ok((remaining, ignored))
}

pub async fn apply_filters(
    base_terms: Vec<Term>,
    language_tools: &LanguageTools,
    anki_filter: AnkiFilter,
) -> Result<FilterResult, YomineError> {
    let (not_ignored, mut ignore_filtered) = apply_ignore_filter(base_terms, language_tools)?;

    for term in &mut ignore_filtered {
        term.comprehension = 1.0;
    }

    let (unknown_terms, anki_filtered): (Vec<Term>, Vec<Term>) = match anki_filter {
        AnkiFilter::KnownLemmas(known) => not_ignored
            .into_iter()
            .partition(|t| t.possible_known_match.is_some() || !known.contains(&t.lemma_form)),
        AnkiFilter::Snapshot(Some(state)) => state.filter_existing_terms(not_ignored),
        AnkiFilter::Snapshot(None) => (
            not_ignored
                .into_iter()
                .map(|mut term| {
                    term.possible_known_match = None;
                    term.comprehension = 0.0;
                    term
                })
                .collect(),
            Vec::new(),
        ),
    };

    Ok(FilterResult { terms: unknown_terms, anki_filtered, ignore_filtered })
}

pub fn refilter_known(
    base_terms: Vec<Term>,
    shown: &[Term],
    known_lemmas: &HashSet<String>,
    keep: impl Fn(&Term) -> bool,
    state: &AnkiState,
) -> FilterResult {
    let key = |t: &Term| (t.lemma_form.clone(), t.lemma_reading.clone());
    let shown: HashSet<_> = shown.iter().map(key).collect();
    let order: std::collections::HashMap<_, usize> =
        base_terms.iter().enumerate().map(|(i, t)| (key(t), i)).collect();
    let (mut terms, mut candidates, mut ignore_filtered) = (Vec::new(), Vec::new(), Vec::new());
    for term in base_terms {
        if shown.contains(&key(&term)) {
            if keep(&term) {
                terms.push(term);
            } else {
                candidates.push(term);
            }
        } else if known_lemmas.contains(&term.lemma_form) {
            candidates.push(term);
        } else {
            ignore_filtered.push(term);
        }
    }
    let (unknown, anki_filtered) = state.filter_existing_terms(candidates);
    terms.extend(unknown);
    terms.sort_by_key(|t| order.get(&key(t)).copied());
    FilterResult { terms, anki_filtered, ignore_filtered }
}
