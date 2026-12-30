//! QuarkCode external LSP process manager (stdio / JSON-RPC).

pub mod client;
pub mod error;
pub mod manager;
pub mod spec;
pub mod transport;

pub use client::{LspClient, LspEvent};
pub use error::LspError;
pub use manager::LspManager;
pub use spec::LspServerSpec;
