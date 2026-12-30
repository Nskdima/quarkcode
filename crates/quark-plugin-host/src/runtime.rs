use std::collections::HashMap;
use std::path::{Path, PathBuf};

use quark_core::{Buffer, TextChange};
use quark_plugin_api::{PluginLspSpec, PluginPermissions, PluginUiCommand};

use crate::{InstalledPlugin, PluginHostError, default_plugins_dir, install_qkcode};

/// Abstract plugin runtime backend (implemented by `StubRuntime` for fast UI builds,
/// and ready for `wasmtime` Component Model under the `plugins-wasm` feature).
pub trait PluginRuntime: Send {
    fn id(&self) -> &str;
    fn activate(&mut self) -> Result<Vec<PluginUiCommand>, PluginHostError>;
    fn deactivate(&mut self);
    fn provide_lsp_servers(&mut self) -> Vec<PluginLspSpec>;
    fn on_document_open(&mut self, buffer: &Buffer) -> Vec<PluginUiCommand>;
    fn on_document_change(
        &mut self,
        buffer: &Buffer,
        changes: &[TextChange],
    ) -> Vec<PluginUiCommand>;
    fn on_command(
        &mut self,
        command_id: &str,
        active_buffer: Option<&Buffer>,
    ) -> Result<Vec<PluginUiCommand>, PluginHostError>;
}

/// Lightweight no-op runtime used when `plugins-wasm` is disabled.
pub struct StubRuntime {
    plugin_id: String,
}

impl StubRuntime {
    pub fn new(plugin_id: impl Into<String>) -> Self {
        Self {
            plugin_id: plugin_id.into(),
        }
    }
}

impl PluginRuntime for StubRuntime {
    fn id(&self) -> &str {
        &self.plugin_id
    }

    fn activate(&mut self) -> Result<Vec<PluginUiCommand>, PluginHostError> {
        tracing::info!(plugin_id = %self.plugin_id, "activated plugin in stub mode");
        Ok(Vec::new())
    }

    fn deactivate(&mut self) {
        tracing::info!(plugin_id = %self.plugin_id, "deactivated plugin in stub mode");
    }

    fn provide_lsp_servers(&mut self) -> Vec<PluginLspSpec> {
        Vec::new()
    }

    fn on_document_open(&mut self, _buffer: &Buffer) -> Vec<PluginUiCommand> {
        Vec::new()
    }

    fn on_document_change(
        &mut self,
        _buffer: &Buffer,
        _changes: &[TextChange],
    ) -> Vec<PluginUiCommand> {
        Vec::new()
    }

    fn on_command(
        &mut self,
        _command_id: &str,
        _active_buffer: Option<&Buffer>,
    ) -> Result<Vec<PluginUiCommand>, PluginHostError> {
        Ok(Vec::new())
    }
}

/// Enforces manifest capability flags before honoring plugin requests.
pub fn filter_ui_commands(
    plugin_id: &str,
    perms: &PluginPermissions,
    commands: Vec<PluginUiCommand>,
) -> Vec<PluginUiCommand> {
    commands
        .into_iter()
        .filter(|cmd| match cmd {
            PluginUiCommand::RegisterCommand(_) => {
                if !perms.register_commands {
                    tracing::warn!(plugin_id, "blocked RegisterCommand: missing permission");
                }
                perms.register_commands
            }
            PluginUiCommand::SetStatusBarItem(_) | PluginUiCommand::RemoveStatusBarItem { .. } => {
                if !perms.ui_status_bar {
                    tracing::warn!(plugin_id, "blocked StatusBar update: missing permission");
                }
                perms.ui_status_bar
            }
            PluginUiCommand::SetTreeItems { .. } => {
                if !perms.ui_tree_view {
                    tracing::warn!(plugin_id, "blocked TreeView update: missing permission");
                }
                perms.ui_tree_view
            }
            PluginUiCommand::SetDiagnostics { .. } | PluginUiCommand::Notify { .. } => true,
        })
        .collect()
}

/// Host manager for installed `.qkcode` packages and active plugin runtimes.
pub struct PluginHost {
    plugins_dir: PathBuf,
    installed: HashMap<String, InstalledPlugin>,
    runtimes: HashMap<String, Box<dyn PluginRuntime>>,
}

impl PluginHost {
    pub fn new(plugins_dir: PathBuf) -> Self {
        Self {
            plugins_dir,
            installed: HashMap::new(),
            runtimes: HashMap::new(),
        }
    }

    pub fn with_default_dir() -> Option<Self> {
        default_plugins_dir().map(Self::new)
    }

    pub fn plugins_dir(&self) -> &Path {
        &self.plugins_dir
    }

    pub fn installed(&self) -> impl Iterator<Item = &InstalledPlugin> {
        self.installed.values()
    }

    pub fn install_package(
        &mut self,
        archive_path: &Path,
        expected_sha256: Option<&str>,
    ) -> Result<&InstalledPlugin, PluginHostError> {
        let pkg = install_qkcode(archive_path, &self.plugins_dir, expected_sha256)?;
        let id = pkg.manifest.id.clone();
        self.installed.insert(id.clone(), pkg);
        Ok(self.installed.get(&id).expect("just inserted"))
    }

    pub fn register_installed(&mut self, pkg: InstalledPlugin) {
        self.installed.insert(pkg.manifest.id.clone(), pkg);
    }

    /// Scans `plugins_dir/<id>/<version>/` and registers all valid unpacked `.qkcode` plugins.
    pub fn discover_installed(&mut self) -> Vec<String> {
        let mut discovered = Vec::new();
        let Ok(id_entries) = std::fs::read_dir(&self.plugins_dir) else {
            return discovered;
        };

        for id_entry in id_entries.flatten() {
            let id_path = id_entry.path();
            if !id_path.is_dir() {
                continue;
            }
            let Ok(ver_entries) = std::fs::read_dir(&id_path) else {
                continue;
            };
            // Pick latest directory name lexicographically for each plugin id.
            let mut versions: Vec<PathBuf> = ver_entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            versions.sort();
            if let Some(ver_dir) = versions.pop() {
                let manifest_path = ver_dir.join(crate::MANIFEST_FILE);
                let Ok(src) = std::fs::read_to_string(&manifest_path) else {
                    continue;
                };
                let Ok(manifest) = quark_plugin_api::PluginManifest::parse_toml(&src) else {
                    continue;
                };
                let wasm_path = ver_dir.join(&manifest.entry);
                if !wasm_path.is_file() {
                    continue;
                }
                let id = manifest.id.clone();
                self.installed.insert(
                    id.clone(),
                    InstalledPlugin {
                        manifest,
                        root_dir: ver_dir,
                        wasm_path,
                        sha256_hex: String::new(),
                    },
                );
                discovered.push(id);
            }
        }
        discovered
    }

    pub fn load_stub(&mut self, plugin_id: &str) -> Result<Vec<PluginUiCommand>, PluginHostError> {
        let pkg = self
            .installed
            .get(plugin_id)
            .ok_or_else(|| PluginHostError::Runtime(format!("plugin '{plugin_id}' not installed")))?;
        let mut rt = StubRuntime::new(plugin_id);
        let raw = rt.activate()?;
        let filtered = filter_ui_commands(plugin_id, &pkg.manifest.permissions, raw);
        self.runtimes.insert(plugin_id.to_string(), Box::new(rt));
        Ok(filtered)
    }

    /// Loads and activates a plugin using `WasmRuntime` when `plugins-wasm` is enabled,
    /// otherwise falling back to `StubRuntime`. Returns filtered UI commands and LSP specs.
    pub fn load_plugin(
        &mut self,
        plugin_id: &str,
    ) -> Result<(Vec<PluginUiCommand>, Vec<PluginLspSpec>), PluginHostError> {
        let pkg = self
            .installed
            .get(plugin_id)
            .ok_or_else(|| PluginHostError::Runtime(format!("plugin '{plugin_id}' not installed")))?
            .clone();

        #[cfg(feature = "plugins-wasm")]
        let mut rt: Box<dyn PluginRuntime> =
            Box::new(crate::wasm_runtime::WasmRuntime::load(plugin_id, &pkg.wasm_path)?);

        #[cfg(not(feature = "plugins-wasm"))]
        let mut rt: Box<dyn PluginRuntime> = Box::new(StubRuntime::new(plugin_id));

        let raw_ui = rt.activate()?;
        let filtered_ui = filter_ui_commands(plugin_id, &pkg.manifest.permissions, raw_ui);
        let lsp_specs = if pkg.manifest.permissions.provide_lsp {
            rt.provide_lsp_servers()
        } else {
            Vec::new()
        };
        self.runtimes.insert(plugin_id.to_string(), rt);
        Ok((filtered_ui, lsp_specs))
    }

    pub fn is_wasm_enabled() -> bool {
        cfg!(feature = "plugins-wasm")
    }

    pub fn notify_document_open(&mut self, buffer: &Buffer) -> Vec<PluginUiCommand> {
        let mut out = Vec::new();
        for (id, rt) in &mut self.runtimes {
            if let Some(pkg) = self.installed.get(id)
                && pkg.manifest.permissions.buffer_read
            {
                let raw = rt.on_document_open(buffer);
                out.extend(filter_ui_commands(id, &pkg.manifest.permissions, raw));
            }
        }
        out
    }

    pub fn notify_document_change(
        &mut self,
        buffer: &Buffer,
        changes: &[TextChange],
    ) -> Vec<PluginUiCommand> {
        let mut out = Vec::new();
        for (id, rt) in &mut self.runtimes {
            if let Some(pkg) = self.installed.get(id)
                && pkg.manifest.permissions.buffer_read
            {
                let raw = rt.on_document_change(buffer, changes);
                out.extend(filter_ui_commands(id, &pkg.manifest.permissions, raw));
            }
        }
        out
    }

    pub fn dispatch_command(
        &mut self,
        command_id: &str,
        active_buffer: Option<&Buffer>,
    ) -> Option<Result<Vec<PluginUiCommand>, PluginHostError>> {
        let target_id = self
            .runtimes
            .keys()
            .find(|pid| command_id.starts_with(&format!("{pid}.")))
            .cloned()?;
        let pkg = self.installed.get(&target_id)?;
        let rt = self.runtimes.get_mut(&target_id)?;
        match rt.on_command(command_id, active_buffer) {
            Ok(raw) => Some(Ok(filter_ui_commands(
                &target_id,
                &pkg.manifest.permissions,
                raw,
            ))),
            Err(err) => Some(Err(err)),
        }
    }

    pub fn unload(&mut self, plugin_id: &str) {
        if let Some(mut rt) = self.runtimes.remove(plugin_id) {
            rt.deactivate();
        }
    }
}
