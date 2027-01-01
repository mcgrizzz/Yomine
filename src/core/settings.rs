use std::{
    collections::{
        BTreeMap,
        HashMap,
    },
    num::NonZeroU16,
};

use crate::{
    anki::FieldMapping,
    media::clip::MediaFormat,
};

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize, Debug)]
pub struct FrequencyDictionarySetting {
    pub weight: f32,
    pub enabled: bool,
    #[serde(default)]
    pub hidden: bool,
}

impl Default for FrequencyDictionarySetting {
    fn default() -> Self {
        Self { weight: 1.0, enabled: true, hidden: false }
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct WebSocketSettings {
    pub port: u16,
}

impl Default for WebSocketSettings {
    fn default() -> Self {
        Self { port: 8766 }
    }
}

#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AnkiConnectionSettings {
    #[serde(deserialize_with = "deserialize_anki_host")]
    pub host: String,
    pub port: NonZeroU16,
    pub api_key: String,
}

impl Default for AnkiConnectionSettings {
    fn default() -> Self {
        Self {
            host: "localhost".into(),
            port: NonZeroU16::new(8765).unwrap(),
            api_key: String::new(),
        }
    }
}

fn deserialize_anki_host<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<String, D::Error> {
    let host = <String as serde::Deserialize>::deserialize(deserializer)?.trim().to_owned();
    if host.is_empty()
        || host.chars().any(char::is_whitespace)
        || host.contains(['/', '\\', '@', '?', '#'])
        || (host.starts_with('[') && !host.ends_with(']'))
    {
        return Err(serde::de::Error::custom("Anki host must be a hostname or IP address"));
    }
    let authority = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.clone()
    };
    reqwest::Url::parse(&format!("http://{authority}/")).map_err(serde::de::Error::custom)?;
    Ok(host)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SentenceColoring {
    #[default]
    Knowledge,
    None,
}

impl<'de> serde::Deserialize<'de> for SentenceColoring {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match String::deserialize(deserializer)?.as_str() {
            "none" => Self::None,
            _ => Self::Knowledge,
        })
    }
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct UnderlineToggles {
    #[serde(default = "default_true")]
    pub unknown: bool,
    #[serde(default = "default_true")]
    pub new: bool,
    #[serde(default = "default_true")]
    pub young: bool,
    #[serde(default = "default_true")]
    pub mature: bool,
}

impl Default for UnderlineToggles {
    fn default() -> Self {
        Self { unknown: true, new: true, young: true, mature: true }
    }
}

#[derive(Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoMineStop {
    #[default]
    Count,
    MinScore,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AutoMine {
    pub stop: AutoMineStop,
    pub limit: u32,
    pub min_score: i32,
    pub max_cards: Option<u32>,
    pub pos_points: BTreeMap<String, i32>,
    pub jlpt_points: BTreeMap<String, i32>,
    pub skip: SkipReasons,
    pub warn_mined_cards: Option<u32>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SkipReasons {
    pub speaker_name: bool,
    pub grammar: bool,
    pub kanji_fragment: bool,
    pub english_loanword: bool,
    pub made_in_japan_loanword: bool,
    pub other_loanword: bool,
}

impl Default for SkipReasons {
    fn default() -> Self {
        Self {
            speaker_name: true,
            grammar: true,
            kanji_fragment: true,
            english_loanword: false,
            made_in_japan_loanword: false,
            other_loanword: false,
        }
    }
}

impl Default for AutoMine {
    fn default() -> Self {
        let points =
            |pairs: &[(&str, i32)]| pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect();
        Self {
            stop: AutoMineStop::Count,
            limit: 10,
            min_score: 80,
            max_cards: Some(40),
            pos_points: points(&[
                ("Noun", 25),
                ("Verb", 25),
                ("SuruVerb", 30),
                ("AdjectivalNoun", 30),
                ("Adjective", 20),
                ("Adverb", 5),
                ("ProperNoun", -10),
                ("Pronoun", -10),
            ]),
            jlpt_points: points(&[("N5", 15), ("N4", 20), ("N3", 20), ("N2", 20), ("N1", 20)]),
            skip: SkipReasons::default(),
            warn_mined_cards: Some(1),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PoolPickMode {
    #[default]
    Pool,
    PerVideo,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PoolMine {
    pub roots: Vec<String>,
    pub excluded: Vec<String>,
    pub skip_mined_cards: Option<u32>,
    pub max_cards: Option<u32>,
    pub pick_mode: PoolPickMode,
}

impl Default for PoolMine {
    fn default() -> Self {
        Self {
            roots: Vec::new(),
            excluded: Vec::new(),
            skip_mined_cards: Some(1),
            max_cards: None,
            pick_mode: PoolPickMode::Pool,
        }
    }
}

/// Shows, films, folders and books kept together. `items` holds the Library's keys for them,
/// including any whose files can't be found now.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LibraryGroup {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub items: Vec<String>,
    /// What was taken out while a folder it came from stays in, which would add it back.
    #[serde(default)]
    pub excluded: Vec<String>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct TableColumn {
    pub id: String,
    pub visible: bool,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct UserTheme {
    pub name: String,
    pub dark: bool,
    pub colors: HashMap<String, String>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct TextFilterSetting {
    pub pattern: String,
    pub replacement: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct SettingsData {
    pub anki_model_mappings: HashMap<String, FieldMapping>,
    #[serde(default)]
    pub anki_connection: AnkiConnectionSettings,
    #[serde(default = "default_interval")]
    pub anki_interval: u32,
    #[serde(default)]
    pub websocket_settings: WebSocketSettings,
    #[serde(default)]
    pub frequency_weights: HashMap<String, FrequencyDictionarySetting>,
    #[serde(default = "default_pos_filters")]
    pub pos_filters: HashMap<String, bool>,
    #[serde(default)]
    pub jlpt_filters: HashMap<String, bool>,
    #[serde(default)]
    pub freq_filter_min: Option<u32>,
    #[serde(default)]
    pub freq_filter_max: Option<u32>,
    #[serde(default)]
    pub freq_include_unknown: bool,
    #[serde(default)]
    pub use_serif_font: bool,
    #[serde(default = "default_true")]
    pub show_possible_known_matches: bool,
    #[serde(default)]
    pub show_auto_skipped: bool,
    #[serde(default = "default_true")]
    pub dark_mode: bool,
    #[serde(default = "default_theme_dark")]
    pub theme_dark: String,
    #[serde(default = "default_theme_light")]
    pub theme_light: String,
    #[serde(default)]
    pub asbplayer_follow_new_media: bool,
    /// On by default because asbplayer captures the visible tab.
    #[serde(default = "default_true")]
    pub asbplayer_follow_active_tab: bool,
    #[serde(default = "default_asbplayer_poll_secs")]
    pub asbplayer_poll_secs: u32,
    #[serde(default)]
    pub auto_mine: AutoMine,
    #[serde(default)]
    pub pool: PoolMine,
    #[serde(default)]
    pub library_groups: Vec<LibraryGroup>,
    #[serde(default)]
    pub auto_review: bool,
    #[serde(default = "default_font_scale")]
    pub font_scale: f32,
    #[serde(default = "default_font_scale")]
    pub definition_scale: f32,
    #[serde(default = "default_yomitan_url")]
    pub yomitan_url: String,
    #[serde(default = "default_mpv_path")]
    pub mpv_path: String,
    #[serde(default)]
    pub sentence_coloring: SentenceColoring,
    #[serde(default)]
    pub sentence_underlines: UnderlineToggles,
    #[serde(default = "default_true")]
    pub show_jlpt_tags: bool,
    #[serde(default)]
    pub table_columns: Vec<TableColumn>,
    #[serde(default)]
    pub text_filters: Vec<TextFilterSetting>,
    #[serde(default)]
    pub text_filter_presets: HashMap<String, bool>,
    #[serde(default)]
    pub mining_mode: MiningMode,
    #[serde(default)]
    pub media_format: MediaFormat,
    #[serde(default)]
    pub ffmpeg_path: String,
    #[serde(default)]
    pub tmdb_api_key: String,
    #[serde(default = "default_true")]
    pub tmdb_matching: bool,
    #[serde(default)]
    pub term_options: TermOptions,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TermOptions {
    pub suru_as_verb: bool,
    pub keep_affixed_nouns: bool,
    pub verb_phrases: bool,
    pub other_phrases: bool,
    pub potential_forms: bool,
    pub causative_forms: bool,
    pub passive_forms: bool,
}

impl Default for TermOptions {
    fn default() -> Self {
        Self {
            suru_as_verb: false,
            keep_affixed_nouns: false,
            verb_phrases: true,
            other_phrases: true,
            potential_forms: false,
            causative_forms: false,
            passive_forms: false,
        }
    }
}

const fn default_font_scale() -> f32 {
    1.0
}

fn default_yomitan_url() -> String {
    "http://127.0.0.1:19633".to_string()
}

fn default_mpv_path() -> String {
    "mpv".to_string()
}

const fn default_asbplayer_poll_secs() -> u32 {
    3
}

fn default_pos_filters() -> HashMap<String, bool> {
    ["Unknown", "Other", "Symbol"].into_iter().map(|key| (key.to_owned(), false)).collect()
}

const fn default_interval() -> u32 {
    30
}

const fn default_true() -> bool {
    true
}

fn default_theme_dark() -> String {
    "dracula".to_string()
}

fn default_theme_light() -> String {
    "paper".to_string()
}

impl Default for SettingsData {
    fn default() -> Self {
        Self {
            anki_model_mappings: HashMap::new(),
            anki_connection: AnkiConnectionSettings::default(),
            anki_interval: default_interval(),
            websocket_settings: WebSocketSettings::default(),
            frequency_weights: HashMap::new(),
            pos_filters: default_pos_filters(),
            jlpt_filters: HashMap::new(),
            freq_filter_min: None,
            freq_filter_max: None,
            freq_include_unknown: false,
            use_serif_font: false,
            show_possible_known_matches: true,
            show_auto_skipped: false,
            dark_mode: true,
            theme_dark: default_theme_dark(),
            theme_light: default_theme_light(),
            asbplayer_follow_new_media: false,
            asbplayer_follow_active_tab: true,
            asbplayer_poll_secs: default_asbplayer_poll_secs(),
            auto_mine: AutoMine::default(),
            pool: PoolMine::default(),
            library_groups: Vec::new(),
            auto_review: false,
            font_scale: default_font_scale(),
            definition_scale: default_font_scale(),
            yomitan_url: default_yomitan_url(),
            mpv_path: default_mpv_path(),
            sentence_coloring: SentenceColoring::default(),
            sentence_underlines: UnderlineToggles::default(),
            show_jlpt_tags: true,
            table_columns: Vec::new(),
            text_filters: Vec::new(),
            text_filter_presets: HashMap::new(),
            mining_mode: MiningMode::default(),
            media_format: MediaFormat::default(),
            ffmpeg_path: String::new(),
            tmdb_api_key: String::new(),
            tmdb_matching: true,
            term_options: TermOptions::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MiningMode {
    Local,
    #[default]
    Asbplayer,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct AnkiModelInfo {
    pub name: String,
    pub fields: Vec<String>,
    pub sample_note: Option<HashMap<String, String>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pool_saved_before_pick_modes_keeps_its_choices() {
        let settings: SettingsData = serde_json::from_str(
            r#"{"anki_model_mappings":{},
                "pool":{"roots":["/tv"],"excluded":["/tv/a"],"skip_mined_cards":3,"max_cards":30}}"#,
        )
        .unwrap();
        let pool = serde_json::to_value(&settings.pool).unwrap();
        assert_eq!(
            pool,
            serde_json::json!({
                "roots": ["/tv"], "excluded": ["/tv/a"], "skip_mined_cards": 3, "max_cards": 30,
                "pick_mode": "pool",
            })
        );
    }

    #[test]
    fn settings_saved_before_groups_load_and_groups_round_trip() {
        let mut settings: SettingsData =
            serde_json::from_str(r#"{"anki_model_mappings":{}}"#).unwrap();
        assert!(settings.library_groups.is_empty());

        settings.library_groups = vec![LibraryGroup {
            id: "a".into(),
            name: "冬アニメ".into(),
            items: vec!["folder:/tv/A\na".into(), "book:/b/a.epub".into()],
            excluded: vec!["movie:42".into()],
        }];
        let restored: SettingsData =
            serde_json::from_value(serde_json::to_value(&settings).unwrap()).unwrap();
        assert_eq!(restored.library_groups, settings.library_groups);
    }

    #[test]
    fn anki_connection_defaults_and_credentials_round_trip() {
        let mut settings: SettingsData =
            serde_json::from_str(r#"{"anki_model_mappings":{}}"#).unwrap();
        assert_eq!(settings.anki_connection.port.get(), 8765);
        assert_eq!(settings.anki_connection.host, "localhost");
        assert!(settings.anki_connection.api_key.is_empty());

        settings.anki_connection.port = NonZeroU16::new(18765).unwrap();
        settings.anki_connection.host = "192.168.1.20".into();
        settings.anki_connection.api_key = "test-key".into();
        let restored: SettingsData =
            serde_json::from_value(serde_json::to_value(settings).unwrap()).unwrap();
        assert_eq!(restored.anki_connection.port.get(), 18765);
        assert_eq!(restored.anki_connection.host, "192.168.1.20");
        assert_eq!(restored.anki_connection.api_key, "test-key");
    }

    #[test]
    fn anki_connection_accepts_hosts_and_rejects_urls() {
        let legacy: AnkiConnectionSettings =
            serde_json::from_str(r#"{"port":18765,"api_key":"existing-key"}"#).unwrap();
        assert_eq!(legacy.host, "localhost");
        assert_eq!(legacy.port.get(), 18765);
        assert_eq!(legacy.api_key, "existing-key");
        for host in ["localhost", "anki.local", "192.168.1.20", "::1", "[2001:db8::1]"] {
            let connection: AnkiConnectionSettings =
                serde_json::from_value(serde_json::json!({ "host": format!(" {host} ") })).unwrap();
            assert_eq!(connection.host, host);
        }
        for host in [
            "",
            " ",
            "http://anki.local",
            "anki.local:80",
            "anki.local/path",
            "user@anki.local",
            "anki.local?query",
            "anki.local#fragment",
            "bad host",
        ] {
            assert!(
                serde_json::from_value::<AnkiConnectionSettings>(
                    serde_json::json!({ "host": host })
                )
                .is_err(),
                "{host}"
            );
        }
    }

    #[test]
    fn anki_connection_rejects_invalid_ports() {
        for port in ["0", "-1", "65536", "8765.5", "null"] {
            assert!(serde_json::from_str::<AnkiConnectionSettings>(&format!(
                r#"{{"port":{port}}}"#
            ))
            .is_err());
        }
        for port in [1, 65535] {
            let connection: AnkiConnectionSettings =
                serde_json::from_value(serde_json::json!({ "port": port })).unwrap();
            assert_eq!(connection.port.get(), port);
            assert!(connection.api_key.is_empty());
        }
    }

    #[test]
    fn released_settings_still_load() {
        let saved = include_str!("../../tests/fixtures/saved/v0.8.0/settings.json");
        let settings: SettingsData = serde_json::from_str(saved)
            .expect("a setting older files lack needs a serde default, or loading resets them all");
        assert_eq!(settings.anki_model_mappings["Lapis"].term_field, "Expression");
        assert_eq!(settings.anki_connection.api_key, "made-up-key");
        assert_eq!(settings.websocket_settings.port, 9001);
        assert_eq!(settings.auto_mine.limit, 7);
        assert!(settings.mining_mode == MiningMode::Local);
    }

    #[test]
    fn legacy_defaults_and_explicit_preference_round_trip() {
        let mut value = serde_json::to_value(SettingsData::default()).unwrap();
        value.as_object_mut().unwrap().remove("show_possible_known_matches");
        let mut restored: SettingsData = serde_json::from_value(value).unwrap();
        assert!(restored.show_possible_known_matches);
        restored.show_possible_known_matches = false;
        let restored: SettingsData =
            serde_json::from_value(serde_json::to_value(restored).unwrap()).unwrap();
        assert!(!restored.show_possible_known_matches);
    }

    #[test]
    fn auto_mine_saved_before_skip_reasons_keeps_skipping() {
        let mut value = serde_json::to_value(AutoMine::default()).unwrap();
        value.as_object_mut().unwrap().remove("skip");
        let restored: AutoMine = serde_json::from_value(value).unwrap();
        assert!(
            restored.skip.grammar && restored.skip.kanji_fragment && restored.skip.speaker_name
        );
        assert!(!restored.skip.english_loanword);
    }
}
