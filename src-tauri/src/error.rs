use serde::{Serialize, Serializer};

/// Errors returned to the frontend. Serialized as a plain string so the
/// TypeScript side can show it directly.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("could not reach the model backend: {0}")]
    Http(#[from] reqwest::Error),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    IncompleteOutput(String),
    #[error("{0}")]
    OutputLimit(String),
    #[error("{0}")]
    ToolProtocol(String),
    #[error("{0}")]
    Other(String),
}

pub type AppResult<T> = Result<T, AppError>;

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&readable(self.to_string()))
    }
}

/// What the window says when the disk is full, whatever ran into it. The path
/// and the error number help nobody; what to do about it does.
const DISK_FULL: &str = "Your Mac's disk is full, so Outrein couldn't save what it needs. Free some space, then try again.";

fn readable(message: String) -> String {
    // The system's own error, and SQLite's.
    let full = ["(os error 28)", "database or disk is full"];
    if full.iter().any(|f| message.contains(f)) {
        DISK_FULL.into()
    } else {
        message
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_disk_is_said_in_plain_words() {
        let shown = |e: AppError| serde_json::to_value(e).unwrap();
        let full = std::io::Error::from_raw_os_error(28);
        let made = AppError::Other(format!("could not create /Users/x/scratch/1: {full}"));
        assert_eq!(shown(made), DISK_FULL);
        assert_eq!(shown(AppError::Io(full)), DISK_FULL);
        let db = rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_FULL),
            Some("database or disk is full".into()),
        );
        assert_eq!(shown(AppError::Db(db)), DISK_FULL);
        assert_eq!(
            shown(AppError::Other("No such chat.".into())),
            "No such chat."
        );
    }
}
