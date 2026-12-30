use std::collections::BTreeMap;
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PluginApiError {
    #[error("failed to parse manifest.toml: {0}")]
    ManifestParse(#[from] toml::de::Error),

    #[error("invalid manifest field '{field}': {reason}")]
    InvalidField { field: &'static str, reason: String },
}

fn default_entry() -> String {
    "plugin.wasm".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_entry")]
    pub entry: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub languages: BTreeMap<String, LanguageContribution>,
    #[serde(default)]
    pub permissions: PluginPermissions,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LanguageContribution {
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub comment_line: Option<String>,
}

/// Least-privilege capability flags requested by a `.qkcode` plugin.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PluginPermissions {
    #[serde(default)]
    pub buffer_read: bool,
    #[serde(default)]
    pub buffer_write: bool,
    #[serde(default)]
    pub register_commands: bool,
    #[serde(default)]
    pub ui_status_bar: bool,
    #[serde(default)]
    pub ui_tree_view: bool,
    #[serde(default)]
    pub provide_lsp: bool,
}

impl PluginManifest {
    pub fn parse_toml(src: &str) -> Result<Self, PluginApiError> {
        let manifest: Self = toml::from_str(src)?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> Result<(), PluginApiError> {
        if self.id.trim().is_empty() {
            return Err(PluginApiError::InvalidField {
                field: "id",
                reason: "must not be empty".to_string(),
            });
        }
        if !self
            .id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        {
            return Err(PluginApiError::InvalidField {
                field: "id",
                reason: "only ASCII alphanumeric, '.', '-', and '_' are allowed".to_string(),
            });
        }
        if self.name.trim().is_empty() {
            return Err(PluginApiError::InvalidField {
                field: "name",
                reason: "must not be empty".to_string(),
            });
        }
        if self.version.trim().is_empty() {
            return Err(PluginApiError::InvalidField {
                field: "version",
                reason: "must not be empty".to_string(),
            });
        }
        if !is_safe_relative_path(&self.entry) {
            return Err(PluginApiError::InvalidField {
                field: "entry",
                reason: format!("unsafe relative path '{}'", self.entry),
            });
        }
        if let Some(icon) = &self.icon
            && !is_safe_relative_path(icon)
        {
            return Err(PluginApiError::InvalidField {
                field: "icon",
                reason: format!("unsafe relative path '{icon}'"),
            });
        }
        Ok(())
    }
}

/// Checks that a path from a manifest or `.qkcode` archive cannot escape the plugin directory.
pub fn is_safe_relative_path(raw: &str) -> bool {
    if raw.is_empty() || raw.contains('\0') {
        return false;
    }
    let normalized = raw.replace('\\', "/");
    if normalized.starts_with('/') {
        return false;
    }
    // Reject Windows drive prefixes like `C:...`
    let bytes = normalized.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return false;
    }
    let path = Path::new(&normalized);
    for comp in path.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_manifest() {
        let src = r#"
id = "org.quarkcode.rust-lsp"
name = "Rust Language Support"
version = "0.1.0"
author = "QuarkCode"
description = "LSP glue for rust-analyzer"

[languages.rust]
extensions = ["rs"]
comment_line = "//"

[permissions]
buffer_read = true
provide_lsp = true
"#;
        let m = PluginManifest::parse_toml(src).unwrap();
        assert_eq!(m.id, "org.quarkcode.rust-lsp");
        assert_eq!(m.entry, "plugin.wasm");
        assert!(m.permissions.buffer_read);
        assert!(m.permissions.provide_lsp);
        assert!(!m.permissions.buffer_write);
    }

    #[test]
    fn rejects_invalid_id_and_path_traversal() {
        let bad_id = r#"
id = "bad id/with spaces"
name = "Bad"
version = "0.1.0"
"#;
        assert!(PluginManifest::parse_toml(bad_id).is_err());

        let traversal = r#"
id = "org.example.evil"
name = "Evil"
version = "0.1.0"
entry = "../outside.wasm"
"#;
        assert!(PluginManifest::parse_toml(traversal).is_err());
        assert!(!is_safe_relative_path("C:\\Windows\\System32\\cmd.exe"));
        assert!(!is_safe_relative_path("/etc/passwd"));
    }
}
