use std::{
    collections::HashMap,
    path::Path,
};

use rusqlite::{
    params,
    Connection,
    OptionalExtension,
};
use serde::Serialize;

use super::sources::{
    self,
    LATEST,
    UNRECORDED,
};
use crate::{
    catalog::{
        signature::{
            Signature,
            SAME_EPISODE,
        },
        Kind,
        Match,
        Work,
    },
    core::settings::MiningMode,
    media::subtitles::is_video,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchedBy {
    Name,
    Content,
    User,
}

impl MatchedBy {
    pub fn as_str(self) -> &'static str {
        match self {
            MatchedBy::Name => "name",
            MatchedBy::Content => "content",
            MatchedBy::User => "user",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        match key {
            "name" => Some(MatchedBy::Name),
            "content" => Some(MatchedBy::Content),
            "user" => Some(MatchedBy::User),
            _ => None,
        }
    }
}

pub fn link(
    conn: &Connection,
    fingerprint: &str,
    found: &Match,
    by: MatchedBy,
) -> rusqlite::Result<()> {
    let tx = conn.unchecked_transaction()?;
    let source = sources::recorded(&tx, fingerprint)?;
    if by == MatchedBy::User || !decided(&tx, source)? {
        let work = work_id(&tx, &found.work)?;
        let episode = match found.episode {
            Some(number) => {
                Some(episode_id(&tx, work, found.season, number, found.episode_title.as_deref())?)
            }
            None => None,
        };
        tx.execute(
            "UPDATE sources SET work_id = ?2, episode_id = ?3, matched_by = ?4 WHERE id = ?1",
            params![source, work, episode, by.as_str()],
        )?;
    }
    tx.commit()
}

pub fn unlink(conn: &Connection, fingerprint: &str, by_user: bool) -> rusqlite::Result<()> {
    let tx = conn.unchecked_transaction()?;
    let source = sources::recorded(&tx, fingerprint)?;
    if by_user || !decided(&tx, source)? {
        tx.execute(
            "UPDATE sources SET work_id = NULL, episode_id = NULL, matched_by = ?2 WHERE id = ?1",
            params![source, by_user.then_some(MatchedBy::User.as_str())],
        )?;
    }
    tx.commit()
}

fn decided(conn: &Connection, source: i64) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sources WHERE id = ?1 AND matched_by = ?2)",
        params![source, MatchedBy::User.as_str()],
        |r| r.get(0),
    )
}

pub fn user_decided(conn: &Connection, fingerprint: &str) -> rusqlite::Result<bool> {
    sources::find(conn, fingerprint)?.map_or(Ok(false), |source| decided(conn, source))
}

#[derive(Debug, Clone, PartialEq)]
pub struct NamedSource {
    pub fingerprint: String,
    pub path: String,
    pub title: Option<String>,
}

const NAMED: &str = "SELECT s.fingerprint, coalesce(o.path, s.video), coalesce(o.title, s.title)
     FROM sources s LEFT JOIN opens o ON o.id =
         (SELECT id FROM opens WHERE source_id = s.id ORDER BY opened_at DESC LIMIT 1)";

fn read_named(r: &rusqlite::Row) -> rusqlite::Result<NamedSource> {
    Ok(NamedSource { fingerprint: r.get(0)?, path: r.get(1)?, title: r.get(2)? })
}

pub fn named(conn: &Connection, fingerprint: &str) -> rusqlite::Result<Option<NamedSource>> {
    let sql = format!("{NAMED} WHERE s.fingerprint = ?1 AND coalesce(o.path, s.video) IS NOT NULL");
    if let Some(found) = conn.query_row(&sql, params![fingerprint], read_named).optional()? {
        return Ok(Some(found));
    }
    Ok(unrecorded(conn)?.into_iter().find(|s| s.fingerprint == fingerprint))
}

/// Every video or subtitle file matched `by`, or matched to nothing and not refused by the user.
pub fn matched_by(conn: &Connection, by: Option<MatchedBy>) -> rusqlite::Result<Vec<NamedSource>> {
    let mut found: Vec<NamedSource> = conn
        .prepare(&format!(
            "{NAMED} WHERE s.matched_by IS ?1 AND coalesce(s.kind, '') NOT IN ('epub', 'text')
             AND coalesce(o.path, s.video) IS NOT NULL"
        ))?
        .query_map(params![by.map(MatchedBy::as_str)], read_named)?
        .collect::<rusqlite::Result<_>>()?;
    if by.is_none() {
        found.extend(unrecorded(conn)?);
    }
    Ok(found)
}

/// Files last opened before 0.8, whose history was imported with no source.
fn unrecorded(conn: &Connection) -> rusqlite::Result<Vec<NamedSource>> {
    conn.prepare(&format!(
        "SELECT '{UNRECORDED}' || path, path, title, max(opened_at) FROM opens
         WHERE lower(path) NOT LIKE '%.epub' AND lower(path) NOT LIKE '%.txt'
         GROUP BY path HAVING max(source_id) IS NULL"
    ))?
    .query_map([], read_named)?
    .collect()
}

pub fn shows(conn: &Connection) -> rusqlite::Result<Vec<i64>> {
    conn.prepare("SELECT DISTINCT tmdb_id FROM works WHERE kind = 'tv' AND tmdb_id IS NOT NULL")?
        .query_map([], |r| r.get(0))?
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LibraryWork {
    #[serde(flatten)]
    pub work: Work,
    pub notes: u32,
    pub episodes: Vec<LibraryEpisode>,
}

/// For a film, or a show's files with no episode number, `episode` is `None`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LibraryEpisode {
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub title: Option<String>,
    pub notes: u32,
    pub files: Vec<LibraryFile>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LibraryFile {
    pub path: String,
    /// The video a subtitle file is paired with.
    pub video: Option<String>,
    pub mode: MiningMode,
    /// Epoch milliseconds.
    pub opened_at: Option<i64>,
}

/// Lists a path only under the match of what it last held: opening it again after it changed, or
/// after its match was corrected, leaves the older source with its notes but no file.
pub fn library(conn: &Connection, collection: &str) -> rusqlite::Result<Vec<LibraryWork>> {
    let mut files: HashMap<i64, Vec<LibraryFile>> = HashMap::new();
    let mut opened = conn.prepare(&format!(
        "WITH {LATEST}
         SELECT l.source_id, l.path, s.video, l.mode, l.last_opened
         FROM latest l JOIN sources s ON s.id = l.source_id
         WHERE s.work_id IS NOT NULL AND l.mode IS NOT NULL"
    ))?;
    let mut rows = opened.query([])?;
    while let Some(r) = rows.next()? {
        let asbplayer = r.get::<_, String>(3)? == "asbplayer";
        let path: String = r.get(1)?;
        let paired: Option<String> = r.get(2)?;
        files.entry(r.get(0)?).or_default().push(LibraryFile {
            video: paired.filter(|_| !is_video(Path::new(&path))),
            path,
            mode: if asbplayer { MiningMode::Asbplayer } else { MiningMode::Local },
            opened_at: r.get(4)?,
        });
    }

    let mut works: Vec<LibraryWork> = Vec::new();
    let mut matched = conn.prepare(&format!(
        "SELECT s.id,
                (SELECT count(*) FROM notes n WHERE n.source_id = s.id AND n.deleted_at IS NULL
                   AND (n.collection = ?1 OR n.collection IS NULL)),
                {MATCH_COLUMNS}
         FROM sources s {MATCH_JOINS}
         WHERE w.tmdb_id IS NOT NULL ORDER BY w.id, e.season, e.number, s.id"
    ))?;
    let mut rows = matched.query(params![collection])?;
    while let Some(r) = rows.next()? {
        let Some(found) = read_match(r, 2)? else { continue };
        let notes: u32 = r.get(1)?;
        let files = files.remove(&r.get(0)?).unwrap_or_default();
        if notes == 0 && files.is_empty() {
            continue;
        }
        if works
            .last()
            .is_none_or(|w| (w.work.kind, w.work.tmdb_id) != (found.work.kind, found.work.tmdb_id))
        {
            works.push(LibraryWork { work: found.work, notes: 0, episodes: Vec::new() });
        }
        let work = works.last_mut().unwrap();
        work.notes += notes;
        if work
            .episodes
            .last()
            .is_none_or(|e| (e.season, e.episode) != (found.season, found.episode))
        {
            work.episodes.push(LibraryEpisode {
                season: found.season,
                episode: found.episode,
                title: found.episode_title,
                notes: 0,
                files: Vec::new(),
            });
        }
        let episode = work.episodes.last_mut().unwrap();
        episode.notes += notes;
        episode.files.extend(files);
        episode.files.sort_by_key(|f| std::cmp::Reverse(f.opened_at));
    }
    Ok(works)
}

fn work_id(conn: &Connection, work: &Work) -> rusqlite::Result<i64> {
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM works WHERE kind = ?1 AND tmdb_id = ?2",
            params![work.kind.as_str(), work.tmdb_id],
            |r| r.get(0),
        )
        .optional()?;
    match existing {
        Some(id) => {
            conn.execute(
                "UPDATE works SET title = ?2, original_title = ?3 WHERE id = ?1",
                params![id, work.title, work.original_title],
            )?;
            Ok(id)
        }
        None => {
            conn.execute(
                "INSERT INTO works (kind, title, tmdb_id, original_title) VALUES (?1, ?2, ?3, ?4)",
                params![work.kind.as_str(), work.title, work.tmdb_id, work.original_title],
            )?;
            Ok(conn.last_insert_rowid())
        }
    }
}

fn episode_id(
    conn: &Connection,
    work: i64,
    season: Option<u32>,
    number: u32,
    title: Option<&str>,
) -> rusqlite::Result<i64> {
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM episodes WHERE work_id = ?1 AND season IS ?2 AND number = ?3",
            params![work, season, number],
            |r| r.get(0),
        )
        .optional()?;
    match existing {
        Some(id) => {
            conn.execute(
                "UPDATE episodes SET title = coalesce(?2, title) WHERE id = ?1",
                params![id, title],
            )?;
            Ok(id)
        }
        None => {
            conn.execute(
                "INSERT INTO episodes (work_id, season, number, title) VALUES (?1, ?2, ?3, ?4)",
                params![work, season, number, title],
            )?;
            Ok(conn.last_insert_rowid())
        }
    }
}

pub fn source_match(
    conn: &Connection,
    fingerprint: &str,
) -> rusqlite::Result<Option<(Match, MatchedBy)>> {
    conn.query_row(
        &format!(
            "SELECT {MATCH_COLUMNS}, s.matched_by
             FROM sources s {MATCH_JOINS}
             WHERE s.fingerprint = ?1 AND w.tmdb_id IS NOT NULL"
        ),
        params![fingerprint],
        |r| {
            let by = r.get::<_, Option<String>>(7)?.as_deref().and_then(MatchedBy::from_key);
            Ok(read_match(r, 0)?.zip(by))
        },
    )
    .optional()
    .map(Option::flatten)
}

pub fn sources_of(
    conn: &Connection,
    kind: Kind,
    tmdb_id: i64,
) -> rusqlite::Result<Vec<(String, Match)>> {
    conn.prepare(&format!(
        "SELECT s.fingerprint, {MATCH_COLUMNS} FROM sources s {MATCH_JOINS}
         WHERE w.kind = ?1 AND w.tmdb_id = ?2"
    ))?
    .query_map(params![kind.as_str(), tmdb_id], |r| Ok((r.get(0)?, read_match(r, 1)?)))?
    .filter_map(|row| row.map(|(fingerprint, found)| found.map(|f| (fingerprint, f))).transpose())
    .collect()
}

pub(super) const MATCH_COLUMNS: &str =
    "w.kind, w.tmdb_id, w.title, w.original_title, e.season, e.number, e.title";
pub(super) const MATCH_JOINS: &str =
    "LEFT JOIN works w ON w.id = s.work_id AND w.tmdb_id IS NOT NULL
     LEFT JOIN episodes e ON e.id = s.episode_id";

pub(super) fn read_match(r: &rusqlite::Row, at: usize) -> rusqlite::Result<Option<Match>> {
    let Some(kind) = r.get::<_, Option<String>>(at)?.as_deref().and_then(Kind::from_key) else {
        return Ok(None);
    };
    Ok(Some(Match {
        work: Work {
            kind,
            tmdb_id: r.get(at + 1)?,
            title: r.get(at + 2)?,
            original_title: r.get::<_, Option<String>>(at + 3)?.unwrap_or_default(),
        },
        season: r.get(at + 4)?,
        episode: r.get(at + 5)?,
        episode_title: r.get(at + 6)?,
    }))
}

pub fn set_signature(
    conn: &Connection,
    fingerprint: &str,
    signature: &Signature,
) -> rusqlite::Result<()> {
    let source = sources::id(conn, fingerprint)?;
    conn.execute(
        "UPDATE sources SET signature = ?2 WHERE id = ?1",
        params![source, signature.to_bytes()],
    )
    .map(|_| ())
}

pub fn same_episode(
    conn: &Connection,
    fingerprint: &str,
    signature: &Signature,
) -> rusqlite::Result<Option<Match>> {
    let mut statement = conn.prepare(
        "SELECT fingerprint, signature FROM sources
         WHERE signature IS NOT NULL AND work_id IS NOT NULL AND fingerprint != ?1",
    )?;
    let best = statement
        .query_map(params![fingerprint], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?)))?
        .filter_map(Result::ok)
        .filter_map(|(other, bytes)| {
            let shared = signature.containment(&Signature::from_bytes(&bytes)?);
            (shared >= SAME_EPISODE).then_some((shared, other))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0));
    match best {
        Some((_, other)) => Ok(source_match(conn, &other)?.map(|(found, _)| found)),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::db::tests::scratch;

    fn frieren(episode: u32) -> Match {
        Match {
            work: Work {
                kind: Kind::Tv,
                tmdb_id: 209867,
                title: "Frieren: Beyond Journey's End".into(),
                original_title: "葬送のフリーレン".into(),
            },
            season: Some(1),
            episode: Some(episode),
            episode_title: None,
        }
    }

    #[test]
    fn a_users_link_outlasts_automatic_matches() {
        let (dir, conn) = scratch("works");
        link(&conn, "a", &frieren(3), MatchedBy::User).unwrap();
        link(&conn, "a", &frieren(4), MatchedBy::Name).unwrap();
        assert_eq!(source_match(&conn, "a").unwrap(), Some((frieren(3), MatchedBy::User)));

        unlink(&conn, "a", false).unwrap();
        assert_eq!(source_match(&conn, "a").unwrap(), Some((frieren(3), MatchedBy::User)));
        assert!(matched_by(&conn, Some(MatchedBy::Name)).unwrap().is_empty());

        link(&conn, "b", &frieren(3), MatchedBy::Name).unwrap();
        let episodes: i64 =
            conn.query_row("SELECT count(*) FROM episodes", [], |r| r.get(0)).unwrap();
        assert_eq!(episodes, 1);
        drop(conn);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_works_sources_leave_out_other_works_and_unlinked_ones() {
        let (dir, conn) = scratch("works-sources");
        let film = Match {
            work: Work { kind: Kind::Movie, tmdb_id: 209867, ..frieren(1).work },
            season: None,
            episode: None,
            episode_title: None,
        };
        link(&conn, "a", &frieren(1), MatchedBy::Name).unwrap();
        link(&conn, "b", &frieren(2), MatchedBy::User).unwrap();
        link(&conn, "c", &film, MatchedBy::Name).unwrap();
        link(&conn, "d", &frieren(3), MatchedBy::Name).unwrap();
        unlink(&conn, "d", true).unwrap();

        let mut sources = sources_of(&conn, Kind::Tv, 209867).unwrap();
        sources.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(sources, vec![("a".into(), frieren(1)), ("b".into(), frieren(2))]);
        drop(conn);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
