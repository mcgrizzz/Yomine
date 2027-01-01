use rusqlite::{
    params,
    Connection,
    OptionalExtension,
};

use super::sources;

pub struct StoredBatch {
    pub id: String,
    pub fingerprint: String,
    pub title: String,
    pub path: String,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub run_ms: Option<i64>,
    pub auto: bool,
    pub collection: Option<String>,
    /// The harvest it was mined in, which has a batch for each video.
    pub session_id: Option<String>,
    pub session_label: Option<String>,
    pub items: Vec<String>,
}

pub fn latest_id(conn: &Connection, collection: Option<&str>) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        "SELECT id FROM batches WHERE ?1 IS NULL OR collection = ?1 OR collection IS NULL
         ORDER BY started_at DESC, id DESC LIMIT 1",
        params![collection],
        |r| r.get(0),
    )
    .optional()
}

pub fn ids(conn: &Connection, collection: &str) -> rusqlite::Result<Vec<String>> {
    conn.prepare(
        "SELECT id FROM batches WHERE collection = ?1 OR collection IS NULL
         ORDER BY started_at DESC, id DESC",
    )?
    .query_map(params![collection], |r| r.get(0))?
    .collect()
}

pub fn read(conn: &Connection, id: &str) -> rusqlite::Result<Option<StoredBatch>> {
    let Some(mut batch) = conn
        .query_row(
            "SELECT b.started_at, b.finished_at, b.auto, b.path, s.fingerprint, coalesce(s.title, ''),
                 b.collection, b.run_ms, b.session_id, b.session_label
             FROM batches b JOIN sources s ON s.id = b.source_id WHERE b.id = ?1",
            params![id],
            |r| {
                Ok(StoredBatch {
                    id: id.to_string(),
                    started_at: r.get(0)?,
                    finished_at: r.get(1)?,
                    run_ms: r.get(7)?,
                    auto: r.get(2)?,
                    path: r.get(3)?,
                    fingerprint: r.get(4)?,
                    title: r.get(5)?,
                    collection: r.get(6)?,
                    session_id: r.get(8)?,
                    session_label: r.get(9)?,
                    items: Vec::new(),
                })
            },
        )
        .optional()?
    else {
        return Ok(None);
    };
    batch.items = conn
        .prepare("SELECT item FROM batch_items WHERE batch_id = ?1 ORDER BY position")?
        .query_map(params![id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Some(batch))
}

pub(super) fn put(conn: &Connection, batch: &StoredBatch) -> rusqlite::Result<i64> {
    let source = sources::id(conn, &batch.fingerprint)?;
    conn.execute(
        "INSERT INTO batches (id, source_id, path, started_at, finished_at, auto, collection, run_ms,
             session_id, session_label)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT (id) DO UPDATE SET finished_at = excluded.finished_at, run_ms = excluded.run_ms",
        params![
            batch.id,
            source,
            batch.path,
            batch.started_at,
            batch.finished_at,
            batch.auto,
            batch.collection,
            batch.run_ms,
            batch.session_id,
            batch.session_label
        ],
    )?;
    conn.execute("DELETE FROM batch_items WHERE batch_id = ?1", params![batch.id])?;
    for (position, item) in batch.items.iter().enumerate() {
        conn.execute(
            "INSERT INTO batch_items (batch_id, position, item) VALUES (?1, ?2, ?3)",
            params![batch.id, position as i64, item],
        )?;
    }
    Ok(source)
}

pub fn write(conn: &mut Connection, batch: &StoredBatch) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    let source = put(&tx, batch)?;
    sources::set_title(&tx, source, &batch.title)?;
    tx.commit()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn batch(id: &str, started_at: i64, collection: Option<&str>) -> StoredBatch {
        StoredBatch {
            id: id.into(),
            fingerprint: "test".into(),
            title: "Test".into(),
            path: "test.srt".into(),
            started_at,
            finished_at: None,
            run_ms: None,
            auto: false,
            collection: collection.map(Into::into),
            session_id: None,
            session_label: None,
            items: vec![r#"{"note":42}"#.into()],
        }
    }

    #[test]
    fn each_profile_has_its_own_newest_batch() {
        let (dir, mut conn) = super::super::tests::scratch("batches");
        write(&mut conn, &batch("legacy", 1, None)).unwrap();
        write(&mut conn, &batch("main", 2, Some("Main"))).unwrap();
        drop(conn);

        let mut conn = super::super::open(&dir.join(super::super::DB_FILE), &dir).unwrap();
        assert_eq!(read(&conn, "main").unwrap().unwrap().items, [r#"{"note":42}"#]);
        assert_eq!(latest_id(&conn, Some("Other")).unwrap().as_deref(), Some("legacy"));
        write(&mut conn, &batch("other", 3, Some("Other"))).unwrap();

        assert_eq!(latest_id(&conn, Some("Main")).unwrap().as_deref(), Some("main"));
        assert_eq!(latest_id(&conn, None).unwrap().as_deref(), Some("other"));
        drop(conn);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
