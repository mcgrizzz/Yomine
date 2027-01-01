use std::collections::HashSet;

use rusqlite::{
    params,
    Connection,
    OptionalExtension,
};

use super::works::{
    read_match,
    MATCH_COLUMNS,
    MATCH_JOINS,
};
use crate::{
    anki::mined::normalize_sentence,
    core::{
        recent_files::RecentFileEntry,
        settings::MiningMode,
    },
};

pub fn id(conn: &Connection, fingerprint: &str) -> rusqlite::Result<i64> {
    conn.execute("INSERT OR IGNORE INTO sources (fingerprint) VALUES (?1)", params![fingerprint])?;
    conn.query_row("SELECT id FROM sources WHERE fingerprint = ?1", params![fingerprint], |r| {
        r.get(0)
    })
}

/// Starts the stand-in fingerprint of a file whose opens have no source, before its path.
pub(super) const UNRECORDED: &str = "path:";

/// The source a match of `fingerprint` belongs to. A stand-in fingerprint names whatever its path
/// was last opened as, or a source of its own, which takes over the opens that have none.
pub(super) fn recorded(conn: &Connection, fingerprint: &str) -> rusqlite::Result<i64> {
    let Some(path) = fingerprint.strip_prefix(UNRECORDED) else { return id(conn, fingerprint) };
    let id = match opened_from(conn, path)? {
        Some(opened) => id(conn, &opened)?,
        None => id(conn, fingerprint)?,
    };
    conn.execute(
        "UPDATE sources SET kind = 'subtitles' WHERE id = ?1 AND kind IS NULL",
        params![id],
    )?;
    conn.execute(
        "UPDATE opens SET source_id = ?1 WHERE path = ?2 AND source_id IS NULL",
        params![id, path],
    )?;
    Ok(id)
}

/// Whether most sentences of the notes from `source` are among `lines`, or `None` without any.
fn has_noted_lines(
    conn: &Connection,
    source: i64,
    lines: &[impl AsRef<str>],
) -> rusqlite::Result<Option<bool>> {
    let noted: HashSet<String> = conn
        .prepare("SELECT sentence FROM notes WHERE source_id = ?1 AND sentence != ''")?
        .query_map(params![source], |r| r.get::<_, String>(0).map(|s| normalize_sentence(&s)))?
        .collect::<rusqlite::Result<_>>()?;
    if noted.is_empty() {
        return Ok(None);
    }
    let lines: HashSet<String> = lines.iter().map(|l| normalize_sentence(l.as_ref())).collect();
    Ok(Some(noted.intersection(&lines).count() * 2 > noted.len()))
}

/// Merges the stand-in of the file just read into `source` when it's likely the same file.
/// Otherwise the stand-in keeps its match and notes.
fn replace_stand_in(
    conn: &Connection,
    source: i64,
    open: &Open,
    lines: &[String],
) -> rusqlite::Result<()> {
    let Some(stand_in) = find(conn, &format!("{UNRECORDED}{}", open.path))? else {
        return Ok(());
    };
    let last_open = conn
        .query_row(
            "SELECT title, file_size FROM opens WHERE source_id = ?1
             ORDER BY opened_at DESC, id DESC LIMIT 1",
            params![stand_in],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?)),
        )
        .optional()?;
    let Some((old_title, old_size)) = last_open else { return Ok(()) };
    let is_same_size = old_size.zip(open.file_size).map(|(old, new)| old == new);
    let has_same_lines = has_noted_lines(conn, stand_in, lines)?
        .unwrap_or(is_same_size == Some(true) && old_title == open.title);
    if is_same_size == Some(false) || !has_same_lines {
        return Ok(());
    }
    // What the user said of either, a refusal included, outranks a match either was given.
    conn.execute(
        "UPDATE sources SET (work_id, episode_id, matched_by) =
             (SELECT work_id, episode_id, matched_by FROM sources WHERE id = ?2)
         WHERE id = ?1 AND matched_by IS NOT 'user'
           AND (work_id IS NULL
                OR EXISTS (SELECT 1 FROM sources WHERE id = ?2 AND matched_by = 'user'))",
        params![source, stand_in],
    )?;
    for table in ["opens", "notes"] {
        conn.execute(
            &format!("UPDATE {table} SET source_id = ?1 WHERE source_id = ?2"),
            params![source, stand_in],
        )?;
    }
    conn.execute(
        "UPDATE sources SET work_id = NULL, episode_id = NULL, matched_by = NULL WHERE id = ?1",
        params![stand_in],
    )
    .map(|_| ())
}

pub fn find(conn: &Connection, fingerprint: &str) -> rusqlite::Result<Option<i64>> {
    conn.query_row("SELECT id FROM sources WHERE fingerprint = ?1", params![fingerprint], |r| {
        r.get(0)
    })
    .optional()
}

pub struct SourceInfo<'a> {
    pub fingerprint: &'a str,
    pub kind: &'a str,
    pub title: &'a str,
    pub creator: Option<&'a str>,
    pub char_count: usize,
    pub runtime_ms: Option<i64>,
}

pub fn upsert(conn: &Connection, info: &SourceInfo) -> rusqlite::Result<i64> {
    let id = id(conn, info.fingerprint)?;
    conn.execute(
        "UPDATE sources SET kind = ?2, title = ?3, creator = ?4, char_count = ?5, runtime_ms = ?6
         WHERE id = ?1",
        params![id, info.kind, info.title, info.creator, info.char_count as i64, info.runtime_ms],
    )?;
    Ok(id)
}

pub fn video(conn: &Connection, fingerprint: &str) -> rusqlite::Result<Option<String>> {
    let path: Option<String> = conn
        .query_row("SELECT video FROM sources WHERE fingerprint = ?1", params![fingerprint], |r| {
            r.get(0)
        })
        .optional()?
        .flatten();
    Ok(path.filter(|p| std::path::Path::new(p).is_file()))
}

pub fn opened_from(conn: &Connection, path: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        "SELECT s.fingerprint FROM opens o JOIN sources s ON s.id = o.source_id
         WHERE o.path = ?1 ORDER BY o.opened_at DESC, o.id DESC LIMIT 1",
        params![path],
        |r| r.get(0),
    )
    .optional()
}

/// `opened_from`, unless the size or `lines` of the file at `path` show it's another one now.
pub fn still_holds(
    conn: &Connection,
    path: &str,
    file_size: Option<i64>,
    lines: &[&str],
) -> rusqlite::Result<Option<String>> {
    let last_size: Option<i64> = conn
        .query_row(
            "SELECT file_size FROM opens WHERE path = ?1 AND source_id IS NOT NULL
             ORDER BY opened_at DESC, id DESC LIMIT 1",
            params![path],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let has_changed = last_size.zip(file_size).is_some_and(|(old, new)| old != new);
    if has_changed {
        return Ok(None);
    }
    let Some(fingerprint) = opened_from(conn, path)? else { return Ok(None) };
    let has_other_lines = match find(conn, &fingerprint)? {
        Some(source) => has_noted_lines(conn, source, lines)? == Some(false),
        None => false,
    };
    Ok((!has_other_lines).then_some(fingerprint))
}

pub fn set_video(conn: &Connection, fingerprint: &str, path: Option<&str>) -> rusqlite::Result<()> {
    let id = id(conn, fingerprint)?;
    conn.execute("UPDATE sources SET video = ?2 WHERE id = ?1", params![id, path]).map(|_| ())
}

pub fn set_title(conn: &Connection, id: i64, title: &str) -> rusqlite::Result<()> {
    conn.execute("UPDATE sources SET title = ?2 WHERE id = ?1", params![id, title]).map(|_| ())
}

pub fn is_auto_processed(
    conn: &Connection,
    fingerprint: &str,
    collection: &str,
) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT EXISTS (
             SELECT 1 FROM auto_processed a JOIN sources s ON s.id = a.source_id
             WHERE s.fingerprint = ?1 AND a.collection IN (?2, '')
               AND NOT (
                   EXISTS (SELECT 1 FROM notes n WHERE n.source_id = s.id
                             AND n.batch_id IS NOT NULL
                             AND (n.collection = ?2 OR n.collection IS NULL))
                   AND NOT EXISTS (SELECT 1 FROM notes n WHERE n.source_id = s.id
                             AND n.batch_id IS NOT NULL AND n.deleted_at IS NULL
                             AND (n.collection = ?2 OR n.collection IS NULL))))",
        params![fingerprint, collection],
        |r| r.get(0),
    )
}

pub fn set_auto_processed(
    conn: &Connection,
    fingerprint: &str,
    collection: &str,
    at: Option<i64>,
) -> rusqlite::Result<()> {
    let id = id(conn, fingerprint)?;
    match at {
        Some(at) => conn.execute(
            "INSERT OR REPLACE INTO auto_processed (source_id, collection, at) VALUES (?1, ?2, ?3)",
            params![id, collection, at],
        ),
        None => conn.execute(
            "DELETE FROM auto_processed WHERE source_id = ?1 AND collection = ?2",
            params![id, collection],
        ),
    }
    .map(|_| ())
}

pub struct Open<'a> {
    pub path: &'a str,
    pub title: &'a str,
    pub label: Option<&'a str>,
    pub creator: Option<&'a str>,
    pub term_count: Option<i64>,
    pub file_size: Option<i64>,
    pub opened_at: i64,
    pub mode: Option<MiningMode>,
}

fn mode_key(mode: MiningMode) -> &'static str {
    match mode {
        MiningMode::Local => "local",
        MiningMode::Asbplayer => "asbplayer",
    }
}

pub(super) fn insert_open(
    conn: &Connection,
    source: Option<i64>,
    open: &Open,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO opens
             (source_id, path, title, label, creator, term_count, file_size, opened_at, mode)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            source,
            open.path,
            open.title,
            open.label,
            open.creator,
            open.term_count,
            open.file_size,
            open.opened_at,
            open.mode.map(mode_key)
        ],
    )
    .map(|_| ())
}

pub fn record_open(
    conn: &Connection,
    info: &SourceInfo,
    open: &Open,
    lines: &[String],
    epub_parts: &[usize],
) -> rusqlite::Result<()> {
    let tx = conn.unchecked_transaction()?;
    let source = upsert(&tx, info)?;
    replace_stand_in(&tx, source, open, lines)?;
    insert_open(&tx, Some(source), open)?;
    mark_parts_seen(&tx, open.path, epub_parts.iter().map(|p| *p as i64))?;
    tx.commit()
}

/// Adds a video that was harvested but not opened to `opens`. Its `opened_at` has to be the start
/// of its batch, the only sign it wasn't opened: 0.8.0 takes any `mode` but `local` for asbplayer.
pub fn record_harvested(
    conn: &Connection,
    info: &SourceInfo,
    harvest: &Open,
    lines: &[String],
) -> rusqlite::Result<()> {
    let tx = conn.unchecked_transaction()?;
    let source = upsert(&tx, info)?;
    replace_stand_in(&tx, source, harvest, lines)?;
    insert_open(&tx, Some(source), &Open { mode: Some(MiningMode::Local), ..*harvest })?;
    if video(&tx, info.fingerprint)?.is_none() {
        set_video(&tx, info.fingerprint, Some(harvest.path))?;
    }
    tx.commit()
}

/// `latest`: each path in each mode as it was last opened or harvested, so a file that was
/// replaced counts only as what it holds now. `last_opened` is null for a path never opened.
///
/// Harvests from before they had an entry in `opens` left only the source's `video`; the start of
/// the source's last batch stands in for their time.
pub(super) const LATEST: &str = "loads AS (
             SELECT o.id, o.path, o.title, o.label, o.creator, o.opened_at, o.file_size,
                    o.term_count, o.source_id,
                    (o.source_id, o.opened_at) IN (SELECT source_id, started_at FROM batches)
                        AS harvested,
                    CASE
                        WHEN s.kind IN ('epub', 'text')
                          OR (o.source_id IS NULL
                              AND (lower(o.path) LIKE '%.epub' OR lower(o.path) LIKE '%.txt'))
                        THEN NULL
                        ELSE coalesce(o.mode, CASE WHEN instr(o.path, 'asbplayer_subtitles') > 0
                                                   THEN 'asbplayer' ELSE 'local' END)
                    END AS mode
             FROM opens o LEFT JOIN sources s ON s.id = o.source_id
             UNION ALL
             SELECT 0, video, coalesce(title, video), NULL, creator,
                    coalesce((SELECT max(started_at) FROM batches WHERE source_id = sources.id), 0),
                    NULL, NULL, id, 1, 'local'
             FROM sources
             WHERE video IS NOT NULL AND coalesce(kind, '') NOT IN ('epub', 'text')
               AND id NOT IN (SELECT source_id FROM opens WHERE source_id IS NOT NULL)),
         ranked AS (
             SELECT *,
                    max(CASE WHEN harvested THEN NULL ELSE opened_at END)
                        OVER (PARTITION BY path, mode) AS last_opened,
                    max(term_count) OVER (PARTITION BY path, mode, source_id) AS known_terms,
                    row_number() OVER (PARTITION BY path, mode
                                       ORDER BY opened_at DESC, id DESC, source_id DESC) AS nth
             FROM loads),
         latest AS (SELECT * FROM ranked WHERE nth = 1)";

/// Every path opened, latest first, then the unmatched ones only ever harvested. Paths holding the
/// same content each have an entry, as any of them can be the one that's still there.
pub fn recent(conn: &Connection) -> rusqlite::Result<Vec<RecentFileEntry>> {
    conn.prepare(&format!(
        "WITH {LATEST}
         SELECT l.path, l.title, l.label, l.creator, l.last_opened, l.file_size, l.known_terms,
                l.mode, {MATCH_COLUMNS}, coalesce(s.fingerprint, '{UNRECORDED}' || l.path)
         FROM latest AS l
         LEFT JOIN sources s ON s.id = l.source_id {MATCH_JOINS}
         WHERE l.last_opened IS NOT NULL OR s.work_id IS NULL
         ORDER BY l.last_opened DESC"
    ))?
    .query_map([], |r| {
        let mode = match r.get::<_, Option<String>>(7)?.as_deref() {
            Some("local") => Some(MiningMode::Local),
            Some(_) => Some(MiningMode::Asbplayer),
            None => None,
        };
        Ok(RecentFileEntry {
            file_path: r.get(0)?,
            title: r.get(1)?,
            subtitle: r.get(2)?,
            creator: r.get(3)?,
            last_opened: r
                .get::<_, Option<i64>>(4)?
                .and_then(chrono::DateTime::from_timestamp_millis),
            file_size: r.get::<_, Option<i64>>(5)?.map(|n| n as u64),
            term_count: r.get::<_, Option<i64>>(6)?.map(|n| n as usize),
            mode,
            media: read_match(r, 8)?,
            fingerprint: r.get(15)?,
        })
    })?
    .collect()
}

pub(super) fn mark_parts_seen(
    conn: &Connection,
    path: &str,
    parts: impl IntoIterator<Item = i64>,
) -> rusqlite::Result<()> {
    for part in parts {
        conn.execute(
            "INSERT OR IGNORE INTO epub_parts_seen (path, part_id) VALUES (?1, ?2)",
            params![path, part],
        )?;
    }
    Ok(())
}

pub fn epub_parts_seen(conn: &Connection, path: &str) -> rusqlite::Result<Vec<usize>> {
    conn.prepare("SELECT part_id FROM epub_parts_seen WHERE path = ?1")?
        .query_map(params![path], |r| r.get::<_, i64>(0).map(|id| id as usize))?
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        catalog::{
            Kind,
            Match,
            Work,
        },
        persistence::db::{
            notes,
            tests::scratch,
            works::{
                library,
                link,
                source_match,
                unlink,
                MatchedBy,
            },
        },
    };

    fn load(
        conn: &Connection,
        fingerprint: &str,
        kind: &str,
        path: &str,
        at: i64,
        mode: MiningMode,
    ) {
        let info = SourceInfo {
            fingerprint,
            kind,
            title: path,
            creator: None,
            char_count: 0,
            runtime_ms: None,
        };
        let open = Open {
            path,
            title: path,
            label: None,
            creator: None,
            term_count: None,
            file_size: None,
            opened_at: at,
            mode: Some(mode),
        };
        record_open(conn, &info, &open, &[], &[]).unwrap();
    }

    #[test]
    fn each_mode_lists_its_own_latest_load_and_books_show_once() {
        let (dir, conn) = scratch("recent");
        let asb = "C:/data/asbplayer_subtitles/ep1.srt";
        load(&conn, "ep1", "subtitles", "D:/anime/ep1.mkv", 1, MiningMode::Local);
        load(&conn, "ep1", "subtitles", asb, 2, MiningMode::Asbplayer);
        load(&conn, "ep1", "subtitles", "D:/anime/ep1.srt", 3, MiningMode::Local);
        load(&conn, "book", "epub", "D:/books/a.epub", 4, MiningMode::Local);
        load(&conn, "book", "epub", "D:/books/a.epub", 5, MiningMode::Asbplayer);
        let old = Open {
            path: "C:/data/asbplayer_subtitles/ep2.srt",
            title: "ep2",
            label: None,
            creator: None,
            term_count: None,
            file_size: None,
            opened_at: 0,
            mode: None,
        };
        insert_open(&conn, None, &old).unwrap();

        let listed: Vec<(String, Option<MiningMode>)> =
            recent(&conn).unwrap().into_iter().map(|e| (e.file_path, e.mode)).collect();
        assert_eq!(
            listed,
            [
                ("D:/books/a.epub".into(), None),
                ("D:/anime/ep1.srt".into(), Some(MiningMode::Local)),
                (asb.into(), Some(MiningMode::Asbplayer)),
                ("D:/anime/ep1.mkv".into(), Some(MiningMode::Local)),
                ("C:/data/asbplayer_subtitles/ep2.srt".into(), Some(MiningMode::Asbplayer)),
            ]
        );
        drop(conn);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_source_is_no_longer_processed_once_its_mined_notes_are_all_deleted() {
        let (dir, conn) = scratch("processed");
        set_auto_processed(&conn, "ep1", "main", Some(1)).unwrap();
        set_auto_processed(&conn, "empty", "main", Some(1)).unwrap();
        let source = id(&conn, "ep1").unwrap();
        conn.execute(
            "INSERT INTO batches (id, source_id, path, started_at, auto) VALUES ('b', ?1, 'ep1', 0, 1)",
            params![source],
        )
        .unwrap();
        for note_id in [1u64, 2] {
            let note = super::super::notes::NewNote {
                note_id,
                sentence: "猫だ",
                term: Some("猫"),
                source: Some(source),
                batch_id: Some("b"),
                collection: Some("main"),
                deleted_at: None,
            };
            super::super::notes::insert(&conn, &note).unwrap();
        }

        super::super::notes::mark_deleted(&conn, None, &[1], 5).unwrap();
        assert!(is_auto_processed(&conn, "ep1", "main").unwrap());
        super::super::notes::mark_deleted(&conn, None, &[2], 5).unwrap();
        assert!(!is_auto_processed(&conn, "ep1", "main").unwrap());
        assert!(is_auto_processed(&conn, "empty", "main").unwrap());
        drop(conn);
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn subtitles(fingerprint: &str) -> SourceInfo<'_> {
        SourceInfo {
            fingerprint,
            kind: "subtitles",
            title: "",
            creator: None,
            char_count: 0,
            runtime_ms: None,
        }
    }

    fn opened(path: &str, file_size: i64, at: i64) -> Open<'_> {
        Open {
            path,
            title: "Frieren",
            label: None,
            creator: None,
            term_count: None,
            file_size: Some(file_size),
            opened_at: at,
            mode: None,
        }
    }

    fn episode(number: u32) -> Match {
        Match {
            work: Work {
                kind: Kind::Tv,
                tmdb_id: 1,
                title: "Frieren".into(),
                original_title: String::new(),
            },
            season: Some(1),
            episode: Some(number),
            episode_title: None,
        }
    }

    /// The stand-in of an imported `/tv/a.srt` of 10 bytes, with a note mined from it.
    fn imported(conn: &Connection) -> String {
        insert_open(conn, None, &opened("/tv/a.srt", 10, 1)).unwrap();
        let stand_in = recent(conn).unwrap().remove(0).fingerprint.unwrap();
        let note = notes::NewNote {
            note_id: 1,
            sentence: "猫だ",
            term: Some("猫"),
            source: Some(recorded(conn, &stand_in).unwrap()),
            batch_id: None,
            collection: Some("mine"),
            deleted_at: None,
        };
        notes::insert(conn, &note).unwrap();
        stand_in
    }

    fn lines() -> [String; 2] {
        ["猫 だ".into(), "犬だ".into()]
    }

    fn listed(conn: &Connection) -> Vec<(Option<u32>, u32, usize)> {
        let works = library(conn, "mine").unwrap();
        let episodes = works.into_iter().flat_map(|w| w.episodes);
        episodes.map(|e| (e.episode, e.notes, e.files.len())).collect()
    }

    #[test]
    fn an_imported_files_match_and_notes_follow_it_when_its_read() {
        let (dir, conn) = scratch("imported");
        let stand_in = imported(&conn);
        link(&conn, &stand_in, &episode(3), MatchedBy::User).unwrap();
        assert_eq!(listed(&conn), [(Some(3), 1, 1)]);

        conn.execute_batch(
            "CREATE TRIGGER full BEFORE INSERT ON opens BEGIN SELECT raise(ABORT, 'full'); END",
        )
        .unwrap();
        let open = opened("/tv/a.srt", 10, 2);
        record_open(&conn, &subtitles("real"), &open, &lines(), &[]).unwrap_err();
        assert_eq!(find(&conn, "real").unwrap(), None);
        assert_eq!(listed(&conn), [(Some(3), 1, 1)], "a failed open changes nothing");
        conn.execute_batch("DROP TRIGGER full").unwrap();

        record_open(&conn, &subtitles("real"), &open, &lines(), &[]).unwrap();
        assert_eq!(source_match(&conn, "real").unwrap(), Some((episode(3), MatchedBy::User)));
        assert_eq!(listed(&conn), [(Some(3), 1, 1)]);
        link(&conn, "real", &episode(5), MatchedBy::User).unwrap();
        assert_eq!(listed(&conn), [(Some(5), 1, 1)]);
        drop(conn);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_match_refused_before_the_file_was_read_stays_refused() {
        let (dir, conn) = scratch("imported-refusal");
        let stand_in = imported(&conn);
        unlink(&conn, &stand_in, true).unwrap();
        link(&conn, "real", &episode(3), MatchedBy::Name).unwrap();
        let open = opened("/tv/a.srt", 10, 2);
        record_open(&conn, &subtitles("real"), &open, &lines(), &[]).unwrap();
        link(&conn, "real", &episode(3), MatchedBy::Name).unwrap();
        assert_eq!(source_match(&conn, "real").unwrap(), None);
        drop(conn);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn another_file_at_an_imported_path_takes_neither_its_match_nor_its_notes() {
        for (size, line) in [(99, "猫だ"), (10, "鳥だ")] {
            let (dir, conn) = scratch("imported-changed");
            let stand_in = imported(&conn);
            link(&conn, &stand_in, &episode(3), MatchedBy::User).unwrap();
            assert_eq!(still_holds(&conn, "/tv/a.srt", Some(size), &[line]).unwrap(), None);

            let harvest = opened("/tv/a.srt", size, 2);
            record_harvested(&conn, &subtitles("real"), &harvest, &[line.into()]).unwrap();
            assert_eq!(source_match(&conn, "real").unwrap(), None);
            assert_eq!(listed(&conn), [(Some(3), 1, 0)]);
            drop(conn);
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn a_harvest_is_no_open_and_is_stored_in_a_mode_0_8_0_knows() {
        let (dir, conn) = scratch("harvest-mode");
        let source = id(&conn, "ep1").unwrap();
        conn.execute(
            "INSERT INTO batches (id, source_id, path, started_at, auto) VALUES ('b', ?1, '', 2, 1)",
            params![source],
        )
        .unwrap();
        record_harvested(&conn, &subtitles("ep1"), &opened("/tv/a.mkv", 10, 2), &[]).unwrap();

        let mode: String = conn.query_row("SELECT mode FROM opens", [], |r| r.get(0)).unwrap();
        assert_eq!(mode, "local");
        assert_eq!(recent(&conn).unwrap()[0].last_opened, None);
        drop(conn);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
