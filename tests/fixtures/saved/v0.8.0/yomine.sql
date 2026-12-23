-- Written by v0.8.0's own code, then dumped with sqlite3.
PRAGMA foreign_keys=OFF;
BEGIN TRANSACTION;
CREATE TABLE works (
    id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL,
    title TEXT NOT NULL,
    tvdb_id INTEGER,
    anidb_id INTEGER,
    anilist_id INTEGER
);
INSERT INTO works VALUES(1,'tv','Ep',NULL,NULL,NULL);
CREATE TABLE episodes (
    id INTEGER PRIMARY KEY,
    work_id INTEGER NOT NULL REFERENCES works(id),
    season INTEGER,
    number INTEGER,
    title TEXT,
    tvdb_id INTEGER,
    anidb_id INTEGER
);
INSERT INTO episodes VALUES(1,1,1,2,'Two',NULL,NULL);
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
, video TEXT);
INSERT INTO sources VALUES(1,'test','subtitles','Test',NULL,NULL,NULL,1,1,'test.mkv');
CREATE TABLE auto_processed (
    source_id INTEGER NOT NULL REFERENCES sources(id),
    collection TEXT NOT NULL,
    at INTEGER NOT NULL,
    PRIMARY KEY (source_id, collection)
);
INSERT INTO auto_processed VALUES(1,'Main',5);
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
, mode TEXT);
INSERT INTO opens VALUES(1,1,'test.srt','Test',NULL,NULL,NULL,NULL,5,'local');
CREATE TABLE epub_parts_seen (
    path TEXT NOT NULL,
    part_id INTEGER NOT NULL,
    PRIMARY KEY (path, part_id)
);
INSERT INTO epub_parts_seen VALUES('book.epub',1);
CREATE TABLE batches (
    id TEXT PRIMARY KEY,
    source_id INTEGER NOT NULL REFERENCES sources(id),
    path TEXT NOT NULL,
    started_at INTEGER NOT NULL,
    finished_at INTEGER,
    auto INTEGER NOT NULL,
    collection TEXT
);
INSERT INTO batches VALUES('first',1,'test.srt',1,9,0,'Main');
CREATE TABLE batch_items (
    batch_id TEXT NOT NULL REFERENCES batches(id),
    position INTEGER NOT NULL,
    item TEXT NOT NULL,
    PRIMARY KEY (batch_id, position)
);
INSERT INTO batch_items VALUES('first',0,'{"key":"猫 ねこ","lemma":"猫","surface":"猫","sentence":"猫だ","timestamp":null,"entry_index":null,"format_name":null,"scan_text":null,"adhoc":false,"mine_media":true,"outcome":{"status":"created","note_id":42,"audio":"done","picture":"failed","error":null}}');
INSERT INTO batch_items VALUES('first',1,'{"key":"猫 ねこ","lemma":"猫","surface":"猫","sentence":"猫だ","timestamp":null,"entry_index":null,"format_name":null,"scan_text":null,"adhoc":false,"mine_media":true,"outcome":{"status":"unattempted"}}');
INSERT INTO batch_items VALUES('first',2,'{"key":"猫 ねこ","lemma":"猫","surface":"猫","sentence":"猫だ","timestamp":null,"entry_index":null,"format_name":null,"scan_text":null,"adhoc":false,"mine_media":true,"outcome":{"status":"attempting","key":"k"}}');
INSERT INTO batch_items VALUES('first',3,'{"key":"猫 ねこ","lemma":"猫","surface":"猫","sentence":"猫だ","timestamp":null,"entry_index":null,"format_name":null,"scan_text":null,"adhoc":false,"mine_media":true,"outcome":{"status":"duplicate"}}');
INSERT INTO batch_items VALUES('first',4,'{"key":"猫 ねこ","lemma":"猫","surface":"猫","sentence":"猫だ","timestamp":null,"entry_index":null,"format_name":null,"scan_text":null,"adhoc":false,"mine_media":true,"outcome":{"status":"failed","error":{"stage":"Creating note","scope":"item","message":"refused","fallback":null,"kind":null}}}');
INSERT INTO batch_items VALUES('first',5,'{"key":"猫 ねこ","lemma":"猫","surface":"猫","sentence":"猫だ","timestamp":null,"entry_index":null,"format_name":null,"scan_text":null,"adhoc":false,"mine_media":true,"outcome":{"status":"deleted","note_id":43}}');
CREATE TABLE notes (
    note_id INTEGER PRIMARY KEY,
    sentence TEXT NOT NULL,
    term TEXT,
    source_id INTEGER REFERENCES sources(id),
    batch_id TEXT REFERENCES batches(id),
    collection TEXT,
    deleted_at INTEGER
);
INSERT INTO notes VALUES(42,'猫だ','猫',1,'first','Main',NULL);
CREATE TABLE meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
INSERT INTO meta VALUES('active_collection','Main');
CREATE TABLE anki_notes (
    collection TEXT NOT NULL,
    note_id INTEGER NOT NULL,
    first_seen_at INTEGER NOT NULL,
    gone_at INTEGER,
    PRIMARY KEY (collection, note_id)
);
INSERT INTO anki_notes VALUES('Main',42,5,NULL);
CREATE TABLE anki_cards (
    collection TEXT NOT NULL,
    card_id INTEGER NOT NULL,
    note_id INTEGER,
    term TEXT NOT NULL,
    reading TEXT NOT NULL,
    interval REAL,
    first_seen_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    gone_at INTEGER,
    PRIMARY KEY (collection, card_id)
);
INSERT INTO anki_cards VALUES('Main',7,42,'猫','ねこ',21.0,5,5,NULL);
CREATE TABLE anki_card_history (
    collection TEXT NOT NULL,
    card_id INTEGER NOT NULL,
    at INTEGER NOT NULL,
    interval REAL
);
INSERT INTO anki_card_history VALUES('Main',7,5,21.0);
CREATE TABLE anki_sentences (
    collection TEXT NOT NULL,
    note_id INTEGER NOT NULL,
    sentence TEXT NOT NULL,
    first_seen_at INTEGER NOT NULL,
    gone_at INTEGER,
    PRIMARY KEY (collection, note_id)
);
INSERT INTO anki_sentences VALUES('Main',42,'猫だ',5,NULL);
CREATE INDEX opens_by_path ON opens(path, opened_at);
CREATE INDEX anki_card_history_by_card ON anki_card_history(collection, card_id, at);
COMMIT;
PRAGMA user_version=3;
