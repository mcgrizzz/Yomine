//! Persisted application settings and Anki model metadata.
//!
//! These types are UI-neutral (Constitution IV) so both the egui app and the
//! Tauri backend can read/write them. They cross the Tauri IPC boundary, so they
//! derive serde (Constitution III). The on-disk format (`settings.json`) is
//! unchanged, so existing users' settings load in both apps.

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

/// How sentence segments are marked in the term table (issue #94).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SentenceColoring {
    #[default]
    Knowledge,
    None,
}

// Manual so an unrecognized value (e.g. the removed "pos") falls back to the
// default instead of failing the whole settings.json load.
impl<'de> serde::Deserialize<'de> for SentenceColoring {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match String::deserialize(deserializer)?.as_str() {
            "none" => Self::None,
            _ => Self::Knowledge,
        })
    }
}

/// Per-state visibility of the knowledge underlines (issue #94).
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

/// When auto mode stops picking from a video.
#[derive(Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoMineStop {
    /// After `limit` cards.
    #[default]
    Count,
    /// Once no term left scores `min_score`, or at `max_cards`.
    MinScore,
}

/// Card limit and pick preferences for auto mode. Points are added to a term's frequency
/// points; keys are `POS::as_key()` values and JLPT levels.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AutoMine {
    pub stop: AutoMineStop,
    pub limit: u32,
    pub min_score: i32,
    /// `None` mines every term above `min_score`.
    pub max_cards: Option<u32>,
    pub pos_points: BTreeMap<String, i32>,
    pub jlpt_points: BTreeMap<String, i32>,
    pub skip: SkipReasons,
    /// How many cards a video must already have in Anki for auto mode to ask before mining it
    /// and for opening it to say so; `None` never does.
    pub warn_mined_cards: Option<u32>,
}

/// Which of a term's `AutoSkip` reasons make auto mode pass over it. A spelling already in
/// Anki always does: Anki refuses the note.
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
            // Inside the horizon, JLPT nouns, verbs and adjectives score at least 80 and words
            // without a level at most 70. Someone with only Kaishi 1.5k sees about 60 such
            // terms an episode, so the cap usually decides.
            min_score: 80,
            max_cards: Some(40),
            // Frequency points are flat inside the horizon, so these order whole groups: a
            // gap between nouns and verbs would give a beginner's first picks to nouns only.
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

/// Pool mining's folders and limits.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PoolMine {
    /// Folders whose videos, at any depth, make up the pool.
    pub roots: Vec<String>,
    /// Folders under `roots` left out, with everything under them.
    pub excluded: Vec<String>,
    /// Leaves out a video with this many cards in Anki or more; `None` keeps every one.
    pub skip_mined_cards: Option<u32>,
    /// Most cards from one pool, however many videos; `None` has no cap.
    pub max_cards: Option<u32>,
}

impl Default for PoolMine {
    fn default() -> Self {
        Self { roots: Vec::new(), excluded: Vec::new(), skip_mined_cards: Some(1), max_cards: None }
    }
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
    /// POS key → enabled; missing = enabled.
    #[serde(default = "default_pos_filters")]
    pub pos_filters: HashMap<String, bool>,
    /// JLPT chip key (N5..N1, "none") → enabled; missing = enabled.
    #[serde(default)]
    pub jlpt_filters: HashMap<String, bool>,
    /// Set only when narrowed inside the file's frequency bounds; clamped per file.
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
    /// Which preferred theme slot is active (`theme_dark` vs `theme_light`).
    #[serde(default = "default_true")]
    pub dark_mode: bool,
    #[serde(default = "default_theme_dark")]
    pub theme_dark: String,
    #[serde(default = "default_theme_light")]
    pub theme_light: String,
    /// Follow mode (issue #105): auto-load NEW subtitled videos asbplayer binds.
    #[serde(default)]
    pub asbplayer_follow_new_media: bool,
    /// Follow mode (issue #105): switch to asbplayer's active subtitled tab.
    /// Default on — it keeps mined screenshots correct (asbplayer captures the visible tab).
    #[serde(default = "default_true")]
    pub asbplayer_follow_active_tab: bool,
    /// How often follow mode polls asbplayer's bound-media list, in seconds.
    #[serde(default = "default_asbplayer_poll_secs")]
    pub asbplayer_poll_secs: u32,
    #[serde(default)]
    pub auto_mine: AutoMine,
    #[serde(default)]
    pub pool: PoolMine,
    /// Restores Review at startup; Mine comes back as Review.
    #[serde(default)]
    pub auto_review: bool,
    /// Whole-UI scale factor (Tauri app only; 1.0 = 100%). The egui app ignores it.
    #[serde(default = "default_font_scale")]
    pub font_scale: f32,
    /// Definition popover scale factor (issue #113), independent of `font_scale`.
    #[serde(default = "default_font_scale")]
    pub definition_scale: f32,
    /// yomitan-api base URL (one-click mining, issue #105).
    #[serde(default = "default_yomitan_url")]
    pub yomitan_url: String,
    /// Path or command name of the mpv executable (issue #89).
    #[serde(default = "default_mpv_path")]
    pub mpv_path: String,
    #[serde(default)]
    pub sentence_coloring: SentenceColoring,
    #[serde(default)]
    pub sentence_underlines: UnderlineToggles,
    /// JLPT level tags in the term table (issue #112); filtering is unaffected.
    #[serde(default = "default_true")]
    pub show_jlpt_tags: bool,
    /// Term-table column order/visibility (issue #122); empty = built-in layout.
    #[serde(default)]
    pub table_columns: Vec<TableColumn>,
    /// Custom regex text filters (issue #92), applied in order.
    #[serde(default)]
    pub text_filters: Vec<TextFilterSetting>,
    /// Preset id → enabled (`text_filter::presets`); missing = off.
    #[serde(default)]
    pub text_filter_presets: HashMap<String, bool>,
    #[serde(default)]
    pub mining_mode: MiningMode,
    #[serde(default)]
    pub media_format: MediaFormat,
    /// Empty finds ffmpeg on PATH or uses the downloaded copy.
    #[serde(default)]
    pub ffmpeg_path: String,
    /// Empty uses the key Yomine's builds embed.
    #[serde(default)]
    pub tmdb_api_key: String,
    /// Whether loaded files are matched by name on their own, which sends the names to TMDB.
    #[serde(default = "default_true")]
    pub tmdb_matching: bool,
    #[serde(default)]
    pub term_options: TermOptions,
}

/// Mining options that change which terms the engine produces; the defaults are its own
/// choices.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TermOptions {
    /// A noun + する is the verb (勉強する), not the noun (勉強).
    pub suru_as_verb: bool,
    /// A noun keeps a prefix or suffix JMdict doesn't list it with (騎士達, not 騎士).
    pub keep_affixed_nouns: bool,
    /// Build expressions that conjugate like a verb or adjective (気が引ける, ほうがいい).
    pub verb_phrases: bool,
    /// Build other expressions (これから, 目の前). Words JMdict lists that UniDic splits
    /// (二日酔い, 何気に) are built either way.
    pub other_phrases: bool,
    /// A potential verb JMdict lists is its own term (読める, not 読む).
    pub potential_forms: bool,
    /// A causative verb JMdict lists is its own term (驚かせる, not 驚く).
    pub causative_forms: bool,
    /// A passive verb JMdict lists is its own term (思われる, not 思う).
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
            dark_mode: true,
            theme_dark: default_theme_dark(),
            theme_light: default_theme_light(),
            asbplayer_follow_new_media: false,
            asbplayer_follow_active_tab: true,
            asbplayer_poll_secs: default_asbplayer_poll_secs(),
            auto_mine: AutoMine::default(),
            pool: PoolMine::default(),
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

/// Where mined cards get their sentence audio and screenshot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MiningMode {
    /// Cut from the paired video file with ffmpeg.
    Local,
    /// Recorded by asbplayer in the browser.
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
