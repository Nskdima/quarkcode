//! QuarkCode plugin API contract, `manifest.toml` schema, and declarative UI types.

pub mod events;
pub mod manifest;

pub use events::{PluginLspSpec, PluginUiCommand};
pub use manifest::{
    LanguageContribution, PluginApiError, PluginManifest, PluginPermissions, is_safe_relative_path,
};
