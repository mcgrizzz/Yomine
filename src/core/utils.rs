use std::{
    borrow::Cow,
    sync::LazyLock,
};

use jp_deinflector::deinflect;
use regex::Regex;

pub trait NormalizeLongVowel {
    fn normalize_long_vowel(&self) -> Cow<'_, str>;
}

pub trait FilterKana {
    fn filter_kana(&self) -> Cow<'_, str>;
}

static LONG_VOWEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"([おこそとのほもよろごぞどぼぽ])お|([えけせてねへめれげぜでべぺ])え").unwrap()
});

impl NormalizeLongVowel for str {
    fn normalize_long_vowel(&self) -> Cow<'_, str> {
        if self.is_hiragana() {
            let re = &*LONG_VOWEL;

            if re.is_match(self) {
                let replaced = re.replace_all(self, |captures: &regex::Captures| {
                    if let Some(o_row) = captures.get(1) {
                        format!("{}う", o_row.as_str())
                    } else if let Some(e_row) = captures.get(2) {
                        format!("{}い", e_row.as_str())
                    } else {
                        captures[0].to_string()
                    }
                });
                Cow::Owned(replaced.to_string())
            } else {
                Cow::Borrowed(self)
            }
        } else {
            Cow::Borrowed(self)
        }
    }
}

impl NormalizeLongVowel for String {
    fn normalize_long_vowel(&self) -> Cow<'_, str> {
        self.as_str().normalize_long_vowel()
    }
}

impl FilterKana for String {
    fn filter_kana(&self) -> Cow<'_, str> {
        self.as_str().chars().filter(|&c| is_char_kana(c)).collect()
    }
}

pub fn harmonic_frequency(nums: &[u32]) -> Option<u32> {
    let mut sum_of_reciprocals = 0.0;
    let mut count = 0;

    nums.iter().for_each(|num| {
        if num > &0 {
            sum_of_reciprocals += 1.0 / (*num as f32);
            count += 1;
        }
    });

    if count > 0 {
        Some(((count as f32) / sum_of_reciprocals).round() as u32)
    } else {
        None
    }
}

pub fn is_kanji_char(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '々')
}

/// Text-direction marks, zero-width characters and byte-order marks.
pub fn is_invisible_mark(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
}

pub fn normalize_japanese_text(text: &str) -> String {
    text.to_hiragana().normalize_long_vowel().to_string()
}

pub fn normalize_reading(surface: &str, reading: &str) -> String {
    if surface.is_katakana() {
        reading.to_katakana()
    } else {
        reading.to_hiragana()
    }
}

pub fn text_matches_search(text: &str, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }

    let normalized_text = normalize_japanese_text(text);
    let normalized_query = normalize_japanese_text(query);

    if normalized_text.contains(&normalized_query) {
        return true;
    }

    let text_lower = text.to_lowercase();
    let query_lower = query.to_lowercase();

    text_lower.contains(&query_lower)
}

use serde::{
    Deserialize,
    Deserializer,
};
use wana_kana::{
    utils::is_char_kana,
    ConvertJapanese,
    IsJapaneseStr,
};

fn kana_suffix_length(word: &str) -> usize {
    word.chars().rev().take_while(|&c| is_char_kana(c)).count()
}

fn kanji_mapping(word: &str, reading: &str) -> (String, String) {
    let suffix_len = kana_suffix_length(word);

    let word_char_count = word.chars().count();
    let base_len = word_char_count.saturating_sub(suffix_len);
    let base: String = word.chars().take(base_len).collect();

    let reading_char_count = reading.chars().count();
    let base_reading_len = reading_char_count.saturating_sub(suffix_len);
    let base_reading: String = reading.chars().take(base_reading_len).collect();

    (base, base_reading)
}

pub fn pairwise_deinflection(word: &str, reading: &str) -> Vec<(String, String)> {
    let mut results = vec![(word.to_string(), reading.to_string())];
    // jp-deinflector's suffix scan steps byte indices by 3 and panics on any
    // char that isn't 3 UTF-8 bytes (ASCII "-", 4-byte kanji, emoji).
    if !word.chars().all(|c| c.len_utf8() == 3) {
        return results;
    }

    let deinflections = deinflect(word);

    if deinflections.is_empty() {
        return results;
    }

    let (base, base_reading) = kanji_mapping(word, reading);

    for deinflected_word in deinflections {
        let adjusted_reading = deinflected_word.replacen(&base, &base_reading, 1);
        results.push((deinflected_word, adjusted_reading));
    }

    results
}

pub fn deserialize_number_or_numeric_string<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;

    match value {
        serde_json::Value::Number(num) => {
            if let Some(n) = num.as_u64() {
                if n <= (u32::MAX as u64) {
                    Ok(n as u32)
                } else {
                    Err(serde::de::Error::custom(format!("number {} is too large for u32", n)))
                }
            } else {
                Err(serde::de::Error::custom("number cannot be converted to u32"))
            }
        }
        serde_json::Value::String(s) => match s.parse::<u32>() {
            Ok(num) => Ok(num),
            Err(_) => {
                Err(serde::de::Error::custom(format!("string '{}' is not a valid number", s)))
            }
        },
        _ => Err(serde::de::Error::custom(format!(
            "expected a number or numeric string, got: {}",
            value
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The UI's search runs the same cases, in `src-tauri/ui/tests/table.test.ts`.
    #[test]
    fn searches_normalize_like_the_ui() {
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/normalize.json")).unwrap();
        for case in cases["japanese"].as_array().unwrap() {
            assert_eq!(
                normalize_japanese_text(case[0].as_str().unwrap()),
                case[1].as_str().unwrap()
            );
        }
    }

    #[test]
    fn test_pairwise_deinflection_non_japanese_bytes() {
        for (word, reading) in [("-（御", "-（ご"), ("𠮟った", "しかった")] {
            let result = pairwise_deinflection(word, reading);
            assert_eq!(result, vec![(word.to_string(), reading.to_string())]);
        }
    }

    #[test]
    fn test_pairwise_deinflection_comprehensive() {
        let word = "行った";
        let reading = "いった";
        let result = pairwise_deinflection(word, reading);
        let expected = vec![
            ("行った".to_string(), "いった".to_string()),
            ("行く".to_string(), "いく".to_string()),
            ("行う".to_string(), "いう".to_string()),
            ("行つ".to_string(), "いつ".to_string()),
            ("行る".to_string(), "いる".to_string()),
            ("行っる".to_string(), "いっる".to_string()),
        ];
        assert_eq!(result, expected, "Irregular verb deinflection failed");

        let word = "読ませられる";
        let reading = "よませられる";
        let result = pairwise_deinflection(word, reading);
        let expected = vec![
            ("読ませられる".to_string(), "よませられる".to_string()),
            ("読まする".to_string(), "よまする".to_string()),
            ("読ませる".to_string(), "よませる".to_string()),
            ("読ませらる".to_string(), "よませらる".to_string()),
            ("読む".to_string(), "よむ".to_string()),
            ("読ます".to_string(), "よます".to_string()),
        ];
        assert_eq!(result, expected, "Causative/passive verb deinflection failed");

        let word = "思いました";
        let reading = "おもいました";
        let result = pairwise_deinflection(word, reading);
        let expected = vec![
            ("思いました".to_string(), "おもいました".to_string()),
            ("思う".to_string(), "おもう".to_string()),
            ("思いる".to_string(), "おもいる".to_string()),
            ("思います".to_string(), "おもいます".to_string()),
            ("思いまする".to_string(), "おもいまする".to_string()),
            ("思いましる".to_string(), "おもいましる".to_string()),
        ];
        assert_eq!(result, expected, "Polite verb form deinflection failed");
    }

    #[test]
    fn test_pairwise_deinflection_adjective_forms() {
        let test_cases = vec![
            ("近く", "ちかく", "近い", "ちかい"),
            ("高く", "たかく", "高い", "たかい"),
            ("早く", "はやく", "早い", "はやい"),
            ("美しく", "うつくしく", "美しい", "うつくしい"),
        ];

        for (inflected, inflected_reading, base, base_reading) in test_cases {
            let result = pairwise_deinflection(inflected, inflected_reading);

            let contains_base_form = result.iter().any(|(w, r)| w == base && r == base_reading);
            assert!(contains_base_form,
                "Expected to find base adjective form '{}' with reading '{}' in deinflection results for '{}': {:?}", 
                base, base_reading, inflected, result);

            let contains_original =
                result.iter().any(|(w, r)| w == inflected && r == inflected_reading);
            assert!(
                contains_original,
                "Expected to find original form '{}' with reading '{}' in results: {:?}",
                inflected, inflected_reading, result
            );
        }
    }
}
