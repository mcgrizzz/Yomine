//! TMDB posters kept on disk: `{kind}_{id}.jpg`, or an empty `{kind}_{id}.none` for a work TMDB
//! has no poster of.

use std::{
    path::{
        Path,
        PathBuf,
    },
    time::Duration,
};

use tokio::sync::Semaphore;

use super::{
    tmdb::Tmdb,
    Kind,
};
use crate::{
    core::YomineError,
    persistence::atomic_write,
};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const KEPT: Duration = DAY.saturating_mul(180);
const NONE_KEPT: Duration = DAY.saturating_mul(7);

static FETCHES: Semaphore = Semaphore::const_new(4);

fn file(dir: &Path, kind: Kind, id: i64, extension: &str) -> PathBuf {
    dir.join(format!("{}_{id}.{extension}", kind.as_str()))
}

fn fresh(path: &Path, kept: Duration) -> bool {
    let modified = std::fs::metadata(path).and_then(|m| m.modified());
    modified.is_ok_and(|at| at.elapsed().map_or(true, |age| age < kept))
}

/// The outer `None` means TMDB has to be asked.
pub fn cached(dir: &Path, kind: Kind, id: i64) -> Option<Option<Vec<u8>>> {
    let poster = file(dir, kind, id, "jpg");
    if fresh(&poster, KEPT) {
        if let Ok(bytes) = std::fs::read(&poster) {
            return Some(Some(bytes));
        }
    }
    fresh(&file(dir, kind, id, "none"), NONE_KEPT).then_some(None)
}

fn keep(dir: &Path, kind: Kind, id: i64, poster: Option<&[u8]>) -> std::io::Result<()> {
    let (kept, other) = if poster.is_some() { ("jpg", "none") } else { ("none", "jpg") };
    atomic_write(&file(dir, kind, id, kept), poster.unwrap_or_default())?;
    match std::fs::remove_file(file(dir, kind, id, other)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

pub async fn fetch(
    tmdb: &Tmdb,
    dir: &Path,
    kind: Kind,
    id: i64,
) -> Result<Option<Vec<u8>>, YomineError> {
    let _slot = FETCHES.acquire().await;
    let poster = match tmdb.poster_path(kind, id).await? {
        Some(path) => Some(tmdb.poster(&path).await?),
        None => None,
    };
    if let Err(e) = keep(dir, kind, id, poster.as_deref()) {
        eprintln!("[catalog] Couldn't keep the poster of {} {id}: {e}", kind.as_str());
    }
    Ok(poster)
}
