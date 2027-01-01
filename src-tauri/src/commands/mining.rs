use std::{
    collections::HashMap,
    sync::Mutex,
    time::{
        Duration,
        Instant,
    },
};

use tauri::{
    ipc::Channel,
    State,
};
use yomine::{
    anki::{
        self,
        mined,
        AnkiError,
        CreateOutcome,
        FieldMapping,
        NewNote,
    },
    core::{
        settings::MiningMode,
        YomineError,
    },
    yomitan::{
        self,
        EntryChoice,
        MediaItem,
    },
};

use super::pool;
use crate::{
    batches::{
        self,
        BatchItem,
        BatchRecord,
        BatchSource,
        Failure,
        FailureKind,
        FailureScope,
        Fallback,
        Media,
        Outcome,
        Part,
    },
    dto::{
        CardFormatDto,
        DefaultEntryDto,
        DefinitionEntryDto,
        MinedStateDto,
        TimeStampDto,
        YomitanStatusDto,
    },
    events::LoadingMessage,
    media::{
        media_fields,
        Cut,
        EnrichError,
        LineMedia,
        MediaSource,
        Preview,
    },
    player_task::PlayerHandle,
    state::AppState,
};

const MATCH_LOOKUP_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(serde::Deserialize, Clone)]
pub struct MineOptions {
    record: bool,
    require_dictionary_media: bool,
}

#[derive(serde::Serialize)]
pub struct BatchStep {
    batch: BatchRecord,
    failure: Option<Failure>,
    preview_file: Option<String>,
    preview_image: Option<String>,
    steps: Steps,
}

#[derive(serde::Serialize, Clone, Default)]
pub struct Steps(Vec<(&'static str, u64)>);

impl Steps {
    pub fn since(&mut self, step: &'static str, start: Instant) {
        self.0.push((step, start.elapsed().as_millis() as u64));
    }
}

#[tauri::command]
pub async fn mine_batch_item(
    state: State<'_, Mutex<AppState>>,
    player: State<'_, PlayerHandle>,
    batch_id: String,
    item_index: usize,
    media_target: Option<String>,
    options: MineOptions,
    progress: Channel<LoadingMessage>,
) -> Result<BatchStep, String> {
    let _operation =
        batches::OPERATION.try_lock().map_err(|_| "Mining or undo is already running")?;
    let started = Instant::now();
    let mut steps = Steps::default();
    let at = Instant::now();
    let mut batch = batches::load_for_profile(&batch_id, "continue it").await?;
    steps.since("profile", at);
    let item = batch.items.get(item_index).ok_or("Batch item not found")?.clone();
    let (url, source, local_mappings, lexeme) = {
        let state = state.lock().unwrap();
        let read = batch.video.as_deref().and_then(pool::read_video);
        let lexeme = if let Some(read) = read.filter(|r| r.source.matches(&batch.source)) {
            read.lexemes.get(&item.key).cloned()
        } else if BatchSource::from_file(&state.file).is_ok_and(|s| batch.source.matches(&s)) {
            (!item.adhoc).then(|| row_lexeme(&state.file, &item.key)).flatten()
        } else {
            return Err("Load the original source before retrying this batch".into());
        };
        let source = batch_media(&state, &batch, media_target);
        (
            state.settings.yomitan_url.clone(),
            source,
            (batch.video.is_some() || state.settings.mining_mode == MiningMode::Local)
                .then(|| state.settings.anki_model_mappings.clone())
                .filter(|_| item.mine_media && options.record),
            lexeme,
        )
    };
    let (mut preview_file, mut preview_image) = (None, None);
    let result = async {
        let mut show = |preview| match preview {
            Some(Preview::AnkiFile(file)) => preview_file = Some(file),
            Some(Preview::DataUri(uri)) => preview_image = Some(uri),
            None => {}
        };
        match item.outcome {
            Outcome::Unattempted | Outcome::Failed { .. } => {
                let preview = mine(
                    &url,
                    &item,
                    lexeme,
                    options,
                    &progress,
                    &mut batch,
                    item_index,
                    local_mappings.as_ref(),
                    source.as_ref().ok(),
                    &mut steps,
                )
                .await?;
                show(preview);
            }
            Outcome::Created { note_id, media, .. } if media.missing() => {
                let source = source
                    .as_ref()
                    .map_err(|reason| Failure::new("Local video", FailureScope::Shared, reason))?;
                let at = Instant::now();
                source.validate(&player).await?;
                let media = media.with_missing(Part::Pending);
                batches::checkpoint(
                    &mut batch,
                    item_index,
                    Outcome::Created { note_id, media, error: None },
                )?;
                let attached = source
                    .attach(
                        &player,
                        note_id,
                        item.timestamp.as_ref(),
                        media,
                        batch.collection.as_deref(),
                        &progress,
                    )
                    .await;
                steps.since("attach", at);
                show(attached.preview);
                let failure = attached.error.map(|e| e.failure());
                batches::checkpoint(
                    &mut batch,
                    item_index,
                    Outcome::Created { note_id, media: attached.media, error: failure.clone() },
                )?;
                if let Some(failure) = failure {
                    return Err(failure);
                }
            }
            Outcome::Attempting { ref key } => {
                let anki = anki::current();
                match key.as_deref().and_then(unconfirmed) {
                    Some(request) if anki.can_resend_create() => {
                        let preview =
                            create(&anki, request, &item, &mut batch, item_index, &mut steps)
                                .await?;
                        show(preview);
                    }
                    _ => return Err(unconfirmed_stop(None)),
                }
            }
            _ => {
                return Err(Failure::new(
                    "Batch recovery",
                    FailureScope::Stop,
                    "This item cannot be retried automatically",
                ))
            }
        }
        Ok(())
    }
    .await;
    let mut failure = result.err();
    if let Some(error) = &failure {
        if error.scope != FailureScope::Stop {
            let outcome = match &batch.items[item_index].outcome {
                Outcome::Unattempted | Outcome::Failed { .. } => {
                    Some(Outcome::Failed { error: error.clone() })
                }
                Outcome::Created { note_id, media, .. } => Some(Outcome::Created {
                    note_id: *note_id,
                    media: *media,
                    error: Some(error.clone()),
                }),
                _ => None,
            };
            if let Some(outcome) = outcome {
                if let Err(storage) = batches::checkpoint(&mut batch, item_index, outcome) {
                    failure = Some(storage);
                }
            }
        }
    }
    steps.since("total", started);
    Ok(BatchStep { batch, failure, preview_file, preview_image, steps })
}

fn row_lexeme(file: &crate::state::FileData, key: &str) -> Option<String> {
    let (lemma, reading) = key.split_once(' ')?;
    file.base_terms
        .iter()
        .find(|t| t.lemma_form == lemma && t.lemma_reading == reading)?
        .lexeme
        .clone()
}

async fn request_failure(yomitan_url: &str, term: &str, error: YomineError) -> Failure {
    if let Err(e) = yomitan::get_version(yomitan_url).await {
        return Failure::new("Yomitan connection", FailureScope::Shared, e);
    }
    let message = if matches!(&error, YomineError::Reqwest(e) if e.is_timeout()) {
        format!("Yomitan didn't finish rendering 「{term}」 in time")
    } else {
        format!("Yomitan dropped the request for 「{term}」: {error}")
    };
    Failure::new("Rendering card", FailureScope::Unknown, message).with_kind(FailureKind::Transient)
}

/// A harvest's batch is cut from the video it read, whatever file is open.
fn batch_media(
    state: &AppState,
    batch: &BatchRecord,
    media_target: Option<String>,
) -> Result<MediaSource, String> {
    match &batch.video {
        Some(video) => Ok(MediaSource::local(state, video.into())),
        None => MediaSource::for_file(state, media_target),
    }
}

fn preview_source(state: &AppState, video: Option<&str>) -> Option<MediaSource> {
    match video {
        Some(video) => Some(MediaSource::local(state, video.into())),
        None => MediaSource::for_file(state, None).ok(),
    }
}

#[tauri::command]
pub fn prepare_media(
    state: State<'_, Mutex<AppState>>,
    cues: Vec<TimeStampDto>,
    video: Option<String>,
) -> Result<(), String> {
    if let Some(source) = preview_source(&state.lock().unwrap(), video.as_deref()) {
        crate::media::prepare(&source, cues);
    }
    Ok(())
}

#[tauri::command]
pub fn prefetch_pool_media(
    state: State<'_, Mutex<AppState>>,
    videos: Vec<(String, Vec<TimeStampDto>)>,
) -> Result<(), String> {
    let (ffmpeg_path, format) = {
        let state = state.lock().unwrap();
        (state.settings.ffmpeg_path.clone(), state.settings.media_format.clone())
    };
    let videos = videos.into_iter().map(|(video, cues)| (video.into(), cues)).collect();
    crate::media::prefetch(videos, &ffmpeg_path, &format);
    Ok(())
}

#[tauri::command]
pub fn stop_pool_media() {
    crate::media::stop_prefetch();
}

#[tauri::command]
pub async fn get_line_media(
    state: State<'_, Mutex<AppState>>,
    cue: TimeStampDto,
    kind: LineMedia,
    video: Option<String>,
) -> Result<Option<String>, String> {
    let Some(source) = preview_source(&state.lock().unwrap(), video.as_deref()) else {
        return Ok(None);
    };
    crate::media::line_media(&source, &cue, kind).await
}

#[tauri::command]
pub async fn get_default_entry(
    state: State<'_, Mutex<AppState>>,
    key: String,
    lemma: String,
    scan_text: Option<String>,
    lexeme: Option<String>,
) -> Result<DefaultEntryDto, String> {
    let (url, lexeme) = {
        let state = state.lock().unwrap();
        (state.settings.yomitan_url.clone(), lexeme.or_else(|| row_lexeme(&state.file, &key)))
    };
    let term = scan_text.unwrap_or_else(|| lemma.clone());
    Ok(match default_entry(&url, &key, &lemma, &term, lexeme.as_deref()).await {
        EntryChoice::Entry(index) => DefaultEntryDto { index: Some(index), matched: None },
        EntryChoice::PartOnly(matched) => DefaultEntryDto { index: None, matched },
    })
}

/// Yomitan's first entry can be a different word with the same spelling (止める as やめる when
/// the sentence reads とめる), so a row picks the entry for its own word. The first entry when
/// Yomitan doesn't answer.
async fn default_entry(
    yomitan_url: &str,
    key: &str,
    lemma: &str,
    term: &str,
    lexeme: Option<&str>,
) -> EntryChoice {
    let reading = match key.split_once(' ') {
        Some((key_lemma, reading)) if key_lemma == lemma => reading,
        _ => return EntryChoice::Entry(0),
    };
    let choice = tokio::time::timeout(
        MATCH_LOOKUP_TIMEOUT,
        yomitan::entry_index_for(
            yomitan_url,
            term,
            lemma,
            reading,
            lexeme.map(yomine::segmentation::word::lexeme_name),
        ),
    )
    .await
    .ok()
    .flatten();
    choice.unwrap_or(EntryChoice::Entry(0))
}

#[allow(clippy::too_many_arguments)]
async fn mine(
    yomitan_url: &str,
    item: &BatchItem,
    lexeme: Option<String>,
    options: MineOptions,
    progress: &Channel<LoadingMessage>,
    batch: &mut BatchRecord,
    index: usize,
    local_mappings: Option<&HashMap<String, FieldMapping>>,
    source: Option<&MediaSource>,
    steps: &mut Steps,
) -> Result<Option<Preview>, Failure> {
    let term = item.scan_text.as_ref().unwrap_or(&item.lemma).clone();
    let surface = item.surface.clone();
    let sentence = item.sentence.clone();
    let entry_index = item.entry_index;
    let format_name = item.format_name.clone();
    let timestamp_secs = item.timestamp.as_ref().map(|t| t.start_secs);
    let at = Instant::now();
    let entry_index = match entry_index {
        Some(index) => index,
        None if item.adhoc => 0,
        None => match default_entry(yomitan_url, &item.key, &item.lemma, &term, lexeme.as_deref())
            .await
        {
            EntryChoice::Entry(index) => index,
            EntryChoice::PartOnly(_) => {
                return Err(Failure::new(
                    "Dictionary entry",
                    FailureScope::Item,
                    format!("Yomitan has no dictionary entry for all of 「{}」", term),
                )
                .with_kind(FailureKind::PartOnly))
            }
        },
    };

    steps.since("entry", at);
    let _ = progress.send(LoadingMessage::new(format!("Rendering 「{}」 with Yomitan…", term)));
    let at = Instant::now();
    let formats = yomitan::get_term_card_formats(yomitan_url)
        .await
        .map_err(|e| Failure::new("Yomitan connection", FailureScope::Shared, e))?;
    steps.since("formats", at);
    let format = match &format_name {
        Some(name) => formats.iter().find(|f| &f.name == name).ok_or_else(|| {
            Failure::new(
                "Card format",
                FailureScope::Shared,
                format!("Yomitan card format \"{}\" no longer exists", name),
            )
        })?,
        None => formats.first().ok_or_else(|| {
            Failure::new(
                "Card format",
                FailureScope::Shared,
                "Configure a term card format in Yomitan",
            )
        })?,
    };
    if let Some(mappings) = local_mappings.filter(|_| item.mine_media) {
        if media_fields(mappings.get(&format.model)).is_none() {
            let mut failure = Failure::new(
                "Media fields",
                FailureScope::Shared,
                format!(
                    "Choose where {} keeps sentence audio and screenshots in Anki Settings, then \
                     mine again.",
                    format.model
                ),
            )
            .with_kind(FailureKind::MediaFieldsUnset);
            failure.note_type = Some(format.model.clone());
            return Err(failure);
        }
    }
    let format_markers = yomitan::collect_markers(format);
    let mut markers = format_markers.clone();
    for extra in ["expression", "reading"] {
        if !markers.iter().any(|m| m == extra) {
            markers.push(extra.to_string());
        }
    }
    let at = Instant::now();
    let rendered =
        match yomitan::render_fields(yomitan_url, &term, &markers, entry_index as u32 + 1, true)
            .await
        {
            Ok(rendered) => rendered,
            Err(e @ YomineError::Reqwest(_)) => {
                return Err(request_failure(yomitan_url, &term, e).await)
            }
            Err(e) => return Err(Failure::new("Rendering card", FailureScope::Unknown, e)),
        };
    steps.since("render", at);

    let empty = std::collections::HashMap::new();
    let marker_values = rendered.fields.get(entry_index).unwrap_or(&empty);
    if format_markers.iter().all(|m| marker_values.get(m).is_none_or(|v| v.trim().is_empty())) {
        return Err(Failure::new(
            "Dictionary entry",
            FailureScope::Item,
            format!("Yomitan has no dictionary entry for 「{}」", term),
        ));
    }
    let at = Instant::now();
    let matched = tokio::time::timeout(
        MATCH_LOOKUP_TIMEOUT,
        yomitan::matched_source(yomitan_url, &term, entry_index),
    )
    .await
    .ok()
    .flatten();
    steps.since("match", at);
    let cloze_term = matched
        .as_deref()
        .filter(|m| sentence.contains(m) && (m.starts_with(&surface) || surface.starts_with(*m)))
        .or(if !surface.is_empty() && sentence.contains(&surface) {
            Some(surface.as_str())
        } else {
            None
        })
        .unwrap_or(term.as_str());
    let ctx = yomitan::SentenceContext { sentence: &sentence, term: cloze_term };
    let mut fields = yomitan::assemble_fields(format, marker_values, Some(ctx));
    if fields.is_empty() {
        return Err(Failure::new(
            "Rendering card",
            FailureScope::Item,
            format!("Yomitan rendered no card content for 「{}」", term),
        ));
    }

    if let Some((field, text)) = source.and_then(|source| {
        source.source_field(&format.model, &batch.source.fingerprint, item.timestamp.as_ref())
    }) {
        fields.insert(field, text);
    }

    let wanted = match (item.mine_media, options.record) {
        (false, _) => Media::both(Part::NotRequested),
        (true, false) => Media::both(Part::Skipped),
        (true, true) => Media::both(Part::Pending),
    };
    let at = Instant::now();
    let cut = match (source, &item.timestamp) {
        (Some(source), Some(timestamp)) if wanted.audio == Part::Pending => {
            if matches!(source, MediaSource::LocalFile { .. }) {
                let _ = progress.send(LoadingMessage::new("Cutting audio & screenshot…"));
            }
            let cut = source.cut(&format.model, timestamp, wanted).await;
            cut.unwrap_or_else(|error| Cut::failed(wanted, error))
        }
        _ => Cut::nothing(wanted),
    };
    steps.since("cut", at);

    let _ = progress.send(LoadingMessage::new("Creating Anki note…"));

    let anki = anki::current();
    let at = Instant::now();
    let media = rendered.audio_media.iter().chain(&rendered.dictionary_media);
    upload(&anki, batch, media, &mut fields, options.require_dictionary_media).await?;
    steps.since("dictionary_media", at);

    let mut tags = vec!["yomine".to_string()];
    if timestamp_secs.is_none() {
        tags.push("yomine::no-media".to_string());
    }
    if batch.auto {
        tags.push("yomine::auto".to_string());
    }
    let note = NewNote {
        deck: format.deck.clone(),
        note_type: format.model.clone(),
        fields,
        tags,
        attachments: cut.attachments,
    };
    let request = CreateRequest {
        key: anki::request_key(),
        note,
        media: cut.media,
        media_error: cut.error,
        preview: cut.preview,
        first_sent: Instant::now(),
    };
    create(&anki, request, item, batch, index, steps).await
}

async fn confirm_profile(anki: &anki::Anki, batch: &BatchRecord) -> Result<(), Failure> {
    batches::check_profile(anki, batch.collection.as_deref(), "continue it")
        .await
        .map_err(|e| Failure::new("Anki profile", FailureScope::Stop, e))
}

async fn upload(
    anki: &anki::Anki,
    batch: &BatchRecord,
    media: impl Iterator<Item = &MediaItem>,
    fields: &mut HashMap<String, String>,
    is_required: bool,
) -> Result<(), Failure> {
    for media in media {
        confirm_profile(anki, batch).await?;
        match anki.store_media(&media.anki_filename, &media.content).await {
            // Anki renames a file whose name is taken by different bytes.
            Ok(stored) if stored != media.anki_filename => {
                for value in fields.values_mut() {
                    *value = value.replace(&media.anki_filename, &stored);
                }
            }
            Ok(_) => {}
            Err(AnkiError::Rejected(error)) if is_required => {
                return Err(Failure::new(
                    "Uploading media",
                    FailureScope::Unknown,
                    format!("{}: {}", media.anki_filename, error),
                )
                .with_fallback(Fallback::WithoutDictionaryMedia))
            }
            Err(AnkiError::Rejected(error)) => {
                eprintln!("storeMediaFile {}: {}", media.anki_filename, error)
            }
            Err(e) => return Err(Failure::new("Uploading media", FailureScope::Shared, e)),
        }
    }
    Ok(())
}

/// A create request as sent, kept to resend unchanged: Tsunagi refuses a reused key with
/// a different body, and a new render can differ.
struct CreateRequest {
    key: String,
    note: NewNote,
    media: Media,
    media_error: Option<String>,
    preview: Option<Preview>,
    first_sent: Instant,
}

/// Tsunagi keeps a key for ten minutes; a later resend runs as a new request.
const RESEND_WINDOW: Duration = Duration::from_secs(9 * 60);

static UNCONFIRMED: Mutex<Option<CreateRequest>> = Mutex::new(None);

const NOT_CONFIRMED: &str = "Anki did not confirm whether the note was created.";

fn unconfirmed(key: &str) -> Option<CreateRequest> {
    let request = UNCONFIRMED.lock().unwrap().take_if(|r| r.key == key)?;
    (request.first_sent.elapsed() < RESEND_WINDOW).then_some(request)
}

fn unconfirmed_stop(error: Option<AnkiError>) -> Failure {
    let check = format!("{NOT_CONFIRMED} Check Anki before mining it again.");
    let message = match error {
        Some(e) => format!("{check} {e}"),
        None => check,
    };
    Failure::new("Creating note", FailureScope::Stop, message)
}

async fn create(
    anki: &anki::Anki,
    request: CreateRequest,
    item: &BatchItem,
    batch: &mut BatchRecord,
    index: usize,
    steps: &mut Steps,
) -> Result<Option<Preview>, Failure> {
    if let Err(stop) = confirm_profile(anki, batch).await {
        if let Outcome::Attempting { .. } = batch.items[index].outcome {
            *UNCONFIRMED.lock().unwrap() = Some(request);
        }
        return Err(stop);
    }
    batches::checkpoint(batch, index, Outcome::Attempting { key: Some(request.key.clone()) })?;
    let at = Instant::now();
    let created = anki.create_note(&request.note, &request.key).await;
    steps.since("create", at);
    let id = match created {
        Ok(CreateOutcome::Created(id)) => id,
        Ok(CreateOutcome::Duplicate) => {
            batches::checkpoint(batch, index, Outcome::Duplicate)?;
            return Ok(None);
        }
        Ok(CreateOutcome::Rejected { reason, setup }) => {
            let scope = if setup { FailureScope::Shared } else { FailureScope::Unknown };
            let error = Failure::new("Creating note", scope, reason);
            batches::checkpoint(batch, index, Outcome::Failed { error: error.clone() })?;
            return Err(error);
        }
        Err(e @ AnkiError::NotSent(_)) => {
            let error = Failure::new("Anki connection", FailureScope::Shared, e);
            batches::checkpoint(batch, index, Outcome::Failed { error: error.clone() })?;
            return Err(error);
        }
        Err(e) if anki.can_resend_create() => {
            let message =
                format!("{NOT_CONFIRMED} Retrying asks again without adding it twice. {e}");
            *UNCONFIRMED.lock().unwrap() = Some(request);
            return Err(Failure::new("Creating note", FailureScope::Unknown, message));
        }
        Err(e) => return Err(unconfirmed_stop(Some(e))),
    };
    batches::checkpoint(
        batch,
        index,
        Outcome::Created {
            note_id: id,
            media: request.media,
            error: request.media_error.map(|e| EnrichError::Failed(e).failure()),
        },
    )?;
    let at = Instant::now();
    mined::record_note(
        id,
        &item.sentence,
        &item.lemma,
        &batch.source.fingerprint,
        Some(batch.id.as_str()),
        batch.collection.as_deref(),
    );
    steps.since("record_note", at);
    Ok(request.preview)
}

#[tauri::command]
pub async fn get_media_preview(filename: String) -> Result<Option<String>, String> {
    let extension = filename.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase());
    let mime = match extension.as_deref() {
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("avif") => "image/avif",
        Some("mp3") => "audio/mpeg",
        Some("ogg" | "oga" | "opus") => "audio/ogg",
        Some("m4a" | "aac") => "audio/mp4",
        Some("wav") => "audio/wav",
        Some("flac") => "audio/flac",
        Some("webm") => "audio/webm",
        _ => return Ok(None),
    };
    let data = anki::current().media(&filename).await.map_err(|e| e.to_string())?;
    Ok(data.map(|d| format!("data:{mime};base64,{d}")))
}

#[tauri::command]
pub async fn open_in_anki(note_id: u64) -> Result<(), String> {
    anki::current().open_note(note_id).await.map_err(gui_error)
}

#[tauri::command]
pub async fn open_notes_in_anki(note_ids: Vec<u64>) -> Result<(), String> {
    anki::current().browse_notes(&note_ids).await.map_err(gui_error)
}

fn gui_error(error: AnkiError) -> String {
    match error {
        AnkiError::Rejected(message) => message,
        e => format!("Anki is unreachable: {e}"),
    }
}

#[tauri::command]
pub fn get_mined_state(state: State<'_, Mutex<AppState>>) -> MinedStateDto {
    crate::anki_sync::mined_state(&state.lock().unwrap())
}

#[tauri::command]
pub async fn get_card_formats(
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<CardFormatDto>, String> {
    let yomitan_url = { state.lock().unwrap().settings.yomitan_url.clone() };
    Ok(yomitan::get_term_card_formats(&yomitan_url)
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|f| CardFormatDto { name: f.name, deck: f.deck, model: f.model })
        .collect())
}

const DEFINITION_MAX_ENTRIES: u32 = 8;

#[tauri::command]
pub async fn render_definition(
    state: State<'_, Mutex<AppState>>,
    term: String,
) -> Result<Vec<DefinitionEntryDto>, String> {
    let yomitan_url = { state.lock().unwrap().settings.yomitan_url.clone() };
    let markers: Vec<String> = ["expression", "reading", "furigana", "frequencies", "glossary"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let rendered =
        yomitan::render_fields(&yomitan_url, &term, &markers, DEFINITION_MAX_ENTRIES, false)
            .await
            .map_err(|e| e.to_string())?;

    let mut guard = state.lock().unwrap();
    let known = &*guard.known_entry_keys.get_or_insert_with(mined::known_entry_keys);

    Ok(rendered
        .fields
        .into_iter()
        .enumerate()
        .filter_map(|(index, mut entry)| {
            let glossary_html = entry.remove("glossary").unwrap_or_default();
            if glossary_html.trim().is_empty() {
                return None;
            }
            let expression = entry.remove("expression").unwrap_or_default();
            let reading = entry.remove("reading").unwrap_or_default();
            let key = mined::entry_key(&expression, &reading);
            Some(DefinitionEntryDto {
                index,
                known: known.contains(&key),
                key,
                expression,
                reading,
                furigana_html: entry.remove("furigana").unwrap_or_default(),
                frequencies_html: entry.remove("frequencies").unwrap_or_default(),
                glossary_html,
            })
        })
        .collect())
}

#[tauri::command]
pub async fn get_yomitan_status(
    state: State<'_, Mutex<AppState>>,
    url: Option<String>,
) -> Result<YomitanStatusDto, String> {
    let yomitan_url = url.unwrap_or_else(|| state.lock().unwrap().settings.yomitan_url.clone());
    match yomitan::get_version(&yomitan_url).await {
        Ok(version) => Ok(YomitanStatusDto { reachable: true, version: Some(version) }),
        Err(_) => Ok(YomitanStatusDto { reachable: false, version: None }),
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::{
            Read,
            Write,
        },
        path::Path,
    };

    use yomine::core::settings::{
        AnkiConnectionSettings,
        SettingsData,
    };

    use super::*;
    use crate::{
        batches::tests::batch,
        state::FileData,
    };

    /// AnkiConnect with the profile "Other" open, and each request it answers.
    fn other_profile() -> (anki::Anki, std::sync::mpsc::Receiver<String>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let connection = AnkiConnectionSettings {
            host: "127.0.0.1".into(),
            port: std::num::NonZeroU16::new(listener.local_addr().unwrap().port()).unwrap(),
            api_key: String::new(),
        };
        let (asked, requests) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut request = String::new();
                while !request.contains("}") {
                    let mut part = [0; 4096];
                    let n = stream.read(&mut part).unwrap();
                    request += std::str::from_utf8(&part[..n]).unwrap();
                }
                let body = r#"{"result":"Other","error":null}"#;
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
                stream.write_all((head + body).as_bytes()).unwrap();
                if asked.send(request).is_err() {
                    return;
                }
            }
        });
        (anki::probe(connection), requests)
    }

    #[tokio::test]
    async fn no_note_is_made_while_anki_has_another_profile_open() {
        let (anki, asked) = other_profile();
        let mut batch = BatchRecord { collection: Some("Main".into()), ..batch() };
        batch.items[0].outcome = Outcome::Unattempted;
        let item = batch.items[0].clone();
        let request = CreateRequest {
            key: "key".into(),
            note: NewNote {
                deck: String::new(),
                note_type: String::new(),
                fields: HashMap::new(),
                tags: Vec::new(),
                attachments: Vec::new(),
            },
            media: Media::both(Part::Done),
            media_error: None,
            preview: None,
            first_sent: Instant::now(),
        };
        let made = create(&anki, request, &item, &mut batch, 0, &mut Steps::default()).await;
        assert_eq!(made.err().unwrap().scope, FailureScope::Stop);
        assert!(matches!(batch.items[0].outcome, Outcome::Unattempted));
        let asked: Vec<_> = asked.try_iter().collect();
        assert!(asked.len() == 1 && asked[0].contains("getActiveProfile"), "{asked:?}");
    }

    #[test]
    fn a_harvests_retry_is_cut_from_its_own_video_not_the_one_paired_with_its_subtitles() {
        let mut state =
            AppState::new(SettingsData { mining_mode: MiningMode::Local, ..Default::default() });
        state.install(FileData { local_video: Some("/tv/A.mp4".into()), ..Default::default() });
        let batch = BatchRecord { video: Some("/tv/A.mkv".into()), ..batch() };
        match batch_media(&state, &batch, None) {
            Ok(MediaSource::LocalFile { video, .. }) => assert_eq!(video, Path::new("/tv/A.mkv")),
            _ => panic!("local files are cut from a video"),
        }
    }
}
