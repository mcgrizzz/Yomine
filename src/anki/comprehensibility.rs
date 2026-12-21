use crate::core::{
    Sentence,
    Term,
};

pub fn comp_term(interval: Option<f32>, known_interval: u32) -> f32 {
    match interval {
        None => 0.0,
        Some(days) => {
            let ratio = (days + 1.0) / (known_interval as f32 + 1.0);
            if ratio >= 1.0 {
                1.0
            } else {
                (days + 1.0).ln() / (known_interval as f32 + 1.0).ln()
            }
        }
    }
}

pub fn calculate_sentence_comprehension(sentence: &mut Sentence, terms: &[Term]) {
    let sentence_terms: Vec<&Term> = terms
        .iter()
        .filter(|t| t.sentence_references.iter().any(|(sid, _)| *sid == sentence.id))
        .collect();

    if sentence_terms.is_empty() {
        sentence.comprehension = 0.0;
        return;
    }

    let sum: f32 = sentence_terms.iter().map(|t| t.comprehension).sum();
    sentence.comprehension = sum / sentence_terms.len() as f32;
}
