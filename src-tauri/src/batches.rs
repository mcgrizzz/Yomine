use std::{
    collections::HashSet,
    path::Path,
    sync::{
        atomic::{
            AtomicBool,
            Ordering,
        },
        Mutex,
    },
};

use serde::{
    Deserialize,
    Serialize,
};
use tauri::{
    AppHandle,
    State,
};
use yomine::{
    anki::{
        self,
        mined,
    },
    core::{
        models::SourceFile,
        Sentence,
    },
    persistence::db,
};

use crate::{
    dto::TimeStampDto,
    state::{
        AppState,
        FileData,
    },
};

pub static OPERATION: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
pub static RUNNING: AtomicBool = AtomicBool::new(false);
pub static AUTO: AtomicBool = AtomicBool::new(false);

#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct BatchSource {
    pub title: String,
    pub locator: String,
    pub fingerprint: String,
}

impl BatchSource {
    pub fn from_file(file: &FileData) -> Result<Self, String> {
        let source = file.source_file.as_ref().ok_or("Load the original source first")?;
        Ok(Self::new(source, &file.sentences))
    }

    pub fn new(source: &SourceFile, sentences: &[Sentence]) -> Self {
        let sentences: Vec<_> = sentences
            .iter()
            .map(|s| {
                let times = s.timestamp.as_ref().map(|t| {
                    let (a, b) = t.to_secs();
                    ((a * 1000.0).round() as i64, (b * 1000.0).round() as i64)
                });
                (s.text_with_readings.as_ref().unwrap_or(&s.text), times)
            })
            .collect();
        let bytes = serde_json::to_vec(&(source.epub_chapters.as_ref(), sentences))
            .expect("source identity is plain data");
        let hash = bytes
            .iter()
            .fold(0xcbf29ce484222325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100000001b3));
        Self {
            title: source.title.clone(),
            locator: source.original_file.clone(),
            fingerprint: format!("{hash:016x}"),
        }
    }

    pub fn matches(&self, other: &Self) -> bool {
        self.locator == other.locator && self.fingerprint == other.fingerprint
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum FailureScope {
    Item,
    Shared,
    Unknown,
    Stop,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Fallback {
    WithoutDictionaryMedia,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum FailureKind {
    MediaUnverified,
    MediaFieldsUnset,
    Transient,
    PartOnly,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Failure {
    pub stage: String,
    pub scope: FailureScope,
    pub message: String,
    pub fallback: Option<Fallback>,
    pub kind: Option<FailureKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note_type: Option<String>,
}

impl Failure {
    pub fn new(stage: &str, scope: FailureScope, message: impl ToString) -> Self {
        Self {
            stage: stage.into(),
            scope,
            message: message.to_string(),
            fallback: None,
            kind: None,
            note_type: None,
        }
    }
    pub fn with_kind(self, kind: FailureKind) -> Self {
        Self { kind: Some(kind), ..self }
    }
    pub fn with_fallback(self, fallback: Fallback) -> Self {
        Self { fallback: Some(fallback), ..self }
    }
    pub fn storage(message: impl ToString) -> Self {
        Self::new("Saving batch", FailureScope::Stop, message)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    NotRequested,
    Skipped,
    Pending,
    Done,
    Failed,
}

impl Part {
    pub fn missing(self) -> bool {
        matches!(self, Part::Skipped | Part::Pending | Part::Failed)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(from = "StoredMedia")]
pub struct Media {
    pub audio: Part,
    pub picture: Part,
}

impl Media {
    pub fn both(part: Part) -> Self {
        Self { audio: part, picture: part }
    }

    pub fn missing(self) -> bool {
        self.audio.missing() || self.picture.missing()
    }

    pub fn with_missing(self, part: Part) -> Self {
        let set = |p: Part| if p.missing() { part } else { p };
        Self { audio: set(self.audio), picture: set(self.picture) }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum StoredMedia {
    Parts { audio: Part, picture: Part },
    Single { media: SingleMedia },
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum SingleMedia {
    NotRequested,
    Pending,
    Complete,
    Failed,
    Skipped,
}

impl From<StoredMedia> for Media {
    fn from(stored: StoredMedia) -> Self {
        match stored {
            StoredMedia::Parts { audio, picture } => Self { audio, picture },
            StoredMedia::Single { media } => Self::both(match media {
                SingleMedia::NotRequested => Part::NotRequested,
                SingleMedia::Pending => Part::Pending,
                SingleMedia::Complete => Part::Done,
                SingleMedia::Failed => Part::Failed,
                SingleMedia::Skipped => Part::Skipped,
            }),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Outcome {
    #[default]
    Unattempted,
    Attempting {
        #[serde(default)]
        key: Option<String>,
    },
    Created {
        note_id: u64,
        #[serde(flatten)]
        media: Media,
        error: Option<Failure>,
    },
    Duplicate,
    Failed {
        error: Failure,
    },
    Deleted {
        note_id: u64,
    },
}

#[derive(Serialize, Deserialize, Clone)]
pub struct BatchItem {
    pub key: String,
    pub lemma: String,
    pub surface: String,
    pub sentence: String,
    pub timestamp: Option<TimeStampDto>,
    pub entry_index: Option<usize>,
    pub format_name: Option<String>,
    pub scan_text: Option<String>,
    pub adhoc: bool,
    pub mine_media: bool,
    #[serde(default)]
    pub outcome: Outcome,
}

fn created_ids<'a>(items: impl IntoIterator<Item = &'a BatchItem>) -> Vec<u64> {
    items
        .into_iter()
        .filter_map(|item| match item.outcome {
            Outcome::Created { note_id, .. } => Some(note_id),
            _ => None,
        })
        .collect()
}

#[derive(Serialize, Deserialize, Clone)]
pub struct BatchRecord {
    pub id: String,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    #[serde(default)]
    pub run_ms: Option<i64>,
    pub source: BatchSource,
    pub items: Vec<BatchItem>,
    #[serde(default)]
    pub auto: bool,
    #[serde(default)]
    pub collection: Option<String>,
    /// The video a harvest read these from. Its lines can come from a subtitle file another video
    /// shares, so the source alone doesn't name it.
    #[serde(default)]
    pub video: Option<String>,
    /// The harvest it was mined in, which has a batch for each video.
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub session_label: Option<String>,
}

#[derive(Serialize)]
struct StoredItem<'a> {
    #[serde(flatten)]
    item: &'a BatchItem,
    #[serde(skip_serializing_if = "Option::is_none")]
    video: Option<&'a str>,
}

#[derive(Deserialize)]
struct StoredVideo {
    video: Option<String>,
}

impl BatchRecord {
    pub(crate) fn stored(&self) -> db::batches::StoredBatch {
        db::batches::StoredBatch {
            id: self.id.clone(),
            fingerprint: self.source.fingerprint.clone(),
            title: self.source.title.clone(),
            path: self.source.locator.clone(),
            started_at: self.started_at,
            finished_at: self.finished_at,
            run_ms: self.run_ms,
            auto: self.auto,
            collection: self.collection.clone(),
            session_id: self.session_id.clone(),
            session_label: self.session_label.clone(),
            items: self
                .items
                .iter()
                .map(|item| StoredItem { item, video: self.video.as_deref() })
                .map(|item| serde_json::to_string(&item).expect("batch items are plain data"))
                .collect(),
        }
    }

    fn from_stored(stored: db::batches::StoredBatch) -> Result<Self, String> {
        let items = stored
            .items
            .iter()
            .map(|item| serde_json::from_str(item))
            .collect::<Result<_, _>>()
            .map_err(|e| format!("A saved batch is unreadable: {e}"))?;
        let video = stored
            .items
            .first()
            .and_then(|item| serde_json::from_str::<StoredVideo>(item).ok())
            .and_then(|item| item.video);
        Ok(Self {
            id: stored.id,
            started_at: stored.started_at,
            finished_at: stored.finished_at,
            run_ms: stored.run_ms,
            source: BatchSource {
                title: stored.title,
                locator: stored.path,
                fingerprint: stored.fingerprint,
            },
            items,
            auto: stored.auto,
            collection: stored.collection,
            video,
            session_id: stored.session_id,
            session_label: stored.session_label,
        })
    }
}

fn load(id: &str) -> Result<BatchRecord, String> {
    let (batch, newest) =
        db::with(|conn| Ok((db::batches::read(conn, id)?, db::batches::latest_id(conn, None)?)))?;
    let batch = batch.ok_or("This batch is no longer available")?;
    if batch.collection.is_none() && newest.as_deref() != Some(id) {
        return Err("This batch was saved without its Anki profile, so it can't be changed once \
                    another has been mined"
            .into());
    }
    BatchRecord::from_stored(batch)
}

/// The batch, if Anki has the profile open that it was mined into: Anki adds to and deletes
/// from whichever profile is open.
pub async fn load_for_profile(id: &str, action: &str) -> Result<BatchRecord, String> {
    let batch = load(id)?;
    check_profile(&anki::current(), batch.collection.as_deref(), action).await?;
    Ok(batch)
}

/// Anki can switch profile at any time, so ask right before each write.
pub async fn check_profile(
    anki: &anki::Anki,
    collection: Option<&str>,
    action: &str,
) -> Result<(), String> {
    let Some(profile) = collection else { return Ok(()) };
    let open = anki.profile().await.map_err(|e| format!("Anki is unreachable: {e}"))?;
    if open != profile {
        return Err(format!(
            "This batch was mined into the Anki profile \"{profile}\". Switch Anki to it to {action}."
        ));
    }
    Ok(())
}

pub fn unrecorded_lemmas(collection: &str, fingerprint: &str) -> Vec<String> {
    let batch = db::with(|conn| {
        db::batches::latest_id(conn, Some(collection))?
            .map(|id| db::batches::read(conn, &id))
            .transpose()
            .map(Option::flatten)
    });
    let Some(batch) = batch.ok().flatten().and_then(|b| BatchRecord::from_stored(b).ok()) else {
        return Vec::new();
    };
    if batch.source.fingerprint != fingerprint {
        return Vec::new();
    }
    let created = created_ids(&batch.items);
    let recorded = db::with(|conn| db::notes::recorded(conn, &created)).unwrap_or_default();
    batch
        .items
        .into_iter()
        .filter(|item| match item.outcome {
            Outcome::Attempting { .. } => true,
            Outcome::Created { note_id, .. } => !recorded.contains(&note_id),
            _ => false,
        })
        .map(|item| item.lemma)
        .collect()
}

fn still_in_profile(started_in: Option<&str>, open: &str) -> Result<(), String> {
    match started_in {
        Some(started_in) if started_in != open => Err(format!(
            "This harvest was started in the Anki profile \"{started_in}\", and Anki now has \
             \"{open}\" open. Switch Anki back to mine the rest."
        )),
        _ => Ok(()),
    }
}

async fn open_profile() -> Result<String, String> {
    match anki::current().profile().await {
        Ok(profile) => Ok(profile),
        Err(_) => db::with(|conn| db::anki::active_collection(conn)),
    }
}

pub fn save(batch: &BatchRecord) -> Result<(), Failure> {
    db::with(|conn| db::batches::write(conn, &batch.stored())).map_err(Failure::storage)
}

pub fn checkpoint(batch: &mut BatchRecord, index: usize, outcome: Outcome) -> Result<(), Failure> {
    batch.items.get_mut(index).ok_or_else(|| Failure::storage("Batch item not found"))?.outcome =
        outcome;
    batch.finished_at = None;
    save(batch)
}

#[tauri::command]
pub fn set_batch_running(running: bool) {
    RUNNING.store(running, Ordering::Relaxed);
    if !running {
        crate::media::stop_preparing();
    }
}

#[tauri::command]
pub fn set_auto_mode(on: bool) {
    AUTO.store(on, Ordering::Relaxed);
}

#[tauri::command]
pub async fn is_media_processed(fingerprint: String) -> Result<bool, String> {
    let profile = open_profile().await?;
    db::with(|conn| db::sources::is_auto_processed(conn, &fingerprint, &profile))
}

/// Marks it in the Anki profile its batch was mined into, or the open one for a batch without.
#[tauri::command]
pub async fn mark_media_processed(
    fingerprint: String,
    collection: Option<String>,
) -> Result<(), String> {
    let profile = match collection {
        Some(collection) => collection,
        None => open_profile().await?,
    };
    db::with(|conn| {
        db::sources::set_auto_processed(conn, &fingerprint, &profile, Some(db::now_ms()))
    })
}

#[tauri::command]
pub async fn get_last_batch() -> Result<Option<BatchRecord>, String> {
    let profile = open_profile().await?;
    db::with(|conn| {
        db::batches::latest_id(conn, Some(&profile))?
            .map(|id| db::batches::read(conn, &id))
            .transpose()
    })?
    .flatten()
    .map(read_back)
    .transpose()
}

/// The batch with this id, in any profile, once whatever is mining or undoing has saved it.
#[tauri::command]
pub async fn get_batch(batch_id: String) -> Result<Option<BatchRecord>, String> {
    let _operation = OPERATION.lock().await;
    db::with(|conn| db::batches::read(conn, &batch_id))?.map(read_back).transpose()
}

fn read_back(stored: db::batches::StoredBatch) -> Result<BatchRecord, String> {
    let mut batch = BatchRecord::from_stored(stored)?;
    mark_gone(std::slice::from_mut(&mut batch));
    Ok(batch)
}

/// The profile Anki has open, or had when it was last reachable.
#[tauri::command]
pub async fn get_anki_profile() -> Result<Option<String>, String> {
    open_profile().await.map(|profile| Some(profile).filter(|p| !p.is_empty()))
}

#[tauri::command]
pub async fn list_batches() -> Result<Vec<BatchRecord>, String> {
    let profile = open_profile().await?;
    db::with(|conn| {
        db::batches::ids(conn, &profile)?
            .iter()
            .filter_map(|id| db::batches::read(conn, id).transpose())
            .collect::<Result<Vec<_>, _>>()
    })?
    .into_iter()
    .map(BatchRecord::from_stored)
    .collect::<Result<Vec<_>, _>>()
    .map(|mut batches| {
        mark_gone(&mut batches);
        batches
    })
}

fn mark_gone(batches: &mut [BatchRecord]) {
    let created = created_ids(batches.iter().flat_map(|b| &b.items));
    let gone = db::with(|conn| db::notes::deleted(conn, &created)).unwrap_or_else(|e| {
        eprintln!("{e}");
        Vec::new()
    });
    for item in batches.iter_mut().flat_map(|b| &mut b.items) {
        if let Outcome::Created { note_id, .. } = item.outcome {
            if gone.contains(&note_id) {
                item.outcome = Outcome::Deleted { note_id };
            }
        }
    }
}

const SOURCE_CHANGED: &str = "The source changed. Review the queue before mining";

/// The open file, if it's still `source` and still from the browser video `media_id`: another tab
/// or a saved copy can hold the same lines.
fn still_open(
    file: &FileData,
    source: &BatchSource,
    media_id: Option<&str>,
) -> Result<BatchSource, String> {
    let opened = BatchSource::from_file(file)?;
    if !source.matches(&opened) || media_id != file.media_id() {
        return Err(SOURCE_CHANGED.into());
    }
    Ok(opened)
}

/// Whether `video`'s lines are open as that video, whose open is already in the history. Another
/// video can share its subtitle file.
fn is_open_as(file: &FileData, source: &BatchSource, video: &str) -> bool {
    BatchSource::from_file(file).is_ok_and(|opened| opened.matches(source))
        && file.local_video.as_deref() == Some(Path::new(video))
}

#[tauri::command]
pub async fn create_batch(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    source: BatchSource,
    mut items: Vec<BatchItem>,
    auto: bool,
    video: Option<String>,
    media_id: Option<String>,
    collection: Option<String>,
    session_id: Option<String>,
    session_label: Option<String>,
) -> Result<BatchRecord, String> {
    let _operation = OPERATION.try_lock().map_err(|_| "Mining or undo is already running")?;
    if items.is_empty() {
        return Err("The batch is empty".into());
    }
    let read = video.as_deref().and_then(crate::commands::pool::read_video);
    let (current, is_open) = {
        let state = state.lock().unwrap();
        match &read {
            Some(read) if source.matches(&read.source) => {
                (read.source.clone(), is_open_as(&state.file, &read.source, &read.video))
            }
            Some(_) => return Err(SOURCE_CHANGED.into()),
            None if video.is_some() => return Err("This video has to be read again first".into()),
            None => (still_open(&state.file, &source, media_id.as_deref())?, true),
        }
    };
    for item in &mut items {
        item.outcome = Outcome::Unattempted;
    }
    let profile =
        anki::current().profile().await.map_err(|e| format!("Anki is unreachable: {e}"))?;
    still_in_profile(collection.as_deref(), &profile)?;
    let now = chrono::Utc::now();
    let batch = BatchRecord {
        id: now.timestamp_nanos_opt().ok_or("Could not assign a batch ID")?.to_string(),
        started_at: now.timestamp_millis(),
        finished_at: None,
        run_ms: Some(0),
        source: current,
        items,
        auto,
        collection: Some(profile),
        video: read.as_ref().map(|r| r.video.clone()),
        session_id,
        session_label,
    };
    db::with(|conn| db::batches::write(conn, &batch.stored()))?;
    if let Some(read) = read.filter(|_| !is_open) {
        crate::commands::file::record_unopened(&app, &read.record, &read.video, batch.started_at);
    }
    Ok(batch)
}

#[tauri::command]
pub async fn finish_batch(batch_id: String, run_ms: i64) -> Result<BatchRecord, String> {
    let _operation = OPERATION.try_lock().map_err(|_| "Mining or undo is already running")?;
    let mut batch = load(&batch_id)?;
    batch.finished_at = Some(chrono::Utc::now().timestamp_millis());
    batch.run_ms = batch.run_ms.map(|ms| ms + run_ms);
    save(&batch).map_err(|e| e.message)?;
    mark_gone(std::slice::from_mut(&mut batch));
    Ok(batch)
}

#[derive(Serialize)]
pub struct UndoResult {
    pub batches: Vec<BatchRecord>,
    pub deleted: usize,
    pub already_gone: usize,
    pub remaining: usize,
    /// The batches whose videos auto mode can mine again.
    pub reopened: Vec<String>,
}

/// Undoes the batches as one: a harvest has one for each video.
#[tauri::command]
pub async fn undo_batches(batch_ids: Vec<String>) -> Result<UndoResult, String> {
    let _operation = OPERATION.try_lock().map_err(|_| "Mining or undo is already running")?;
    undo(&anki::current(), &batch_ids).await
}

pub(crate) async fn undo(anki: &anki::Anki, batch_ids: &[String]) -> Result<UndoResult, String> {
    let mut batches =
        batch_ids.iter().map(|id| load(id)).collect::<Result<Vec<BatchRecord>, String>>()?;
    let profiles: HashSet<_> = batches.iter().map(|b| b.collection.clone()).collect();
    for profile in &profiles {
        check_profile(anki, profile.as_deref(), "undo it").await?;
    }
    let ids = created_ids(batches.iter().flat_map(|b| &b.items));
    let existing = anki.existing(&ids).await.map_err(|e| e.to_string())?;
    if !existing.is_empty() {
        anki.delete(&existing).await.map_err(|e| e.to_string())?;
    }
    let remaining = anki.existing(&existing).await.map_err(|e| e.to_string())?;
    // In a profile opened meanwhile, notes that are still there look deleted.
    for profile in &profiles {
        check_profile(anki, profile.as_deref(), "undo it").await?;
    }
    let mut reopened = Vec::new();
    for batch in &mut batches {
        let (left, gone): (Vec<u64>, Vec<u64>) =
            created_ids(&batch.items).into_iter().partition(|id| remaining.contains(id));
        mark_deleted(batch, &remaining);
        save(batch).map_err(|e| format!("Anki deletion was checked, but recovery history could not be saved: {}. Retry Undo to reconcile it.", e.message))?;
        mined::mark_notes_deleted(batch.collection.as_deref(), &gone)?;
        if batch.auto && left.is_empty() {
            let profile = batch.collection.as_deref().unwrap_or_default();
            db::with(|conn| {
                db::sources::set_auto_processed(conn, &batch.source.fingerprint, profile, None)
            })?;
            reopened.push(batch.id.clone());
        }
    }
    Ok(UndoResult {
        deleted: existing.len() - remaining.len(),
        already_gone: ids.len() - existing.len(),
        remaining: remaining.len(),
        reopened,
        batches,
    })
}

fn mark_deleted(batch: &mut BatchRecord, remaining: &[u64]) {
    for item in &mut batch.items {
        if let Outcome::Created { note_id, .. } = item.outcome {
            if !remaining.contains(&note_id) {
                item.outcome = Outcome::Deleted { note_id };
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use yomine::core::{
        pipeline::filter_text,
        text_filter::CompiledFilter,
    };

    use super::*;

    pub(crate) fn batch() -> BatchRecord {
        BatchRecord {
            id: "first".into(),
            started_at: 1,
            finished_at: None,
            run_ms: None,
            source: BatchSource {
                title: "Test".into(),
                locator: "test.srt".into(),
                fingerprint: "test".into(),
            },
            items: vec![BatchItem {
                key: "猫 ねこ".into(),
                lemma: "猫".into(),
                surface: "猫".into(),
                sentence: "猫だ".into(),
                timestamp: None,
                entry_index: None,
                format_name: None,
                scan_text: None,
                adhoc: false,
                mine_media: true,
                outcome: Outcome::Created {
                    note_id: 42,
                    media: Media { audio: Part::Done, picture: Part::Failed },
                    error: None,
                },
            }],
            auto: false,
            collection: None,
            video: None,
            session_id: None,
            session_label: None,
        }
    }

    #[test]
    fn a_batch_keeps_the_video_it_was_harvested_from() {
        let mut original = batch();
        assert_eq!(BatchRecord::from_stored(original.stored()).unwrap().video, None);
        original.video = Some("/tv/A.mkv".into());
        original.items[0].outcome = Outcome::Duplicate;
        let restored = BatchRecord::from_stored(original.stored()).unwrap();
        assert_eq!(restored.video.as_deref(), Some("/tv/A.mkv"));
        assert!(matches!(restored.items[0].outcome, Outcome::Duplicate));
    }

    #[test]
    fn a_file_with_bracketed_readings_is_still_the_same_file() {
        let path = std::env::temp_dir().join(format!("yomine-readings-{}.srt", std::process::id()));
        let lines = [
            "00:00:01,000 --> 00:00:02,000\n高順（ガオシュン）様は<ruby>私<rt>わたくし</rt></ruby>だ",
            "00:00:02,000 --> 00:00:03,000\n高順（ガオシュン）",
            "00:00:03,000 --> 00:00:04,000\n高順",
            "00:00:05,000 --> 00:00:06,000\n（鈴麗(リンリー)の泣き声）",
            "00:00:07,000 --> 00:00:08,000\n予告《よこく》",
        ];
        std::fs::write(&path, lines.map(|line| format!("1\n{line}\n")).join("\n")).unwrap();
        let source = SourceFile {
            file_type: yomine::core::models::SourceFileType::SRT,
            original_file: path.display().to_string(),
            ..Default::default()
        };
        let mut sentences = yomine::parser::read(&source).unwrap();
        std::fs::remove_file(&path).unwrap();
        let filters = ["（[^（）()]*）|\\([^（）()]*\\)", "^予告《よこく》$"];
        filter_text(&filters.map(|f| CompiledFilter::new(f, "").unwrap()), &mut sentences);
        assert_eq!(BatchSource::new(&source, &sentences).fingerprint, "22a0c0fcde9f58c8");
    }

    #[test]
    fn only_the_browser_video_the_queue_was_picked_from_is_mined() {
        use crate::state::BrowserVideo;

        let bound = |media_id: Option<&str>| FileData {
            source_file: Some(SourceFile::default()),
            browser: media_id.map(|id| BrowserVideo {
                media_id: id.into(),
                subtitle_file: None,
                tracks: None,
                srt: String::new(),
            }),
            ..Default::default()
        };
        let source = BatchSource::from_file(&bound(None)).unwrap();
        let mines = |open, picked_from| still_open(&bound(open), &source, picked_from).is_ok();
        assert!(mines(Some("a"), Some("a")) && mines(None, None));
        assert!(!mines(Some("b"), Some("a")), "another tab has the same subtitles");
        assert!(!mines(None, Some("a")), "a saved copy was opened in its place");
        assert!(!mines(Some("a"), None));
        assert!(still_open(&FileData::default(), &source, None).is_err());
    }

    #[test]
    fn a_harvest_mines_only_into_the_profile_it_started_in() {
        assert!(still_in_profile(Some("Main"), "Main").is_ok());
        assert!(still_in_profile(None, "Main").is_ok());
        let refused = still_in_profile(Some("Main"), "Other").unwrap_err();
        assert!(refused.contains("\"Main\"") && refused.contains("\"Other\""), "{refused}");
    }

    #[test]
    fn stored_items_read_back_as_the_same_outcomes() {
        let original = batch();
        let restored = BatchRecord::from_stored(original.stored()).unwrap();
        assert!(matches!(
            restored.items[0].outcome,
            Outcome::Created {
                note_id: 42,
                media: Media { audio: Part::Done, picture: Part::Failed },
                ..
            }
        ));
        assert!(restored.source == original.source);
        let keyless = serde_json::from_str(r#"{"status":"attempting"}"#).unwrap();
        assert!(matches!(keyless, Outcome::Attempting { key: None }));
        let single = r#"{"status":"created","note_id":1,"media":"complete","error":null}"#;
        let single = serde_json::from_str(single).unwrap();
        assert!(
            matches!(single, Outcome::Created { media, .. } if media == Media::both(Part::Done))
        );
    }

    #[test]
    fn a_released_batch_still_reads() {
        let saved = include_str!("../../tests/fixtures/saved/v0.8.0/yomine.sql");
        let mut stored = batch().stored();
        stored.items = saved
            .lines()
            .filter_map(|l| l.strip_prefix("INSERT INTO batch_items VALUES('first',"))
            .map(|l| l[l.find('{').unwrap()..=l.rfind('}').unwrap()].to_string())
            .collect();
        let batch = BatchRecord::from_stored(stored)
            .expect("a field older batches lack needs a serde default, or no batch can be opened");
        assert_eq!(batch.items.len(), 6);
        assert!(matches!(batch.items[0].outcome, Outcome::Created { note_id: 42, .. }));
        assert!(matches!(batch.items[4].outcome, Outcome::Failed { .. }));
    }

    #[test]
    fn undo_only_marks_confirmed_absent_created_notes() {
        let mut record = batch();
        for outcome in [
            Outcome::Duplicate,
            Outcome::Attempting { key: None },
            Outcome::Unattempted,
            Outcome::Created { note_id: 43, media: Media::both(Part::Done), error: None },
        ] {
            let mut item = record.items[0].clone();
            item.outcome = outcome;
            record.items.push(item);
        }
        mark_deleted(&mut record, &[43]);
        assert!(matches!(record.items[0].outcome, Outcome::Deleted { note_id: 42 }));
        assert!(matches!(record.items[1].outcome, Outcome::Duplicate));
        assert!(matches!(record.items[2].outcome, Outcome::Attempting { .. }));
        assert!(matches!(record.items[3].outcome, Outcome::Unattempted));
        assert!(matches!(record.items[4].outcome, Outcome::Created { note_id: 43, .. }));
    }
}
