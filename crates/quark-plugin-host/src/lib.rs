//! QuarkCode `.qkcode` package loader and WebAssembly plugin host.

pub mod catalog;
pub mod error;
pub mod package;
pub mod runtime;
#[cfg(feature = "plugins-wasm")]
pub mod wasm_runtime;

pub use catalog::{
    CatalogEntry, CatalogIndex, DEFAULT_CATALOG_URL, fetch_catalog, install_from_catalog,
};
pub use error::PluginHostError;
pub use package::{
    InstalledPlugin, MANIFEST_FILE, compute_sha256, default_plugins_dir, install_qkcode,
    install_qkcode_bytes,
};
pub use runtime::{PluginHost, PluginRuntime, StubRuntime, filter_ui_commands};
#[cfg(feature = "plugins-wasm")]
pub use wasm_runtime::WasmRuntime;
