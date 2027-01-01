use serde_json::{Value, json};
use tokio::sync::oneshot;

pub const DEFAULT_MCP_PORT: u16 = 49152;
pub const MCP_PROTOCOL_VERSION: &str = "2025-03-26";

/// Incoming MCP tool call dispatched to the live QuarkCode UI/editor loop.
pub struct McpRequest {
    pub tool_name: String,
    pub arguments: Value,
    pub respond: oneshot::Sender<Result<Value, String>>,
}

/// Returns the JSON-RPC `tools/list` schema for all built-in QuarkCode IDE tools.
pub fn tool_definitions() -> Value {
    json!({
        "tools": [
            {
                "name": "get_workspace_info",
                "description": "Returns the currently opened workspace folder, active file/tab, git branch, and live LSP diagnostic counts.",
                "inputSchema": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            },
            {
                "name": "list_open_tabs",
                "description": "Lists all open tabs in QuarkCode with their title, path, dirty flag, and active status.",
                "inputSchema": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            },
            {
                "name": "read_active_buffer",
                "description": "Reads the live text of the active editor buffer (including unsaved edits in memory). Optionally pass 1-based inclusive start_line and end_line.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "start_line": { "type": "integer", "minimum": 1 },
                        "end_line": { "type": "integer", "minimum": 1 }
                    },
                    "additionalProperties": false
                }
            },
            {
                "name": "edit_active_buffer",
                "description": "Edits the active editor buffer live (updates syntax highlighting, undo stack, and UI immediately). Provide either (target + replacement) OR (start_line + end_line + replacement, 1-based inclusive).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "target": { "type": "string", "description": "Exact substring to replace (first match)." },
                        "start_line": { "type": "integer", "minimum": 1 },
                        "end_line": { "type": "integer", "minimum": 1 },
                        "replacement": { "type": "string" }
                    },
                    "required": ["replacement"],
                    "additionalProperties": false
                }
            },
            {
                "name": "open_file",
                "description": "Opens a file inside the workspace in a QuarkCode tab and optionally jumps the cursor to a 1-based line number.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Relative to workspace root or absolute path inside workspace." },
                        "line": { "type": "integer", "minimum": 1 }
                    },
                    "required": ["path"],
                    "additionalProperties": false
                }
            },
            {
                "name": "save_active_file",
                "description": "Saves the currently active buffer to disk.",
                "inputSchema": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            },
            {
                "name": "read_file",
                "description": "Reads a UTF-8 file inside the opened workspace (with optional 1-based start_line/end_line).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" },
                        "start_line": { "type": "integer", "minimum": 1 },
                        "end_line": { "type": "integer", "minimum": 1 }
                    },
                    "required": ["path"],
                    "additionalProperties": false
                }
            },
            {
                "name": "get_diagnostics",
                "description": "Returns all live LSP errors and warnings currently tracked by QuarkCode.",
                "inputSchema": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            },
            {
                "name": "search_workspace",
                "description": "Searches text across the opened workspace (respecting .gitignore) and returns matching file paths, 1-based line numbers, and snippets.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string" }
                    },
                    "required": ["query"],
                    "additionalProperties": false
                }
            },
            {
                "name": "run_terminal_command",
                "description": "Executes a shell command in the workspace root, shows the output inside QuarkCode's built-in Terminal panel, and returns combined stdout/stderr and success status.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "command": { "type": "string" }
                    },
                    "required": ["command"],
                    "additionalProperties": false
                }
            }
        ]
    })
}

/// Formats a ready-to-paste MCP client configuration JSON snippet for `127.0.0.1:<port>/mcp`.
pub fn client_config_snippet(port: u16) -> String {
    serde_json::to_string_pretty(&json!({
        "mcpServers": {
            "quarkcode": {
                "url": format!("http://127.0.0.1:{port}/mcp")
            }
        }
    }))
    .unwrap_or_default()
}
