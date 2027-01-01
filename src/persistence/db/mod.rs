use std::{
    path::Path,
    sync::Mutex,
};

use rusqlite::{
    params,
    Connection,
};

pub mod anki;
pub mod batches;
mod import;
pub mod notes;
pub mod sources;
pub mod works;

pub const DB_FILE: &str = "yomine.db";
const VERSION: i64 = 6;

const SCHEMA: &str = "
CREATE TABLE works (
    id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL,
    title TEXT NOT NULL,
    tvdb_id INTEGER,
    anidb_id INTEGER,
    anilist_id INTEGER
);

CREATE TABLE episodes (
    id INTEGER PRIMARY KEY,
    work_id INTEGER NOT NULL REFERENCES works(id),
    season INTEGER,
    number INTEGER,
    title TEXT,
    tvdb_id INTEGER,
    anidb_id INTEGER
);

CREATE TABLE sources (
    id INTEGER PRIMARY KEY,
    fingerprint TEXT NOT NULL UNIQUE,
    kind TEXT,
    title TEXT,
    creator TEXT,
    char_count INTEGER,
    runtime_ms INTEGER,
    work_id INTEGER REFERENCES works(id),
    episode_id INTEGER REFERENCES episodes(id)
);

CREATE TABLE auto_processed (
    source_id INTEGER NOT NULL REFERENCES sources(id),
    collection TEXT NOT NULL,
    at INTEGER NOT NULL,
    PRIMARY KEY (source_id, collection)
);

CREATE TABLE opens (
    id INTEGER PRIMARY KEY,
    source_id INTEGER REFERENCES sources(id),
    path TEXT NOT NULL,
    title TEXT NOT NULL,
    label TEXT,
    creator TEXT,
    term_count INTEGER,
    file_size INTEGER,
    opened_at INTEGER NOT NULL
);
CREATE INDEX opens_by_path ON opens(path, opened_at);

CREATE TABLE epub_parts_seen (
    path TEXT NOT NULL,
    part_id INTEGER NOT NULL,
    PRIMARY KEY (path, part_id)
);

CREATE TABLE batches (
    id TEXT PRIMARY KEY,
    source_id INTEGER NOT NULL REFERENCES sources(id),
    path TEXT NOT NULL,
    started_at INTEGER NOT NULL,
    finished_at INTEGER,
    auto INTEGER NOT NULL,
    collection TEXT
);

CREATE TABLE batch_items (
    batch_id TEXT NOT NULL REFERENCES batches(id),
    position INTEGER NOT NULL,
    item TEXT NOT NULL,
    PRIMARY KEY (batch_id, position)
);

-- An Anki note id is its creation time in epoch milliseconds.
CREATE TABLE notes (
    note_id INTEGER PRIMARY KEY,
    sentence TEXT NOT NULL,
    term TEXT,
    source_id INTEGER REFERENCES sources(id),
    batch_id TEXT REFERENCES batches(id),
    collection TEXT,
    deleted_at INTEGER
);

CREATE TABLE meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE anki_notes (
    collection TEXT NOT NULL,
    note_id INTEGER NOT NULL,
    first_seen_at INTEGER NOT NULL,
    gone_at INTEGER,
    PRIMARY KEY (collection, note_id)
);

CREATE TABLE anki_cards (
    collection TEXT NOT NULL,
    card_id INTEGER NOT NULL,
    note_id INTEGER,
    term TEXT NOT NULL,
    reading TEXT NOT NULL,
    -- Days; fractional while learning.
    interval REAL,
    first_seen_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    gone_at INTEGER,
    PRIMARY KEY (collection, card_id)
);

CREATE TABLE anki_card_history (
    collection TEXT NOT NULL,
    card_id INTEGER NOT NULL,
    at INTEGER NOT NULL,
    interval REAL
);
CREATE INDEX anki_card_history_by_card ON anki_card_history(collection, card_id, at);

CREATE TABLE anki_sentences (
    collection TEXT NOT NULL,
    note_id INTEGER NOT NULL,
    sentence TEXT NOT NULL,
    first_seen_at INTEGER NOT NULL,
    gone_at INTEGER,
    PRIMARY KEY (collection, note_id)
);
";

static DB: Mutex<Option<Connection>> = Mutex::new(None);

pub fn with<T>(f: impl FnOnce(&mut Connection) -> rusqlite::Result<T>) -> Result<T, String> {
    let mut guard = DB.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        let dir = super::get_profile_dir();
        *guard = Some(
            open(&dir.join(DB_FILE), &dir)
                .map_err(|e| format!("Could not open the history database: {e}"))?,
        );
    }
    f(guard.as_mut().expect("opened above")).map_err(|e| format!("History database error: {e}"))
}

pub fn open(path: &Path, json_dir: &Path) -> rusqlite::Result<Connection> {
    let mut conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "foreign_keys", true)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    // A schema change adds a step here for the versions before it; released steps
    // never change. A step can run again: builds up to 0.8.0 stamp their own version
    // on a newer file.
    let tx = conn.transaction()?;
    if version < 1 {
        tx.execute_batch(SCHEMA)?;
    }
    if version < 2 {
        add_column(&tx, "sources", "video", "TEXT")?;
    }
    if version < 3 {
        add_column(&tx, "opens", "mode", "TEXT")?;
    }
    if version < 4 {
        add_column(&tx, "batches", "run_ms", "INTEGER")?;
    }
    if version < 5 {
        add_column(&tx, "works", "tmdb_id", "INTEGER")?;
        add_column(&tx, "works", "original_title", "TEXT")?;
        add_column(&tx, "sources", "matched_by", "TEXT")?;
        add_column(&tx, "sources", "signature", "BLOB")?;
        tx.execute_batch(
            "CREATE UNIQUE INDEX IF NOT EXISTS works_by_tmdb ON works(kind, tmdb_id);
             CREATE UNIQUE INDEX IF NOT EXISTS episodes_by_number
                 ON episodes(work_id, season, number);",
        )?;
    }
    if version < 6 {
        add_column(&tx, "batches", "session_id", "TEXT")?;
        add_column(&tx, "batches", "session_label", "TEXT")?;
    }
    if version < 1 {
        import::import_json(&tx, json_dir)?;
        import::import_anki_caches(&tx, json_dir)?;
    }
    tx.pragma_update(None, "user_version", version.max(VERSION))?;
    tx.commit()?;
    Ok(conn)
}

fn add_column(conn: &Connection, table: &str, column: &str, kind: &str) -> rusqlite::Result<()> {
    let exists = conn
        .prepare(&format!("SELECT 1 FROM pragma_table_info('{table}') WHERE name = ?1"))?
        .exists([column])?;
    if !exists {
        conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {kind};"))?;
    }
    Ok(())
}

pub fn copy(from: &Path, to: &Path) -> rusqlite::Result<()> {
    let conn = Connection::open_with_flags(from, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.execute("VACUUM INTO ?1", params![to.to_string_lossy()])?;
    Ok(())
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn count(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    pub(crate) fn scratch(label: &str) -> (std::path::PathBuf, Connection) {
        let dir = std::env::temp_dir().join(format!(
            "yomine-db-{label}-{}-{}",
            std::process::id(),
            now_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let conn = open(&dir.join(DB_FILE), &dir).unwrap();
        (dir, conn)
    }

    #[test]
    fn a_copy_includes_writes_still_in_the_open_database_log() {
        let (dir, conn) = scratch("copy");
        conn.execute("INSERT INTO notes (note_id, sentence) VALUES (1, '猫だ')", []).unwrap();

        copy(&dir.join(DB_FILE), &dir.join("copy.db")).unwrap();
        let copied = open(&dir.join("copy.db"), &dir).unwrap();
        assert_eq!(count(&copied, "SELECT count(*) FROM notes"), 1);
        drop((conn, copied));
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn columns(conn: &Connection) -> Vec<String> {
        conn.prepare(
            "SELECT m.type || ' ' || m.name || coalesce(' ' || c.name || ' ' || c.type, '')
             FROM sqlite_master m LEFT JOIN pragma_table_info(m.name) c ORDER BY 1",
        )
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
    }

    #[test]
    fn a_released_database_upgrades_to_the_schema_a_new_one_gets() {
        let (dir, new) = scratch("released");
        let path = dir.join("released.db");
        Connection::open(&path)
            .unwrap()
            .execute_batch(include_str!("../../../tests/fixtures/saved/v0.8.0/yomine.sql"))
            .unwrap();

        let upgraded = open(&path, &dir).unwrap();
        assert_eq!(
            columns(&upgraded),
            columns(&new),
            "add the new column or table in a `version <` step of `open`, not in SCHEMA"
        );
        assert_eq!(count(&upgraded, "SELECT count(*) FROM batch_items"), 6);
        assert_eq!(count(&upgraded, "SELECT count(*) FROM notes WHERE batch_id = 'first'"), 1);
        drop((new, upgraded));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn batches_from_before_sessions_stay_on_their_own() {
        let (dir, conn) = scratch("sessions");
        conn.execute_batch(
            "ALTER TABLE batches DROP COLUMN session_id;
             ALTER TABLE batches DROP COLUMN session_label;
             INSERT INTO sources (id, fingerprint) VALUES (1, 'ep1');
             INSERT INTO batches (id, source_id, path, started_at, auto) VALUES ('old', 1, '', 1, 1);
             INSERT INTO batch_items VALUES ('old', 0, '{}');
             PRAGMA user_version = 5;",
        )
        .unwrap();
        drop(conn);

        let conn = open(&dir.join(DB_FILE), &dir).unwrap();
        let old = batches::read(&conn, "old").unwrap().unwrap();
        assert_eq!((old.session_id, old.session_label, old.items.len()), (None, None, 1));
        drop(conn);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reopens_a_file_an_older_build_stamped_with_its_version() {
        let (dir, conn) = scratch("restamped");
        conn.pragma_update(None, "user_version", 3).unwrap();
        drop(conn);

        let conn = open(&dir.join(DB_FILE), &dir).unwrap();
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(version, VERSION);
        conn.pragma_update(None, "user_version", 9).unwrap();
        drop(conn);

        let conn = open(&dir.join(DB_FILE), &dir).unwrap();
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(version, 9);
        drop(conn);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
