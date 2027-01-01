mod anki_sync;
mod background;
mod batches;
mod commands;
mod dto;
mod events;
mod media;
mod media_match;
mod player_task;
mod recommended;
mod state;

use std::sync::Mutex;

use tauri::{
    Emitter,
    Manager,
};
use yomine::core::settings::SettingsData;

use crate::state::AppState;

fn unreadable_settings(copy: std::io::Result<std::path::PathBuf>) -> events::ErrorPayload {
    events::ErrorPayload {
        title: "Your settings couldn't be read".into(),
        message: match &copy {
            Ok(path) => format!(
                "Yomine started with the defaults. Your old settings are kept in {}.",
                path.display()
            ),
            Err(_) => "Yomine started with the defaults and couldn't keep a copy of your old \
                       settings. Copy settings.json before you change anything."
                .into(),
        },
        detail: copy.err().map(|e| e.to_string()),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    yomine::core::user_themes::migrate_from_settings();
    let (settings, unreadable) = yomine::persistence::load_json_at_keeping_unreadable::<SettingsData>(
        &yomine::persistence::get_data_file_path("settings.json"),
    );
    yomine::anki::configure(settings.anki_connection.clone());
    let websocket_port = settings.websocket_settings.port;
    let mining_mode = settings.mining_mode;
    let mut state = AppState::new(settings);
    state.startup_error = unreadable.map(unreadable_settings);

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(Mutex::new(state))
        .invoke_handler(tauri::generate_handler![
            commands::lifecycle::load_language_tools,
            media_match::get_media_match,
            media_match::get_media_matches,
            media_match::get_season_episodes,
            media_match::find_episodes,
            media_match::get_library_works,
            media_match::get_work_poster,
            media_match::list_work_artwork,
            media_match::set_work_artwork,
            media_match::match_unmatched_sources,
            media_match::get_media_suggestions,
            media_match::has_builtin_tmdb_key,
            media_match::search_media,
            media_match::set_media_match,
            media_match::clear_media_match,
            media_match::rematch_work,
            media_match::get_media_details,
            media_match::get_unmatched_reason,
            commands::lifecycle::get_pos_catalog,
            commands::lifecycle::get_settings,
            commands::lifecycle::get_startup_error,
            commands::lifecycle::get_default_settings,
            commands::lifecycle::save_settings,
            commands::lifecycle::get_user_themes,
            commands::lifecycle::save_user_themes,
            commands::lifecycle::get_text_filter_presets,
            commands::lifecycle::test_text_filters,
            commands::lifecycle::open_data_folder,
            commands::lifecycle::open_themes_window,
            commands::lifecycle::export_theme_file,
            commands::lifecycle::import_theme_file,
            commands::file::open_file_dialog,
            commands::file::close_file,
            commands::file::open_folder_dialog,
            commands::pool::scan_pool_folders,
            commands::pool::analyze_pool,
            commands::pool::stop_pool_analysis,
            commands::pool::save_pool_timings,
            commands::mining::prefetch_pool_media,
            commands::mining::stop_pool_media,
            commands::file::get_epub_chapters,
            commands::file::open_video_dialog,
            commands::file::open_executable_dialog,
            commands::file::process_file,
            commands::file::get_terms,
            commands::file::refresh_terms,
            commands::file::reload_current_file,
            commands::file::get_recent_files,
            commands::file::load_asbplayer_media,
            commands::ignore::get_ignore_list,
            commands::ignore::add_to_ignore_list,
            commands::ignore::remove_from_ignore_list,
            commands::ignore::get_ignore_list_full,
            commands::ignore::import_ignore_file,
            commands::ignore::refresh_ignore_file,
            commands::ignore::save_ignore_list,
            commands::ignore::get_default_ignored_terms,
            commands::ignore::export_ignore_list,
            commands::anki::get_anki_status,
            commands::anki::test_anki_connection,
            commands::anki::sync_anki,
            commands::anki::list_anki_models,
            commands::anki::get_anki_sample_note,
            commands::dictionary::list_dictionaries,
            commands::dictionary::set_dictionary_state,
            commands::dictionary::set_dictionary_states,
            commands::dictionary::load_frequency_dictionaries,
            commands::recommended::get_recommended_dictionaries,
            commands::recommended::install_recommended_dictionary,
            commands::recommended::remove_dictionary,
            commands::analysis::find_analysis_files,
            commands::analysis::start_analysis,
            commands::analysis::cancel_analysis,
            commands::analysis::export_analysis,
            commands::player::seek_timestamp,
            commands::player::get_player_status,
            commands::player::set_websocket_port,
            commands::player::get_asbplayer_media,
            commands::file::is_open_video_playing,
            commands::player::launch_mpv,
            commands::local_media::get_ffmpeg_status,
            commands::local_media::install_ffmpeg,
            commands::file::pair_video,
            commands::file::open_video,
            commands::mining::mine_batch_item,
            commands::mining::get_default_entry,
            commands::mining::prepare_media,
            commands::mining::get_line_media,
            commands::mining::get_media_preview,
            batches::create_batch,
            batches::get_last_batch,
            batches::get_batch,
            batches::get_anki_profile,
            batches::list_batches,
            batches::set_batch_running,
            batches::set_auto_mode,
            batches::is_media_processed,
            batches::mark_media_processed,
            batches::finish_batch,
            batches::undo_batches,
            commands::mining::get_mined_state,
            commands::mining::get_yomitan_status,
            commands::mining::render_definition,
            commands::mining::get_card_formats,
            commands::mining::open_in_anki,
            commands::mining::open_notes_in_anki,
            commands::setup::get_setup_status,
            commands::profiles::list_profiles,
            commands::profiles::create_profile,
            commands::profiles::copy_profile,
            commands::profiles::switch_profile,
            commands::profiles::rename_profile,
            commands::profiles::delete_profile,
            commands::update::check_for_update,
            commands::knowledge::get_knowledge_summary,
        ])
        .on_window_event(|window, event| {
            if !matches!(event, tauri::WindowEvent::Destroyed) {
                return;
            }
            match window.label() {
                "main" => {
                    if let Some(themes) = window.app_handle().get_webview_window("themes") {
                        let _ = themes.close();
                    }
                }
                "themes" => {
                    let _ = window.app_handle().emit_to("main", events::names::THEMES_CLOSED, ());
                }
                _ => {}
            }
        })
        .setup(move |app| {
            if let Some(name) = yomine::persistence::profiles::active_title_name() {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.set_title(&format!("Yomine - {name}"));
                }
            }

            tauri::async_runtime::spawn_blocking(yomine::media::ffmpeg::remove_leftovers);

            let player = player_task::spawn(app.handle().clone(), websocket_port, mining_mode);
            app.manage(player);

            background::spawn(app.handle().clone());
            media_match::spawn_past(app.handle().clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
