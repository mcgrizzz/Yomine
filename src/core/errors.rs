use std::{
    io,
    path::Path,
};

use thiserror::Error;
use tokio::sync::mpsc::error::SendError;
use tokio_tungstenite::tungstenite;

#[derive(Error, Debug)]
pub enum YomineError {
    #[error("I/O error: {0}")]
    Io(Box<std::io::Error>),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Regex error: {0}")]
    Regex(#[from] regex::Error),

    #[error("Reqwest error: {0}")]
    Reqwest(Box<reqwest::Error>),

    #[error("Vibrato error: {0}")]
    Vibrato(Box<vibrato::errors::VibratoError>),

    #[error("WebSocket error: {0}")]
    WebSocket(Box<tungstenite::Error>),

    #[error("WebSocket send error: {0}")]
    WebSocketSend(String),

    #[error("Invalid timestamp format")]
    InvalidTimestamp,

    #[error("index.json must have either 'format' or 'version'")]
    MissingVersion,

    #[error("{0}")]
    UnreadableFile(String),

    #[error("Failed to load unsupported file type: {0}")]
    UnsupportedFileType(String),

    #[error("YomineError: {0}")]
    Custom(String),
}

const ERROR_SHARING_VIOLATION: i32 = 32;
const ERROR_LOCK_VIOLATION: i32 = 33;

impl YomineError {
    pub fn unreadable(path: impl AsRef<Path>, error: io::Error) -> Self {
        let path = path.as_ref();
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
        let in_use = cfg!(windows)
            && matches!(error.raw_os_error(), Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION));
        Self::UnreadableFile(match error.kind() {
            _ if in_use => format!("Another program is using {name}."),
            io::ErrorKind::NotFound => format!("{name} was moved or deleted."),
            io::ErrorKind::PermissionDenied => format!("Yomine isn’t allowed to open {name}."),
            _ => error.to_string(),
        })
    }
}

impl<T> From<SendError<T>> for YomineError {
    fn from(error: SendError<T>) -> Self {
        YomineError::WebSocketSend(error.to_string())
    }
}

impl From<std::io::Error> for YomineError {
    fn from(error: std::io::Error) -> Self {
        YomineError::Io(Box::new(error))
    }
}

impl From<reqwest::Error> for YomineError {
    fn from(error: reqwest::Error) -> Self {
        YomineError::Reqwest(Box::new(error))
    }
}

impl From<vibrato::errors::VibratoError> for YomineError {
    fn from(error: vibrato::errors::VibratoError) -> Self {
        YomineError::Vibrato(Box::new(error))
    }
}

impl From<tungstenite::Error> for YomineError {
    fn from(error: tungstenite::Error) -> Self {
        YomineError::WebSocket(Box::new(error))
    }
}
