use regex::Regex;

use super::{
    settings::SettingsData,
    GivenReading,
};

pub struct FilterPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub pattern: &'static str,
}

pub fn presets() -> &'static [FilterPreset] {
    &[
        FilterPreset {
            id: "parentheses",
            label: "Remove （…） text",
            description:
                "Speaker names and sound descriptions like （田中） or （ スマホ の 着信音 ）",
            pattern: r"[（(][^（）()]*[）)]",
        },
        FilterPreset {
            id: "lyric-lines",
            label: "Drop ♪ lyric lines",
            description: "Drops lines containing the song markers ♪ ♫ ♬",
            pattern: r"^.*[♪♫♬].*$",
        },
        FilterPreset {
            id: "lenticular",
            label: "Remove 【…】 text",
            description: "On-screen text and announcements like 【次回予告】",
            pattern: r"【[^【】]*】",
        },
        FilterPreset {
            id: "angle",
            label: "Remove 《…》 text",
            description: "Off-screen narration or radio-voice markers in some sources",
            pattern: r"《[^《》]*》",
        },
    ]
}

pub struct CompiledFilter {
    regex: Regex,
    replacement: String,
}

impl CompiledFilter {
    pub fn new(pattern: &str, replacement: &str) -> Result<Self, regex::Error> {
        Ok(Self { regex: Regex::new(pattern)?, replacement: replacement.to_string() })
    }
}

pub fn compile_filters(settings: &SettingsData) -> Vec<CompiledFilter> {
    let mut filters = Vec::new();
    for preset in presets() {
        if settings.text_filter_presets.get(preset.id).copied().unwrap_or(false) {
            filters
                .push(CompiledFilter::new(preset.pattern, "").expect("preset patterns are valid"));
        }
    }
    for rule in &settings.text_filters {
        if !rule.enabled {
            continue;
        }
        match CompiledFilter::new(&rule.pattern, &rule.replacement) {
            Ok(filter) => filters.push(filter),
            Err(e) => eprintln!("Skipping invalid text filter \"{}\": {}", rule.pattern, e),
        }
    }
    filters
}

/// Readings move with the text around them. One whose word a filter rewrote no longer applies.
pub fn apply_to_text(
    filters: &[CompiledFilter],
    text: &str,
    readings: &mut Vec<GivenReading>,
) -> String {
    let mut text = text.to_string();
    for filter in filters {
        let mut out = String::with_capacity(text.len());
        let mut last = 0;
        let mut edits = Vec::new();
        for found in filter.regex.captures_iter(&text) {
            let edited = found.get(0).expect("whole match").range();
            out.push_str(&text[last..edited.start]);
            last = edited.end;
            let written_at = out.len();
            found.expand(&filter.replacement, &mut out);
            edits.push((edited, out.len() - written_at));
        }
        out.push_str(&text[last..]);
        text = out;
        readings.retain_mut(|reading| {
            let mut start = reading.start;
            for (edited, written) in &edits {
                if edited.end <= reading.start {
                    start = start + written - edited.len();
                } else if edited.start < reading.end {
                    return false;
                }
            }
            reading.end = reading.end - reading.start + start;
            reading.start = start;
            true
        });
    }
    let lead = text.len() - text.trim_start().len();
    for reading in readings {
        reading.start -= lead;
        reading.end -= lead;
    }
    text.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::settings::TextFilterSetting;

    fn preset_only(id: &str) -> Vec<CompiledFilter> {
        let mut settings = SettingsData::default();
        settings.text_filter_presets.insert(id.to_string(), true);
        compile_filters(&settings)
    }

    #[test]
    fn all_preset_patterns_compile() {
        for preset in presets() {
            assert!(Regex::new(preset.pattern).is_ok(), "preset {} is invalid", preset.id);
        }
    }

    #[test]
    fn parentheses_preset_strips_names_and_drops_sfx_lines() {
        let filters = preset_only("parentheses");
        assert_eq!(apply_to_text(&filters, "（田中）こんにちは", &mut Vec::new()), "こんにちは");
        assert_eq!(apply_to_text(&filters, "（ スマホ の 着信音 ）", &mut Vec::new()), "");
        assert_eq!(apply_to_text(&filters, "(山田)おはよう", &mut Vec::new()), "おはよう");
        assert_eq!(apply_to_text(&filters, "括弧なしの文", &mut Vec::new()), "括弧なしの文");
    }

    #[test]
    fn lyric_preset_drops_marked_lines_only() {
        let filters = preset_only("lyric-lines");
        assert_eq!(apply_to_text(&filters, "♪ 夢の中へ", &mut Vec::new()), "");
        assert_eq!(apply_to_text(&filters, "普通のセリフ", &mut Vec::new()), "普通のセリフ");
    }

    #[test]
    fn bracket_presets_strip_their_pair() {
        assert_eq!(
            apply_to_text(&preset_only("lenticular"), "【次回予告】続きへ", &mut Vec::new()),
            "続きへ"
        );
        assert_eq!(
            apply_to_text(&preset_only("angle"), "《ラジオ》ニュースです", &mut Vec::new()),
            "ニュースです"
        );
    }

    #[test]
    fn custom_rules_apply_in_order_with_replacement() {
        let settings = SettingsData {
            text_filters: vec![
                TextFilterSetting {
                    pattern: "〜".into(), replacement: "ー".into(), enabled: true
                },
                TextFilterSetting { pattern: "A".into(), replacement: "".into(), enabled: false },
            ],
            ..Default::default()
        };
        let filters = compile_filters(&settings);
        assert_eq!(filters.len(), 1);
        assert_eq!(apply_to_text(&filters, "そ〜だA", &mut Vec::new()), "そーだA");
    }

    #[test]
    fn invalid_custom_pattern_is_skipped() {
        let settings = SettingsData {
            text_filters: vec![TextFilterSetting {
                pattern: "[unclosed".into(),
                replacement: "".into(),
                enabled: true,
            }],
            ..Default::default()
        };
        assert!(compile_filters(&settings).is_empty());
    }

    #[test]
    fn readings_move_with_the_text() {
        let filters = vec![
            CompiledFilter::new(r"（[^（）]*）", "").unwrap(),
            CompiledFilter::new("俺", "おれ").unwrap(),
        ];
        let text = "（田中） 俺の家と俺";
        let given = |word: &str, reading: &str| {
            let start = text.find(word).unwrap();
            GivenReading { start, end: start + word.len(), reading: reading.into(), exact: true }
        };
        let mut readings = vec![given("俺", "オレ"), given("家", "うち")];
        let out = apply_to_text(&filters, text, &mut readings);
        assert_eq!(out, "おれの家とおれ");
        assert_eq!(readings.len(), 1);
        assert_eq!(&out[readings[0].start..readings[0].end], "家");
    }
}
