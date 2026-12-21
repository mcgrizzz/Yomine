use std::{
    collections::HashMap,
    fs,
    path::{
        Path,
        PathBuf,
    },
    sync::Mutex,
};

use tauri::{
    ipc::Channel,
    AppHandle,
    State,
};
use yomine::{
    core::http,
    dictionary::frequency_manager::get_frequency_dict_dir,
    persistence,
};

use super::dictionary::reload_and_swap;
use crate::{
    dto::RecommendedDictionaryDto,
    events::LoadingMessage,
    recommended::{
        parse_manifest,
        RecommendedEntry,
        BAKED_MANIFEST,
        MANIFEST_URL,
    },
    state::AppState,
};

#[tauri::command]
pub async fn get_recommended_dictionaries(
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<RecommendedDictionaryDto>, String> {
    let installed: HashMap<String, String> = {
        let guard = state.lock().unwrap();
        guard
            .language_tools
            .as_ref()
            .map(|t| t.frequency_manager.dictionary_revisions())
            .unwrap_or_default()
    };

    let entries =
        tauri::async_runtime::spawn_blocking(move || -> Result<Vec<RecommendedEntry>, String> {
            let mut entries = http::fetch_text(MANIFEST_URL)
                .ok()
                .and_then(|text| parse_manifest(&text).ok())
                .map_or_else(|| parse_manifest(BAKED_MANIFEST), Ok)?;
            for entry in &mut entries {
                let Some(url) = &entry.index_url else { continue };
                if let Some(rev) = http::fetch_text(url)
                    .ok()
                    .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
                    .and_then(|v| v.get("revision").and_then(|r| r.as_str()).map(String::from))
                {
                    entry.latest_revision = Some(rev);
                }
            }
            Ok(entries)
        })
        .await
        .map_err(|e| e.to_string())??;

    state.lock().unwrap().recommended_catalog = entries.clone();

    Ok(entries
        .into_iter()
        .map(|e| {
            let installed_revision = installed.get(&e.title).cloned();
            let status = match (&installed_revision, &e.latest_revision) {
                (None, _) => "not-installed",
                (Some(_), None) => "installed",
                (Some(inst), Some(latest)) if inst == latest => "up-to-date",
                _ => "update-available",
            };
            RecommendedDictionaryDto {
                name: e.name,
                title: e.title,
                description: e.description,
                installed_revision,
                latest_revision: e.latest_revision,
                status: status.to_string(),
            }
        })
        .collect())
}

#[tauri::command]
pub async fn install_recommended_dictionary(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    title: String,
    progress: Channel<LoadingMessage>,
) -> Result<(), String> {
    let entry = {
        let guard = state.lock().unwrap();
        if guard.language_tools.is_none() {
            return Err("Language tools are still loading".to_string());
        }
        guard
            .recommended_catalog
            .iter()
            .find(|e| e.title == title)
            .cloned()
            .ok_or_else(|| "Unknown recommended dictionary — reopen the manager".to_string())?
    };

    let progress_dl = progress.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let dir = get_frequency_dict_dir();
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let stem = sanitize_stem(&entry.title);
        let dest = dir.join(format!("{stem}.zip"));
        let tmp = dir.join(format!("{stem}.zip.part"));

        let _ = progress_dl.send(LoadingMessage::new(format!("Downloading {}...", entry.name)));
        let client = http::http_client().map_err(|e| e.to_string())?;
        let callback: Box<dyn Fn(String) + Send> = Box::new(move |message: String| {
            let _ = progress_dl.send(LoadingMessage::new(message));
        });
        http::download_with_progress(
            &client,
            &entry.download_url,
            &tmp,
            &entry.name,
            Some(callback.as_ref()),
        )
        .map_err(|e| e.to_string())?;

        remove_dictionary_files(&entry.title)?;
        fs::rename(&tmp, &dest).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    reload_and_swap(&app, &state, &progress).await
}

#[tauri::command]
pub async fn remove_dictionary(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    title: String,
    progress: Channel<LoadingMessage>,
) -> Result<(), String> {
    if state.lock().unwrap().language_tools.is_none() {
        return Err("Language tools are still loading".to_string());
    }

    let for_removal = title.clone();
    let removed =
        tauri::async_runtime::spawn_blocking(move || remove_dictionary_files(&for_removal))
            .await
            .map_err(|e| e.to_string())??;
    if !removed {
        return Err(format!("No installed dictionary titled '{title}' was found on disk"));
    }

    let settings_to_save = {
        let mut guard = state.lock().unwrap();
        guard.settings.frequency_weights.remove(&title);
        guard.settings.clone()
    };
    persistence::save_json(&settings_to_save, "settings.json").map_err(|e| e.to_string())?;

    reload_and_swap(&app, &state, &progress).await
}

fn remove_dictionary_files(title: &str) -> Result<bool, String> {
    let dir = get_frequency_dict_dir();
    let Ok(entries) = fs::read_dir(&dir) else { return Ok(false) };
    let mut removed = false;
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let matches = fs::read_to_string(path.join("index.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| v.get("title").and_then(|t| t.as_str()).map(|t| t == title))
            .unwrap_or(false);
        if !matches {
            continue;
        }
        fs::remove_dir_all(&path)
            .map_err(|e| format!("Failed to remove {}: {e}", path.display()))?;
        let zip = source_zip(&path);
        if zip.exists() {
            let _ = fs::remove_file(&zip);
        }
        removed = true;
    }
    Ok(removed)
}

fn sanitize_stem(title: &str) -> String {
    title.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) { '_' } else { c }).collect()
}

fn source_zip(folder: &Path) -> PathBuf {
    let mut zip = folder.as_os_str().to_owned();
    zip.push(".zip");
    zip.into()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::source_zip;

    #[test]
    fn source_zip_keeps_dots_in_the_folder_name() {
        assert_eq!(source_zip(Path::new("dicts/JPDB v2.2")), Path::new("dicts/JPDB v2.2.zip"));
    }
}
