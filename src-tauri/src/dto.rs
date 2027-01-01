use std::collections::{
    HashMap,
    HashSet,
};

use serde::{
    Deserialize,
    Serialize,
};
use yomine::{
    core::models::{
        Sentence,
        SourceFile,
        Term,
    },
    segmentation::word::POS,
    tools::knowledge_summary::{
        BandStats,
        KnowledgeSummary,
    },
};

#[derive(Serialize, Clone)]
pub struct MinedStateDto {
    pub mined_terms: Vec<String>,
    pub mined_sentences: Vec<String>,
    pub collection: String,
}

#[derive(Serialize)]
pub struct DefaultEntryDto {
    pub index: Option<usize>,
    pub matched: Option<String>,
}

#[derive(Serialize, Clone, PartialEq)]
pub struct YomitanStatusDto {
    pub reachable: bool,
    pub version: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct CardFormatDto {
    pub name: String,
    pub deck: String,
    pub model: String,
}

#[derive(Serialize, Clone)]
pub struct FilterPresetDto {
    pub id: String,
    pub label: String,
    pub description: String,
}

#[derive(Serialize, Clone)]
pub struct DefinitionEntryDto {
    pub index: usize,
    pub expression: String,
    pub reading: String,
    pub key: String,
    pub known: bool,
    pub furigana_html: String,
    pub frequencies_html: String,
    pub glossary_html: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct SegmentDto {
    pub surface: String,
    pub reading: String,
    pub pos: POS,
    pub start: usize,
    pub end: usize,
    pub reading_given: bool,
    pub knowledge: Option<SegmentKnowledge>,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[serde(rename_all = "lowercase")]
pub enum SegmentKnowledge {
    Unknown,
    New,
    Young,
    Mature,
}

impl SegmentKnowledge {
    fn classify(in_anki: bool, comprehension: f32) -> Self {
        match (in_anki, comprehension) {
            (true, c) if c >= 1.0 => Self::Mature,
            (true, c) if c <= 0.0 => Self::New,
            (true, _) => Self::Young,
            (false, c) if c >= 1.0 => Self::Mature,
            (false, _) => Self::Unknown,
        }
    }
}

pub type TermSpan = (usize, usize, SegmentKnowledge);

pub fn term_spans_by_sentence(
    terms: &[Term],
    anki_lemmas: &HashSet<String>,
) -> HashMap<usize, Vec<TermSpan>> {
    let mut map: HashMap<usize, Vec<TermSpan>> = HashMap::new();
    for term in terms.iter().filter(|t| !t.is_punctuation()) {
        let knowledge = SegmentKnowledge::classify(
            term.possible_known_match.is_none() && anki_lemmas.contains(&term.lemma_form),
            term.comprehension,
        );
        let len = match term.part_of_speech {
            POS::Expression | POS::NounExpression => term.full_segment.len(),
            _ => term.surface_form.len(),
        };
        for (sentence_id, start) in &term.sentence_references {
            map.entry(*sentence_id).or_default().push((*start, start + len, knowledge));
        }
    }
    map
}

#[derive(Serialize, Deserialize, Clone)]
pub struct TimeStampDto {
    pub start_secs: f32,
    pub end_secs: f32,
    pub start_label: String,
    pub end_label: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct SentenceDto {
    pub id: usize,
    pub source_id: u32,
    pub text: String,
    pub text_with_readings: Option<String>,
    pub segments: Vec<SegmentDto>,
    pub timestamp: Option<TimeStampDto>,
    pub comprehension: f32,
}

impl SentenceDto {
    pub fn from_sentence(s: &Sentence, term_spans: &[TermSpan]) -> Self {
        let text = &s.text;
        let segments = s
            .segments
            .iter()
            .map(|(reading, pos, start, end)| SegmentDto {
                surface: text[*start..*end].to_string(),
                reading: reading.clone(),
                pos: *pos,
                start: *start,
                end: *end,
                reading_given: s
                    .readings
                    .iter()
                    .any(|given| given.start < *end && given.end > *start),
                knowledge: term_spans
                    .iter()
                    .filter(|(ts, te, _)| ts < end && te > start)
                    .map(|(_, _, k)| *k)
                    .min(),
            })
            .collect();

        let timestamp = s.timestamp.as_ref().map(|ts| {
            let (start_secs, end_secs) = ts.to_secs();
            let (start_label, end_label) = ts.to_human_readable();
            TimeStampDto { start_secs, end_secs, start_label, end_label }
        });

        Self {
            id: s.id,
            source_id: s.source_id,
            text: s.text.clone(),
            text_with_readings: s.text_with_readings.clone(),
            segments,
            timestamp,
            comprehension: s.comprehension,
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct FileLoadResult {
    pub source_file: SourceFile,
    pub terms: Vec<Term>,
    pub sentences: Vec<SentenceDto>,
    pub file_comprehension: f32,
    pub anki_filter_active: bool,
    pub total_terms: usize,
    pub ignored_terms: usize,
    pub batch_source: crate::batches::BatchSource,
    pub local_video: Option<String>,
    pub subtitle_tracks: Vec<yomine::media::subtitles::SubtitleChoice>,
    pub subtitle_track: Option<String>,
    #[serde(default)]
    pub mined_before: Option<yomine::anki::mined::MinedBefore>,
    /// The browser video this file was opened from, while it's open as that.
    pub asbplayer_media_id: Option<String>,
    pub asbplayer_subtitle_file: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct IgnoreFileView {
    pub path: String,
    pub enabled: bool,
    pub exists: bool,
    pub term_count: usize,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct IgnoreListView {
    pub terms: Vec<String>,
    pub files: Vec<IgnoreFileView>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct PosInfo {
    pub key: String,
    pub display_name: String,
}

impl PosInfo {
    pub fn from_pos(pos: POS) -> Self {
        Self { key: pos.as_key().to_string(), display_name: pos.display_name().to_string() }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct DictionaryStateDto {
    pub name: String,
    pub weight: f32,
    pub enabled: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct AnalysisProgressDto {
    pub total_files: usize,
    pub current_file: usize,
    pub message: String,
    pub total_bytes: u64,
    pub bytes_processed: u64,
    pub eta_secs: Option<f32>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct AnalysisPreviewEntry {
    pub term: String,
    pub reading: Option<String>,
    pub frequency: u32,
    pub count: u32,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct AnalysisPreview {
    pub entries: Vec<AnalysisPreviewEntry>,
    pub bottom: Vec<AnalysisPreviewEntry>,
    pub total: usize,
}

#[derive(Serialize, Clone)]
pub struct ProfileDto {
    pub slug: String,
    pub display_name: String,
    pub active: bool,
}

#[derive(Serialize, Clone)]
pub struct ProfileListDto {
    pub profiles: Vec<ProfileDto>,
}

#[derive(Serialize, Clone)]
pub struct ProfileMutationDto {
    pub requires_relaunch: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct SetupStatus {
    pub tools_loaded: bool,
    pub anki_connected: bool,
    pub has_field_mapping: bool,
    pub has_frequency_dict: bool,
    pub frequency_dict_count: usize,
    pub media_ready: bool,
    pub yomitan_connected: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct JlptBand {
    pub level: String,
    pub stats: BandStats,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct FrequencyBand {
    pub label: String,
    pub stats: BandStats,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct KnowledgeSummaryDto {
    pub jlpt: Vec<JlptBand>,
    pub frequency: Vec<FrequencyBand>,
    #[serde(default)]
    pub horizon: Option<u32>,
}

impl KnowledgeSummaryDto {
    pub fn from_summary(s: KnowledgeSummary) -> Self {
        Self {
            jlpt: s
                .jlpt
                .into_iter()
                .map(|(level, stats)| JlptBand { level: level.label().to_string(), stats })
                .collect(),
            frequency: s
                .frequency
                .into_iter()
                .map(|(label, stats)| FrequencyBand { label, stats })
                .collect(),
            horizon: s.horizon,
        }
    }
}

#[derive(Serialize, Clone)]
pub struct RecommendedDictionaryDto {
    pub name: String,
    pub title: String,
    pub description: String,
    pub installed_revision: Option<String>,
    pub latest_revision: Option<String>,
    pub status: String,
}

#[derive(Serialize, Clone)]
pub struct QueuedVideoDto {
    pub path: String,
    pub show: Option<String>,
    pub episode: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct EpubPartDto {
    pub id: usize,
    pub char_count: usize,
    pub seen: bool,
}

#[derive(Serialize, Clone)]
pub struct EpubChapterDto {
    pub title: String,
    pub char_count: usize,
    pub parts: Vec<EpubPartDto>,
}

#[derive(Serialize, Clone)]
pub struct EpubBookDto {
    pub title: String,
    pub chapters: Vec<EpubChapterDto>,
}

#[derive(Serialize, Clone)]
pub struct SubtitleTrackDto {
    pub track_number: u32,
    pub file_name: String,
}

#[derive(Serialize, Clone)]
pub struct BoundMediaDto {
    pub id: String,
    pub media_type: String,
    pub title: Option<String>,
    pub favicon_url: Option<String>,
    pub loaded_subtitles: Vec<SubtitleTrackDto>,
    pub active: bool,
}

impl From<yomine::websocket::BoundMedia> for BoundMediaDto {
    fn from(m: yomine::websocket::BoundMedia) -> Self {
        Self {
            id: m.id,
            media_type: m.media_type,
            title: m.title,
            favicon_url: m.favicon_url,
            loaded_subtitles: m
                .loaded_subtitles
                .into_iter()
                .map(|t| SubtitleTrackDto { track_number: t.track_number, file_name: t.file_name })
                .collect(),
            active: m.active,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn term(surface: &str, pos: POS, comprehension: f32, start: usize) -> Term {
        Term {
            possible_known_match: None,
            auto_skip: Default::default(),
            lexical_family: None,
            lexeme: None,
            id: 1,
            lemma_form: surface.to_string(),
            lemma_reading: String::new(),
            surface_form: surface.to_string(),
            surface_reading: String::new(),
            is_kana: false,
            part_of_speech: pos,
            frequencies: HashMap::new(),
            full_segment: surface.to_string(),
            full_segment_reading: String::new(),
            sentence_references: vec![(1, start)],
            comprehension,
            jlpt_level: None,
        }
    }

    #[test]
    fn segment_knowledge_from_term_spans() {
        use SegmentKnowledge::*;

        let sentence = Sentence {
            id: 1,
            source_id: 3,
            text: "気になる人がよく来る".to_string(),
            readings: Vec::new(),
            text_with_readings: None,
            segments: vec![
                ("キ".to_string(), POS::Noun, 0, 3),
                ("ニ".to_string(), POS::Postposition, 3, 6),
                ("ナル".to_string(), POS::Verb, 6, 12),
                ("ヒト".to_string(), POS::Noun, 12, 15),
                ("ガ".to_string(), POS::Postposition, 15, 18),
                ("ヨク".to_string(), POS::Adverb, 18, 24),
                ("クル".to_string(), POS::Verb, 24, 30),
            ],
            timestamp: None,
            comprehension: 0.0,
        };
        let terms = vec![
            term("気になる", POS::Expression, 0.2, 0),
            term("気", POS::Noun, 1.0, 0),
            term("人", POS::Noun, 0.0, 12),
            term("よく", POS::Adverb, 1.0, 18),
            term("来る", POS::Verb, 0.4, 24),
        ];
        let anki: HashSet<String> = ["気", "人", "来る"].iter().map(|s| s.to_string()).collect();

        let spans = term_spans_by_sentence(&terms, &anki);
        let dto = SentenceDto::from_sentence(&sentence, &spans[&1]);

        let knowledge: Vec<Option<SegmentKnowledge>> =
            dto.segments.iter().map(|s| s.knowledge).collect();
        assert_eq!(
            knowledge,
            vec![
                Some(Unknown),
                Some(Unknown),
                Some(Unknown),
                Some(New),
                None,
                Some(Mature),
                Some(Young),
            ]
        );
    }
    #[test]
    fn a_possible_match_is_not_colored_as_known_by_a_shared_lemma() {
        let mut possible = term("はし", POS::Noun, 0.0, 0);
        possible.possible_known_match = Some("橋".to_string());
        let spans = term_spans_by_sentence(&[possible], &HashSet::from(["はし".to_string()]));
        assert_eq!(spans[&1], vec![(0, 6, SegmentKnowledge::Unknown)]);
    }
}
