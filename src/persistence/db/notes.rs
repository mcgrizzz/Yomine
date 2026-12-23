use std::collections::HashSet;

use rusqlite::{
    params,
    Connection,
};

use crate::anki::mined::MinedSentence;

pub struct NewNote<'a> {
    pub note_id: u64,
    pub sentence: &'a str,
    pub term: Option<&'a str>,
    pub source: Option<i64>,
    pub batch_id: Option<&'a str>,
    pub collection: Option<&'a str>,
    pub deleted_at: Option<i64>,
}

pub fn insert(conn: &Connection, note: &NewNote) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO notes
             (note_id, sentence, term, source_id, batch_id, collection, deleted_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            note.note_id as i64,
            note.sentence,
            note.term,
            note.source,
            note.batch_id,
            note.collection,
            note.deleted_at
        ],
    )
    .map(|_| ())
}

/// Anki profiles that share a deck share its note ids, so a note deleted in one stays live in
/// the other.
pub fn mark_deleted(
    conn: &Connection,
    collection: Option<&str>,
    note_ids: &[u64],
    at: i64,
) -> rusqlite::Result<()> {
    for id in note_ids {
        conn.execute(
            "UPDATE notes SET deleted_at = ?2 WHERE note_id = ?1 AND deleted_at IS NULL
             AND (?3 IS NULL OR collection = ?3 OR collection IS NULL)",
            params![*id as i64, at, collection],
        )?;
    }
    Ok(())
}

/// Clears the mark from notes that are back in the collection. `asked_at` is when Anki was asked
/// for `present`: a note deleted since then can still be in it.
pub fn restore(
    conn: &Connection,
    collection: &str,
    present: &HashSet<u64>,
    asked_at: i64,
) -> rusqlite::Result<usize> {
    let back: Vec<i64> = conn
        .prepare("SELECT note_id FROM notes WHERE collection = ?1 AND deleted_at < ?2")?
        .query_map(params![collection, asked_at], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<i64>>>()?
        .into_iter()
        .filter(|id| present.contains(&(*id as u64)))
        .collect();
    for id in &back {
        conn.execute("UPDATE notes SET deleted_at = NULL WHERE note_id = ?1", params![id])?;
    }
    Ok(back.len())
}

pub fn live_sentences(conn: &Connection, collection: &str) -> rusqlite::Result<Vec<MinedSentence>> {
    conn.prepare(
        "SELECT note_id, sentence FROM notes
         WHERE deleted_at IS NULL AND sentence != '' AND (collection = ?1 OR collection IS NULL)",
    )?
    .query_map(params![collection], |r| {
        Ok(MinedSentence { note_id: r.get::<_, i64>(0)? as u64, sentence: r.get(1)? })
    })?
    .collect()
}

pub fn ids(conn: &Connection) -> rusqlite::Result<Vec<u64>> {
    conn.prepare("SELECT note_id FROM notes")?
        .query_map([], |r| r.get::<_, i64>(0).map(|id| id as u64))?
        .collect()
}

pub fn recorded(conn: &Connection, note_ids: &[u64]) -> rusqlite::Result<Vec<u64>> {
    let mut statement = conn.prepare("SELECT 1 FROM notes WHERE note_id = ?1")?;
    let mut found = Vec::new();
    for id in note_ids {
        if statement.exists(params![*id as i64])? {
            found.push(*id);
        }
    }
    Ok(found)
}

pub fn live_from_source(
    conn: &Connection,
    collection: &str,
    source: i64,
) -> rusqlite::Result<Option<(usize, u64)>> {
    conn.query_row(
        "SELECT count(*), max(note_id) FROM notes
         WHERE source_id = ?2 AND deleted_at IS NULL AND (collection = ?1 OR collection IS NULL)",
        params![collection, source],
        |r| {
            let (count, last): (i64, Option<i64>) = (r.get(0)?, r.get(1)?);
            Ok(last.map(|last| (count as usize, last as u64)))
        },
    )
}

pub fn deleted(conn: &Connection, note_ids: &[u64]) -> rusqlite::Result<Vec<u64>> {
    let mut statement =
        conn.prepare("SELECT 1 FROM notes WHERE note_id = ?1 AND deleted_at IS NOT NULL")?;
    let mut found = Vec::new();
    for id in note_ids {
        if statement.exists(params![*id as i64])? {
            found.push(*id);
        }
    }
    Ok(found)
}

pub fn live_ids(conn: &Connection, collection: &str) -> rusqlite::Result<Vec<u64>> {
    conn.prepare("SELECT note_id FROM notes WHERE deleted_at IS NULL AND collection = ?1")?
        .query_map(params![collection], |r| r.get::<_, i64>(0).map(|id| id as u64))?
        .collect()
}

pub fn live_terms(
    conn: &Connection,
    collection: &str,
    fingerprint: &str,
) -> rusqlite::Result<Vec<String>> {
    conn.prepare(
        "SELECT DISTINCT n.term FROM notes n JOIN sources s ON s.id = n.source_id
         WHERE n.deleted_at IS NULL AND n.term IS NOT NULL AND s.fingerprint = ?2
           AND (n.collection = ?1 OR n.collection IS NULL)",
    )?
    .query_map(params![collection, fingerprint], |r| r.get(0))?
    .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        super::{
            sources,
            tests::scratch,
        },
        *,
    };

    #[test]
    fn a_sources_live_notes_are_those_in_the_collection_not_deleted() {
        let (_dir, conn) = scratch("live-terms");
        let file = sources::id(&conn, "file").unwrap();
        let other = sources::id(&conn, "other").unwrap();
        let note = |note_id, term, source, collection| NewNote {
            note_id,
            sentence: "文",
            term: Some(term),
            source: Some(source),
            batch_id: None,
            collection: Some(collection),
            deleted_at: None,
        };
        for n in [
            note(1, "犬", file, "A"),
            note(2, "猫", file, "A"),
            note(3, "鳥", other, "A"),
            note(4, "魚", file, "B"),
        ] {
            insert(&conn, &n).unwrap();
        }
        mark_deleted(&conn, Some("A"), &[2], 10).unwrap();
        assert_eq!(live_terms(&conn, "A", "file").unwrap(), ["犬"]);
        assert_eq!(live_from_source(&conn, "A", file).unwrap(), Some((1, 1)));
        assert_eq!(live_ids(&conn, "A").unwrap(), [1, 3]);
    }

    #[test]
    fn deleting_and_restoring_a_note_leaves_its_copy_in_another_profile_alone() {
        let (_dir, conn) = scratch("shared-deck");
        let mined_in_a = NewNote {
            note_id: 1,
            sentence: "文",
            term: None,
            source: None,
            batch_id: None,
            collection: Some("A"),
            deleted_at: None,
        };
        insert(&conn, &mined_in_a).unwrap();
        let live = || live_ids(&conn, "A").unwrap();
        let present = HashSet::from([1]);

        mark_deleted(&conn, Some("B"), &[1], 10).unwrap();
        assert_eq!(live(), [1]);

        mark_deleted(&conn, Some("A"), &[1], 10).unwrap();
        restore(&conn, "B", &present, 20).unwrap();
        assert!(live().is_empty());
        restore(&conn, "A", &present, 5).unwrap();
        assert!(live().is_empty(), "Anki was asked before the note was deleted");
        restore(&conn, "A", &present, 20).unwrap();
        assert_eq!(live(), [1]);
    }
}
