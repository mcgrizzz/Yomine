use std::{
    collections::{
        HashMap,
        HashSet,
    },
    path::{
        Path,
        PathBuf,
    },
    sync::Mutex,
    time::SystemTime,
};

use base64::Engine;
use serde::Serialize;
use tauri::{
    ipc::Channel,
    AppHandle,
    Emitter,
    Manager,
};
use yomine::{
    anki::mined::{
        self,
        Unrecorded,
    },
    catalog::{
        self,
        posters::{
            self,
            Artwork,
        },
        signature::Signature,
        store,
        tmdb::{
            self,
            ArtworkKind,
            Candidate,
            Episode,
            Image,
            Tmdb,
        },
        Kind,
        Match,
        Query,
        Reference,
    },
    core::{
        models::{
            SourceFile,
            SourceFileType,
        },
        Sentence,
        YomineError,
    },
    media::{
        ffmpeg,
        subtitles,
    },
    parser,
    persistence::db::{
        self,
        works::{
            self,
            LibraryWork,
            MatchedBy,
            NamedSource,
        },
    },
};

use crate::{
    events::names,
    state::AppState,
};

static SUGGESTIONS: Mutex<Option<HashMap<String, Match>>> = Mutex::new(None);

fn suggestions<T>(f: impl FnOnce(&mut HashMap<String, Match>) -> T) -> T {
    f(SUGGESTIONS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

static UNMATCHED: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

fn unmatched<T>(f: impl FnOnce(&mut HashMap<String, String>) -> T) -> T {
    f(UNMATCHED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

const NOT_A_SHOW: &str = "You said this isn't a show or film.";

#[derive(Serialize, Clone)]
struct Unmatched {
    fingerprint: String,
    reason: String,
}

#[tauri::command]
pub fn get_unmatched_reason(fingerprint: String) -> Option<String> {
    unmatched(|u| u.get(&fingerprint).cloned())
}

#[derive(Serialize, Clone)]
pub struct MediaMatchDto {
    pub fingerprint: String,
    #[serde(flatten)]
    pub found: Match,
    pub matched_by: &'static str,
}

#[tauri::command]
pub fn get_media_match(fingerprint: String) -> Option<MediaMatchDto> {
    if let Some((found, by)) =
        db::with(|conn| works::source_match(conn, &fingerprint)).ok().flatten()
    {
        let found = catalog::displayed(found);
        return Some(MediaMatchDto { fingerprint, found, matched_by: by.as_str() });
    }
    let found = catalog::displayed(suggestions(|s| s.get(&fingerprint).cloned())?);
    Some(MediaMatchDto { fingerprint, found, matched_by: "suggested" })
}

#[tauri::command]
pub fn get_media_matches(fingerprints: Vec<String>) -> Result<HashMap<String, Match>, String> {
    db::with(|conn| {
        let mut found = HashMap::new();
        for fingerprint in fingerprints {
            if let Some((m, _)) = works::source_match(conn, &fingerprint)? {
                found.insert(fingerprint, catalog::displayed(m));
            }
        }
        Ok(found)
    })
}

#[tauri::command]
pub async fn get_season_episodes(
    app: AppHandle,
    show: i64,
    season: u32,
) -> Result<Option<Vec<Episode>>, String> {
    let Ok(tmdb) = tmdb_client(&app) else { return Ok(None) };
    catalog::aired_episodes(&tmdb, show, season).await.map(Some).map_err(|e| e.to_string())
}

/// Every show and film matched to an opened or harvested file. Only `verify_files` leaves out
/// the files no longer on disk, which can take seconds on a network share.
#[tauri::command]
pub async fn get_library_works(verify_files: Option<bool>) -> Result<Vec<LibraryWork>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let works = db::with(|conn| works::library(conn, &db::anki::active_collection(conn)?))?;
        Ok(displayed_works(works, verify_files.unwrap_or(false)))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn displayed_works(mut works: Vec<LibraryWork>, verify_files: bool) -> Vec<LibraryWork> {
    if verify_files {
        drop_missing_files(&mut works);
    }
    for LibraryWork { work, episodes, .. } in &mut works {
        for episode in episodes {
            if let (Some(season), Some(number)) = (episode.season, episode.episode) {
                let (season, number) = catalog::displayed_episode(work.tmdb_id, season, number);
                (episode.season, episode.episode) = (Some(season), Some(number));
            }
        }
    }
    works
}

fn drop_missing_files(works: &mut [LibraryWork]) {
    let missing = missing_paths(
        works
            .iter()
            .flat_map(|w| &w.episodes)
            .flat_map(|e| &e.files)
            .flat_map(|f| [Some(&f.path), f.video.as_ref()])
            .flatten()
            .cloned()
            .collect(),
    );
    for episode in works.iter_mut().flat_map(|w| &mut w.episodes) {
        episode.files.retain(|f| !missing.contains(&f.path));
        for file in &mut episode.files {
            file.video.take_if(|v| missing.contains(v));
        }
    }
}

/// Checks several at once: each can take a while on a network share.
pub(crate) fn missing_paths(paths: HashSet<String>) -> HashSet<String> {
    const WORKERS: usize = 12;
    let workers = WORKERS.min(paths.len());
    let paths = Mutex::new(paths.into_iter());
    let next = || paths.lock().unwrap().next();
    std::thread::scope(|scope| {
        let checks: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    std::iter::from_fn(next).filter(|p| !Path::new(p).exists()).collect::<Vec<_>>()
                })
            })
            .collect();
        checks.into_iter().flat_map(|check| check.join().unwrap()).collect()
    })
}

fn posters_dir() -> PathBuf {
    yomine::persistence::get_shared_file_path("posters")
}

fn image_uri(bytes: Vec<u8>) -> String {
    format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// A `data:` URI, or nothing when the work has no poster or TMDB can't be asked.
#[tauri::command]
pub async fn get_work_poster(
    app: AppHandle,
    kind: Kind,
    tmdb_id: i64,
) -> Result<Option<String>, String> {
    let dir = posters_dir();
    let image = match posters::cached(&dir, kind, tmdb_id) {
        Some(cached) => cached,
        None => {
            let Ok(tmdb) = matching_client(&app) else { return Ok(None) };
            posters::fetch(&tmdb, &dir, kind, tmdb_id).await.unwrap_or_else(|e| {
                eprintln!("[catalog] No poster for {} {tmdb_id}: {e}", kind.as_str());
                None
            })
        }
    };
    Ok(image.map(image_uri))
}

#[derive(Serialize)]
pub struct ArtworkChoice {
    #[serde(flatten)]
    artwork: Artwork,
    aspect_ratio: f64,
    preview: String,
    chosen: bool,
}

#[tauri::command]
pub async fn list_work_artwork(
    app: AppHandle,
    kind: Kind,
    tmdb_id: i64,
) -> Result<Vec<ArtworkChoice>, String> {
    let images = tmdb_client(&app)?.images(kind, tmdb_id).await.map_err(|e| artwork_problem(&e))?;
    let chosen = posters::chosen(&posters_dir(), kind, tmdb_id);
    let of = |kind: ArtworkKind, images: Vec<Image>| {
        let chosen = chosen.clone();
        images.into_iter().map(move |image| {
            let artwork = Artwork { file_path: image.file_path, kind };
            ArtworkChoice {
                aspect_ratio: image.aspect_ratio,
                preview: tmdb::preview_url(kind, &artwork.file_path),
                chosen: chosen.as_ref() == Some(&artwork),
                artwork,
            }
        })
    };
    Ok(of(ArtworkKind::Poster, images.posters)
        .chain(of(ArtworkKind::Backdrop, images.backdrops))
        .collect())
}

#[tauri::command]
pub async fn set_work_artwork(
    app: AppHandle,
    kind: Kind,
    tmdb_id: i64,
    artwork: Option<Artwork>,
) -> Result<Option<String>, String> {
    let tmdb = tmdb_client(&app)?;
    posters::choose(&tmdb, &posters_dir(), kind, tmdb_id, artwork)
        .await
        .map(|image| image.map(image_uri))
        .map_err(|e| artwork_problem(&e))
}

fn artwork_problem(e: &YomineError) -> String {
    match e {
        YomineError::Reqwest(r) if r.is_connect() || r.is_timeout() => {
            "Couldn't reach TMDB. The artwork you have stays as it is.".to_string()
        }
        YomineError::Reqwest(r) if r.status().is_some_and(|s| s.as_u16() == 401) => {
            request_problem(e)
        }
        _ => format!("The artwork request failed: {e}"),
    }
}

#[derive(Serialize)]
pub struct MediaSearch {
    pub kind: Kind,
    pub results: Vec<Candidate>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
}

#[tauri::command]
pub async fn search_media(app: AppHandle, text: String, kind: Kind) -> Result<MediaSearch, String> {
    let tmdb = tmdb_client(&app)?;
    let reference = Reference::parse(&text, kind);
    let mut search = MediaSearch {
        kind: reference.as_ref().map_or(kind, |r| r.kind),
        results: Vec::new(),
        season: reference.as_ref().and_then(|r| r.season),
        episode: reference.as_ref().and_then(|r| r.episode),
    };
    if let Some(r) = &reference {
        search.results.extend(tmdb.details(r.kind, r.tmdb_id).await.map_err(|e| e.to_string())?);
        if let (Kind::Tv, Some(season), Some(episode)) = (r.kind, r.season, r.episode) {
            let layout = catalog::layout(&tmdb, r.tmdb_id).await.map_err(|e| e.to_string())?;
            if let Some((season, episode)) = layout.and_then(|l| l.from_tmdb(season, episode)) {
                search.season = Some(season);
                search.episode = Some(episode);
            }
        }
    }
    if !text.contains("themoviedb.org") {
        let found = catalog::search_titled(&tmdb, kind, &text, None).await;
        for candidate in found.map_err(|e| e.to_string())? {
            if search.results.iter().all(|c| c.id != candidate.id) {
                search.results.push(candidate);
            }
        }
    }
    Ok(search)
}

#[tauri::command]
pub async fn set_media_match(
    app: AppHandle,
    fingerprint: String,
    reference: Reference,
) -> Result<MediaMatchDto, String> {
    let tmdb = tmdb_client(&app)?;
    let found = catalog::lookup(&tmdb, &reference)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("TMDB has no entry with that ID")?;
    db::with(|conn| works::link(conn, &fingerprint, &found, MatchedBy::User))?;
    suggestions(|s| s.remove(&fingerprint));
    unmatched(|u| u.remove(&fingerprint));
    if let Some(query) = query_for(&fingerprint)? {
        catalog::remember(&query, &found).map_err(|e| e.to_string())?;
        relink(&tmdb, &query, &fingerprint).await;
    }
    let found = catalog::displayed(found);
    Ok(MediaMatchDto { fingerprint, found, matched_by: MatchedBy::User.as_str() })
}

#[tauri::command]
pub async fn clear_media_match(app: AppHandle, fingerprint: String) -> Result<(), String> {
    db::with(|conn| works::unlink(conn, &fingerprint, true))?;
    suggestions(|s| s.remove(&fingerprint));
    unmatched(|u| u.insert(fingerprint.clone(), NOT_A_SHOW.to_string()));
    if let Some(query) = query_for(&fingerprint)? {
        catalog::forget(&query).map_err(|e| e.to_string())?;
        if let Ok(tmdb) = tmdb_client(&app) {
            relink(&tmdb, &query, &fingerprint).await;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn get_media_details(
    app: AppHandle,
    kind: Kind,
    tmdb_id: i64,
) -> Result<Option<Candidate>, String> {
    tmdb_client(&app)?.details(kind, tmdb_id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn rematch_work(
    app: AppHandle,
    kind: Kind,
    tmdb_id: i64,
    to: Option<Reference>,
) -> Result<(), String> {
    let sources = db::with(|conn| works::sources_of(conn, kind, tmdb_id))?;
    let Some(to) = to else {
        for (fingerprint, _) in &sources {
            db::with(|conn| works::unlink(conn, fingerprint, true))?;
            if let Some(query) = query_for(fingerprint)? {
                catalog::forget(&query).map_err(|e| e.to_string())?;
            }
            suggestions(|s| s.remove(fingerprint));
            unmatched(|u| u.insert(fingerprint.clone(), NOT_A_SHOW.to_string()));
        }
        return Ok(());
    };
    let tmdb = tmdb_client(&app)?;
    let work = catalog::lookup(&tmdb, &Reference { season: None, episode: None, ..to })
        .await
        .map_err(|e| e.to_string())?
        .ok_or("TMDB has no entry with that ID")?
        .work;
    let tv = work.kind == Kind::Tv;
    for (fingerprint, old) in sources {
        let mut found = None;
        if let Some(query) = query_for(&fingerprint)?.filter(|q| q.kind == work.kind) {
            let named =
                Match { work: work.clone(), season: None, episode: None, episode_title: None };
            catalog::remember(&query, &named).map_err(|e| e.to_string())?;
            found =
                catalog::resolve(&tmdb, &query).await.map_err(|e| e.to_string())?.map(|r| r.found);
        }
        let found = found.unwrap_or_else(|| Match {
            work: work.clone(),
            season: old.season.filter(|_| tv),
            episode: old.episode.filter(|_| tv),
            episode_title: None,
        });
        db::with(|conn| works::link(conn, &fingerprint, &found, MatchedBy::User))?;
        suggestions(|s| s.remove(&fingerprint));
    }
    Ok(())
}

#[derive(Serialize, Clone)]
pub struct FoundEpisode {
    pub path: String,
    #[serde(flatten)]
    pub found: Match,
    pub subtitles: Option<bool>,
    pub mined_before: bool,
}

#[tauri::command]
pub async fn find_episodes(
    app: AppHandle,
    opened: Vec<(String, i64)>,
    rescan: bool,
    found: Channel<FoundEpisode>,
) -> Result<(), String> {
    let send = move |episode: FoundEpisode| {
        if let Err(e) = found.send(episode) {
            eprintln!("[catalog] {e}");
        }
    };
    let tmdb = matching_client(&app).ok();
    let mut shows: HashMap<PathBuf, HashSet<i64>> = HashMap::new();
    for (path, show) in &opened {
        if let Some(dir) = Path::new(path).parent() {
            shows.entry(dir.to_path_buf()).or_default().insert(*show);
        }
    }
    let dirs: Vec<PathBuf> = shows.keys().cloned().collect();
    let listed = tauri::async_runtime::spawn_blocking(move || {
        dirs.into_iter().map(|dir| (subtitles::episodes_in(&dir), dir)).collect::<Vec<_>>()
    })
    .await
    .map_err(|e| e.to_string())?;
    let opened: HashSet<String> = opened.into_iter().map(|(path, _)| path).collect();
    let mut matched = Vec::new();
    let mut reopened = Vec::new();
    let mut offline = false;
    for (files, dir) in listed {
        for (file, meta) in files {
            let path = file.display().to_string();
            if opened.contains(&path) {
                reopened.push(file);
                continue;
            }
            let stamp = store::FileStamp {
                size: meta.len(),
                modified: meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64),
            };
            let stored = store::found_file(&path, stamp).unwrap_or_else(|e| {
                eprintln!("[catalog] {e}");
                None
            });
            let stored = stored.map(|s| (Checked::from(&s), s.found));
            let client = tmdb.as_ref().filter(|_| !offline && (rescan || stored.is_none()));
            let resolved = match client.zip(Query::from_name(&path)) {
                Some((tmdb, query)) => match catalog::resolve(tmdb, &query).await {
                    Ok(resolved) => {
                        let found = resolved.map(|r| r.found);
                        if let Err(e) =
                            store::set_found_file(&path, stamp, &query.key(), found.as_ref())
                        {
                            eprintln!("[catalog] {e}");
                        }
                        Some((Checked::Unknown, found))
                    }
                    Err(e) => {
                        eprintln!("[catalog] Matching found files stopped at {path}: {e}");
                        offline = true;
                        None
                    }
                },
                None => None,
            };
            let Some((checked, matched_to)) = resolved.or(stored) else { continue };
            let Some(matched_to) =
                matched_to.filter(|f| f.episode.is_some() && shows[&dir].contains(&f.work.tmdb_id))
            else {
                continue;
            };
            let episode = FoundEpisode {
                path,
                found: catalog::displayed(matched_to),
                subtitles: (checked == Checked::Subtitles).then_some(true),
                mined_before: false,
            };
            send(episode.clone());
            matched.push((file, episode, checked));
        }
    }
    let configured = app.state::<Mutex<AppState>>().lock().unwrap().settings.ffmpeg_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let configured = Some(configured.trim()).filter(|p| !p.is_empty()).map(Path::new);
        let probing = matched.iter().any(|(.., checked)| *checked == Checked::Unknown);
        let ffmpeg = probing.then(|| ffmpeg::find(configured)).flatten();
        let unrecorded = Unrecorded::load();
        for (file, episode, checked) in matched {
            let known = checked == Checked::Subtitles;
            let subtitles = known || has_minable(&file, &episode.path, checked, ffmpeg.as_ref());
            let lines = if subtitles { subtitle_lines(&file) } else { Vec::new() };
            let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
            let mined_before = !unrecorded.mined_from(&lines).is_empty();
            if !known || mined_before {
                send(FoundEpisode { subtitles: Some(subtitles), mined_before, ..episode });
            }
        }
        for file in reopened {
            let lines = subtitle_lines(&file);
            let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
            if unrecorded.mined_from(&lines).is_empty() {
                continue;
            }
            let path = file.display().to_string();
            let file_size = file.metadata().map(|m| m.len() as i64).ok();
            match db::with(|conn| db::sources::still_holds(conn, &path, file_size, &lines)) {
                Ok(Some(fingerprint)) => {
                    mined::mined_before(&fingerprint, &lines);
                }
                Ok(None) => {}
                Err(e) => eprintln!("[catalog] {e}"),
            }
        }
    })
    .await
    .map_err(|e| e.to_string())
}

fn subtitle_lines(file: &Path) -> Vec<String> {
    let subtitle = if subtitles::is_video(file) {
        subtitles::default_choice(&subtitles::sidecars(file)).and_then(|c| c.path.clone())
    } else {
        Some(file.to_path_buf())
    };
    let Some(subtitle) = subtitle else { return Vec::new() };
    let path = subtitle.display().to_string();
    let source = SourceFile {
        file_type: SourceFileType::from_extension(&path),
        original_file: path,
        ..Default::default()
    };
    let sentences = parser::read(&source).unwrap_or_default();
    sentences.iter().flat_map(Sentence::texts).map(String::from).collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Checked {
    Unknown,
    Subtitles,
    NoTrack,
}

impl From<&store::FoundFile> for Checked {
    fn from(file: &store::FoundFile) -> Self {
        match (file.subtitles, file.probed) {
            (true, _) => Checked::Subtitles,
            (false, true) => Checked::NoTrack,
            (false, false) => Checked::Unknown,
        }
    }
}

fn has_minable(file: &Path, path: &str, checked: Checked, ffmpeg: Option<&ffmpeg::Ffmpeg>) -> bool {
    let has = !subtitles::is_video(file)
        || subtitles::has_minable_beside(file)
        || ffmpeg
            .filter(|_| checked == Checked::Unknown)
            .is_some_and(|ffmpeg| has_minable_track(file, path, ffmpeg));
    if has {
        if let Err(e) = store::set_found_subtitles(path) {
            eprintln!("[catalog] {e}");
        }
    }
    has
}

fn has_minable_track(file: &Path, path: &str, ffmpeg: &ffmpeg::Ffmpeg) -> bool {
    match subtitles::has_minable_track(file, ffmpeg) {
        Ok(true) => true,
        Ok(false) => {
            if let Err(e) = store::set_found_probed(path) {
                eprintln!("[catalog] {e}");
            }
            false
        }
        Err(e) => {
            eprintln!("[catalog] Couldn't probe {path}: {e}");
            false
        }
    }
}

#[tauri::command]
pub fn has_builtin_tmdb_key() -> bool {
    tmdb::api_key(None).is_some()
}

fn tmdb_client(app: &AppHandle) -> Result<Tmdb, String> {
    let user_key = app.state::<Mutex<AppState>>().lock().unwrap().settings.tmdb_api_key.clone();
    tmdb::api_key(Some(&user_key)).map(Tmdb::new).ok_or_else(|| {
        "This build has no TMDB key; add your own in Settings → Show matching".to_string()
    })
}

fn matching_client(app: &AppHandle) -> Result<Tmdb, String> {
    if !app.state::<Mutex<AppState>>().lock().unwrap().settings.tmdb_matching {
        return Err("Matching by file name is off in Settings → Show matching.".to_string());
    }
    tmdb_client(app)
}

fn request_problem(e: &YomineError) -> String {
    match e {
        YomineError::Reqwest(e) if e.status().is_some_and(|s| s.as_u16() == 401) => {
            "TMDB refused the API key. Check it in Settings → Show matching.".to_string()
        }
        YomineError::Reqwest(e) if e.is_connect() || e.is_timeout() => {
            "Couldn't reach TMDB. Opening the file again tries again.".to_string()
        }
        e => format!("Matching failed: {e}"),
    }
}

fn query_for(fingerprint: &str) -> Result<Option<Query>, String> {
    let source = db::with(|conn| works::named(conn, fingerprint))?;
    Ok(source.as_ref().and_then(query_of))
}

/// A stream's title can say more than the name its subtitles were saved under.
fn query_of(source: &NamedSource) -> Option<Query> {
    Query::from_name(&source.path).or_else(|| Query::from_name(source.title.as_deref()?))
}

async fn relink(tmdb: &Tmdb, corrected: &Query, except: &str) {
    let named = match db::with(|conn| works::matched_by(conn, Some(MatchedBy::Name))) {
        Ok(named) => named,
        Err(e) => return eprintln!("[catalog] Couldn't list matched sources: {e}"),
    };
    let key = corrected.key();
    for source in named {
        let Some(query) =
            query_of(&source).filter(|q| source.fingerprint != except && q.key() == key)
        else {
            continue;
        };
        let NamedSource { fingerprint, path, .. } = source;
        let result = match catalog::resolve(tmdb, &query).await {
            Ok(Some(resolved)) if resolved.confident => {
                db::with(|conn| works::link(conn, &fingerprint, &resolved.found, MatchedBy::Name))
            }
            Ok(_) => db::with(|conn| works::unlink(conn, &fingerprint, false)),
            Err(e) => Err(e.to_string()),
        };
        if let Err(e) = result {
            eprintln!("[catalog] Matching {path} again failed: {e}");
        }
    }
}

pub fn spawn_past(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let Ok(tmdb) = matching_client(&app) else { return };
        let unmatched = match db::with(|conn| works::matched_by(conn, None)) {
            Ok(unmatched) => unmatched,
            Err(e) => return eprintln!("[catalog] Couldn't list unmatched sources: {e}"),
        };
        let mut linked = false;
        for show in db::with(|conn| works::shows(conn)).unwrap_or_default() {
            if matches!(store::layout(show), Ok(Some(_))) {
                continue;
            }
            match catalog::layout(&tmdb, show).await {
                Ok(layout) => linked |= layout.is_some(),
                Err(e) => {
                    eprintln!("[catalog] Finding the seasons of show {show} failed: {e}");
                    break;
                }
            }
        }
        let progress = match_sources(&tmdb, unmatched, |_| {}).await;
        if linked || progress.matched + progress.unsure > 0 {
            let _ = app.emit(names::PAST_MEDIA_MATCHED, ());
        }
    });
}

#[derive(Serialize, Clone, Default)]
pub struct MatchProgress {
    done: usize,
    total: usize,
    matched: usize,
    unsure: usize,
    problem: Option<String>,
}

#[tauri::command]
pub async fn match_unmatched_sources(
    app: AppHandle,
    progress: Channel<MatchProgress>,
) -> Result<MatchProgress, String> {
    let tmdb = tmdb_client(&app)?;
    let sources = tauri::async_runtime::spawn_blocking(|| {
        let mut sources = db::with(|conn| works::matched_by(conn, None))?;
        sources.retain(|s| Path::new(&s.path).exists());
        Ok::<_, String>(sources)
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(match_sources(&tmdb, sources, |p| {
        let _ = progress.send(p.clone());
    })
    .await)
}

#[tauri::command]
pub fn get_media_suggestions() -> HashMap<String, Match> {
    let found = suggestions(|s| s.clone());
    found.into_iter().map(|(fingerprint, m)| (fingerprint, catalog::displayed(m))).collect()
}

async fn match_sources(
    tmdb: &Tmdb,
    sources: Vec<NamedSource>,
    report: impl Fn(&MatchProgress),
) -> MatchProgress {
    let mut progress = MatchProgress { total: sources.len(), ..Default::default() };
    for source in sources {
        let query = query_of(&source);
        match match_by_name(tmdb, &source.fingerprint, query).await {
            Ok(Ok((_, "suggested"))) => progress.unsure += 1,
            Ok(Ok(_)) => progress.matched += 1,
            Ok(Err(reason)) => {
                unmatched(|u| u.insert(source.fingerprint, reason));
            }
            Err(e) => {
                eprintln!("[catalog] Matching past files stopped at {}: {e}", source.path);
                progress.problem = Some(request_problem(&e));
                break;
            }
        }
        progress.done += 1;
        report(&progress);
    }
    progress
}

pub fn spawn(app: AppHandle, fingerprint: String, name: String, lines: Vec<String>) {
    tauri::async_runtime::spawn(async move {
        match find(&app, &fingerprint, &name, &lines).await {
            Ok(Some((found, matched_by))) => {
                unmatched(|u| u.remove(&fingerprint));
                let found = catalog::displayed(found);
                let _ = app
                    .emit(names::MEDIA_MATCHED, MediaMatchDto { fingerprint, found, matched_by });
            }
            Ok(None) => {}
            Err(reason) => {
                unmatched(|u| u.insert(fingerprint.clone(), reason.clone()));
                let _ = app.emit(names::MEDIA_UNMATCHED, Unmatched { fingerprint, reason });
            }
        }
    });
}

async fn find(
    app: &AppHandle,
    fingerprint: &str,
    name: &str,
    lines: &[String],
) -> Result<Option<(Match, &'static str)>, String> {
    let (linked, decided) = db::with(|conn| {
        Ok((
            works::source_match(conn, fingerprint)?.is_some(),
            works::user_decided(conn, fingerprint)?,
        ))
    })?;
    if linked {
        return Ok(None);
    }
    if decided {
        return Err(NOT_A_SHOW.to_string());
    }
    if let Some(signature) = Signature::of(lines.iter().map(String::as_str)) {
        let same = db::with(|conn| {
            works::set_signature(conn, fingerprint, &signature)?;
            works::same_episode(conn, fingerprint, &signature)
        })?;
        if let Some(found) = same {
            db::with(|conn| works::link(conn, fingerprint, &found, MatchedBy::Content))?;
            return Ok(Some((found, MatchedBy::Content.as_str())));
        }
    }
    let tmdb = matching_client(app)?;
    let found = match_by_name(&tmdb, fingerprint, Query::from_name(name)).await;
    found.map_err(|e| request_problem(&e))?.map(Some)
}

/// Links a file to what its name says it is, or keeps an uncertain match as a suggestion. The
/// inner error is why nothing matches; the outer one, why that couldn't be found out.
async fn match_by_name(
    tmdb: &Tmdb,
    fingerprint: &str,
    query: Option<Query>,
) -> Result<Result<(Match, &'static str), String>, YomineError> {
    let Some(query) = query else {
        return Ok(Err(
            "Its file name doesn't give a show and episode, or a film and year.".to_string()
        ));
    };
    Ok(match catalog::resolve(tmdb, &query).await? {
        Some(resolved) if resolved.confident => {
            db::with(|conn| works::link(conn, fingerprint, &resolved.found, MatchedBy::Name))
                .map_err(YomineError::Custom)?;
            suggestions(|s| s.remove(fingerprint));
            unmatched(|u| u.remove(fingerprint));
            Ok((resolved.found, MatchedBy::Name.as_str()))
        }
        Some(resolved) => {
            suggestions(|s| s.insert(fingerprint.to_string(), resolved.found.clone()));
            Ok((resolved.found, "suggested"))
        }
        None if matches!(store::correction(&query.key()), Ok(Some(None))) => {
            Err(format!("You said files named “{}” aren't a show or film.", query.title))
        }
        None => Err(format!("TMDB has no show or film named “{}”.", query.title)),
    })
}
