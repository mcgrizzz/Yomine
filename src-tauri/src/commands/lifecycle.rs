use std::sync::{
    atomic::Ordering,
    Arc,
    Mutex,
};

use tauri::{
    ipc::Channel,
    AppHandle,
    Emitter,
    State,
};
use tauri_plugin_opener::OpenerExt;
use yomine::{
    core::{
        settings::{
            SettingsData,
            UserTheme,
        },
        user_themes,
        IgnoreList,
        LanguageTools,
    },
    dictionary::{
        frequency_manager,
        token_dictionary::DictType,
    },
    jlpt::JlptDatabase,
    persistence,
    segmentation::{
        tokenizer::init_vibrato,
        word::POS,
    },
};

use super::apply_frequency_weights;
use crate::{
    dto::PosInfo,
    events::{
        names,
        ErrorPayload,
        LanguageToolsStatus,
        LoadingMessage,
    },
    state::AppState,
};

fn progress_callback(channel: Channel<LoadingMessage>) -> Box<dyn Fn(String) + Send> {
    Box::new(move |message: String| {
        let _ = channel.send(LoadingMessage::new(message));
    })
}

#[tauri::command]
pub async fn load_language_tools(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    progress: Channel<LoadingMessage>,
) -> Result<(), String> {
    if state.lock().unwrap().language_tools.is_some() {
        let _ = app.emit(names::LANGUAGE_TOOLS_STATUS, LanguageToolsStatus::Ready);
        return Ok(());
    }

    let (known_interval, term_options) = {
        let guard = state.lock().unwrap();
        (guard.settings.anki_interval, guard.settings.term_options.clone())
    };

    let progress_for_blocking = progress.clone();
    let loaded = tauri::async_runtime::spawn_blocking(move || -> Result<LanguageTools, String> {
        let _ = progress_for_blocking.send(LoadingMessage::new("Loading tokenizer..."));
        let tokenizer = Arc::new(
            init_vibrato(&DictType::Unidic, Some(progress_callback(progress_for_blocking.clone())))
                .map_err(|e| e.to_string())?,
        );

        let _ =
            progress_for_blocking.send(LoadingMessage::new("Loading frequency dictionaries..."));
        let frequency_manager = Arc::new(
            frequency_manager::process_frequency_dictionaries(Some(progress_callback(
                progress_for_blocking.clone(),
            )))
            .map_err(|e| e.to_string())?,
        );

        let _ = progress_for_blocking.send(LoadingMessage::new("Loading ignore list..."));
        let ignore_list = Arc::new(Mutex::new(IgnoreList::load().map_err(|e| e.to_string())?));

        let jlpt = Arc::new(JlptDatabase::load());

        Ok(LanguageTools {
            tokenizer,
            frequency_manager,
            ignore_list,
            jlpt,
            known_interval,
            term_options,
        })
    })
    .await
    .map_err(|e| e.to_string())?;

    match loaded {
        Ok(tools) => {
            let mut guard = state.lock().unwrap();
            apply_frequency_weights(&tools.frequency_manager, &guard.settings.frequency_weights);
            guard.language_tools = Some(tools);
            drop(guard);
            let _ = progress.send(LoadingMessage::clear());
            let _ = app.emit(names::LANGUAGE_TOOLS_STATUS, LanguageToolsStatus::Ready);

            let app_handle = app.clone();
            tauri::async_runtime::spawn(async move {
                crate::background::refresh_knowledge_summary(&app_handle).await;
            });
            Ok(())
        }
        Err(e) => {
            let _ = progress.send(LoadingMessage::clear());
            let _ = app.emit(names::LANGUAGE_TOOLS_STATUS, LanguageToolsStatus::Error(e.clone()));
            Err(e)
        }
    }
}

/// Opening from Rust via the opener plugin bypasses JS scope — no extra capability needed.
#[tauri::command]
pub fn open_data_folder(app: AppHandle) -> Result<(), String> {
    let dir = persistence::get_app_data_dir();
    app.opener()
        .open_path(dir.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn export_theme_file(app: AppHandle, name: String, json: String) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_file_name(format!("{name}.json"))
        .add_filter("Theme JSON", &["json"])
        .save_file(move |path| {
            let _ = tx.send(path);
        });
    let chosen = rx.await.map_err(|_| "file dialog closed unexpectedly".to_string())?;
    match chosen.and_then(|p| p.into_path().ok()) {
        Some(path) => {
            std::fs::write(&path, json).map_err(|e| e.to_string())?;
            Ok(true)
        }
        None => Ok(false),
    }
}

#[tauri::command]
pub async fn import_theme_file(app: AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().add_filter("Theme JSON", &["json"]).pick_file(move |path| {
        let _ = tx.send(path);
    });
    let chosen = rx.await.map_err(|_| "file dialog closed unexpectedly".to_string())?;
    match chosen.and_then(|p| p.into_path().ok()) {
        Some(path) => Ok(Some(std::fs::read_to_string(&path).map_err(|e| e.to_string())?)),
        None => Ok(None),
    }
}

/// Async because building a window from a sync command deadlocks on Windows.
#[tauri::command]
pub async fn open_themes_window(app: AppHandle) -> Result<(), String> {
    use tauri::{
        Manager,
        WebviewUrl,
        WebviewWindowBuilder,
    };
    if let Some(win) = app.get_webview_window("themes") {
        return win.set_focus().map_err(|e| e.to_string());
    }
    WebviewWindowBuilder::new(&app, "themes", WebviewUrl::App("/themes".into()))
        .title("Themes")
        .inner_size(800.0, 500.0)
        .min_inner_size(380.0, 320.0)
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn get_pos_catalog() -> Vec<PosInfo> {
    POS::all().iter().copied().map(PosInfo::from_pos).collect()
}

#[tauri::command]
pub fn get_default_settings() -> SettingsData {
    SettingsData::default()
}

#[tauri::command]
pub fn get_settings(state: State<'_, Mutex<AppState>>) -> SettingsData {
    state.lock().unwrap().settings.clone()
}

#[tauri::command]
pub fn get_startup_error(state: State<'_, Mutex<AppState>>) -> Option<ErrorPayload> {
    state.lock().unwrap().startup_error.clone()
}

#[tauri::command]
pub fn get_text_filter_presets() -> Vec<crate::dto::FilterPresetDto> {
    yomine::core::text_filter::presets()
        .iter()
        .map(|p| crate::dto::FilterPresetDto {
            id: p.id.to_string(),
            label: p.label.to_string(),
            description: p.description.to_string(),
        })
        .collect()
}

#[tauri::command]
pub fn test_text_filters(
    presets: std::collections::HashMap<String, bool>,
    filters: Vec<yomine::core::settings::TextFilterSetting>,
    sample: String,
) -> Result<String, String> {
    use yomine::core::text_filter::{
        self,
        CompiledFilter,
    };

    for rule in filters.iter().filter(|r| r.enabled) {
        if let Err(e) = CompiledFilter::new(&rule.pattern, &rule.replacement) {
            return Err(format!("Invalid pattern \"{}\": {}", rule.pattern, e));
        }
    }
    let staged =
        SettingsData { text_filters: filters, text_filter_presets: presets, ..Default::default() };
    let compiled = text_filter::compile_filters(&staged);
    Ok(text_filter::apply_to_text(&compiled, &sample, &mut Vec::new()))
}

#[tauri::command]
pub fn get_user_themes() -> Vec<UserTheme> {
    user_themes::load()
}

#[tauri::command]
pub fn save_user_themes(app: AppHandle, themes: Vec<UserTheme>) -> Result<(), String> {
    user_themes::save(&themes).map_err(|e| e.to_string())?;
    let _ = app.emit(names::USER_THEMES_CHANGED, themes);
    Ok(())
}

/// `current` with the fields in `patch`. These two change only through commands of their own.
fn patched(
    current: &SettingsData,
    patch: serde_json::Map<String, serde_json::Value>,
) -> Result<SettingsData, String> {
    let mut settings = serde_json::to_value(current).map_err(|e| e.to_string())?;
    for (field, value) in patch {
        if !["frequency_weights", "mining_mode"].contains(&field.as_str()) {
            settings[field] = value;
        }
    }
    serde_json::from_value(settings).map_err(|e| e.to_string())
}

/// Takes only the fields that changed: each window has a copy of the settings, and the rest of it
/// can be older than what another has saved.
#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    patch: serde_json::Map<String, serde_json::Value>,
) -> Result<(), String> {
    let mut guard = state.lock().unwrap();
    let settings = patched(&guard.settings, patch)?;
    let summary_changed = guard.settings.anki_interval != settings.anki_interval;
    let terms_changed = guard.settings.term_options != settings.term_options;
    let connection_changed = guard.settings.anki_connection != settings.anki_connection;
    let matching_changed = summary_changed
        || connection_changed
        || guard.settings.anki_model_mappings != settings.anki_model_mappings;
    persistence::save_json(&settings, "settings.json").map_err(|e| e.to_string())?;
    if connection_changed {
        yomine::anki::configure(settings.anki_connection.clone());
    }
    guard.settings = settings.clone();
    if let Some(tools) = guard.language_tools.as_mut() {
        tools.known_interval = settings.anki_interval;
        tools.term_options = settings.term_options.clone();
    }
    if terms_changed {
        guard.invalidate_dictionary_evidence();
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let _ = super::dictionary::refresh_loaded_file(&app).await;
        });
    }
    if matching_changed {
        guard.invalidate_anki_cache();
        crate::anki_sync::sync_in_background(&app);
    }
    if summary_changed {
        guard.knowledge_dirty.store(true, Ordering::Relaxed);
    }
    let _ = app.emit(names::SETTINGS_CHANGED, settings);
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_save_changes_only_the_fields_it_names() {
        let settings = SettingsData {
            theme_light: "latte".into(),
            frequency_weights: [("JPDB".to_string(), Default::default())].into(),
            ..Default::default()
        };
        let patch = json!({ "theme_dark": "dracula", "frequency_weights": {} });
        let saved = patched(&settings, patch.as_object().unwrap().clone()).unwrap();
        assert_eq!((saved.theme_dark.as_str(), saved.theme_light.as_str()), ("dracula", "latte"));
        assert!(saved.frequency_weights.contains_key("JPDB"));
    }
}
