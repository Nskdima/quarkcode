use serde::{Deserialize, Serialize};

/// Declarative status-bar item emitted by core or Wasm plugins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusBarItem {
    pub id: String,
    pub text: String,
    pub tooltip: Option<String>,
    pub command_id: Option<String>,
    pub alignment_right: bool,
}

/// Declarative tree-view item emitted by Wasm plugins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeItem {
    pub id: String,
    pub label: String,
    pub description: Option<String>,
    pub command_id: Option<String>,
    pub collapsible: bool,
}
