use thiserror::Error;

#[derive(Debug, Error)]
pub enum LspError {
    #[error("failed to spawn LSP server '{command}': {source}")]
    Spawn {
        command: String,
        #[source]
        source: std::io::Error,
    },

    #[error("I/O error on LSP stream: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("invalid LSP protocol framing: {0}")]
    Protocol(String),

    #[error("LSP server exited unexpectedly")]
    ServerExited,

    #[error("LSP response channel was dropped")]
    ResponseDropped,

    #[error("LSP RPC error ({code}): {message}")]
    RpcError { code: i64, message: String },
}
