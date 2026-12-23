use serde::{
    Deserialize,
    Serialize,
};

pub const MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/mcgrizzz/Yomine/main/assets/recommended_dictionaries.json";

pub const BAKED_MANIFEST: &str = include_str!("../../assets/recommended_dictionaries.json");

#[derive(Serialize, Deserialize, Clone)]
pub struct RecommendedEntry {
    pub name: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub download_url: String,
    #[serde(default)]
    pub latest_revision: Option<String>,
    /// Live update-index endpoint (Yomitan `indexUrl`); its `revision` field
    /// overrides `latest_revision` when reachable.
    #[serde(default)]
    pub index_url: Option<String>,
}

#[derive(Deserialize)]
struct RecommendedManifest {
    dictionaries: Vec<RecommendedEntry>,
}

pub fn parse_manifest(text: &str) -> Result<Vec<RecommendedEntry>, String> {
    serde_json::from_str::<RecommendedManifest>(text)
        .map(|m| m.dictionaries)
        .map_err(|e| format!("Invalid recommended-dictionaries manifest: {e}"))
}
