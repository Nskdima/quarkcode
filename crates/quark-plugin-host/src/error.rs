use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PluginHostError {
    #[error(transparent)]
    Manifest(#[from] quark_plugin_api::PluginApiError),

    #[error("I/O error for '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("ZIP archive error: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("missing required file '{0}' in .qkcode archive")]
    MissingEntry(String),

    #[error("unsafe path '{0}' in .qkcode archive (zip-slip blocked)")]
    UnsafePath(String),

    #[error("SHA-256 mismatch: expected {expected}, got {actual}")]
    ChecksumMismatch { expected: String, actual: String },

    #[error("plugin '{plugin_id}' lacks required permission '{permission}'")]
    PermissionDenied {
        plugin_id: String,
        permission: &'static str,
    },

    #[error("plugin runtime error: {0}")]
    Runtime(String),
}
