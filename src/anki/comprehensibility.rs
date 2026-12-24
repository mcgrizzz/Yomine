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

/// Sets each sentence's comprehension and returns the file's, their average. Sentences without
/// words are left out of it.
pub fn calculate_comprehension(sentences: &mut [Sentence], terms: &[Term]) -> f32 {
    let words: Vec<&Term> = terms.iter().filter(|t| !t.is_punctuation()).collect();
    let mut with_words = Vec::new();

    for sentence in sentences {
        let scores: Vec<f32> = words
            .iter()
            .filter(|t| t.sentence_references.iter().any(|(sid, _)| *sid == sentence.id))
            .map(|t| t.comprehension)
            .collect();
        sentence.comprehension = average(&scores);
        if !scores.is_empty() {
            with_words.push(sentence.comprehension);
        }
    }

    average(&with_words)
}

fn average(values: &[f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    values.iter().sum::<f32>() / values.len() as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        dictionary::{
            frequency_manager::FrequencyManager,
            token_dictionary::DictType,
        },
        segmentation::tokenizer::{
            extract_words,
            init_vibrato,
        },
    };

    #[test]
    fn punctuation_does_not_lower_comprehension() {
        let tokenizer = init_vibrato(&DictType::Unidic, None).expect("UniDic must be available");
        let mut sentences: Vec<Sentence> = ["犬が走る。➡", "♪～", "５０％、α波。"]
            .iter()
            .enumerate()
            .map(|(id, text)| Sentence {
                id,
                source_id: 0,
                text: text.to_string(),
                readings: Vec::new(),
                text_with_readings: None,
                segments: Vec::new(),
                timestamp: None,
                comprehension: 0.0,
            })
            .collect();
        let manager = FrequencyManager::from_dictionaries(Vec::new());
        let mut terms = extract_words(tokenizer.new_worker(), &mut sentences, &manager);
        for term in &mut terms {
            let known = ["犬", "が", "走る"].contains(&term.surface_form.as_str());
            term.comprehension = if known { 1.0 } else { 0.0 };
        }

        let file = calculate_comprehension(&mut sentences, &terms);

        assert_eq!(sentences[0].comprehension, 1.0);
        assert_eq!(file, 0.5, "a line of only marks doesn't count");
        let words: Vec<&str> =
            terms.iter().filter(|t| !t.is_punctuation()).map(|t| t.surface_form.as_str()).collect();
        assert_eq!(words, ["犬", "が", "走る", "％", "α", "波"]);
    }
}
