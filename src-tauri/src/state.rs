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
        pipeline::FilterResult,
        settings::SettingsData,
        LanguageTools,
    },
    media::subtitles::SubtitleChoice,
    tools::analysis::FrequencyAnalysisResult,
};

use crate::{
    commands::file::subtitle_stem,
    dto::KnowledgeSummaryDto,
    events::ErrorPayload,
};

pub const KNOWLEDGE_SUMMARY_CACHE: &str = "knowledge_summary_cache.json";

#[derive(Clone)]
pub struct BrowserVideo {
    pub media_id: String,
    pub subtitle_file: Option<String>,
    pub tracks: Option<Vec<u32>>,
    pub srt: String,
}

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
    pub browser: Option<BrowserVideo>,
    pub local_video: Option<PathBuf>,
    pub subtitle_tracks: Vec<SubtitleChoice>,
    pub subtitle_track: Option<String>,
}

impl FileData {
    pub fn read(
        source_file: SourceFile,
        base_terms: Vec<Term>,
        filtered: FilterResult,
        sentences: Vec<Sentence>,
        file_comprehension: f32,
    ) -> Self {
        Self {
            source_file: Some(source_file),
            terms: filtered.terms,
            base_terms,
            anki_known_lemmas: filtered.anki_filtered.into_iter().map(|t| t.lemma_form).collect(),
            ignored_count: filtered.ignore_filtered.len(),
            sentences,
            file_comprehension,
            ..Self::default()
        }
    }

    pub fn media_id(&self) -> Option<&str> {
        self.browser.as_ref().map(|b| b.media_id.as_str())
    }
}

/// A file being read, which may replace the open one only while nothing it gives way to happened.
pub struct Loading {
    kind: LoadKind,
    opens: u64,
    installs: u64,
}

#[derive(Clone, Copy)]
pub enum LoadKind {
    /// The user's: only a later open or Close stops it.
    Open,
    /// Following asbplayer: anything the user opened or closed since stops it.
    Follow,
    /// The open file read again: any other file in its place stops it.
    Reload,
}

pub const SUPERSEDED: &str = "Another file was opened or closed meanwhile";

pub struct AppState {
    pub input_revision: Arc<()>,
    pub dictionary_refresh_pending: Option<Arc<()>>,
    pub language_tools: Option<LanguageTools>,
    pub settings: SettingsData,
    pub startup_error: Option<ErrorPayload>,
    pub file: FileData,
    opens: u64,
    installs: u64,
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
            opens: 0,
            installs: 0,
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

    pub fn start_loading(&mut self, kind: LoadKind) -> Loading {
        if let LoadKind::Open = kind {
            self.opens += 1;
        }
        Loading { kind, opens: self.opens, installs: self.installs }
    }

    pub fn may_install(&self, loading: &Loading) -> bool {
        match loading.kind {
            LoadKind::Open => self.opens == loading.opens,
            LoadKind::Follow => self.opens == loading.opens && self.installs == loading.installs,
            LoadKind::Reload => self.installs == loading.installs,
        }
    }

    pub fn install(&mut self, file: FileData) {
        self.installs += 1;
        self.file = file;
    }

    /// Points the open file at `video` when it's the same one in another page, as after asbplayer
    /// reloads. Tabs often name different subtitles alike, so only the same lines show it.
    pub fn rebind(&mut self, loading: &Loading, video: &BrowserVideo) -> bool {
        if !self.may_install(loading) {
            return false;
        }
        let stem = |name: &Option<String>| name.as_deref().map(subtitle_stem).map(str::to_string);
        match &mut self.file.browser {
            Some(open)
                if open.srt == video.srt
                    && stem(&open.subtitle_file) == stem(&video.subtitle_file) =>
            {
                *open = video.clone();
                true
            }
            _ => false,
        }
    }

    pub fn close_file(&mut self) {
        self.opens += 1;
        self.install(FileData::default());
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
    fn a_late_load_never_replaces_what_the_user_opened_or_closed_since() {
        let mut state = AppState::new(SettingsData::default());
        let follow = state.start_loading(LoadKind::Follow);
        let first = state.start_loading(LoadKind::Open);
        let second = state.start_loading(LoadKind::Open);
        assert!(!state.may_install(&follow) && !state.may_install(&first));
        assert!(state.may_install(&second));
        state.close_file();
        assert!(!state.may_install(&second), "a closed file stays closed");
    }

    #[test]
    fn the_open_file_follows_only_the_same_lines_to_another_page() {
        let video = |media_id: &str, srt: &str| BrowserVideo {
            media_id: media_id.into(),
            subtitle_file: Some("Show - 01.srt".into()),
            tracks: None,
            srt: srt.into(),
        };
        let mut state = AppState::new(SettingsData::default());
        state.install(FileData { browser: Some(video("a", "one")), ..Default::default() });
        let follow = state.start_loading(LoadKind::Follow);
        assert!(!state.rebind(&follow, &video("b", "another")));
        assert_eq!(state.file.media_id(), Some("a"));
        assert!(state.rebind(&follow, &video("b", "one")));
        assert_eq!(state.file.media_id(), Some("b"));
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
