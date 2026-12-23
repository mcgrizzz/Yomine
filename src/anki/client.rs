use std::{
    collections::HashMap,
    time::Duration,
};

use serde::Serialize;

use super::{
    ankiconnect,
    connection,
    tsunagi,
    types::{
        FieldMapping,
        Model,
    },
};
use crate::core::settings::AnkiConnectionSettings;

pub(super) const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Backend {
    AnkiConnect,
    Tsunagi { version: String },
}

#[derive(Debug, thiserror::Error)]
pub enum AnkiError {
    #[error("{0}")]
    NotSent(String),
    #[error("{0}")]
    TimedOut(String),
    #[error("{0}")]
    Unconfirmed(String),
    #[error("{0}")]
    Rejected(String),
}

pub enum NoteEvent {
    Ready,
    Changed(Vec<u64>),
    Deleted(Vec<u64>),
    Stale,
}

pub struct NoteInfo {
    pub id: u64,
    pub note_type: String,
    pub fields: HashMap<String, String>,
    pub cards: Vec<u64>,
}

pub struct NewNote {
    pub deck: String,
    pub note_type: String,
    pub fields: HashMap<String, String>,
    pub tags: Vec<String>,
    pub attachments: Vec<Attachment>,
}

pub(super) fn files(attachments: &[Attachment], kind: AttachmentKind) -> Vec<&Attachment> {
    attachments.iter().filter(|a| a.kind == kind).collect()
}

#[derive(Serialize)]
pub struct Attachment {
    #[serde(skip)]
    pub kind: AttachmentKind,
    pub filename: String,
    pub data: String,
    pub fields: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum AttachmentKind {
    Audio,
    Picture,
}

pub fn request_key() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

pub(super) fn setup_problem(reason: &str) -> bool {
    let lower = reason.to_lowercase();
    ["deck", "model", "note type", "api key", "permission"].iter().any(|s| lower.contains(s))
}

pub enum CreateOutcome {
    Created(u64),
    /// Anki's duplicate check: a note of the same type with the same first field.
    Duplicate,
    Rejected {
        reason: String,
        setup: bool,
    },
}

#[derive(Serialize)]
pub struct MissingPermissions {
    pub app: String,
    pub role: String,
    pub features: Vec<MissingFeature>,
}

#[derive(Serialize)]
pub struct MissingFeature {
    pub feature: String,
    pub needs: String,
}

pub struct Anki {
    pub(super) connection: AnkiConnectionSettings,
    pub(super) timeout: Option<Duration>,
    pub(super) backend: Backend,
}

pub fn current() -> Anki {
    Anki {
        connection: connection::active(),
        timeout: None,
        backend: connection::backend().unwrap_or(Backend::AnkiConnect),
    }
}

pub fn probe(connection: AnkiConnectionSettings) -> Anki {
    Anki { connection, timeout: Some(PROBE_TIMEOUT), backend: Backend::AnkiConnect }
}

pub async fn reachable() -> bool {
    let anki = current();
    let detected = anki.detect().await.ok();
    connection::set_backend(&anki.connection, detected.clone());
    if detected.is_none() {
        super::sync::anki_unreachable();
    }
    detected.is_some()
}

impl Anki {
    pub(super) fn redact(&self, message: String) -> String {
        if self.connection.api_key.is_empty() {
            message
        } else {
            message.replace(&self.connection.api_key, "[redacted]")
        }
    }

    pub async fn version(&self) -> Result<u32, AnkiError> {
        ankiconnect::version(self).await
    }

    pub async fn detect(&self) -> Result<Backend, AnkiError> {
        let Some(health) = tsunagi::health(self).await else {
            self.version().await?;
            return Ok(Backend::AnkiConnect);
        };
        if !health.caller.enabled {
            let message =
                format!("The app \"{}\" is turned off in Tsunagi's settings", health.caller.name);
            return Err(AnkiError::Rejected(message));
        }
        Ok(Backend::Tsunagi { version: health.version })
    }

    pub async fn detected(mut self) -> Self {
        if let Some(health) = tsunagi::health(&self).await {
            self.backend = Backend::Tsunagi { version: health.version };
        }
        self
    }

    fn tsunagi(&self) -> bool {
        matches!(self.backend, Backend::Tsunagi { .. })
    }

    pub fn is_configured_tsunagi(&self) -> bool {
        self.tsunagi()
            && self.connection == connection::active()
            && connection::backend().as_ref() == Some(&self.backend)
    }

    pub async fn follow_notes(
        &self,
        on: impl FnMut(NoteEvent),
    ) -> Result<Option<String>, AnkiError> {
        if !self.tsunagi() {
            return Err(AnkiError::Rejected("Only Tsunagi announces changes".into()));
        }
        tsunagi::follow_notes(self, on).await
    }

    pub async fn missing_permissions(&self) -> Option<MissingPermissions> {
        tsunagi::missing_permissions(self).await
    }

    pub async fn profile(&self) -> Result<String, AnkiError> {
        if self.tsunagi() {
            tsunagi::profile(self).await
        } else {
            ankiconnect::active_profile(self).await
        }
    }

    pub async fn note_types(&self) -> Result<Vec<Model>, AnkiError> {
        if self.tsunagi() {
            tsunagi::note_types(self).await
        } else {
            ankiconnect::note_types(self).await
        }
    }

    pub async fn sample_note(
        &self,
        note_type: &str,
    ) -> Result<Option<HashMap<String, String>>, AnkiError> {
        let query = format!("note:\"{}\"", note_type.replace('"', "\\\""));
        let ids = self.find_notes(&query).await?;
        let Some(id) = ids.get(ids.len() / 2) else { return Ok(None) };
        Ok(self.notes(&[*id]).await?.into_iter().next().map(|note| note.fields))
    }

    pub(crate) async fn find_notes(&self, query: &str) -> Result<Vec<u64>, AnkiError> {
        if self.tsunagi() {
            tsunagi::find_notes(self, query).await
        } else {
            ankiconnect::find_notes(self, query).await
        }
    }

    /// Notes edited since `since` (epoch ms); on AnkiConnect, also the others edited that
    /// day.
    pub(crate) async fn edited_since(&self, since: i64, now: i64) -> Result<Vec<u64>, AnkiError> {
        let search = edited_search(since, now);
        if self.tsunagi() {
            tsunagi::edited_since(self, &search, since).await
        } else {
            ankiconnect::find_notes(self, &search).await
        }
    }

    pub(crate) async fn vocab_notes(
        &self,
        ids: &[u64],
        mapping: &HashMap<String, FieldMapping>,
    ) -> Result<Vec<NoteInfo>, AnkiError> {
        if self.tsunagi() {
            tsunagi::vocab_notes(self, ids, mapping).await
        } else {
            ankiconnect::notes(self, ids).await
        }
    }

    pub async fn notes(&self, ids: &[u64]) -> Result<Vec<NoteInfo>, AnkiError> {
        if self.tsunagi() {
            tsunagi::notes(self, ids).await
        } else {
            ankiconnect::notes(self, ids).await
        }
    }

    /// Each card's latest interval: in days, or negative seconds while learning, and 0 for a
    /// new card; in the order of `card_ids`.
    pub(crate) async fn intervals(&self, card_ids: &[u64]) -> Result<Vec<i32>, AnkiError> {
        if self.tsunagi() {
            tsunagi::intervals(self, card_ids).await
        } else {
            ankiconnect::intervals(self, card_ids).await
        }
    }

    pub async fn existing(&self, ids: &[u64]) -> Result<Vec<u64>, AnkiError> {
        if self.tsunagi() {
            tsunagi::existing(self, ids).await
        } else {
            ankiconnect::existing(self, ids).await
        }
    }

    pub async fn delete(&self, ids: &[u64]) -> Result<(), AnkiError> {
        if self.tsunagi() {
            tsunagi::delete(self, ids).await
        } else {
            ankiconnect::delete(self, ids).await
        }
    }

    pub async fn create_note(&self, note: &NewNote, key: &str) -> Result<CreateOutcome, AnkiError> {
        if self.tsunagi() {
            tsunagi::create_note(self, note, key).await
        } else {
            ankiconnect::create_note(self, note).await
        }
    }

    pub fn can_resend_create(&self) -> bool {
        self.tsunagi()
    }

    pub async fn attach(&self, note_id: u64, attachments: &[Attachment]) -> Result<(), AnkiError> {
        if self.tsunagi() {
            tsunagi::attach(self, note_id, attachments).await
        } else {
            ankiconnect::attach(self, note_id, attachments).await
        }
    }

    pub async fn store_media(
        &self,
        filename: &str,
        base64_data: &str,
    ) -> Result<String, AnkiError> {
        if self.tsunagi() {
            tsunagi::store_media(self, filename, base64_data).await
        } else {
            ankiconnect::store_media(self, filename, base64_data).await
        }
    }

    pub async fn media(&self, filename: &str) -> Result<Option<String>, AnkiError> {
        if self.tsunagi() {
            tsunagi::media(self, filename).await
        } else {
            ankiconnect::media(self, filename).await
        }
    }

    pub async fn open_note(&self, note_id: u64) -> Result<(), AnkiError> {
        self.browse(&format!("nid:{note_id}")).await?;
        if let Ok(notes) = self.notes(&[note_id]).await {
            if let Some(&card) = notes.first().and_then(|n| n.cards.first()) {
                let _ = self.select_card(card).await;
            }
        }
        Ok(())
    }

    pub async fn browse_notes(&self, ids: &[u64]) -> Result<(), AnkiError> {
        let ids = ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
        self.browse(&format!("nid:{ids}")).await
    }

    async fn browse(&self, query: &str) -> Result<(), AnkiError> {
        if self.tsunagi() {
            tsunagi::browse(self, query).await
        } else {
            ankiconnect::browse(self, query).await
        }
    }

    async fn select_card(&self, card_id: u64) -> Result<(), AnkiError> {
        if self.tsunagi() {
            tsunagi::select_card(self, card_id).await
        } else {
            ankiconnect::select_card(self, card_id).await
        }
    }
}

/// `edited:1` is only today, so a `since` under 24 hours ago can still need `edited:2`.
fn edited_search(since: i64, now: i64) -> String {
    format!("edited:{}", (now - since) / 86_400_000 + 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_tsunagi_can_be_asked_twice_for_the_same_note() {
        let anki = |backend| Anki { backend, ..probe(AnkiConnectionSettings::default()) };
        assert!(!anki(Backend::AnkiConnect).can_resend_create());
        assert!(anki(Backend::Tsunagi { version: "1".into() }).can_resend_create());
    }

    #[test]
    fn edited_search_reaches_a_sync_late_yesterday() {
        let hour = 3_600_000;
        assert_eq!(edited_search(0, 10 * hour), "edited:2");
        assert_eq!(edited_search(0, 25 * hour), "edited:3");
    }
}
