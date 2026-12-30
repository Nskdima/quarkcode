use std::io::Read;
use std::path::{Path, PathBuf};

use quark_plugin_api::PluginPermissions;
use serde::{Deserialize, Serialize};

use crate::{InstalledPlugin, PluginHostError, install_qkcode_bytes};

pub const DEFAULT_CATALOG_URL: &str = "https://nskdima.github.io/quarkplugin/index.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogIndex {
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub plugins: Vec<CatalogEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub repository: String,
    pub download_url: String,
    pub sha256: String,
    #[serde(default)]
    pub min_editor_version: String,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub permissions: PluginPermissions,
}

/// Downloads and parses the remote `index.json` plugin catalog.
pub fn fetch_catalog(url: &str) -> Result<CatalogIndex, PluginHostError> {
    let resp = ureq::get(url)
        .timeout(std::time::Duration::from_secs(15))
        .call()
        .map_err(|e| PluginHostError::Runtime(format!("catalog fetch failed: {e}")))?;
    let index: CatalogIndex = resp
        .into_json()
        .map_err(|e| PluginHostError::Runtime(format!("catalog JSON parse failed: {e}")))?;
    Ok(index)
}

/// Downloads a `.qkcode` archive from `entry.download_url`, verifies its SHA-256
/// against `entry.sha256`, and unpacks it into `plugins_dir`.
pub fn install_from_catalog(
    entry: &CatalogEntry,
    plugins_dir: &Path,
) -> Result<InstalledPlugin, PluginHostError> {
    let resp = ureq::get(&entry.download_url)
        .timeout(std::time::Duration::from_secs(30))
        .call()
        .map_err(|e| PluginHostError::Runtime(format!("download failed: {e}")))?;

    let mut bytes = Vec::new();
    resp.into_reader()
        .take(50 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|source| PluginHostError::Io {
            path: PathBuf::from(&entry.download_url),
            source,
        })?;

    install_qkcode_bytes(&bytes, plugins_dir, Some(&entry.sha256))
}
