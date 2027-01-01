use serde::{
    Deserialize,
    Serialize,
};

use crate::{
    catalog::Match,
    core::settings::MiningMode,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecentFileEntry {
    pub file_path: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    pub creator: Option<String>,
    /// `None` for one only ever harvested.
    pub last_opened: Option<chrono::DateTime<chrono::Utc>>,
    pub file_size: Option<u64>,
    pub term_count: Option<usize>,
    #[serde(default)]
    pub mode: Option<MiningMode>,
    #[serde(default)]
    pub media: Option<Match>,
    #[serde(default)]
    pub fingerprint: Option<String>,
}
