use std::{
    collections::{
        BTreeMap,
        HashMap,
        HashSet,
    },
    sync::Mutex,
    time::Instant,
};

use rayon::iter::{
    IntoParallelIterator,
    ParallelIterator,
};
use wana_kana::IsJapaneseStr;

use super::{
    client::{
        AnkiError,
        NoteInfo,
    },
    types::{
        FieldMapping,
        Vocab,
    },
};
use crate::{
    core::utils::{
        FilterKana,
        NormalizeLongVowel,
    },
    persistence::db,
};

static RUNNING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub async fn sync(model_mapping: &HashMap<String, FieldMapping>) -> Result<bool, AnkiError> {
    let _running = RUNNING.lock().await;
    harvest(model_mapping).await.inspect_err(|_| anki_unreachable())
}

pub async fn sync_changed(
    model_mapping: &HashMap<String, FieldMapping>,
    changed: &[u64],
    deleted: &[u64],
) -> Result<bool, AnkiError> {
    let _running = RUNNING.lock().await;
    let mapping = mapping_key(model_mapping);
    let stored = db::with(|conn| {
        let collection = db::anki::active_collection(conn)?;
        Ok((db::anki::harvest_state(conn, &collection)?, collection))
    })
    .inspect_err(|e| eprintln!("{e}"))
    .ok()
    .filter(|(state, collection)| {
        CURRENT.lock().unwrap_or_else(|e| e.into_inner()).contains(collection)
            && state.mapping.as_deref() == Some(mapping.as_str())
    });
    let Some((stored, collection)) = stored else {
        return harvest(model_mapping).await.inspect_err(|_| anki_unreachable());
    };

    let deleted: HashSet<u64> = deleted.iter().copied().collect();
    let fetch: Vec<u64> = changed
        .iter()
        .copied()
        .filter(|id| !deleted.contains(id))
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let asked_at = db::now_ms();
    let (cards, sentences) = fetch_vocab(&super::current(), &fetch, model_mapping).await?;
    let answered: HashSet<u64> =
        cards.iter().map(|(id, _)| *id).chain(sentences.iter().map(|s| s.note_id)).collect();
    let mut present = stored.notes;
    present.extend(&fetch);
    present.retain(|id| !deleted.contains(id));
    let note_ids: Vec<u64> = present.into_iter().collect();
    let now = db::now_ms();
    let harvest = db::anki::Harvest {
        note_ids: &note_ids,
        fetched: &fetch,
        cards: &cards,
        sentences: &sentences,
        full: false,
        mapping: &mapping,
    };
    let deleted: Vec<u64> = deleted.into_iter().collect();
    println!(
        "Synced {} changed and {} deleted notes from Anki profile {collection:?}",
        fetch.len(),
        deleted.len()
    );
    db::with(|conn| {
        db::anki::apply_harvest(conn, &collection, &harvest, now)?;
        db::notes::mark_deleted(conn, Some(&collection), &deleted, now)?;
        db::notes::restore(conn, &collection, &answered, asked_at)
    })
    .map_err(|e| eprintln!("Failed to save Anki vocab cache: {e}"))
    .ok();
    Ok(!fetch.is_empty() || !deleted.is_empty())
}

fn mapping_key(model_mapping: &HashMap<String, FieldMapping>) -> String {
    serde_json::to_string(&model_mapping.iter().collect::<BTreeMap<_, _>>())
        .expect("field mappings are plain data")
}

static CURRENT: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub(crate) fn anki_unreachable() {
    CURRENT.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

async fn harvest(model_mapping: &HashMap<String, FieldMapping>) -> Result<bool, AnkiError> {
    let start = Instant::now();
    let anki = super::current();
    let collection = anki.profile().await?;
    let mapping = mapping_key(model_mapping);
    let asked_at = db::now_ms();
    let note_ids = anki.find_notes("deck:*").await?;
    let now = db::now_ms();

    let current = CURRENT.lock().unwrap_or_else(|e| e.into_inner()).contains(&collection);
    let stored = db::with(|conn| db::anki::harvest_state(conn, &collection))
        .inspect_err(|e| eprintln!("{e}"))
        .ok()
        .filter(|s| {
            current && s.mapping.as_deref() == Some(mapping.as_str()) && !s.notes.is_empty()
        });
    let fetch: Vec<u64> = match (&stored, stored.as_ref().and_then(|s| s.harvested_at)) {
        (Some(stored), Some(harvested_at)) => {
            let edited: HashSet<u64> =
                anki.edited_since(harvested_at, now).await?.into_iter().collect();
            note_ids
                .iter()
                .copied()
                .filter(|id| !stored.notes.contains(id) || edited.contains(id))
                .collect()
        }
        _ => note_ids.clone(),
    };
    let full = fetch.len() == note_ids.len();

    let (cards, sentences) = fetch_vocab(&anki, &fetch, model_mapping).await?;
    println!(
        "Harvested {} of {} notes from Anki profile {collection:?} ({:.1}s)",
        fetch.len(),
        note_ids.len(),
        start.elapsed().as_secs_f32()
    );

    let present: HashSet<u64> = note_ids.iter().copied().collect();
    let removed = stored.as_ref().is_some_and(|s| s.notes.iter().any(|id| !present.contains(id)));
    let recorded_changed = update_recorded(&collection, &present, asked_at, now);

    if full && cards.is_empty() {
        eprintln!("Anki returned no vocab; keeping the existing cache");
        return Ok(recorded_changed);
    }
    let harvest = db::anki::Harvest {
        note_ids: &note_ids,
        fetched: &fetch,
        cards: &cards,
        sentences: &sentences,
        full,
        mapping: &mapping,
    };
    match db::with(|conn| db::anki::apply_harvest(conn, &collection, &harvest, now)) {
        Ok(()) if full => CURRENT.lock().unwrap_or_else(|e| e.into_inner()).push(collection),
        Ok(()) => {}
        Err(e) => {
            eprintln!("Failed to save Anki vocab cache: {e}");
            return Ok(recorded_changed);
        }
    }
    Ok(!fetch.is_empty() || removed || recorded_changed)
}

async fn fetch_vocab(
    anki: &super::Anki,
    ids: &[u64],
    model_mapping: &HashMap<String, FieldMapping>,
) -> Result<(Vec<(u64, Vocab)>, Vec<super::mined::MinedSentence>), AnkiError> {
    let (mut cards, sentences) =
        read_notes(model_mapping, anki.vocab_notes(ids, model_mapping).await?);
    let card_ids: Vec<u64> = cards.iter().filter_map(|(_, card)| card.card_id).collect();
    let intervals: HashMap<u64, i32> =
        card_ids.iter().copied().zip(anki.intervals(&card_ids).await?).collect();
    for (_, card) in &mut cards {
        // Negative intervals are in seconds (learning/relearning), positive in days.
        card.interval = card.card_id.and_then(|id| intervals.get(&id)).map(|&interval| {
            if interval >= 0 {
                interval as f32
            } else {
                interval.unsigned_abs() as f32 / 86400.0
            }
        });
    }
    Ok((cards, sentences))
}

fn update_recorded(collection: &str, present: &HashSet<u64>, asked_at: i64, now: i64) -> bool {
    let result = db::with(|conn| {
        let gone: Vec<u64> = db::notes::live_ids(conn, collection)?
            .into_iter()
            .filter(|id| !present.contains(id))
            .collect();
        db::notes::mark_deleted(conn, Some(collection), &gone, now)?;
        let restored = db::notes::restore(conn, collection, present, asked_at)?;
        Ok(!gone.is_empty() || restored > 0)
    });
    result.unwrap_or_else(|e| {
        eprintln!("Failed to update which mined notes are deleted: {e}");
        false
    })
}

fn read_notes(
    model_mapping: &HashMap<String, FieldMapping>,
    notes: Vec<NoteInfo>,
) -> (Vec<(u64, Vocab)>, Vec<super::mined::MinedSentence>) {
    let sentences = notes
        .iter()
        .filter_map(|note| {
            let mapping = model_mapping.get(&note.note_type)?;
            let sentence_field = mapping.sentence_field.as_ref()?;
            let value = note.fields.get(sentence_field)?;
            let normalized = super::mined::normalize_sentence(value);
            (!normalized.is_empty())
                .then_some(super::mined::MinedSentence { note_id: note.id, sentence: normalized })
        })
        .collect();

    let cards = notes
        .into_par_iter()
        .filter_map(|note| {
            let field_mapping = model_mapping.get(&note.note_type)?;
            let term = note.fields.get(&field_mapping.term_field)?.clone();
            let mut reading = note.fields.get(&field_mapping.reading_field)?.clone();
            if reading.trim().is_empty() && term.as_str().is_kana() {
                reading = term.clone();
            }
            Some((
                note.id,
                Vocab {
                    term,
                    reading: reading.filter_kana().normalize_long_vowel().into_owned(),
                    card_id: note.cards.first().copied(),
                    interval: None,
                },
            ))
        })
        .collect();
    (cards, sentences)
}
