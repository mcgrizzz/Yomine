use serde::{
    Deserialize,
    Serialize,
};

pub mod names {
    pub const LANGUAGE_TOOLS_STATUS: &str = "language-tools-status";
    pub const ANKI_STATUS: &str = "anki-status";
    pub const YOMITAN_STATUS: &str = "yomitan-status";
    pub const PLAYER_STATUS: &str = "player-status";
    pub const TERMS_REFRESHED: &str = "terms-refreshed";
    pub const MINED_STATE: &str = "mined-state";
    pub const DICTIONARIES_CHANGED: &str = "dictionaries-changed";
    pub const KNOWLEDGE_SUMMARY: &str = "knowledge-summary";
    pub const ASBPLAYER_MEDIA_LOADED: &str = "asbplayer-media-loaded";
    pub const ASBPLAYER_CONTEXT: &str = "asbplayer-context";
    pub const MEDIA_MATCHED: &str = "media-matched";
    pub const MEDIA_UNMATCHED: &str = "media-unmatched";
    pub const THEMES_CLOSED: &str = "themes-closed";
    pub const PAST_MEDIA_MATCHED: &str = "past-media-matched";
    pub const ANALYSIS_COMPLETE: &str = "analysis-complete";
    pub const ANALYSIS_CANCELLED: &str = "analysis-cancelled";
    pub const EXPORT_COMPLETE: &str = "export-complete";
    pub const SETTINGS_CHANGED: &str = "settings-changed";
    pub const USER_THEMES_CHANGED: &str = "user-themes-changed";
    pub const ERROR: &str = "error";
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct LoadingMessage {
    pub message: Option<String>,
}

impl LoadingMessage {
    pub fn new(message: impl Into<String>) -> Self {
        Self { message: Some(message.into()) }
    }

    pub fn clear() -> Self {
        Self { message: None }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "lowercase")]
pub enum LanguageToolsStatus {
    Loading,
    Ready,
    Error(String),
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct AnkiStatus {
    pub connected: bool,
    pub fetching: bool,
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct PlayerStatus {
    pub mpv_connected: bool,
    pub ws_clients: usize,
    pub mode: String,
    pub server_state: String,
    pub server_error: Option<String>,
    pub confirmed_timestamps: Vec<f32>,
}

#[derive(Serialize, Deserialize, Clone, Default, PartialEq)]
pub struct AsbplayerContext {
    /// The video the other `active_` fields describe.
    pub active_media_id: Option<String>,
    pub has_active_tab: bool,
    pub active_title: Option<String>,
    pub active_has_subtitles: bool,
    pub active_subtitles: Vec<String>,
    pub loaded_is_active: bool,
    pub loaded_from_asbplayer: bool,
    /// Whether asbplayer has subtitles loaded on the bound media — without
    /// them `mine-subtitle` drops the target and enrichment is impossible.
    pub loaded_has_subtitles: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ExportComplete {
    pub ok: bool,
    pub message: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ErrorPayload {
    pub title: String,
    pub message: String,
    pub detail: Option<String>,
}
