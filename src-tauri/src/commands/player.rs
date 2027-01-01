use std::sync::Mutex;

use tauri::State;
use yomine::persistence;

use crate::{
    events::PlayerStatus,
    player_task::PlayerHandle,
    state::AppState,
};

#[tauri::command]
pub async fn seek_timestamp(
    state: State<'_, Mutex<AppState>>,
    player: State<'_, PlayerHandle>,
    seconds: f32,
    label: String,
) -> Result<(), String> {
    let media_id = { state.lock().unwrap().file.media_id().map(String::from) };
    player.seek(seconds, label, media_id).await
}

#[tauri::command]
pub async fn get_player_status(player: State<'_, PlayerHandle>) -> Result<PlayerStatus, String> {
    player.status().await
}

#[tauri::command]
pub fn set_websocket_port(
    state: State<'_, Mutex<AppState>>,
    player: State<'_, PlayerHandle>,
    port: u16,
) -> Result<(), String> {
    let settings_to_save = {
        let mut guard = state.lock().unwrap();
        guard.settings.websocket_settings.port = port;
        guard.settings.clone()
    };
    persistence::save_json(&settings_to_save, "settings.json").map_err(|e| e.to_string())?;
    player.set_port(port);
    Ok(())
}

#[tauri::command]
pub async fn get_asbplayer_media(
    player: State<'_, PlayerHandle>,
) -> Result<Vec<crate::dto::BoundMediaDto>, String> {
    Ok(player.get_bound_media().await?.into_iter().map(Into::into).collect())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MpvLaunchOutcome {
    Launched,
    NotFound,
}

/// Refuses while an mpv is already connected: a second instance would fight over the socket.
#[tauri::command]
pub async fn launch_mpv(
    state: State<'_, Mutex<AppState>>,
    player: State<'_, PlayerHandle>,
    video_path: String,
    subtitle_path: Option<String>,
) -> Result<MpvLaunchOutcome, String> {
    if player.status().await?.mpv_connected {
        return Err("MPV is already connected".to_string());
    }
    let mpv_path = { state.lock().unwrap().settings.mpv_path.clone() };
    let mut command = std::process::Command::new(&mpv_path);
    command.arg(format!("--input-ipc-server={}", yomine::mpv::default_mpv_endpoint()));
    if let Some(subtitles) = &subtitle_path {
        command.arg(format!("--sub-file={subtitles}"));
    }
    match command.arg(&video_path).spawn() {
        Ok(mut child) => {
            // Reap in the background so an exited mpv never lingers as a zombie.
            tauri::async_runtime::spawn_blocking(move || {
                let _ = child.wait();
            });
            Ok(MpvLaunchOutcome::Launched)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(MpvLaunchOutcome::NotFound),
        Err(e) => Err(format!("Failed to launch mpv ({}): {}", mpv_path, e)),
    }
}
