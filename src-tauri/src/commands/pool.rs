//! Pool mining: finding and analyzing many videos without opening any of them.

use std::{
    collections::HashMap,
    path::{
        Path,
        PathBuf,
    },
    sync::{
        atomic::{
            AtomicU64,
            Ordering,
        },
        Mutex,
    },
};

use serde::Serialize;
use tauri::{
    ipc::Channel,
    State,
};
use yomine::{
    anki::mined::{
        self,
        MinedBefore,
    },
    core::{
        pipeline::process_source_file,
        text_filter,
        Term,
    },
    media::{
        ffmpeg,
        subtitles,
    },
};

use super::file::{
    no_japanese_subtitles,
    queued_video,
    video_source_file,
    video_subtitles,
    VideoSubtitles,
};
use crate::{
    batches::BatchSource,
    dto::{
        term_spans_by_sentence,
        QueuedVideoDto,
        SentenceDto,
    },
    state::AppState,
};

/// Bumped to stop the analysis running.
static ANALYSIS: AtomicU64 = AtomicU64::new(0);

#[derive(Serialize, Clone)]
pub struct PoolFolderDto {
    pub path: String,
    pub videos: Vec<PoolVideoDto>,
}

#[derive(Serialize, Clone)]
pub struct PoolVideoDto {
    #[serde(flatten)]
    pub video: QueuedVideoDto,
    /// A Japanese or untagged subtitle file sits beside it. Without one, reading it looks
    /// for an embedded track.
    pub subtitles_beside: bool,
    /// Without a subtitle file beside it: whether it holds a Japanese or untagged text track,
    /// as one video of its release showed. `None` when that couldn't be checked.
    pub subtitles_inside: Option<bool>,
}

/// Tauri delivers a large channel message by a fetch of its own, so the command can return
/// before it arrives; `Done`, sent last, is what says every message has.
#[derive(Serialize, Clone)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScanEvent {
    Folder(PoolFolderDto),
    Done,
}

/// The folders under each of `roots` that hold videos, each sent once read. Probing a video
/// reads only its header, so one video of each release without subtitle files is probed for
/// an embedded track.
#[tauri::command]
pub async fn scan_pool_folders(
    state: State<'_, Mutex<AppState>>,
    roots: Vec<String>,
    folders: Channel<ScanEvent>,
) -> Result<(), String> {
    let ffmpeg_path = state.lock().unwrap().settings.ffmpeg_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let configured = Some(ffmpeg_path.trim()).filter(|p| !p.is_empty());
        let ffmpeg = ffmpeg::find(configured.map(Path::new));
        for root in roots {
            subtitles::video_folders(&PathBuf::from(root), &mut |folder, videos| {
                let mut releases: HashMap<String, Option<bool>> = HashMap::new();
                let mut inside = |video: &Path| {
                    let ffmpeg = ffmpeg.as_ref()?;
                    *releases
                        .entry(release(video))
                        .or_insert_with(|| subtitles::has_minable_track(video, ffmpeg).ok())
                };
                let videos = videos
                    .iter()
                    .map(|(video, beside)| PoolVideoDto {
                        video: queued_video(video),
                        subtitles_beside: *beside,
                        subtitles_inside: if *beside { None } else { inside(video) },
                    })
                    .collect();
                let _ = folders.send(ScanEvent::Folder(PoolFolderDto {
                    path: folder.display().to_string(),
                    videos,
                }));
            });
        }
        let _ = folders.send(ScanEvent::Done);
    })
    .await
    .map_err(|e| e.to_string())
}

/// The release a video is from, as its group's name in the file name (`[LostYears] … .mkv`,
/// `… -ToonsHub.mkv`), or the name without its numbers: what one of its episodes holds, the
/// others do too.
fn release(video: &Path) -> String {
    let stem = video.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let group = match stem.strip_prefix('[').and_then(|s| s.split_once(']')) {
        Some((group, _)) => Some(group),
        None => stem.rsplit_once('-').map(|(_, group)| group).filter(|g| !g.contains(' ')),
    };
    let extension = video.extension().map(|e| e.to_string_lossy()).unwrap_or_default();
    match group {
        Some(group) => format!("{group}.{extension}"),
        None => stem.chars().filter(|c| !c.is_ascii_digit()).collect(),
    }
}

/// A video read for the pool: what opening it would show, without opening it.
#[derive(Serialize, Clone)]
pub struct PoolFileDto {
    pub path: String,
    pub title: String,
    pub batch_source: BatchSource,
    pub terms: Vec<Term>,
    pub sentences: Vec<SentenceDto>,
    pub mined_before: Option<MinedBefore>,
}

/// Sent like `ScanEvent`, with `Done` last.
#[derive(Serialize, Clone)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PoolEvent {
    Read(Box<PoolFileDto>),
    Failed {
        path: String,
        message: String,
        /// It has no Japanese subtitles, beside it or inside.
        no_subtitles: bool,
    },
    Done,
}

/// Reads each video's Japanese subtitles and finds their terms the way opening it would,
/// each sent once read. Records nothing in the history, and the open file stays open.
#[tauri::command]
pub async fn analyze_pool(
    state: State<'_, Mutex<AppState>>,
    paths: Vec<String>,
    files: Channel<PoolEvent>,
) -> Result<(), String> {
    let run = ANALYSIS.fetch_add(1, Ordering::SeqCst) + 1;
    let (tools, filters, ffmpeg_path) = {
        let guard = state.lock().unwrap();
        let tools = guard
            .language_tools
            .clone()
            .ok_or_else(|| "Language tools are still loading".to_string())?;
        (tools, text_filter::compile_filters(&guard.settings), guard.settings.ffmpeg_path.clone())
    };
    let stopped = || ANALYSIS.load(Ordering::SeqCst) != run;
    for path in paths {
        if stopped() {
            break;
        }
        let anki_state = state.lock().unwrap().anki_state();
        let read = read(&path, &tools, &filters, anki_state, &ffmpeg_path, &stopped).await;
        // A video stopped partway is left unread.
        if stopped() {
            break;
        }
        let event = match read {
            Ok(file) => PoolEvent::Read(Box::new(file)),
            Err(Unread { message, no_subtitles }) => {
                PoolEvent::Failed { path, message, no_subtitles }
            }
        };
        let _ = files.send(event);
    }
    let _ = files.send(PoolEvent::Done);
    Ok(())
}

#[tauri::command]
pub fn stop_pool_analysis() {
    ANALYSIS.fetch_add(1, Ordering::SeqCst);
}

struct Unread {
    message: String,
    no_subtitles: bool,
}

impl From<String> for Unread {
    fn from(message: String) -> Self {
        Self { message, no_subtitles: false }
    }
}

async fn read(
    path: &str,
    tools: &yomine::core::LanguageTools,
    filters: &[text_filter::CompiledFilter],
    anki_state: Option<std::sync::Arc<yomine::anki::AnkiState>>,
    ffmpeg_path: &str,
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<PoolFileDto, Unread> {
    let video = PathBuf::from(path);
    let found = video.clone();
    let ffmpeg_path = ffmpeg_path.to_string();
    let VideoSubtitles { all, tracks, chosen } =
        tauri::async_runtime::spawn_blocking(move || video_subtitles(&found, None, &ffmpeg_path))
            .await
            .map_err(|e| e.to_string())??;
    let chosen = chosen.map(|i| &tracks[i]).ok_or_else(|| Unread {
        message: no_japanese_subtitles(&video, &all),
        no_subtitles: true,
    })?;
    if stopped() {
        return Err("Stopped".to_string().into());
    }
    let source_file = video_source_file(path, chosen);
    let (base_terms, filter_result, sentences, _) =
        process_source_file(&source_file, tools, filters, anki_state)
            .await
            .map_err(|e| e.to_string())?;
    let batch_source = BatchSource::new(&source_file, &sentences);
    let lines: Vec<&str> = sentences.iter().map(|s| s.text.as_str()).collect();
    let mined_before = mined::mined_before(&batch_source.fingerprint, &lines);
    let known = filter_result.anki_filtered.iter().map(|t| t.lemma_form.clone()).collect();
    let spans = term_spans_by_sentence(&base_terms, &known);
    Ok(PoolFileDto {
        path: path.to_string(),
        title: source_file.title.clone(),
        batch_source,
        terms: filter_result.terms,
        sentences: sentences
            .iter()
            .map(|s| SentenceDto::from_sentence(s, spans.get(&s.id).map_or(&[], Vec::as_slice)))
            .collect(),
        mined_before,
    })
}
