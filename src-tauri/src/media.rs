//! Sentence audio and a screenshot for a note: cut from a local video, or recorded by
//! asbplayer.

use std::{
    collections::{
        HashMap,
        VecDeque,
    },
    path::{
        Path,
        PathBuf,
    },
    sync::{
        Arc,
        Mutex,
    },
    time::{
        Duration,
        Instant,
    },
};

use base64::Engine;
use sha2::{
    Digest,
    Sha256,
};
use tauri::{
    async_runtime::JoinHandle,
    ipc::Channel,
};
use tokio::sync::OnceCell;
use yomine::{
    anki::{
        self,
        Attachment,
        AttachmentKind,
        FieldMapping,
    },
    catalog::{
        self,
        Kind,
        Match,
    },
    core::settings::MiningMode,
    media::{
        clip::MediaFormat,
        ffmpeg::{
            self,
            Encoded,
        },
        probe::MediaInfo,
    },
    persistence::db::{
        self,
        works,
    },
};

use crate::{
    batches::{
        Failure,
        FailureKind,
        FailureScope,
        Media,
        Part,
    },
    dto::TimeStampDto,
    events::LoadingMessage,
    player_task::PlayerHandle,
    state::AppState,
};

const SEEK_CONFIRM_TIMEOUT: Duration = Duration::from_secs(3);
const SEEK_CONFIRM_POLL: Duration = Duration::from_millis(250);
/// Extra wait past the cue's duration for asbplayer to finish recording.
const RECORD_BUFFER: Duration = Duration::from_millis(1500);
const MEDIA_VERIFY_TIMEOUT: Duration = Duration::from_secs(6);
const MEDIA_VERIFY_POLL: Duration = Duration::from_millis(500);

pub enum MediaSource {
    Asbplayer {
        media_id: Option<String>,
    },
    LocalFile {
        video: PathBuf,
        ffmpeg_path: String,
        format: MediaFormat,
        mappings: HashMap<String, FieldMapping>,
    },
}

/// The fields a note type's media go in; `None` when neither is chosen.
pub fn media_fields(mapping: Option<&FieldMapping>) -> Option<(Option<&str>, Option<&str>)> {
    fn field(f: &Option<String>) -> Option<&str> {
        f.as_deref().filter(|f| !f.is_empty())
    }
    let mapping = mapping?;
    let fields = (field(&mapping.sentence_audio_field), field(&mapping.picture_field));
    (fields.0.is_some() || fields.1.is_some()).then_some(fields)
}

impl MediaSource {
    /// The source the mining mode setting picks for the loaded file. `asbplayer_target` is
    /// the tab to record from when the file didn't come from asbplayer.
    pub fn for_file(state: &AppState, asbplayer_target: Option<String>) -> Result<Self, String> {
        match state.settings.mining_mode {
            MiningMode::Asbplayer => Ok(Self::Asbplayer {
                media_id: state.file.asbplayer_media_id.clone().or(asbplayer_target),
            }),
            MiningMode::Local => Ok(Self::local(
                state,
                state
                    .file
                    .local_video
                    .clone()
                    .ok_or("Pair a video with this file to add audio and a screenshot")?,
            )),
        }
    }

    /// Cuts from `video`, whichever file is loaded.
    pub fn local(state: &AppState, video: PathBuf) -> Self {
        Self::LocalFile {
            video,
            ffmpeg_path: state.settings.ffmpeg_path.clone(),
            format: state.settings.media_format.clone(),
            mappings: state.settings.anki_model_mappings.clone(),
        }
    }

    /// The field `note_type` keeps a card's source in, and what the local video at
    /// `timestamp` puts there.
    pub fn source_field(
        &self,
        note_type: &str,
        fingerprint: &str,
        timestamp: Option<&TimeStampDto>,
    ) -> Option<(String, String)> {
        let Self::LocalFile { video, mappings, .. } = self else { return None };
        let field = match mappings.get(note_type)?.source_field.as_deref() {
            Some(field) => field.to_string(),
            None => anki::known_note_types::detect(note_type, &[])?.source?.to_string(),
        };
        if field.is_empty() {
            return None;
        }
        let found = db::with(|conn| works::source_match(conn, fingerprint)).ok().flatten();
        let page = found.as_ref().map(|(m, _)| tmdb_page(m));
        let shown = found.map(|(m, _)| catalog::displayed(m));
        let at = timestamp.map(|t| t.start_secs);
        Some((field, source_text(video, shown.as_ref(), page.as_deref(), at)))
    }

    /// Checked before a batch records an item, so it pauses instead of failing each one.
    pub async fn validate(&self, player: &PlayerHandle) -> Result<(), Failure> {
        let media_id = match self {
            Self::Asbplayer { media_id } => media_id,
            Self::LocalFile { video, ffmpeg_path, .. } => {
                return validate_local(video, ffmpeg_path).await
            }
        };
        let status = player
            .status()
            .await
            .map_err(|e| Failure::new("asbplayer", FailureScope::Shared, e))?;
        if status.ws_clients == 0 {
            return Err(Failure::new(
                "asbplayer",
                FailureScope::Shared,
                "asbplayer is disconnected. Open the video and reconnect the extension, then retry.",
            ));
        }
        let media = player
            .get_bound_media()
            .await
            .map_err(|e| Failure::new("asbplayer", FailureScope::Unknown, e))?;
        let target =
            media.iter().find(|m| Some(m.id.as_str()) == media_id.as_deref()).ok_or_else(|| {
                Failure::new(
                    "asbplayer",
                    FailureScope::Shared,
                    "The original video is not available. Reopen it in asbplayer before retrying.",
                )
            })?;
        if !target.active || target.loaded_subtitles.is_empty() {
            return Err(Failure::new(
                "asbplayer",
                FailureScope::Shared,
                "Activate the video's tab and load its subtitles in asbplayer, then retry.",
            ));
        }
        Ok(())
    }

    /// Cuts `note_type`'s missing parts from `timestamp` to attach to the note; asbplayer
    /// records its media into the note later, so it cuts nothing.
    pub async fn cut(
        &self,
        note_type: &str,
        timestamp: &TimeStampDto,
        media: Media,
    ) -> Result<Cut, String> {
        let Self::LocalFile { video, ffmpeg_path, format, mappings } = self else {
            return Ok(Cut::nothing(media));
        };
        let (audio_field, picture_field) =
            media_fields(mappings.get(note_type)).ok_or_else(|| {
                format!("Choose where {note_type} keeps sentence audio and screenshots in Anki Settings")
            })?;
        let cutter = cutter_for(video, ffmpeg_path, format);
        let clips = cutter.clips(timestamp).await?;
        let mut cut = Cut::nothing(media);
        let parts = [
            (AttachmentKind::Audio, audio_field, &clips.audio),
            (AttachmentKind::Picture, picture_field, &clips.picture),
        ];
        for (kind, field, clip) in parts {
            let part = part_mut(&mut cut.media, kind);
            let Some(field) = field else {
                *part = Part::NotRequested;
                continue;
            };
            if !part.missing() {
                continue;
            }
            let file = clip.as_ref().map_err(String::clone).and_then(|file| {
                std::fs::read(&file.path)
                    .map(|bytes| (bytes, file.extension))
                    .map_err(|e| e.to_string())
            });
            match file {
                Ok((bytes, extension)) => {
                    let data = base64::engine::general_purpose::STANDARD.encode(&bytes);
                    if kind == AttachmentKind::Picture {
                        cut.preview = Some(Preview::DataUri(data_uri(extension, &data)));
                    }
                    let filename = clip_name(&bytes, extension);
                    cut.attachments.push(Attachment {
                        kind,
                        filename,
                        data,
                        fields: vec![field.into()],
                    });
                    *part = Part::Done;
                }
                Err(error) => {
                    cutter.forget(timestamp);
                    *part = Part::Failed;
                    cut.error = Some(error);
                }
            }
        }
        Ok(cut)
    }

    /// Adds the missing parts of `media` to a note that exists.
    pub async fn attach(
        &self,
        player: &PlayerHandle,
        note_id: u64,
        timestamp: Option<&TimeStampDto>,
        media: Media,
        progress: &Channel<LoadingMessage>,
    ) -> Attached {
        match self {
            Self::Asbplayer { media_id } => {
                match enrich_and_verify(player, note_id, media_id.clone(), timestamp, progress)
                    .await
                {
                    Ok(file) => Attached {
                        media: media.with_missing(Part::Done),
                        preview: file.map(Preview::AnkiFile),
                        error: None,
                    },
                    Err(error) => Attached::failed(media, error),
                }
            }
            Self::LocalFile { .. } => {
                let Some(timestamp) = timestamp else {
                    return Attached::failed(media, "This line has no timestamp to cut media from");
                };
                let _ = progress.send(LoadingMessage::new("Cutting audio & screenshot…"));
                self.attach_cut(note_id, timestamp, media).await
            }
        }
    }

    async fn attach_cut(&self, note_id: u64, timestamp: &TimeStampDto, media: Media) -> Attached {
        let anki = anki::current();
        let note = match anki.notes(&[note_id]).await.map(|notes| notes.into_iter().next()) {
            Ok(Some(note)) => note,
            Ok(None) => return Attached::failed(media, "Anki no longer has this note"),
            Err(e) => return Attached::failed(media, e.to_string()),
        };
        let cut = match self.cut(&note.note_type, timestamp, media).await {
            Ok(cut) => cut,
            Err(error) => return Attached::failed(media, error),
        };
        if !cut.attachments.is_empty() {
            if let Err(e) = anki.attach(note_id, &cut.attachments).await {
                return Attached::failed(media, e.to_string());
            }
        }
        Attached {
            media: cut.media,
            preview: cut.preview,
            error: cut.error.map(EnrichError::Failed),
        }
    }
}

/// Clips cut for a note, as attachments.
pub struct Cut {
    pub attachments: Vec<Attachment>,
    /// The parts once the attachments are in the note.
    pub media: Media,
    pub preview: Option<Preview>,
    /// Why a part couldn't be cut.
    pub error: Option<String>,
}

impl Cut {
    pub fn nothing(media: Media) -> Self {
        Self { attachments: Vec::new(), media, preview: None, error: None }
    }

    pub fn failed(media: Media, error: String) -> Self {
        Self { error: Some(error), ..Self::nothing(media.with_missing(Part::Failed)) }
    }
}

pub struct Attached {
    pub media: Media,
    pub preview: Option<Preview>,
    pub error: Option<EnrichError>,
}

impl Attached {
    fn failed(media: Media, error: impl Into<EnrichError>) -> Self {
        Self { media: media.with_missing(Part::Failed), preview: None, error: Some(error.into()) }
    }
}

fn part_mut(media: &mut Media, kind: AttachmentKind) -> &mut Part {
    match kind {
        AttachmentKind::Audio => &mut media.audio,
        AttachmentKind::Picture => &mut media.picture,
    }
}

/// Named by content, so a clip attached twice is one file and one reference.
fn clip_name(bytes: &[u8], extension: &str) -> String {
    let hash: String = Sha256::digest(bytes)[..8].iter().map(|b| format!("{b:02x}")).collect();
    format!("yomine-{hash}.{extension}")
}

const NO_FFMPEG: &str =
    "ffmpeg wasn't found. Install it, or download it in Settings → Local media, then retry.";

async fn validate_local(video: &Path, ffmpeg_path: &str) -> Result<(), Failure> {
    if !video.is_file() {
        return Err(Failure::new(
            "Local video",
            FailureScope::Shared,
            format!("{} no longer exists. Pair the video again, then retry.", video.display()),
        ));
    }
    let configured = ffmpeg_path.to_string();
    let found = tauri::async_runtime::spawn_blocking(move || find_ffmpeg(&configured).is_some())
        .await
        .unwrap_or(false);
    if !found {
        return Err(Failure::new("ffmpeg", FailureScope::Shared, NO_FFMPEG));
    }
    Ok(())
}

fn find_ffmpeg(configured: &str) -> Option<ffmpeg::Ffmpeg> {
    ffmpeg::find(Some(configured.trim()).filter(|p| !p.is_empty()).map(Path::new))
}

/// The running batch's clips, cut ahead of its record phase.
static PREPARED: Mutex<Option<Prepared>> = Mutex::new(None);

struct Prepared {
    cutter: Arc<Cutter>,
    worker: JoinHandle<()>,
}

/// Clips cut ahead for every video a pool mines, while it opens and mines them one by one.
/// Each batch's `prepare` and `stop_preparing` leave them be.
static POOL: Mutex<Option<Prefetch>> = Mutex::new(None);

struct Prefetch {
    cutters: HashMap<PathBuf, Arc<Cutter>>,
    worker: JoinHandle<()>,
}

/// Cuts every cue of `videos` in the background, in order.
pub fn prefetch(
    videos: Vec<(PathBuf, Vec<TimeStampDto>)>,
    ffmpeg_path: &str,
    format: &MediaFormat,
) {
    let cutters: HashMap<PathBuf, Arc<Cutter>> = videos
        .iter()
        .map(|(video, _)| (video.clone(), Arc::new(Cutter::new(video, ffmpeg_path, format))))
        .collect();
    let jobs = videos
        .into_iter()
        .flat_map(|(video, cues)| {
            let cutter = cutters[&video].clone();
            cues.into_iter().map(move |cue| (cutter.clone(), cue))
        })
        .collect();
    let worker = tauri::async_runtime::spawn(cut_adaptively(jobs));
    if let Some(earlier) = POOL.lock().unwrap().replace(Prefetch { cutters, worker }) {
        earlier.worker.abort();
    }
}

/// Stops the pool's worker and drops its clips.
pub fn stop_prefetch() {
    if let Some(prefetch) = POOL.lock().unwrap().take() {
        prefetch.worker.abort();
    }
}

/// Cuts `jobs` in order, as many cues at once as keeps it getting faster. From a network share
/// a cut mostly waits on reads, which overlap until the share or its disks can't keep up:
/// about two at once on a NAS with spinning disks, more on local files.
async fn cut_adaptively(mut jobs: VecDeque<(Arc<Cutter>, TimeStampDto)>) {
    const WINDOW: usize = 6;
    const GAIN: f64 = 1.15;
    // Each cue runs two ffmpeg processes.
    let max = std::thread::available_parallelism().map_or(1, |n| (n.get() / 4).max(1));
    let mut running = tokio::task::JoinSet::new();
    let (mut limit, mut settled, mut before) = (1, max == 1, None::<f64>);
    let (mut done, mut since) = (0, Instant::now());
    loop {
        while running.len() < limit {
            let Some((cutter, cue)) = jobs.pop_front() else { break };
            running.spawn(async move {
                let _ = cutter.clips(&cue).await;
            });
        }
        if running.join_next().await.is_none() {
            break;
        }
        if settled {
            continue;
        }
        done += 1;
        if done < WINDOW {
            continue;
        }
        let rate = done as f64 / since.elapsed().as_secs_f64();
        if before.is_some_and(|before| rate < before * GAIN) {
            limit -= 1;
            settled = true;
        } else if limit < max {
            before = Some(rate);
            limit += 1;
        } else {
            settled = true;
        }
        (done, since) = (0, Instant::now());
    }
}

/// Cuts every cue's media in the background, in order, keeping clips already cut for the
/// same video and format.
pub fn prepare(source: &MediaSource, cues: Vec<TimeStampDto>) {
    let MediaSource::LocalFile { video, ffmpeg_path, format, .. } = source else { return };
    if pooled(video, ffmpeg_path, format).is_some() {
        return;
    }
    let mut prepared = PREPARED.lock().unwrap();
    let cutter = prepared
        .as_ref()
        .map(|p| p.cutter.clone())
        .filter(|c| c.serves(video, ffmpeg_path, format))
        .unwrap_or_else(|| Arc::new(Cutter::new(video, ffmpeg_path, format)));
    let worker = tauri::async_runtime::spawn({
        let cutter = cutter.clone();
        async move {
            for cue in cues {
                let _ = cutter.clips(&cue).await;
            }
        }
    });
    if let Some(earlier) = prepared.replace(Prepared { cutter, worker }) {
        earlier.worker.abort();
    }
}

#[derive(serde::Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum LineMedia {
    Frame,
    Audio,
}

/// As a `data:` URI, from the prepared cutter's clips when it has the line.
pub async fn line_media(
    source: &MediaSource,
    cue: &TimeStampDto,
    kind: LineMedia,
) -> Result<Option<String>, String> {
    let MediaSource::LocalFile { video, ffmpeg_path, format, .. } = source else { return Ok(None) };
    let clips = cutter_for(video, ffmpeg_path, format).clips(cue).await?;
    let file = match kind {
        LineMedia::Frame => &clips.picture,
        LineMedia::Audio => &clips.audio,
    };
    let Ok(file) = file else { return Ok(None) };
    let bytes = std::fs::read(&file.path).map_err(|e| e.to_string())?;
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(Some(data_uri(file.extension, &data)))
}

/// Like asbplayer's source, the episode and when in it, then its TMDB page and the file.
fn source_text(
    video: &Path,
    shown: Option<&Match>,
    page: Option<&str>,
    at_secs: Option<f32>,
) -> String {
    let file = escape(&video.file_name().unwrap_or_default().to_string_lossy());
    let at = at_secs.map_or(String::new(), |secs| format!(" ({})", clock(secs)));
    let Some(shown) = shown else { return format!("{file}{at}") };
    let mut name = escape(match shown.work.original_title.as_str() {
        "" => &shown.work.title,
        original => original,
    });
    match (shown.season, shown.episode) {
        (Some(season), Some(episode)) => name += &format!(" S{season:02}E{episode:02}"),
        (None, Some(episode)) => name += &format!(" Episode {episode}"),
        _ => {}
    }
    if let Some(title) = shown.episode_title.as_deref().filter(|t| !t.is_empty()) {
        name += &format!(" {}", escape(title));
    }
    match page {
        Some(url) => format!("{name}{at}<br><a href=\"{url}\">{url}</a><br>{file}"),
        None => format!("{name}{at}<br>{file}"),
    }
}

/// In TMDB's numbering, which a split season's display doesn't use.
fn tmdb_page(found: &Match) -> String {
    let id = found.work.tmdb_id;
    match (found.work.kind, found.season, found.episode) {
        (Kind::Movie, ..) => format!("https://www.themoviedb.org/movie/{id}"),
        (Kind::Tv, Some(season), Some(episode)) => {
            format!("https://www.themoviedb.org/tv/{id}/season/{season}/episode/{episode}")
        }
        (Kind::Tv, ..) => format!("https://www.themoviedb.org/tv/{id}"),
    }
}

/// asbplayer's `00h12m33.3s`.
fn clock(secs: f32) -> String {
    let tenths = (secs.max(0.0) * 10.0).round() as u64;
    let (hours, minutes) = (tenths / 36_000, tenths / 600 % 60);
    format!("{hours:02}h{minutes:02}m{:02}.{}s", tenths / 10 % 60, tenths % 10)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn data_uri(extension: &str, base64: &str) -> String {
    let mime = match extension {
        "jpg" => "image/jpeg",
        "png" => "image/png",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        _ => "application/octet-stream",
    };
    format!("data:{mime};base64,{base64}")
}

/// Stops the worker and deletes clips no one is using.
pub fn stop_preparing() {
    if let Some(prepared) = PREPARED.lock().unwrap().take() {
        prepared.worker.abort();
    }
}

fn cutter_for(video: &Path, ffmpeg_path: &str, format: &MediaFormat) -> Arc<Cutter> {
    let prepared = PREPARED.lock().unwrap().as_ref().map(|p| p.cutter.clone());
    pooled(video, ffmpeg_path, format)
        .or(prepared.filter(|c| c.serves(video, ffmpeg_path, format)))
        .unwrap_or_else(|| Arc::new(Cutter::new(video, ffmpeg_path, format)))
}

fn pooled(video: &Path, ffmpeg_path: &str, format: &MediaFormat) -> Option<Arc<Cutter>> {
    let pool = POOL.lock().unwrap();
    pool.as_ref()?.cutters.get(video).filter(|c| c.serves(video, ffmpeg_path, format)).cloned()
}

type CueKey = (u32, u32);

/// Cuts each cue of one video once. The worker and the record step share it, so a cue the
/// worker is still encoding is waited for rather than encoded twice.
struct Cutter {
    video: PathBuf,
    ffmpeg_path: String,
    format: MediaFormat,
    tool: OnceCell<Arc<(ffmpeg::Ffmpeg, MediaInfo)>>,
    clips: Mutex<HashMap<CueKey, Arc<OnceCell<Arc<Clips>>>>>,
}

/// Both are cut whatever the note type needs, since the worker runs before notes exist.
struct Clips {
    audio: Result<Encoded, String>,
    picture: Result<Encoded, String>,
}

impl Cutter {
    fn new(video: &Path, ffmpeg_path: &str, format: &MediaFormat) -> Self {
        Self {
            video: video.to_path_buf(),
            ffmpeg_path: ffmpeg_path.to_string(),
            format: format.clone(),
            tool: OnceCell::new(),
            clips: Mutex::default(),
        }
    }

    fn serves(&self, video: &Path, ffmpeg_path: &str, format: &MediaFormat) -> bool {
        self.video == video && self.ffmpeg_path == ffmpeg_path && &self.format == format
    }

    fn key(cue: &TimeStampDto) -> CueKey {
        (cue.start_secs.to_bits(), cue.end_secs.to_bits())
    }

    async fn clips(&self, cue: &TimeStampDto) -> Result<Arc<Clips>, String> {
        let tool = self
            .tool
            .get_or_try_init(|| {
                let (configured, video) = (self.ffmpeg_path.clone(), self.video.clone());
                async move {
                    tauri::async_runtime::spawn_blocking(move || {
                        let ff = find_ffmpeg(&configured).ok_or(NO_FFMPEG.to_string())?;
                        let info = ff.probe(&video).map_err(|e| e.to_string())?;
                        Ok::<_, String>(Arc::new((ff, info)))
                    })
                    .await
                    .map_err(|e| e.to_string())?
                }
            })
            .await?
            .clone();
        let cell = self.clips.lock().unwrap().entry(Self::key(cue)).or_default().clone();
        let (video, format) = (self.video.clone(), self.format.clone());
        let range = (f64::from(cue.start_secs), f64::from(cue.end_secs));
        cell.get_or_try_init(|| async move {
            // Two ffmpeg runs at once nearly halve a cue's time on a network share: each mostly
            // waits on reads.
            let error = |e: yomine::core::YomineError| e.to_string();
            let audio = tauri::async_runtime::spawn_blocking({
                let (tool, video, format) = (tool.clone(), video.clone(), format.clone());
                move || tool.0.encode_audio(&video, &tool.1, range, &format).map_err(error)
            });
            let picture = tauri::async_runtime::spawn_blocking(move || {
                tool.0.encode_frame(&video, &tool.1, range, &format).map_err(error)
            });
            let audio = audio.await.map_err(|e| e.to_string())?;
            let picture = picture.await.map_err(|e| e.to_string())?;
            Ok::<_, String>(Arc::new(Clips { audio, picture }))
        })
        .await
        .cloned()
    }

    /// Drops a cue's clips so the next attempt cuts them again.
    fn forget(&self, cue: &TimeStampDto) {
        self.clips.lock().unwrap().remove(&Self::key(cue));
    }
}

/// The screenshot a record step added, for the batch preview.
pub enum Preview {
    /// A file in Anki's media folder.
    AnkiFile(String),
    /// The image just cut, so showing it needs no Anki request.
    DataUri(String),
}

pub enum EnrichError {
    Unverified,
    Failed(String),
}

impl From<String> for EnrichError {
    fn from(error: String) -> Self {
        Self::Failed(error)
    }
}

impl From<&str> for EnrichError {
    fn from(error: &str) -> Self {
        Self::Failed(error.into())
    }
}

impl std::fmt::Display for EnrichError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unverified => f.write_str(
                "asbplayer didn't update the card. In a new tab, audio recording usually has to be \
                 enabled first: open the video tab, click the asbplayer button in the browser \
                 toolbar and allow recording, then retry. If recording is already enabled, check \
                 asbplayer's Anki settings (deck, note type, and field mappings).",
            ),
            Self::Failed(error) => f.write_str(error),
        }
    }
}

impl EnrichError {
    pub fn failure(&self) -> Failure {
        let failure = Failure::new("Recording media", FailureScope::Unknown, self);
        match self {
            Self::Unverified => failure.with_kind(FailureKind::MediaUnverified),
            Self::Failed(_) => failure,
        }
    }
}

/// The note's current field values, or `None` when Anki can't serve it.
async fn snapshot_fields(note_id: u64) -> Option<HashMap<String, String>> {
    let notes = anki::current().notes(&[note_id]).await.ok()?;
    Some(notes.into_iter().next()?.fields)
}

/// Seek, mine, then verify the enrichment actually changed the note: asbplayer's
/// `published: true` only means the command was broadcast — recording and the
/// note update happen asynchronously afterwards. Verification also catches a
/// pre-v1.20 extension ignoring `noteId` and updating the last-added note.
async fn enrich_and_verify(
    player: &PlayerHandle,
    note_id: u64,
    media_id: Option<String>,
    timestamp: Option<&TimeStampDto>,
    progress: &Channel<LoadingMessage>,
) -> Result<Option<String>, EnrichError> {
    let _ = progress.send(LoadingMessage::new("Adding audio & screenshot via asbplayer…"));
    let baseline = snapshot_fields(note_id).await;

    if let Some(t) = timestamp {
        player.seek(t.start_secs, t.start_label.clone(), media_id.clone()).await?;
        wait_for_seek_confirmation(player, t.start_secs).await;
    }
    player.mine_subtitle(HashMap::new(), 2, media_id, Some(note_id)).await?;

    let Some(baseline) = baseline else {
        return Err(EnrichError::Failed(
            "Recording was requested, but Anki could not be read to verify the media".into(),
        ));
    };

    let _ = progress.send(LoadingMessage::new("Waiting for asbplayer to record the cue…"));
    let record_secs = timestamp.map_or(0.0, |t| (t.end_secs - t.start_secs).max(0.0));
    tokio::time::sleep(Duration::from_secs_f32(record_secs) + RECORD_BUFFER).await;

    let _ = progress.send(LoadingMessage::new("Verifying the media landed in Anki…"));
    let deadline = std::time::Instant::now() + MEDIA_VERIFY_TIMEOUT;
    loop {
        if let Some(now) = snapshot_fields(note_id).await.filter(|now| *now != baseline) {
            return Ok(new_image(&baseline, &now));
        }
        if std::time::Instant::now() >= deadline {
            return Err(EnrichError::Unverified);
        }
        tokio::time::sleep(MEDIA_VERIFY_POLL).await;
    }
}

fn new_image(before: &HashMap<String, String>, after: &HashMap<String, String>) -> Option<String> {
    after.iter().find_map(|(field, value)| {
        let old = before.get(field).map(String::as_str).unwrap_or_default();
        image_sources(value).into_iter().find(|src| !old.contains(src)).map(str::to_string)
    })
}

fn image_sources(html: &str) -> Vec<&str> {
    html.split("<img")
        .skip(1)
        .filter_map(|tag| {
            let src = tag.split('>').next()?.split_once("src=")?.1;
            match src.chars().next()? {
                quote @ ('"' | '\'') => src[1..].split(quote).next(),
                _ => src.split(char::is_whitespace).next(),
            }
        })
        .filter(|src| !src.is_empty())
        .collect()
}

/// Best-effort seek-ack wait so asbplayer records the right cue; proceeds on
/// timeout rather than failing.
async fn wait_for_seek_confirmation(player: &PlayerHandle, secs: f32) {
    let deadline = std::time::Instant::now() + SEEK_CONFIRM_TIMEOUT;
    while std::time::Instant::now() < deadline {
        if let Ok(status) = player.status().await {
            if status.confirmed_timestamps.iter().any(|t| (t - secs).abs() < 0.01) {
                return;
            }
        }
        tokio::time::sleep(SEEK_CONFIRM_POLL).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_source_names_the_episode_its_tmdb_page_and_the_file() {
        let found = Match {
            work: catalog::Work {
                kind: Kind::Tv,
                tmdb_id: 220542,
                title: "The Apothecary Diaries".into(),
                original_title: "薬屋のひとりごと".into(),
            },
            season: Some(1),
            episode: Some(5),
            episode_title: Some("Covert Operations".into()),
        };
        let video = Path::new("Season 1/Apothecary <BD> S01E05.mkv");
        let page = tmdb_page(&found);
        assert_eq!(
            source_text(video, Some(&found), Some(&page), Some(753.34)),
            "薬屋のひとりごと S01E05 Covert Operations (00h12m33.3s)<br>\
             <a href=\"https://www.themoviedb.org/tv/220542/season/1/episode/5\">\
             https://www.themoviedb.org/tv/220542/season/1/episode/5</a><br>\
             Apothecary &lt;BD&gt; S01E05.mkv"
        );
        assert_eq!(source_text(video, None, None, None), "Apothecary &lt;BD&gt; S01E05.mkv");
    }
}
