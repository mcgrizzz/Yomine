//! TMDB artwork kept on disk: `{kind}_{id}.jpg`, or an empty `{kind}_{id}.none` for a work
//! TMDB has no poster of. `{kind}_{id}.meta` names artwork the user chose over the default.

use std::{
    collections::BTreeMap,
    path::{
        Path,
        PathBuf,
    },
    sync::{
        Mutex,
        MutexGuard,
        PoisonError,
    },
    time::Duration,
};

use serde::{
    Deserialize,
    Serialize,
};
use tokio::sync::Semaphore;

use super::{
    tmdb::{
        ArtworkKind,
        Tmdb,
    },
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

type Choices = BTreeMap<(&'static str, i64), u64>;
/// How many times each work's artwork was chosen. Held while artwork is saved, so a download that
/// ends late can't put an earlier choice back.
static CHOICES: Mutex<Choices> = Mutex::new(BTreeMap::new());

fn choices() -> MutexGuard<'static, Choices> {
    CHOICES.lock().unwrap_or_else(PoisonError::into_inner)
}

fn file(dir: &Path, kind: Kind, id: i64, extension: &str) -> PathBuf {
    dir.join(format!("{}_{id}.{extension}", kind.as_str()))
}

fn fresh(path: &Path, kept: Duration) -> bool {
    let modified = std::fs::metadata(path).and_then(|m| m.modified());
    modified.is_ok_and(|at| at.elapsed().map_or(true, |age| age < kept))
}

/// The outer `None` means TMDB has to be asked.
pub fn cached(dir: &Path, kind: Kind, id: i64) -> Option<Option<Vec<u8>>> {
    let image = file(dir, kind, id, "jpg");
    if fresh(&image, KEPT) {
        if let Ok(bytes) = std::fs::read(&image) {
            return Some(Some(bytes));
        }
    }
    fresh(&file(dir, kind, id, "none"), NONE_KEPT).then_some(None)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Artwork {
    pub file_path: String,
    pub kind: ArtworkKind,
}

pub fn chosen(dir: &Path, kind: Kind, id: i64) -> Option<Artwork> {
    let text = std::fs::read(file(dir, kind, id, "meta")).ok()?;
    serde_json::from_slice(&text).ok()
}

fn keep(dir: &Path, kind: Kind, id: i64, image: Option<&[u8]>) -> std::io::Result<()> {
    let (kept, other) = if image.is_some() { ("jpg", "none") } else { ("none", "jpg") };
    atomic_write(&file(dir, kind, id, kept), image.unwrap_or_default())?;
    remove(&file(dir, kind, id, other))
}

fn remove(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn replace(
    dir: &Path,
    kind: Kind,
    id: i64,
    choice: Option<&Artwork>,
    image: Option<&[u8]>,
) -> Result<(), YomineError> {
    keep(dir, kind, id, image)?;
    let meta = file(dir, kind, id, "meta");
    match choice {
        Some(choice) => atomic_write(&meta, &serde_json::to_vec(choice)?)?,
        None => remove(&meta)?,
    }
    Ok(())
}

async fn download(
    tmdb: &Tmdb,
    kind: Kind,
    id: i64,
    choice: Option<&Artwork>,
) -> Result<Option<Vec<u8>>, YomineError> {
    let _slot = FETCHES.acquire().await;
    let artwork = match choice {
        Some(choice) => Some(choice.clone()),
        None => tmdb
            .poster_path(kind, id)
            .await?
            .map(|file_path| Artwork { file_path, kind: ArtworkKind::Poster }),
    };
    match artwork {
        Some(artwork) => tmdb.image(artwork.kind, &artwork.file_path).await.map(Some),
        None => Ok(None),
    }
}

pub async fn fetch(
    tmdb: &Tmdb,
    dir: &Path,
    kind: Kind,
    id: i64,
) -> Result<Option<Vec<u8>>, YomineError> {
    let choice = chosen(dir, kind, id);
    let image = download(tmdb, kind, id, choice.as_ref()).await?;
    Ok(keep_unless_changed(dir, kind, id, choice.as_ref(), image))
}

fn keep_unless_changed(
    dir: &Path,
    kind: Kind,
    id: i64,
    choice: Option<&Artwork>,
    image: Option<Vec<u8>>,
) -> Option<Vec<u8>> {
    let _saving = choices();
    if chosen(dir, kind, id).as_ref() != choice {
        return cached(dir, kind, id).flatten();
    }
    if let Err(e) = keep(dir, kind, id, image.as_deref()) {
        eprintln!("[catalog] Couldn't keep the artwork of {} {id}: {e}", kind.as_str());
    }
    image
}

fn start_choosing(kind: Kind, id: i64) -> u64 {
    let mut choices = choices();
    let count = choices.entry((kind.as_str(), id)).or_default();
    *count += 1;
    *count
}

fn finish_choosing(
    dir: &Path,
    kind: Kind,
    id: i64,
    number: u64,
    choice: Option<&Artwork>,
    image: Option<Vec<u8>>,
) -> Result<Option<Vec<u8>>, YomineError> {
    let choices = choices();
    if choices.get(&(kind.as_str(), id)) != Some(&number) {
        return Ok(cached(dir, kind, id).flatten());
    }
    replace(dir, kind, id, choice, image.as_deref())?;
    Ok(image)
}

/// Without a `choice`, goes back to TMDB's default. Returns what the work has now, which is
/// something else when another was chosen meanwhile.
pub async fn choose(
    tmdb: &Tmdb,
    dir: &Path,
    kind: Kind,
    id: i64,
    choice: Option<Artwork>,
) -> Result<Option<Vec<u8>>, YomineError> {
    let number = start_choosing(kind, id);
    let image = download(tmdb, kind, id, choice.as_ref()).await?;
    finish_choosing(dir, kind, id, number, choice.as_ref(), image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_artwork_chosen_is_kept_whatever_downloads_last() {
        let dir = std::env::temp_dir().join(format!("yomine-artwork-{}", std::process::id()));
        let art = |name: &str| Artwork { file_path: name.into(), kind: ArtworkKind::Poster };
        let image = |name: &str| Some(name.as_bytes().to_vec());
        let (first, second) = (art("/first.jpg"), art("/second.jpg"));

        let earlier = start_choosing(Kind::Tv, 1);
        let later = start_choosing(Kind::Tv, 1);
        finish_choosing(&dir, Kind::Tv, 1, later, Some(&second), image("second")).unwrap();
        let late_choice =
            finish_choosing(&dir, Kind::Tv, 1, earlier, Some(&first), image("first")).unwrap();
        let late_default = keep_unless_changed(&dir, Kind::Tv, 1, None, image("default"));

        assert_eq!((late_choice, late_default), (image("second"), image("second")));
        assert_eq!(cached(&dir, Kind::Tv, 1), Some(image("second")));
        assert_eq!(chosen(&dir, Kind::Tv, 1), Some(second));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
