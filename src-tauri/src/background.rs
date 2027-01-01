use std::{
    collections::HashSet,
    sync::{
        atomic::{
            AtomicBool,
            Ordering,
        },
        Arc,
        Mutex,
    },
    time::Duration,
};

use tauri::{
    AppHandle,
    Emitter,
    Manager,
};
use tokio::sync::Notify;
use yomine::{
    anki,
    core::settings::MiningMode,
    tools::knowledge_summary::compute_knowledge_summary,
    websocket::BoundMedia,
    yomitan,
};

use crate::{
    commands::file::{
        fetch_video,
        load_asbplayer_into_state,
        load_result,
        subtitle_stem,
        BrowserLoad,
    },
    dto::{
        KnowledgeSummaryDto,
        YomitanStatusDto,
    },
    events::{
        names,
        AnkiStatus,
        ErrorPayload,
    },
    player_task::PlayerHandle,
    state::{
        AppState,
        LoadKind,
        Loading,
        SUPERSEDED,
    },
};

const POLL_INTERVAL: Duration = Duration::from_secs(5);

const KNOWLEDGE_POLL_INTERVAL: Duration = Duration::from_secs(1);

pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(poll_anki(app.clone()));
    tauri::async_runtime::spawn(poll_yomitan(app.clone()));
    tauri::async_runtime::spawn(poll_knowledge(app.clone()));
    crate::anki_sync::follow_events(app.clone());
    tauri::async_runtime::spawn(poll_asbplayer_follow(app));
}

async fn poll_anki(app: AppHandle) {
    let mut last_connected: Option<bool> = None;
    let mut tick = tokio::time::interval(POLL_INTERVAL);

    loop {
        tick.tick().await;

        let connected = anki::reachable().await || adopt_default_tsunagi(&app).await;
        if last_connected != Some(connected) {
            let _ = app.emit(names::ANKI_STATUS, AnkiStatus { connected, fetching: false });
            last_connected = Some(connected);
            if connected {
                crate::anki_sync::hint(&app);
            }
        }
    }
}

async fn adopt_default_tsunagi(app: &AppHandle) -> bool {
    let current = app.state::<Mutex<AppState>>().lock().unwrap().settings.anki_connection.clone();
    let Some(found) = anki::default_tsunagi(&current).await else { return false };
    let state = app.state::<Mutex<AppState>>();
    let mut guard = state.lock().unwrap();
    if guard.settings.anki_connection != current {
        return false;
    }
    let mut settings = guard.settings.clone();
    settings.anki_connection = found.clone();
    if let Err(e) = yomine::persistence::save_json(&settings, "settings.json") {
        eprintln!("Failed to save the Tsunagi connection: {e}");
        return false;
    }
    anki::configure(found);
    guard.settings = settings.clone();
    guard.invalidate_anki_cache();
    let _ = app.emit(names::SETTINGS_CHANGED, settings);
    true
}

async fn poll_yomitan(app: AppHandle) {
    let mut last: Option<YomitanStatusDto> = None;
    let mut tick = tokio::time::interval(POLL_INTERVAL);

    loop {
        tick.tick().await;

        let url = {
            let state = app.state::<Mutex<AppState>>();
            let guard = state.lock().unwrap();
            guard.settings.yomitan_url.clone()
        };
        let status = match yomitan::get_version(&url).await {
            Ok(version) => YomitanStatusDto { reachable: true, version: Some(version) },
            Err(_) => YomitanStatusDto { reachable: false, version: None },
        };
        if last.as_ref() != Some(&status) {
            let _ = app.emit(names::YOMITAN_STATUS, status.clone());
            last = Some(status);
        }
    }
}

pub(crate) async fn refresh_knowledge_summary(app: &AppHandle) {
    let pending = {
        let state = app.state::<Mutex<AppState>>();
        let mut guard = state.lock().unwrap();
        let anki_state = guard.anki_state();
        let frequency_manager =
            guard.language_tools.as_ref().map(|tools| tools.frequency_manager.clone());
        let revision = guard.input_revision.clone();
        anki_state
            .zip(frequency_manager)
            .map(|(a, f)| (a, f, guard.knowledge_dirty.clone(), revision))
    };
    let Some((anki_state, frequency_manager, dirty, revision)) = pending else { return };
    if let Ok(summary) = tauri::async_runtime::spawn_blocking(move || {
        compute_knowledge_summary(&anki_state, frequency_manager)
    })
    .await
    {
        let mut dto = KnowledgeSummaryDto::from_summary(summary);
        {
            let state = app.state::<Mutex<AppState>>();
            let mut guard = state.lock().unwrap();
            if !Arc::ptr_eq(&guard.input_revision, &revision) {
                return;
            }
            if Arc::ptr_eq(&guard.horizon_revision, &revision) {
                let reached = guard.knowledge_summary.as_ref().and_then(|s| s.horizon);
                dto.horizon = dto.horizon.max(reached);
            }
            guard.horizon_revision = revision;
            guard.knowledge_summary = Some(dto.clone());
        }
        let _ = yomine::persistence::save_json(&dto, crate::state::KNOWLEDGE_SUMMARY_CACHE);
        let _ = app.emit(names::KNOWLEDGE_SUMMARY, dto);
        dirty.store(false, Ordering::Relaxed);
    }
}

async fn poll_knowledge(app: AppHandle) {
    let mut tick = tokio::time::interval(KNOWLEDGE_POLL_INTERVAL);

    loop {
        tick.tick().await;

        let dirty = {
            let state = app.state::<Mutex<AppState>>();
            let guard = state.lock().unwrap();
            guard.language_tools.is_some() && guard.knowledge_dirty.load(Ordering::Relaxed)
        };
        if dirty {
            refresh_knowledge_summary(&app).await;
        }
    }
}

fn asbplayer_context(
    media: &[BoundMedia],
    current_media_id: Option<&str>,
) -> crate::events::AsbplayerContext {
    let loaded = current_media_id.and_then(|id| media.iter().find(|m| m.id == id));
    let active = loaded
        .filter(|m| m.active)
        .or_else(|| media.iter().find(|m| m.active && !m.loaded_subtitles.is_empty()))
        .or_else(|| media.iter().find(|m| m.active));
    crate::events::AsbplayerContext {
        active_media_id: active.map(|m| m.id.clone()),
        has_active_tab: active.is_some(),
        active_title: active.and_then(|m| m.title.clone()),
        active_has_subtitles: active.is_some_and(|m| !m.loaded_subtitles.is_empty()),
        active_subtitles: active.map_or_else(Vec::new, |m| {
            m.loaded_subtitles.iter().map(|t| t.file_name.clone()).collect()
        }),
        loaded_is_active: loaded.is_some_and(|m| m.active && !m.loaded_subtitles.is_empty()),
        loaded_from_asbplayer: current_media_id.is_some(),
        loaded_has_subtitles: loaded.is_some_and(|m| !m.loaded_subtitles.is_empty()),
    }
}

pub static MANUAL_PICK: AtomicBool = AtomicBool::new(false);

pub static FOLLOW_WAKE: Notify = Notify::const_new();

#[derive(Default)]
struct Follow {
    seen: Option<HashSet<String>>,
    actives: Option<HashSet<String>>,
    /// Pages named like the open file's lost one, but showing other subtitles, as (lost, page).
    others: HashSet<(String, String)>,
}

#[derive(Debug, PartialEq)]
enum Step<'a> {
    Wait,
    /// The open file changed since the poll began, so its answer says nothing about this one.
    Stale,
    Open(&'a BoundMedia),
    /// The open file's page is gone, and this one may be it again under a new id.
    Compare(&'a BoundMedia),
}

fn has_subtitles(media: &BoundMedia) -> bool {
    !media.loaded_subtitles.is_empty()
}

fn subtitle_file(media: &BoundMedia) -> Option<&str> {
    media.loaded_subtitles.first().map(|t| t.file_name.as_str()).filter(|n| !n.trim().is_empty())
}

struct Now {
    auto: bool,
    mining: bool,
    tools_ready: bool,
}

impl Follow {
    fn step<'a>(
        &mut self,
        state: &AppState,
        loading: &Loading,
        media: &'a [BoundMedia],
        now: Now,
    ) -> Step<'a> {
        let ids = || media.iter().map(|m| m.id.clone());
        let actives_now: HashSet<String> =
            media.iter().filter(|m| m.active && has_subtitles(m)).map(|m| m.id.clone()).collect();
        if !state.may_install(loading) {
            self.seen = Some(ids().collect());
            self.actives = Some(actives_now);
            return Step::Stale;
        }

        let current = state.file.media_id();
        let open_stem =
            state.file.browser.as_ref().and_then(|b| b.subtitle_file.as_deref()).map(subtitle_stem);
        if let (Some(lost), Some(stem)) =
            (current.filter(|id| !media.iter().any(|m| m.id == *id)), open_stem)
        {
            let reloaded = media.iter().find(|m| {
                m.loaded_subtitles.iter().any(|t| subtitle_stem(&t.file_name) == stem)
                    && !self.others.contains(&(lost.to_string(), m.id.clone()))
            });
            if let Some(reloaded) = reloaded {
                return Step::Compare(reloaded);
            }
        }

        let follow_new = state.settings.asbplayer_follow_new_media || now.auto;
        let follow_active = state.settings.asbplayer_follow_active_tab;
        let armed = state.settings.mining_mode == MiningMode::Asbplayer
            && (follow_new || follow_active)
            && now.tools_ready;
        if !armed {
            self.seen = None;
            self.actives = None;
            return Step::Wait;
        }
        let actives_changed = self.actives.as_ref().is_some_and(|a| a != &actives_now);
        self.actives = Some(actives_now.clone());
        let Some(seen) = &mut self.seen else {
            self.seen = Some(ids().collect());
            return Step::Wait;
        };

        let active = || media.iter().filter(|m| m.active && has_subtitles(m));
        // Subtitles often land a poll or two after the video appears.
        let mut next = active().find(|m| follow_new && !seen.contains(&m.id));
        let left = match current {
            Some(id) => !actives_now.contains(id),
            None => actives_changed,
        };
        if next.is_none() && follow_active && left {
            next = active().next();
        }
        let Some(next) = next
            .or_else(|| media.iter().find(|m| Some(m.id.as_str()) == current && has_subtitles(m)))
            .filter(|_| !now.mining)
        else {
            return Step::Wait;
        };
        seen.insert(next.id.clone());
        let is_open = current == Some(next.id.as_str())
            && open_stem == subtitle_file(next).map(subtitle_stem);
        if is_open {
            Step::Wait
        } else {
            Step::Open(next)
        }
    }
}

/// Polls because asbplayer has no push for media changes.
async fn poll_asbplayer_follow(app: AppHandle) {
    let mut follow = Follow::default();
    let mut last_ctx: Option<crate::events::AsbplayerContext> = None;

    loop {
        let poll_secs =
            app.state::<Mutex<AppState>>().lock().unwrap().settings.asbplayer_poll_secs.max(1);
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(poll_secs as u64)) => {}
            _ = FOLLOW_WAKE.notified() => {}
        }

        let state = app.state::<Mutex<AppState>>();
        let loading = state.lock().unwrap().start_loading(LoadKind::Follow);

        let player = app.state::<PlayerHandle>();
        let clients = player.status().await.map(|s| s.ws_clients).unwrap_or(0);
        // get-bound-media also fails for a timeout, a disconnect or an extension without it.
        let media = if clients == 0 { None } else { player.get_bound_media().await.ok() };
        let Some(media) = media else {
            follow = Follow::default();
            if last_ctx.take().is_some() {
                let _ =
                    app.emit(names::ASBPLAYER_CONTEXT, crate::events::AsbplayerContext::default());
            }
            continue;
        };

        if MANUAL_PICK.swap(false, Ordering::Relaxed) {
            follow.seen = None;
        }
        let step = {
            let guard = state.lock().unwrap();
            let now = Now {
                auto: crate::batches::AUTO.load(Ordering::Relaxed),
                mining: crate::batches::RUNNING.load(Ordering::Relaxed),
                tools_ready: guard.language_tools.is_some(),
            };
            let step = follow.step(&guard, &loading, &media, now);
            if step != Step::Stale {
                show_context(&app, &mut last_ctx, asbplayer_context(&media, guard.file.media_id()));
            }
            step
        };
        match step {
            Step::Wait | Step::Stale => {}
            Step::Compare(page) => {
                let (lost, tracks) = {
                    let guard = state.lock().unwrap();
                    let Some(open) = &guard.file.browser else { continue };
                    (open.media_id.clone(), open.tracks.clone())
                };
                let name = subtitle_file(page).map(String::from);
                let Ok((video, _)) = fetch_video(&player, page.id.clone(), tracks, name).await
                else {
                    continue;
                };
                let mut guard = state.lock().unwrap();
                if guard.rebind(&loading, &video) {
                    follow.seen.get_or_insert_default().insert(page.id.clone());
                    show_context(&app, &mut last_ctx, asbplayer_context(&media, Some(&page.id)));
                    let _ = app.emit(names::TERMS_REFRESHED, load_result(&guard.file));
                } else if guard.may_install(&loading) {
                    follow.others.insert((lost, page.id.clone()));
                }
            }
            Step::Open(next) => {
                let title = next.title.clone().unwrap_or_else(|| "asbplayer video".to_string());
                let loaded = load_asbplayer_into_state(
                    &app,
                    &player,
                    &loading,
                    next.id.clone(),
                    None,
                    title,
                    subtitle_file(next).map(String::from),
                    None,
                )
                .await;
                match loaded {
                    Ok((payload, load)) => {
                        // Emitted under the lock, so Close or another open can't come between the
                        // check and the event.
                        let guard = state.lock().unwrap();
                        if guard.file.media_id() != Some(next.id.as_str()) {
                            continue;
                        }
                        show_context(
                            &app,
                            &mut last_ctx,
                            asbplayer_context(&media, Some(&next.id)),
                        );
                        let event = match load {
                            BrowserLoad::New => names::ASBPLAYER_MEDIA_LOADED,
                            BrowserLoad::StillOpen => names::TERMS_REFRESHED,
                        };
                        let _ = app.emit(event, payload);
                    }
                    Err(e) if e == SUPERSEDED => {}
                    Err(e) => {
                        let _ = app.emit(
                            names::ERROR,
                            ErrorPayload {
                                title: "asbplayer follow".into(),
                                message: "Failed to load the new video".into(),
                                detail: Some(e),
                            },
                        );
                    }
                }
            }
        }
    }
}

fn show_context(
    app: &AppHandle,
    last: &mut Option<crate::events::AsbplayerContext>,
    context: crate::events::AsbplayerContext,
) {
    if last.as_ref() != Some(&context) {
        let _ = app.emit(names::ASBPLAYER_CONTEXT, context.clone());
        *last = Some(context);
    }
}
