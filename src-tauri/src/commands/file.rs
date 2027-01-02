use std::{
    path::PathBuf,
    sync::{
        Arc,
        Mutex,
    },
};

use tauri::{
    ipc::Channel,
    AppHandle,
    Emitter,
    Manager,
    State,
};
use tauri_plugin_dialog::DialogExt;
use yomine::{
    catalog,
    core::{
        filename_parser::{
            self,
            MediaType,
        },
        models::{
            Sentence,
            SourceFile,
            SourceFileType,
        },
        pipeline::{
            process_sentences,
            process_source_file,
        },
        recent_files::RecentFileEntry,
        settings::MiningMode,
        text_filter,
        YomineError,
    },
    media::{
        ffmpeg,
        subtitles::{
            self,
            SubtitleChoice,
        },
    },
    persistence::db,
    websocket::BoundMedia,
};

use crate::{
    anki_sync,
    dto::{
        term_spans_by_sentence,
        EpubBookDto,
        EpubChapterDto,
        EpubPartDto,
        FileLoadResult,
        QueuedVideoDto,
        SentenceDto,
    },
    events::{
        names,
        ErrorPayload,
        LoadingMessage,
    },
    media_match::missing_paths,
    player_task::PlayerHandle,
    state::{
        AppState,
        BrowserVideo,
        FileData,
        LoadKind,
        Loading,
        SUPERSEDED,
    },
};

const DEFAULT_SOURCE_FILE_ID: u32 = 3;

pub(crate) fn load_result(file: &FileData) -> Option<FileLoadResult> {
    let source_file = file.source_file.clone()?;
    let spans = term_spans_by_sentence(&file.base_terms, &file.anki_known_lemmas);
    Some(FileLoadResult {
        source_file,
        terms: file.terms.clone(),
        sentences: file
            .sentences
            .iter()
            .map(|s| SentenceDto::from_sentence(s, spans.get(&s.id).map_or(&[], Vec::as_slice)))
            .collect(),
        file_comprehension: file.file_comprehension,
        anki_filter_active: !file.anki_known_lemmas.is_empty(),
        total_terms: file.base_terms.len(),
        ignored_terms: file.ignored_count,
        batch_source: crate::batches::BatchSource::from_file(file).ok()?,
        local_video: file.local_video.as_ref().map(|p| p.display().to_string()),
        subtitle_tracks: file.subtitle_tracks.clone(),
        subtitle_track: file.subtitle_track.clone(),
        mined_before: None,
        asbplayer_media_id: file.media_id().map(String::from),
        asbplayer_subtitle_file: file.browser.as_ref().and_then(|b| b.subtitle_file.clone()),
    })
}

fn source_file_from_path(
    path: &str,
    epub_chapters: Option<Vec<usize>>,
    epub_label: Option<String>,
) -> SourceFile {
    let media_info = filename_parser::parse_filename(path);
    let metadata = media_info.get_metadata_string();
    let file_type = SourceFileType::from_extension(path);
    let is_epub = matches!(file_type, SourceFileType::EPUB);
    let title = if is_epub {
        yomine::epub::book_title(path)
            .ok()
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| media_info.display_title())
    } else {
        media_info.display_title()
    };
    SourceFile {
        id: DEFAULT_SOURCE_FILE_ID,
        source: None,
        file_type,
        title,
        creator: if metadata.is_empty() { None } else { Some(metadata) },
        original_file: path.to_string(),
        epub_chapters,
        epub_label: epub_label
            .filter(|_| is_epub)
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty()),
    }
}

async fn pick_path(
    dialog: tauri_plugin_dialog::FileDialogBuilder<tauri::Wry>,
) -> Result<Option<String>, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    dialog.pick_file(move |path| {
        let _ = tx.send(path);
    });
    let chosen = rx.await.map_err(|_| "file dialog closed unexpectedly".to_string())?;
    Ok(chosen.and_then(|p| p.into_path().ok()).map(|p| p.display().to_string()))
}

#[tauri::command]
pub async fn open_file_dialog(app: AppHandle) -> Result<Vec<String>, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .add_filter(
            "Videos, subtitles & text",
            &[SourceFileType::supported_extensions(), subtitles::VIDEO_EXTENSIONS].concat(),
        )
        .add_filter("Videos", subtitles::VIDEO_EXTENSIONS)
        .add_filter("Subtitles & text", SourceFileType::supported_extensions())
        .pick_files(move |paths| {
            let _ = tx.send(paths);
        });
    let chosen = rx.await.map_err(|_| "file dialog closed unexpectedly".to_string())?;
    Ok(chosen
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| p.into_path().ok())
        .map(|p| p.display().to_string())
        .collect())
}

#[tauri::command]
pub async fn open_folder_dialog(app: AppHandle) -> Result<Option<String>, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().pick_folder(move |path| {
        let _ = tx.send(path);
    });
    let chosen = rx.await.map_err(|_| "folder dialog closed unexpectedly".to_string())?;
    Ok(chosen.and_then(|p| p.into_path().ok()).map(|p| p.display().to_string()))
}

pub(crate) fn queued_video(path: &std::path::Path) -> QueuedVideoDto {
    let path = path.display().to_string();
    let media = filename_parser::parse_filename(&path);
    match (&media, media.episode_label()) {
        (MediaType::TvShow { title, .. }, Some(episode)) => {
            QueuedVideoDto { path, show: Some(title.clone()), episode: Some(episode) }
        }
        _ => QueuedVideoDto { path, show: None, episode: None },
    }
}

#[tauri::command]
pub async fn get_epub_chapters(path: String) -> Result<EpubBookDto, String> {
    let (title, chapters) = yomine::epub::list_chapters(&path).map_err(|e| e.to_string())?;
    let seen = epub_history(&path);
    Ok(EpubBookDto {
        title,
        chapters: chapters
            .into_iter()
            .map(|c| EpubChapterDto {
                title: c.title,
                char_count: c.char_count,
                parts: c
                    .parts
                    .into_iter()
                    .map(|p| EpubPartDto {
                        id: p.id,
                        char_count: p.char_count,
                        seen: seen.contains(&p.id),
                    })
                    .collect(),
            })
            .collect(),
    })
}

fn epub_history(path: &str) -> Vec<usize> {
    db::with(|conn| db::sources::epub_parts_seen(conn, path)).unwrap_or_else(|e| {
        eprintln!("{e}");
        Vec::new()
    })
}

#[tauri::command]
pub async fn open_video_dialog(app: AppHandle) -> Result<Option<String>, String> {
    pick_path(
        app.dialog()
            .file()
            .add_filter("Video", &["mkv", "mp4", "avi", "webm", "mov", "m4v", "ts"])
            .add_filter("All files", &["*"]),
    )
    .await
}

#[tauri::command]
pub async fn open_executable_dialog(app: AppHandle) -> Result<Option<String>, String> {
    let dialog = app.dialog().file();
    #[cfg(windows)]
    let dialog = dialog.add_filter("Executable", &["exe"]);
    pick_path(dialog).await
}

#[tauri::command]
pub async fn process_file(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    path: String,
    epub_chapters: Option<Vec<usize>>,
    epub_label: Option<String>,
    mode: MiningMode,
    progress: Channel<LoadingMessage>,
) -> Result<FileLoadResult, String> {
    let loading = state.lock().unwrap().start_loading(LoadKind::Open);
    let source_file = source_file_from_path(&path, epub_chapters, epub_label);
    load_file(app, state, loading, source_file, None, mode, progress).await
}

struct OpenedVideo {
    path: PathBuf,
    tracks: Vec<SubtitleChoice>,
    track: String,
}

#[tauri::command]
pub async fn open_video(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    path: String,
    track: Option<String>,
    progress: Channel<LoadingMessage>,
) -> Result<FileLoadResult, String> {
    let _ = progress.send(LoadingMessage::new("Reading the video's subtitles..."));
    let (loading, ffmpeg_path) = {
        let mut guard = state.lock().unwrap();
        (guard.start_loading(LoadKind::Open), guard.settings.ffmpeg_path.clone())
    };
    let video = PathBuf::from(&path);
    let found = video.clone();
    let VideoSubtitles { all, tracks, chosen } = tauri::async_runtime::spawn_blocking(move || {
        video_subtitles(&found, track.as_deref(), &ffmpeg_path)
    })
    .await
    .map_err(|e| e.to_string())??;
    let Some(chosen) = chosen.map(|i| &tracks[i]) else {
        return Err(no_japanese_subtitles(&video, &all));
    };
    let source_file = video_source_file(&path, chosen);
    let track = chosen.id.clone();
    let video = OpenedVideo { path: video, tracks, track };
    load_file(app, state, loading, source_file, Some(video), MiningMode::Local, progress).await
}

/// Switches to `mode` for a file about to be installed. Nothing changes when it can't be: another
/// file was opened or closed since, or a batch still mines in the other mode.
fn make_way(
    app: &AppHandle,
    state: &mut AppState,
    loading: &Loading,
    mode: MiningMode,
) -> Result<(), String> {
    if !state.may_install(loading) {
        return Err(SUPERSEDED.into());
    }
    if state.settings.mining_mode != mode {
        if crate::batches::RUNNING.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("Finish or stop the batch before switching modes".into());
        }
        let mut settings = state.settings.clone();
        settings.mining_mode = mode;
        yomine::persistence::save_json(&settings, "settings.json").map_err(|e| e.to_string())?;
        app.state::<PlayerHandle>().set_mode(mode);
        state.settings = settings.clone();
        crate::background::FOLLOW_WAKE.notify_one();
        let _ = app.emit(names::SETTINGS_CHANGED, settings);
    }
    Ok(())
}

fn install(state: &mut AppState, file: FileData) -> FileLoadResult {
    state.install(file);
    load_result(&state.file).expect("file just stored has a source_file")
}

fn sync_after_loading(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if yomine::anki::reachable().await {
            if let Err(e) = anki_sync::sync(&app, true).await {
                let _ = app.emit(
                    names::ERROR,
                    ErrorPayload {
                        title: "Couldn’t refresh the terms".into(),
                        message: e,
                        detail: None,
                    },
                );
            }
        }
    });
}

pub(crate) struct VideoSubtitles {
    pub all: Vec<SubtitleChoice>,
    pub tracks: Vec<SubtitleChoice>,
    pub chosen: Option<usize>,
}

pub(crate) fn video_subtitles(
    video: &std::path::Path,
    wanted: Option<&str>,
    ffmpeg_path: &str,
) -> Result<VideoSubtitles, String> {
    let beside = subtitles::sidecars(video);
    let (all, ffmpeg) = if beside.iter().any(subtitles::is_candidate) {
        (beside, None)
    } else {
        std::fs::File::open(video).map_err(|e| YomineError::unreadable(video, e).to_string())?;
        let configured = Some(ffmpeg_path.trim()).filter(|p| !p.is_empty());
        let ffmpeg = ffmpeg::find(configured.map(std::path::Path::new)).ok_or(
            "Opening a video needs ffmpeg. Download it in Settings → Local media.".to_string(),
        )?;
        let info = ffmpeg.probe(video).map_err(|e| e.to_string())?;
        let mut all = beside;
        all.extend(subtitles::embedded(video, &info).map_err(|e| e.to_string())?);
        (all, Some(ffmpeg))
    };
    let mut tracks: Vec<SubtitleChoice> =
        all.iter().filter(|t| subtitles::is_candidate(t)).cloned().collect();
    let loadable = || tracks.iter().filter(|t| t.path.is_some());
    let uncounted = loadable().count() > 1 && loadable().any(|t| t.lines == 0);
    if let (Some(ffmpeg), true, None) = (&ffmpeg, uncounted, wanted) {
        subtitles::extract(ffmpeg, video, &mut tracks).map_err(|e| e.to_string())?;
    }
    let chosen = match wanted {
        Some(id) => tracks.iter().position(|t| t.id == id && t.path.is_some()),
        None => subtitles::default_choice(&tracks)
            .and_then(|c| tracks.iter().position(|t| t.id == c.id)),
    };
    if let (Some(ffmpeg), Some(i)) = (&ffmpeg, chosen) {
        subtitles::extract(ffmpeg, video, &mut tracks[i..=i]).map_err(|e| e.to_string())?;
    }
    Ok(VideoSubtitles { all, tracks, chosen })
}

pub(crate) fn no_japanese_subtitles(video: &std::path::Path, all: &[SubtitleChoice]) -> String {
    let name = video
        .file_name()
        .map_or_else(|| video.display().to_string(), |n| n.to_string_lossy().into_owned());
    let others = subtitles::other_languages(all);
    let has = if others.is_empty() {
        "no .srt or .ass file beside it with the same name, and no embedded text track".into()
    } else {
        format!("only {} subtitles", others.join(", "))
    };
    format!(
        "{name} has no Japanese subtitles to mine ({has}). Put a Japanese .srt or .ass beside \
         it with the same name."
    )
}

pub(crate) fn video_source_file(video: &str, chosen: &SubtitleChoice) -> SourceFile {
    let subtitle_path =
        chosen.path.clone().expect("chosen tracks have a file").display().to_string();
    let mut source_file = source_file_from_path(&subtitle_path, None, None);
    let named = source_file_from_path(video, None, None);
    source_file.title = named.title;
    source_file.creator = named.creator;
    source_file
}

async fn load_file(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    loading: Loading,
    source_file: SourceFile,
    video: Option<OpenedVideo>,
    mode: MiningMode,
    progress: Channel<LoadingMessage>,
) -> Result<FileLoadResult, String> {
    let (tools, filters, anki_state, input_revision) = {
        let mut guard = state.lock().unwrap();
        let tools = guard
            .language_tools
            .clone()
            .ok_or_else(|| "Language tools are still loading".to_string())?;
        let anki_state = guard.anki_state();
        (
            tools,
            text_filter::compile_filters(&guard.settings),
            anki_state,
            guard.input_revision.clone(),
        )
    };

    let _ = progress.send(LoadingMessage::new("Processing file..."));

    let (base_terms, filter_result, sentences, file_comprehension) =
        process_source_file(&source_file, &tools, &filters, anki_state)
            .await
            .map_err(|e| e.to_string())?;
    if !state.lock().unwrap().may_install(&loading) {
        return Err(SUPERSEDED.into());
    }

    let opened =
        video.as_ref().map_or(source_file.original_file.clone(), |v| v.path.display().to_string());
    let paired =
        record_open(&app, &source_file, &sentences, filter_result.terms.len(), &opened, mode);
    let lines: Vec<&str> = sentences.iter().flat_map(Sentence::texts).collect();
    let mined_before = yomine::anki::mined::mined_before(
        &crate::batches::BatchSource::new(&source_file, &sentences).fingerprint,
        &lines,
    );
    let local_video = match &video {
        Some(video) => Some(video.path.clone()),
        None => paired
            .clone()
            .or_else(|| subtitles::sibling_video(std::path::Path::new(&source_file.original_file))),
    };
    if local_video.is_some() && local_video != paired {
        remember_video(&source_file, &sentences, local_video.as_deref());
    }
    let (subtitle_tracks, subtitle_track) =
        video.map_or((Vec::new(), None), |v| (v.tracks, Some(v.track)));

    let anki_known_lemmas =
        filter_result.anki_filtered.iter().map(|t| t.lemma_form.clone()).collect();

    let mut guard = state.lock().unwrap();
    if !Arc::ptr_eq(&guard.input_revision, &input_revision) {
        return Err("Dictionary or settings changed while loading; reopen the file".to_string());
    }
    let file = FileData {
        revision: Arc::new(()),
        source_file: Some(source_file),
        terms: filter_result.terms,
        base_terms,
        anki_known_lemmas,
        ignored_count: filter_result.ignore_filtered.len(),
        sentences,
        file_comprehension,
        browser: None,
        local_video,
        subtitle_tracks,
        subtitle_track,
    };
    make_way(&app, &mut guard, &loading, mode)?;
    let mut payload = install(&mut guard, file);
    payload.mined_before = mined_before;
    drop(guard);

    sync_after_loading(&app);

    let _ = progress.send(LoadingMessage::clear());
    Ok(payload)
}

#[tauri::command]
pub async fn load_asbplayer_media(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    player: State<'_, PlayerHandle>,
    media_id: String,
    track_numbers: Option<Vec<u32>>,
    title: String,
    subtitle_file_name: Option<String>,
    progress: Channel<LoadingMessage>,
) -> Result<FileLoadResult, String> {
    let loading = state.lock().unwrap().start_loading(LoadKind::Open);
    crate::background::MANUAL_PICK.store(true, std::sync::atomic::Ordering::Relaxed);
    load_asbplayer_into_state(
        &app,
        &player,
        &loading,
        media_id,
        track_numbers,
        title,
        subtitle_file_name,
        Some(&progress),
    )
    .await
    .map(|(payload, _)| payload)
}

/// The current subtitle file's name, without extensions. asbplayer can name a file after the
/// tab's page title plus earlier file names (`Page - 04.srt Show - 08.srt`), and Crunchyroll
/// keeps an earlier episode's page title, so only the last name is this file. Yomine's own
/// saved copy loaded back (`ep.srt.srt`) keeps the same name, so its batch still matches.
pub(crate) fn subtitle_stem(name: &str) -> &str {
    const EXTENSIONS: [&str; 4] = [".srt", ".ass", ".ssa", ".vtt"];
    let lower = name.to_ascii_lowercase();
    let mut pieces = Vec::new();
    let mut start = 0;
    let mut at = 0;
    while at < lower.len() {
        match EXTENSIONS.iter().find(|ext| lower[at..].starts_with(*ext)) {
            Some(ext) => {
                pieces.push(&name[start..at]);
                at += ext.len();
                start = at;
            }
            None => at += lower[at..].chars().next().map_or(1, char::len_utf8),
        }
    }
    pieces.push(&name[start..]);
    pieces
        .into_iter()
        .map(|piece| piece.trim_matches(|c: char| c.is_whitespace() || c == '-'))
        .rfind(|piece| !piece.is_empty())
        .unwrap_or(name.trim())
}

/// asbplayer names a streaming site's subtitles `<page title> - <file or track name>`. The
/// page title is dropped when the rest names an episode or film on its own
/// (`File 31625 - MegaPlay - [SubsPlease] Mushoku Tensei - 02`), and kept when the rest is
/// only a track label (`<episode title> - Watch on Crunchyroll - 日本語`).
fn without_page_title<'a>(stem: &'a str, page_title: &str) -> &'a str {
    let page_title = page_title.trim();
    let Some(rest) = stem
        .strip_prefix(page_title)
        .and_then(|rest| rest.strip_prefix(" - "))
        .filter(|_| !page_title.is_empty())
    else {
        return stem;
    };
    match filename_parser::parse_filename(&format!("{rest}.srt")) {
        filename_parser::MediaType::Generic { .. } => stem,
        _ => rest,
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum BrowserLoad {
    New,
    /// The open file already has these subtitles, and follows them to this video.
    StillOpen,
}

pub(crate) async fn fetch_video(
    player: &PlayerHandle,
    media_id: String,
    tracks: Option<Vec<u32>>,
    subtitle_file: Option<String>,
) -> Result<(BrowserVideo, Vec<yomine::websocket::RemoteSubtitle>), String> {
    let subtitles = player.get_subtitles(Some(media_id.clone()), tracks.clone()).await?;
    let srt = yomine::websocket::subtitles_to_srt(&subtitles);
    Ok((BrowserVideo { media_id, subtitle_file, tracks, srt }, subtitles))
}

/// Whether `open` is in the active tab with the subtitles it was opened with. Tracks can be named
/// alike, so their lines are read again.
pub(crate) async fn still_plays(
    player: &PlayerHandle,
    open: &BrowserVideo,
) -> Result<bool, String> {
    let has_name = |m: &BoundMedia| match &open.subtitle_file {
        Some(name) => m.loaded_subtitles.iter().any(|t| t.file_name == *name),
        None => !m.loaded_subtitles.is_empty(),
    };
    let media = player.get_bound_media().await?;
    if !media.iter().any(|m| m.id == open.media_id && m.active && has_name(m)) {
        return Ok(false);
    }
    let (now, _) = fetch_video(player, open.media_id.clone(), open.tracks.clone(), None).await?;
    Ok(now.srt == open.srt)
}

#[tauri::command]
pub async fn is_open_video_playing(
    state: State<'_, Mutex<AppState>>,
    player: State<'_, PlayerHandle>,
) -> Result<bool, String> {
    let open = state.lock().unwrap().file.browser.clone();
    match open {
        Some(open) => still_plays(&player, &open).await,
        None => Ok(false),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn load_asbplayer_into_state(
    app: &AppHandle,
    player: &PlayerHandle,
    loading: &Loading,
    media_id: String,
    track_numbers: Option<Vec<u32>>,
    title: String,
    subtitle_file_name: Option<String>,
    progress: Option<&Channel<LoadingMessage>>,
) -> Result<(FileLoadResult, BrowserLoad), String> {
    let state = app.state::<Mutex<AppState>>();
    let (tools, filters, anki_state, input_revision) = {
        let mut guard = state.lock().unwrap();
        let tools = guard
            .language_tools
            .clone()
            .ok_or_else(|| "Language tools are still loading".to_string())?;
        let anki_state = guard.anki_state();
        (
            tools,
            text_filter::compile_filters(&guard.settings),
            anki_state,
            guard.input_revision.clone(),
        )
    };

    let file_name = subtitle_file_name.filter(|n| !n.trim().is_empty());
    let send = |msg: &str| {
        if let Some(p) = progress {
            let _ = p.send(LoadingMessage::new(msg));
        }
    };
    send("Fetching subtitles from asbplayer...");
    let (video, subtitles) = fetch_video(player, media_id, track_numbers, file_name).await?;
    if subtitles.is_empty() {
        return Err("asbplayer returned no subtitles for this media — load a subtitle file in \
                    asbplayer first"
            .to_string());
    }
    {
        let mut guard = state.lock().unwrap();
        if guard.rebind(loading, &video) {
            let payload = load_result(&guard.file).expect("a bound file has a source_file");
            return Ok((payload, BrowserLoad::StillOpen));
        }
    }

    let title = if title.trim().is_empty() { "asbplayer video".to_string() } else { title };
    let (stem, display_title, creator) = match &video.subtitle_file {
        Some(name) => {
            let full = subtitle_stem(name);
            let stem = without_page_title(full, &title).to_string();
            let media_info = filename_parser::parse_filename(&format!("{stem}.srt"));
            // The page title can name the site (`Watch on Crunchyroll`).
            let metadata =
                filename_parser::parse_filename(&format!("{full}.srt")).get_metadata_string();
            (
                stem,
                media_info.display_title(),
                if metadata.is_empty() { None } else { Some(metadata) },
            )
        }
        None => (title.clone(), title, None),
    };
    let mut source_file = SourceFile {
        id: DEFAULT_SOURCE_FILE_ID,
        source: Some("asbplayer".to_string()),
        file_type: SourceFileType::Other("asbplayer".to_string()),
        title: display_title,
        creator,
        original_file: format!("asbplayer://{}", video.media_id),
        epub_chapters: None,
        epub_label: None,
    };

    let sentences: Vec<_> = subtitles
        .iter()
        .enumerate()
        .filter_map(|(id, cue)| cue.to_sentence(id, source_file.id))
        .collect();
    if sentences.is_empty() {
        return Err("The subtitles were empty after cleanup".to_string());
    }

    send("Processing subtitles...");
    let (base_terms, filter_result, sentences, file_comprehension) =
        process_sentences(sentences, &tools, &filters, anki_state)
            .await
            .map_err(|e| e.to_string())?;

    let anki_known_lemmas =
        filter_result.anki_filtered.iter().map(|t| t.lemma_form.clone()).collect();
    // Held until the file is installed: Close must not find its copy saved or its history written.
    let mut guard = state.lock().unwrap();
    if !Arc::ptr_eq(&guard.input_revision, &input_revision) {
        return Err(
            "Dictionary or settings changed while loading; reopen the subtitles".to_string()
        );
    }
    make_way(app, &mut guard, loading, MiningMode::Asbplayer)?;
    let copies = yomine::persistence::get_app_data_dir().join("asbplayer_subtitles");
    if let Some(saved) = save_subtitles_srt(&copies, &video.srt, &stem) {
        source_file.file_type = SourceFileType::SRT;
        source_file.original_file = saved;
    }
    let local_video = record_open(
        app,
        &source_file,
        &sentences,
        filter_result.terms.len(),
        &source_file.original_file,
        MiningMode::Asbplayer,
    );
    let file = FileData {
        revision: Arc::new(()),
        source_file: Some(source_file),
        terms: filter_result.terms,
        base_terms,
        anki_known_lemmas,
        ignored_count: filter_result.ignore_filtered.len(),
        sentences,
        file_comprehension,
        browser: Some(video),
        local_video,
        subtitle_tracks: Vec::new(),
        subtitle_track: None,
    };
    let payload = install(&mut guard, file);
    drop(guard);

    sync_after_loading(app);

    if let Some(p) = progress {
        let _ = p.send(LoadingMessage::clear());
    }
    Ok((payload, BrowserLoad::New))
}

#[tauri::command]
pub async fn refresh_terms(app: AppHandle) -> Result<(), String> {
    anki_sync::sync(&app, true).await?;
    match anki_sync::refresh(&app, anki_sync::Refresh::Full).await? {
        anki_sync::RefreshOutcome::Done => Ok(()),
        anki_sync::RefreshOutcome::NoVocab => {
            Err("Anki returned no cards — check the note types mapped in Anki settings".to_string())
        }
    }
}

#[tauri::command]
pub fn get_terms(state: State<'_, Mutex<AppState>>) -> Option<FileLoadResult> {
    load_result(&state.lock().unwrap().file)
}

#[tauri::command]
pub async fn reload_current_file(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    progress: Channel<LoadingMessage>,
) -> Result<FileLoadResult, String> {
    let (loading, tools, filters, source_file, anki_state, input_revision) = {
        let mut guard = state.lock().unwrap();
        let tools = guard
            .language_tools
            .clone()
            .ok_or_else(|| "Language tools are still loading".to_string())?;
        let source_file =
            guard.file.source_file.clone().ok_or_else(|| "No file is loaded".to_string())?;
        let anki_state = guard.anki_state();
        (
            guard.start_loading(LoadKind::Reload),
            tools,
            text_filter::compile_filters(&guard.settings),
            source_file,
            anki_state,
            guard.input_revision.clone(),
        )
    };
    if !std::path::Path::new(&source_file.original_file).exists() {
        return Err(
            "The loaded file no longer exists on disk — reload it from its source".to_string()
        );
    }

    let _ = progress.send(LoadingMessage::new("Reprocessing file..."));
    let (base_terms, filter_result, sentences, file_comprehension) =
        process_source_file(&source_file, &tools, &filters, anki_state)
            .await
            .map_err(|e| e.to_string())?;

    let anki_known_lemmas =
        filter_result.anki_filtered.iter().map(|t| t.lemma_form.clone()).collect();
    let mut guard = state.lock().unwrap();
    if !Arc::ptr_eq(&guard.input_revision, &input_revision) {
        return Err("Dictionary or settings changed while loading; reload the file".to_string());
    }
    let file = FileData {
        revision: Arc::new(()),
        source_file: Some(source_file),
        terms: filter_result.terms,
        base_terms,
        anki_known_lemmas,
        ignored_count: filter_result.ignore_filtered.len(),
        sentences,
        file_comprehension,
        browser: guard.file.browser.clone(),
        local_video: guard.file.local_video.clone(),
        subtitle_tracks: guard.file.subtitle_tracks.clone(),
        subtitle_track: guard.file.subtitle_track.clone(),
    };
    let mode = guard.settings.mining_mode;
    make_way(&app, &mut guard, &loading, mode)?;
    let payload = install(&mut guard, file);
    drop(guard);

    sync_after_loading(&app);

    let _ = progress.send(LoadingMessage::clear());
    Ok(payload)
}

pub(crate) struct SourceRecord {
    fingerprint: String,
    kind: &'static str,
    title: String,
    creator: Option<String>,
    char_count: usize,
    runtime_ms: Option<i64>,
    lines: Vec<String>,
    /// `lines`, and each as it was with its bracketed readings.
    texts: Vec<String>,
}

impl SourceRecord {
    pub fn new(source_file: &SourceFile, sentences: &[Sentence]) -> Self {
        Self {
            fingerprint: crate::batches::BatchSource::new(source_file, sentences).fingerprint,
            kind: match source_file.file_type {
                SourceFileType::SRT | SourceFileType::SSA => "subtitles",
                SourceFileType::TXT => "text",
                SourceFileType::EPUB => "epub",
                SourceFileType::Other(_) => "other",
            },
            title: source_file.title.clone(),
            creator: source_file.creator.clone(),
            char_count: sentences.iter().map(|s| s.text.chars().count()).sum(),
            runtime_ms: sentences
                .iter()
                .filter_map(|s| s.timestamp.as_ref())
                .map(|t| (t.to_secs().1 * 1000.0).round() as i64)
                .max(),
            lines: sentences.iter().map(|s| s.text.clone()).collect(),
            texts: sentences.iter().flat_map(Sentence::texts).map(String::from).collect(),
        }
    }

    fn info(&self) -> db::sources::SourceInfo<'_> {
        db::sources::SourceInfo {
            fingerprint: &self.fingerprint,
            kind: self.kind,
            title: &self.title,
            creator: self.creator.as_deref(),
            char_count: self.char_count,
            runtime_ms: self.runtime_ms,
        }
    }

    fn spawn_match(&self, app: &AppHandle, name: &str) {
        if self.kind == "subtitles" {
            let (fingerprint, lines) = (self.fingerprint.clone(), self.lines.clone());
            crate::media_match::spawn(app.clone(), fingerprint, name.to_string(), lines);
        }
    }
}

fn record_open(
    app: &AppHandle,
    source_file: &SourceFile,
    sentences: &[Sentence],
    term_count: usize,
    opened: &str,
    mode: MiningMode,
) -> Option<PathBuf> {
    let record = SourceRecord::new(source_file, sentences);
    let path = opened;
    let open = db::sources::Open {
        path,
        title: &source_file.title,
        label: source_file.epub_label.as_deref(),
        creator: source_file.creator.as_deref(),
        term_count: Some(term_count as i64),
        file_size: std::fs::metadata(path).map(|m| m.len() as i64).ok(),
        opened_at: db::now_ms(),
        mode: Some(mode),
    };
    let parts = source_file.epub_chapters.as_deref().unwrap_or_default();
    let recorded = db::with(|conn| {
        db::sources::record_open(conn, &record.info(), &open, &record.texts, parts)?;
        db::sources::video(conn, &record.fingerprint)
    });
    record.spawn_match(app, opened);
    recorded
        .unwrap_or_else(|e| {
            eprintln!("Failed to record the file in history: {e}");
            None
        })
        .map(PathBuf::from)
}

pub(crate) fn record_unopened(
    app: &AppHandle,
    record: &SourceRecord,
    video: &str,
    batch_started_at: i64,
) {
    let harvest = db::sources::Open {
        path: video,
        title: &record.title,
        label: None,
        creator: record.creator.as_deref(),
        term_count: None,
        file_size: std::fs::metadata(video).map(|m| m.len() as i64).ok(),
        opened_at: batch_started_at,
        mode: Some(MiningMode::Local),
    };
    let recorded = db::with(|conn| {
        db::sources::record_harvested(conn, &record.info(), &harvest, &record.texts)
    });
    if let Err(e) = recorded {
        eprintln!("Failed to record the source in history: {e}");
    }
    record.spawn_match(app, video);
}

fn remember_video(
    source_file: &SourceFile,
    sentences: &[Sentence],
    video: Option<&std::path::Path>,
) {
    let fingerprint = crate::batches::BatchSource::new(source_file, sentences).fingerprint;
    let path = video.map(|v| v.display().to_string());
    if let Err(e) = db::with(|conn| db::sources::set_video(conn, &fingerprint, path.as_deref())) {
        eprintln!("Failed to remember the paired video: {e}");
    }
}

#[tauri::command]
pub fn close_file(state: State<'_, Mutex<AppState>>) -> Result<(), String> {
    if crate::batches::RUNNING.load(std::sync::atomic::Ordering::Relaxed) {
        return Err("Finish or stop the batch before closing its file".into());
    }
    state.lock().unwrap().close_file();
    Ok(())
}

#[tauri::command]
pub fn pair_video(
    state: State<'_, Mutex<AppState>>,
    path: Option<String>,
) -> Result<Option<FileLoadResult>, String> {
    let mut guard = state.lock().unwrap();
    let fingerprint = crate::batches::BatchSource::from_file(&guard.file)?.fingerprint;
    if path.as_ref().is_some_and(|p| !std::path::Path::new(p).is_file()) {
        return Err("That video no longer exists".into());
    }
    db::with(|conn| db::sources::set_video(conn, &fingerprint, path.as_deref()))?;
    guard.file.local_video = path.map(PathBuf::from);
    Ok(load_result(&guard.file))
}

#[tauri::command]
pub async fn get_recent_files() -> Result<Vec<RecentFileEntry>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let mut recent = db::with(|conn| db::sources::recent(conn))?;
        let missing = missing_paths(recent.iter().map(|e| e.file_path.clone()).collect());
        recent.retain(|e| !missing.contains(&e.file_path));
        for entry in &mut recent {
            entry.media = entry.media.take().map(catalog::displayed);
        }
        Ok(recent)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn save_subtitles_srt(dir: &std::path::Path, srt: &str, title: &str) -> Option<String> {
    if let Err(e) = std::fs::create_dir_all(dir) {
        eprintln!("[asbplayer] Failed to create subtitle dir: {e}");
        return None;
    }
    // Windows forbids these in file names; their full-width forms read the same once titles
    // are normalized for matching. The cap keeps the whole path under Windows' 260.
    let stem: String = title
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => {
                char::from_u32(c as u32 + 0xFEE0).unwrap_or('_')
            }
            c => c,
        })
        .take(150)
        .collect();
    let stem = stem.trim();
    let path = dir.join(format!("{}.srt", if stem.is_empty() { "asbplayer video" } else { stem }));
    match std::fs::write(&path, srt) {
        Ok(()) => Some(path.display().to_string()),
        Err(e) => {
            eprintln!("[asbplayer] Failed to save subtitles to {}: {e}", path.display());
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        subtitle_stem,
        without_page_title,
    };

    #[test]
    fn a_streaming_page_title_is_dropped_before_a_release_name() {
        assert_eq!(
            without_page_title(
                "File 31625 - MegaPlay - [SubsPlease] Mushoku Tensei - 02v2 (1080p) [7A771BA7].ja",
                "File 31625 - MegaPlay"
            ),
            "[SubsPlease] Mushoku Tensei - 02v2 (1080p) [7A771BA7].ja"
        );
        let crunchyroll = "Demon Slayer: Kimetsu no Yaiba The Hashira Unite - Watch on Crunchyroll";
        let track = format!("{crunchyroll} - 日本語");
        assert_eq!(without_page_title(&track, crunchyroll), track);
    }

    #[test]
    fn a_resaved_copy_keeps_the_original_stem() {
        for name in ["Show - 04.srt", "Show - 04.srt.srt.srt", "Show - 04.SRT.ass"] {
            assert_eq!(subtitle_stem(name), "Show - 04");
        }
        assert_eq!(subtitle_stem("Show v1.2.srt"), "Show v1.2");
        assert_eq!(subtitle_stem("Page - Watch on - Show - 04.srt Show - 08.srt"), "Show - 08");
        assert_eq!(subtitle_stem("Page - Show - 04.srt Show - 08.srt.srt"), "Show - 08");
    }
}
