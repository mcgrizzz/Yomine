use std::{
    collections::HashMap,
    hash::Hash,
};

use time::Time;

use super::GivenReading;
use crate::segmentation::word::POS;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum SourceFileType {
    SRT,
    SSA,
    TXT,
    EPUB,
    Other(String),
}

impl SourceFileType {
    pub fn from_extension(file_path: &str) -> Self {
        if let Some(extension) =
            std::path::Path::new(file_path).extension().and_then(|ext| ext.to_str())
        {
            match extension.to_lowercase().as_str() {
                "srt" => SourceFileType::SRT,
                "ass" | "ssa" => SourceFileType::SSA,
                "txt" => SourceFileType::TXT,
                "epub" => SourceFileType::EPUB,
                other => SourceFileType::Other(other.to_uppercase()),
            }
        } else {
            SourceFileType::Other(String::new())
        }
    }

    pub fn supported_extensions() -> &'static [&'static str] {
        &["srt", "ass", "ssa", "txt", "epub"]
    }

    #[inline]
    pub fn is_supported(&self) -> bool {
        !matches!(self, SourceFileType::Other(_))
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SourceFile {
    pub id: u32,
    pub source: Option<String>,
    pub file_type: SourceFileType,
    pub title: String,
    pub creator: Option<String>,
    pub original_file: String,
    #[serde(default)]
    pub epub_chapters: Option<Vec<usize>>,
    #[serde(default)]
    pub epub_label: Option<String>,
}

impl Default for SourceFile {
    fn default() -> Self {
        Self {
            id: 0,
            source: None,
            file_type: SourceFileType::SRT,
            title: String::new(),
            creator: None,
            original_file: String::new(),
            epub_chapters: None,
            epub_label: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TimeStamp {
    pub start: Time,
    pub end: Time,
}

impl TimeStamp {
    pub fn to_secs(&self) -> (f32, f32) {
        fn secs(t: Time) -> f32 {
            let (h, m, s, ms) = t.as_hms_milli();
            (h as f32) * 3600.0 + (m as f32) * 60.0 + (s as f32) + (ms as f32) / 1000.0
        }

        (secs(self.start), secs(self.end))
    }

    pub fn to_human_readable(&self) -> (String, String) {
        fn fmt_time(t: Time) -> String {
            let (h, m, s, _ms) = t.as_hms_milli();

            if h > 0 {
                format!("{}h {}m {}s", h, m, s)
            } else if m > 0 {
                format!("{}m {}s", m, s)
            } else {
                format!("{}s", s)
            }
        }

        let start_str = fmt_time(self.start);
        let stop_str = fmt_time(self.end);

        (format!("{:<11}", start_str), format!("{:<11}", stop_str))
    }
}

#[derive(Debug, Clone)]
pub struct Sentence {
    pub id: usize,
    pub source_id: u32,
    pub text: String,
    pub readings: Vec<GivenReading>,
    pub text_with_readings: Option<String>,
    pub segments: Vec<(String, POS, usize, usize)>,
    pub timestamp: Option<TimeStamp>,
    pub comprehension: f32,
}

impl Sentence {
    pub fn texts(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.text.as_str()).chain(self.text_with_readings.as_deref())
    }
}

#[derive(serde::Deserialize, Debug, Clone, PartialEq, Eq, Hash)]
pub struct PartOfSpeech {
    pub key: String,
    pub english_name: String,
    pub hint: String,
    pub examples: Vec<String>,
}

impl PartOfSpeech {
    pub fn new(key: String) -> Self {
        PartOfSpeech {
            key: key.clone(),
            english_name: key,
            hint: "".to_string(),
            examples: Vec::new(),
        }
    }

    pub fn is_verb(&self) -> bool {
        return self.key.starts_with("動詞");
    }

    pub fn is_i_adjective(&self) -> bool {
        return self.key.starts_with("形容詞");
    }
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AutoSkip {
    /// An Anki card has this spelling under another reading, and Anki refuses a second note
    /// with the same first field.
    pub spelling_in_anki: bool,
    pub speaker_name: bool,
    pub grammar: bool,
    pub kanji_fragment: bool,
    pub english_loanword: bool,
    pub made_in_japan_loanword: bool,
    pub other_loanword: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LoanSource {
    English,
    MadeInJapan,
    Other,
}

impl AutoSkip {
    pub fn loan_source(&self) -> Option<LoanSource> {
        match (self.english_loanword, self.made_in_japan_loanword, self.other_loanword) {
            (_, _, true) => Some(LoanSource::Other),
            (_, true, _) => Some(LoanSource::MadeInJapan),
            (true, _, _) => Some(LoanSource::English),
            _ => None,
        }
    }

    pub fn set_loan_source(&mut self, source: LoanSource) {
        self.english_loanword = source == LoanSource::English;
        self.made_in_japan_loanword = source == LoanSource::MadeInJapan;
        self.other_loanword = source == LoanSource::Other;
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Term {
    #[serde(default)]
    pub possible_known_match: Option<String>,
    #[serde(default)]
    pub auto_skip: AutoSkip,
    #[serde(skip)]
    pub lexical_family: Option<crate::dictionary::lexical_evidence::LexicalFamily>,
    /// UniDic's 語彙素 for this occurrence, picked in context (かく in 恥をかく is 掻く).
    #[serde(default)]
    pub lexeme: Option<String>,
    pub id: u32,
    pub lemma_form: String,
    pub lemma_reading: String,
    pub surface_form: String,
    pub surface_reading: String,
    pub is_kana: bool,
    pub part_of_speech: POS,
    pub frequencies: HashMap<String, u32>,
    pub full_segment: String,
    pub full_segment_reading: String,
    pub sentence_references: Vec<(usize, usize)>,
    pub comprehension: f32,
    #[serde(default)]
    pub jlpt_level: Option<crate::jlpt::JlptLevel>,
}

impl Term {
    /// Part of speech can't tell: UniDic calls ➡ a noun, and letters like Ａ symbols.
    pub fn is_punctuation(&self) -> bool {
        !self.surface_form.chars().chain(self.surface_reading.chars()).any(char::is_alphanumeric)
    }

    pub fn from_slice(terms: &[Term]) -> Self {
        let full_segment = terms.iter().map(|t| t.full_segment.as_str()).collect::<String>();
        let full_segment_reading =
            terms.iter().map(|t| t.full_segment_reading.as_str()).collect::<String>();
        let surface_form = full_segment.clone();
        let surface_reading = full_segment_reading.clone();
        let lemma_form = surface_form.clone();
        let lemma_reading = surface_reading.clone();
        let is_kana = terms.iter().all(|t| t.is_kana);
        Term {
            possible_known_match: None,
            auto_skip: Default::default(),
            lexical_family: None,
            lexeme: None,
            id: 1,
            surface_form,
            surface_reading,
            lemma_form,
            lemma_reading,
            is_kana,
            part_of_speech: POS::Expression,
            full_segment,
            full_segment_reading,
            frequencies: HashMap::new(),
            sentence_references: Vec::new(),
            comprehension: 0.0,
            jlpt_level: None,
        }
    }
}
