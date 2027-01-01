//! Built-in localhost HTTP MCP (Model Context Protocol) server for QuarkCode.
//!
//! Allows external AI coding agents (Claude Code, Antigravity, Gemini CLI, etc.)
//! to inspect and edit live QuarkCode buffers, read LSP diagnostics, and run
//! terminal commands inside the running editor.

pub mod error;
pub mod protocol;
pub mod server;

pub use error::McpError;
pub use protocol::{
    DEFAULT_MCP_PORT, MCP_PROTOCOL_VERSION, McpRequest, client_config_snippet, tool_definitions,
};
pub use server::{McpServerHandle, start_server};
