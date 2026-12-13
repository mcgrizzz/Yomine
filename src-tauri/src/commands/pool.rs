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
        Arc,
        Mutex,
    },
    time::Instant,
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

use super::{
    file::{
        no_japanese_subtitles,
        queued_video,
        video_source_file,
        video_subtitles,
        SourceRecord,
        VideoSubtitles,
    },
    mining::Steps,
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
/// Bumped by each scan, which stops the last one's probes.
static SCAN: AtomicU64 = AtomicU64::new(0);
/// Each video read this session, by fingerprint.
static READ: Mutex<Option<HashMap<String, Arc<ReadVideo>>>> = Mutex::new(None);

/// What mining a video's picks needs, kept from reading it so they mine without opening it.
pub(crate) struct ReadVideo {
    pub source: BatchSource,
    pub video: String,
    /// UniDic's lexeme for each term, keyed like `termKey`: "{lemma} {reading}".
    pub lexemes: HashMap<String, String>,
    pub record: SourceRecord,
}

/// The video read as `source`, if it was read this session.
pub(crate) fn read_video(source: &BatchSource) -> Option<Arc<ReadVideo>> {
    let read = READ.lock().unwrap();
    read.as_ref()?.get(&source.fingerprint).filter(|r| r.source.matches(source)).cloned()
}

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
}

/// Tauri delivers a large channel message by a fetch of its own, so the command can return
/// before it arrives; `Done`, sent last, is what says every message has.
#[derive(Serialize, Clone)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScanEvent {
    Folder(PoolFolderDto),
    /// Every folder is sent; probes follow.
    Listed,
    /// Whether a video without a subtitle file beside it holds a Japanese or untagged text
    /// track; `None` when it couldn't be checked.
    Probed {
        path: String,
        inside: Option<bool>,
    },
    Done,
}

/// The folders under each of `roots` that hold videos, each sent once read, then each video
/// without a subtitle file beside it probed for an embedded track, except in `excluded`
/// folders. A probe reads only the video's header; a later scan stops the probes.
#[tauri::command]
pub async fn scan_pool_folders(
    state: State<'_, Mutex<AppState>>,
    roots: Vec<String>,
    excluded: Vec<String>,
    folders: Channel<ScanEvent>,
) -> Result<(), String> {
    let scan = SCAN.fetch_add(1, Ordering::SeqCst) + 1;
    let ffmpeg_path = state.lock().unwrap().settings.ffmpeg_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut unprobed = Vec::new();
        for root in roots {
            subtitles::video_folders(&PathBuf::from(root), &mut |folder, videos| {
                if !excluded.iter().any(|e| folder.starts_with(e)) {
                    unprobed.extend(
                        videos.iter().filter(|(_, beside)| !beside).map(|(v, _)| v.clone()),
                    );
                }
                let _ = folders.send(ScanEvent::Folder(PoolFolderDto {
                    path: folder.display().to_string(),
                    videos: videos
                        .iter()
                        .map(|(video, beside)| PoolVideoDto {
                            video: queued_video(video),
                            subtitles_beside: *beside,
                        })
                        .collect(),
                }));
            });
        }
        let _ = folders.send(ScanEvent::Listed);
        let configured = Some(ffmpeg_path.trim()).filter(|p| !p.is_empty());
        let ffmpeg = ffmpeg::find(configured.map(Path::new));
        for video in unprobed {
            if SCAN.load(Ordering::SeqCst) != scan {
                break;
            }
            let inside = ffmpeg.as_ref().and_then(|f| subtitles::has_minable_track(&video, f).ok());
            let _ = folders.send(ScanEvent::Probed { path: video.display().to_string(), inside });
        }
        let _ = folders.send(ScanEvent::Done);
    })
    .await
    .map_err(|e| e.to_string())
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
    /// How long reading it took, step by step.
    pub steps: Steps,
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

/// Saves a pool run's step timings as `pool-timings/{started}.json` in the profile folder,
/// until runs are kept as sessions.
#[tauri::command]
pub fn save_pool_timings(started: u64, report: serde_json::Value) -> Result<(), String> {
    let dir = yomine::persistence::get_profile_dir().join("pool-timings");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{started}.json")), json).map_err(|e| e.to_string())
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
    let mut steps = Steps::default();
    let at = Instant::now();
    let video = PathBuf::from(path);
    let found = video.clone();
    let ffmpeg_path = ffmpeg_path.to_string();
    let VideoSubtitles { all, tracks, chosen } =
        tauri::async_runtime::spawn_blocking(move || video_subtitles(&found, None, &ffmpeg_path))
            .await
            .map_err(|e| e.to_string())??;
    steps.since("subtitles", at);
    let chosen = chosen.map(|i| &tracks[i]).ok_or_else(|| Unread {
        message: no_japanese_subtitles(&video, &all),
        no_subtitles: true,
    })?;
    if stopped() {
        return Err("Stopped".to_string().into());
    }
    let source_file = video_source_file(path, chosen);
    let at = Instant::now();
    let (base_terms, filter_result, sentences, _) =
        process_source_file(&source_file, tools, filters, anki_state)
            .await
            .map_err(|e| e.to_string())?;
    steps.since("process", at);
    let batch_source = BatchSource::new(&source_file, &sentences);
    let lines: Vec<&str> = sentences.iter().map(|s| s.text.as_str()).collect();
    let at = Instant::now();
    let mined_before = mined::count_mined_before(&batch_source.fingerprint, &lines);
    steps.since("mined_before", at);
    let known = filter_result.anki_filtered.iter().map(|t| t.lemma_form.clone()).collect();
    let spans = term_spans_by_sentence(&base_terms, &known);
    let mut lexemes = HashMap::new();
    for term in &filter_result.terms {
        if let Some(lexeme) = &term.lexeme {
            let key = format!("{} {}", term.lemma_form, term.lemma_reading);
            lexemes.entry(key).or_insert_with(|| lexeme.clone());
        }
    }
    let read = ReadVideo {
        source: batch_source.clone(),
        video: path.to_string(),
        lexemes,
        record: SourceRecord::new(&source_file, &sentences),
    };
    READ.lock()
        .unwrap()
        .get_or_insert_default()
        .insert(batch_source.fingerprint.clone(), Arc::new(read));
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
        steps,
    })
}
