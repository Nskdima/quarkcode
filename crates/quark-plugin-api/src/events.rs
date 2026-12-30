use quark_core::{Diagnostic, PaletteCommand, Severity, StatusBarItem, TreeItem};
use serde::{Deserialize, Serialize};

/// Declarative UI update emitted by a Wasm plugin and rendered by the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PluginUiCommand {
    RegisterCommand(PaletteCommand),
    SetStatusBarItem(StatusBarItem),
    RemoveStatusBarItem {
        id: String,
    },
    SetDiagnostics {
        uri: String,
        items: Vec<Diagnostic>,
    },
    SetTreeItems {
        view_id: String,
        parent_id: Option<String>,
        items: Vec<TreeItem>,
    },
    Notify {
        severity: Severity,
        message: String,
    },
}

/// LSP server launch spec returned by a plugin (host decides whether to download/run it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginLspSpec {
    pub id: String,
    pub language_ids: Vec<String>,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: Vec<(String, String)>,
    #[serde(default)]
    pub download_url: Option<String>,
}
