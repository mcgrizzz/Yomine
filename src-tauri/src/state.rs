use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{
        atomic::AtomicBool,
        Arc,
    },
};

use yomine::{
    anki::AnkiState,
    core::{
        models::{
            Sentence,
            SourceFile,
            Term,
        },
        settings::SettingsData,
        LanguageTools,
    },
    media::subtitles::SubtitleChoice,
    tools::analysis::FrequencyAnalysisResult,
};

use crate::{
    dto::KnowledgeSummaryDto,
    events::ErrorPayload,
};

pub const KNOWLEDGE_SUMMARY_CACHE: &str = "knowledge_summary_cache.json";

#[derive(Default)]
pub struct FileData {
    pub revision: Arc<()>,
    pub source_file: Option<SourceFile>,
    pub terms: Vec<Term>,
    pub base_terms: Vec<Term>,
    pub anki_known_lemmas: HashSet<String>,
    pub ignored_count: usize,
    pub sentences: Vec<Sentence>,
    pub file_comprehension: f32,
    pub asbplayer_media_id: Option<String>,
    pub asbplayer_subtitle_file: Option<String>,
    pub local_video: Option<PathBuf>,
    pub subtitle_tracks: Vec<SubtitleChoice>,
    pub subtitle_track: Option<String>,
}

pub struct AppState {
    pub input_revision: Arc<()>,
    pub dictionary_refresh_pending: Option<Arc<()>>,
    pub language_tools: Option<LanguageTools>,
    pub settings: SettingsData,
    pub startup_error: Option<ErrorPayload>,
    pub file: FileData,
    pub parked_file: Option<FileData>,
    pub analysis_cancel: Arc<AtomicBool>,
    pub last_analysis: Option<FrequencyAnalysisResult>,
    pub knowledge_dirty: Arc<AtomicBool>,
    pub knowledge_summary: Option<KnowledgeSummaryDto>,
    pub horizon_revision: Arc<()>,
    pub recommended_catalog: Vec<crate::recommended::RecommendedEntry>,
    pub known_entry_keys: Option<HashSet<String>>,
    cached_anki_state: Option<Arc<AnkiState>>,
}

impl AppState {
    pub fn new(settings: SettingsData) -> Self {
        let input_revision = Arc::new(());
        Self {
            horizon_revision: input_revision.clone(),
            input_revision,
            dictionary_refresh_pending: None,
            language_tools: None,
            settings,
            startup_error: None,
            file: FileData::default(),
            parked_file: None,
            analysis_cancel: Arc::new(AtomicBool::new(false)),
            last_analysis: None,
            knowledge_dirty: Arc::new(AtomicBool::new(true)),
            knowledge_summary: {
                let cached: KnowledgeSummaryDto =
                    yomine::persistence::load_json_or_default(KNOWLEDGE_SUMMARY_CACHE);
                (!cached.jlpt.is_empty() || !cached.frequency.is_empty()).then_some(cached)
            },
            recommended_catalog: Vec::new(),
            known_entry_keys: None,
            cached_anki_state: None,
        }
    }

    pub fn anki_state(&mut self) -> Option<Arc<AnkiState>> {
        if self.cached_anki_state.is_none() {
            let tools = self.language_tools.as_ref()?;
            self.cached_anki_state =
                AnkiState::from_cache(tools.frequency_manager.clone(), tools.known_interval)
                    .map(Arc::new);
        }
        self.cached_anki_state.clone()
    }

    pub fn set_anki_state(&mut self, state: Arc<AnkiState>) {
        self.cached_anki_state = Some(state);
        self.known_entry_keys = None;
    }

    pub fn invalidate_anki_cache(&mut self) {
        self.input_revision = Arc::new(());
        self.cached_anki_state = None;
        self.known_entry_keys = None;
    }

    pub fn file_update_is_current(&self, file: &Arc<()>, inputs: &Arc<()>) -> bool {
        Arc::ptr_eq(&self.file.revision, file) && Arc::ptr_eq(&self.input_revision, inputs)
    }

    pub fn invalidate_dictionary_evidence(&mut self) {
        self.invalidate_anki_cache();
        self.dictionary_refresh_pending = Some(self.input_revision.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictionary_refresh_cannot_overwrite_a_new_file_or_newer_settings() {
        let mut state = AppState::new(SettingsData::default());
        let file = state.file.revision.clone();
        let inputs = state.input_revision.clone();
        assert!(state.file_update_is_current(&file, &inputs));

        state.file = FileData::default();
        assert!(!state.file_update_is_current(&file, &inputs));
        let file = state.file.revision.clone();
        assert!(state.file_update_is_current(&file, &inputs));

        state.invalidate_anki_cache();
        assert!(!state.file_update_is_current(&file, &inputs));
    }

    #[test]
    fn later_dictionary_changes_supersede_pending_refreshes() {
        let mut state = AppState::new(SettingsData::default());
        state.invalidate_dictionary_evidence();
        let first = state.input_revision.clone();
        let file = state.file.revision.clone();
        state.invalidate_dictionary_evidence();
        assert!(!state.file_update_is_current(&file, &first));
        assert!(Arc::ptr_eq(
            state.dictionary_refresh_pending.as_ref().unwrap(),
            &state.input_revision,
        ));

        state.invalidate_anki_cache();
        assert!(!Arc::ptr_eq(
            state.dictionary_refresh_pending.as_ref().unwrap(),
            &state.input_revision,
        ));
    }
}
