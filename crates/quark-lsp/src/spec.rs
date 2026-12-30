use serde::{Deserialize, Serialize};

/// Launch specification for an external native LSP server binary.
///
/// Mirrors the `lsp-server-spec` record in `wit/quarkcode.wit` so Wasm plugins
/// act purely as glue returning specs while the host owns process execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LspServerSpec {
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

impl LspServerSpec {
    pub fn matches_language(&self, language_id: &str) -> bool {
        self.language_ids
            .iter()
            .any(|id| id.eq_ignore_ascii_case(language_id))
    }
}
