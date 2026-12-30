use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Persistent user configuration saved at `%LOCALAPPDATA%\QuarkCode\config.toml` (or OS equivalent).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EditorConfig {
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_font_size")]
    pub font_size: f32,
    #[serde(default)]
    pub last_workspace: Option<PathBuf>,
}

fn default_language() -> String {
    "ru".to_string()
}

fn default_theme() -> String {
    "quark-dark".to_string()
}

fn default_font_size() -> f32 {
    14.0
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self {
            language: default_language(),
            theme: default_theme(),
            font_size: default_font_size(),
            last_workspace: None,
        }
    }
}

impl EditorConfig {
    pub fn clamped_font_size(&self) -> f32 {
        self.font_size.clamp(10.0, 32.0)
    }

    pub fn load_from_path(path: &Path) -> Self {
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        let mut cfg: Self = serde_json::from_str(&raw).unwrap_or_default();
        cfg.font_size = cfg.clamped_font_size();
        cfg
    }

    pub fn save_to_path(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(path, json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_roundtrip() {
        let dir = std::env::temp_dir().join(format!("quarkcode_cfg_{}", std::process::id()));
        let file = dir.join("config.json");
        let cfg = EditorConfig {
            language: "en".to_string(),
            theme: "tokyo-night".to_string(),
            font_size: 16.5,
            last_workspace: Some(PathBuf::from("C:/demo")),
        };
        cfg.save_to_path(&file).unwrap();
        let loaded = EditorConfig::load_from_path(&file);
        assert_eq!(loaded, cfg);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
