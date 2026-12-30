use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("I/O error for '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("buffer has no associated file path")]
    NoFilePath,

    #[error("invalid byte range {start}..{end} (buffer len {len})")]
    InvalidByteRange { start: usize, end: usize, len: usize },

    #[error("byte offset {offset} is not on a UTF-8 character boundary")]
    NotCharBoundary { offset: usize },

    #[error("tab {0} not found")]
    TabNotFound(crate::TabId),
}
