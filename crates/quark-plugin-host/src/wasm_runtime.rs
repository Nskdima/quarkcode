//! `wasmtime` Component Model runtime for `.qkcode` plugins.
//!
//! Compiled only when the `plugins-wasm` feature is enabled, keeping default
//! UI builds fast.

use std::path::Path;

use quark_core::{
    Buffer, Diagnostic, PaletteCommand, Point, Range, Severity, StatusBarItem,
    TextChange as CoreTextChange, TreeItem,
};
use quark_plugin_api::{PluginLspSpec, PluginUiCommand};
use wasmtime::component::{Component, Linker, Resource, ResourceTable};
use wasmtime::{Config, Engine, Store};

use crate::{PluginHostError, PluginRuntime};

wasmtime::component::bindgen!({
    path: "../../wit",
    world: "quark-plugin",
    with: {
        "quarkcode:plugin/buffer-api/buffer-handle": HostBuffer,
    },
});

use quarkcode::plugin::buffer_api;
use quarkcode::plugin::host_types;
use quarkcode::plugin::host_ui;

const DEFAULT_CALL_FUEL: u64 = 50_000_000;

pub struct HostBuffer {
    inner: Buffer,
}

pub struct HostState {
    table: ResourceTable,
    pending_ui: Vec<PluginUiCommand>,
}

impl HostState {
    fn new() -> Self {
        Self {
            table: ResourceTable::new(),
            pending_ui: Vec::new(),
        }
    }

    fn drain_ui(&mut self) -> Vec<PluginUiCommand> {
        std::mem::take(&mut self.pending_ui)
    }
}

impl buffer_api::HostBufferHandle for HostState {
    fn id(&mut self, rep: Resource<BufferHandle>) -> u64 {
        self.table
            .get(&rep)
            .map(|b: &HostBuffer| b.inner.id().0)
            .unwrap_or(0)
    }

    fn uri(&mut self, rep: Resource<BufferHandle>) -> String {
        self.table
            .get(&rep)
            .map(|b: &HostBuffer| b.inner.uri())
            .unwrap_or_default()
    }

    fn language_id(&mut self, rep: Resource<BufferHandle>) -> String {
        self.table
            .get(&rep)
            .map(|b: &HostBuffer| b.inner.language_id().to_string())
            .unwrap_or_default()
    }

    fn version(&mut self, rep: Resource<BufferHandle>) -> u64 {
        self.table
            .get(&rep)
            .map(|b: &HostBuffer| b.inner.version())
            .unwrap_or(0)
    }

    fn byte_len(&mut self, rep: Resource<BufferHandle>) -> u64 {
        self.table
            .get(&rep)
            .map(|b: &HostBuffer| b.inner.byte_len() as u64)
            .unwrap_or(0)
    }

    fn line_count(&mut self, rep: Resource<BufferHandle>) -> u32 {
        self.table
            .get(&rep)
            .map(|b: &HostBuffer| b.inner.line_count() as u32)
            .unwrap_or(0)
    }

    fn get_line(&mut self, rep: Resource<BufferHandle>, line: u32) -> Option<String> {
        self.table
            .get(&rep)
            .ok()
            .and_then(|b: &HostBuffer| b.inner.line_without_newline(line as usize))
    }

    fn get_range(
        &mut self,
        rep: Resource<BufferHandle>,
        r: host_types::Range,
    ) -> Option<String> {
        let range = Range::new(
            Point::new(r.start.line, r.start.column),
            Point::new(r.end.line, r.end.column),
        );
        self.table
            .get(&rep)
            .ok()
            .and_then(|b: &HostBuffer| b.inner.range_text(range))
    }

    fn get_byte_slice(
        &mut self,
        rep: Resource<BufferHandle>,
        start: u64,
        end: u64,
    ) -> Option<String> {
        self.table
            .get(&rep)
            .ok()
            .and_then(|b: &HostBuffer| b.inner.byte_slice(start as usize, end as usize))
    }

    fn drop(&mut self, rep: Resource<BufferHandle>) -> wasmtime::Result<()> {
        let _ = self.table.delete(rep)?;
        Ok(())
    }
}

impl buffer_api::Host for HostState {}
impl host_types::Host for HostState {}

impl host_ui::Host for HostState {
    fn register_command(&mut self, cmd: host_types::PaletteCommand) {
        self.pending_ui
            .push(PluginUiCommand::RegisterCommand(PaletteCommand {
                id: cmd.id,
                title: cmd.title,
                category: cmd.category,
            }));
    }

    fn set_status_bar_item(&mut self, item: host_types::StatusBarItem) {
        self.pending_ui
            .push(PluginUiCommand::SetStatusBarItem(StatusBarItem {
                id: item.id,
                text: item.text,
                tooltip: item.tooltip,
                command_id: item.command_id,
                alignment_right: item.alignment_right,
            }));
    }

    fn remove_status_bar_item(&mut self, id: String) {
        self.pending_ui
            .push(PluginUiCommand::RemoveStatusBarItem { id });
    }

    fn set_diagnostics(&mut self, uri: String, items: Vec<host_types::Diagnostic>) {
        let converted = items
            .into_iter()
            .map(|d| Diagnostic {
                uri: d.uri,
                range: Range::new(
                    Point::new(d.range.start.line, d.range.start.column),
                    Point::new(d.range.end.line, d.range.end.column),
                ),
                severity: convert_severity(d.severity),
                message: d.message,
                source: d.source,
            })
            .collect();
        self.pending_ui.push(PluginUiCommand::SetDiagnostics {
            uri,
            items: converted,
        });
    }

    fn set_tree_items(
        &mut self,
        view_id: String,
        parent_id: Option<String>,
        items: Vec<host_types::TreeItem>,
    ) {
        let converted = items
            .into_iter()
            .map(|it| TreeItem {
                id: it.id,
                label: it.label,
                description: it.description,
                command_id: it.command_id,
                collapsible: it.collapsible,
            })
            .collect();
        self.pending_ui.push(PluginUiCommand::SetTreeItems {
            view_id,
            parent_id,
            items: converted,
        });
    }

    fn notify(&mut self, severity: host_types::Severity, message: String) {
        self.pending_ui.push(PluginUiCommand::Notify {
            severity: convert_severity(severity),
            message,
        });
    }
}

fn convert_severity(sev: host_types::Severity) -> Severity {
    match sev {
        host_types::Severity::Info => Severity::Info,
        host_types::Severity::Warning => Severity::Warning,
        host_types::Severity::Error => Severity::Error,
    }
}

/// Live `wasmtime` Component Model instance running a single `.qkcode` plugin.
pub struct WasmRuntime {
    plugin_id: String,
    store: Store<HostState>,
    bindings: QuarkPlugin,
}

impl WasmRuntime {
    pub fn load(plugin_id: impl Into<String>, wasm_path: &Path) -> Result<Self, PluginHostError> {
        let plugin_id = plugin_id.into();
        let mut config = Config::new();
        config.wasm_component_model(true);
        config.consume_fuel(true);

        let engine = Engine::new(&config)
            .map_err(|e| PluginHostError::Runtime(format!("wasmtime engine init: {e}")))?;
        let component = Component::from_file(&engine, wasm_path)
            .map_err(|e| PluginHostError::Runtime(format!("load component '{}': {e}", wasm_path.display())))?;

        let mut linker = Linker::new(&engine);
        QuarkPlugin::add_to_linker(&mut linker, |state: &mut HostState| state)
            .map_err(|e| PluginHostError::Runtime(format!("link host imports: {e}")))?;

        let mut store = Store::new(&engine, HostState::new());
        store
            .set_fuel(DEFAULT_CALL_FUEL)
            .map_err(|e| PluginHostError::Runtime(format!("set fuel: {e}")))?;

        let bindings = QuarkPlugin::instantiate(&mut store, &component, &linker)
            .map_err(|e| PluginHostError::Runtime(format!("instantiate plugin '{plugin_id}': {e}")))?;

        Ok(Self {
            plugin_id,
            store,
            bindings,
        })
    }

    fn refill_fuel(&mut self) {
        let _ = self.store.set_fuel(DEFAULT_CALL_FUEL);
    }

    fn push_buffer(&mut self, buffer: &Buffer) -> Result<Resource<BufferHandle>, PluginHostError> {
        // `ropey::Rope::clone` is O(1) Arc-backed structural sharing (no full text copy).
        self.store
            .data_mut()
            .table
            .push(HostBuffer {
                inner: buffer.clone(),
            })
            .map_err(|e| PluginHostError::Runtime(format!("push buffer handle: {e}")))
    }

    fn drop_buffer(&mut self, res: Resource<BufferHandle>) {
        let _ = self.store.data_mut().table.delete(res);
    }
}

impl PluginRuntime for WasmRuntime {
    fn id(&self) -> &str {
        &self.plugin_id
    }

    fn activate(&mut self) -> Result<Vec<PluginUiCommand>, PluginHostError> {
        self.refill_fuel();
        let res = self
            .bindings
            .call_activate(&mut self.store)
            .map_err(|e| PluginHostError::Runtime(format!("activate trap: {e}")))?;
        if let Err(msg) = res {
            return Err(PluginHostError::Runtime(msg));
        }
        Ok(self.store.data_mut().drain_ui())
    }

    fn deactivate(&mut self) {
        self.refill_fuel();
        if let Err(err) = self.bindings.call_deactivate(&mut self.store) {
            tracing::warn!(plugin_id = %self.plugin_id, %err, "deactivate trapped");
        }
    }

    fn provide_lsp_servers(&mut self) -> Vec<PluginLspSpec> {
        self.refill_fuel();
        match self.bindings.call_provide_lsp_servers(&mut self.store) {
            Ok(specs) => specs
                .into_iter()
                .map(|s| PluginLspSpec {
                    id: s.id,
                    language_ids: s.language_ids,
                    command: s.command,
                    args: s.args,
                    env: s.env,
                    download_url: s.download_url,
                })
                .collect(),
            Err(err) => {
                tracing::warn!(plugin_id = %self.plugin_id, %err, "provide_lsp_servers trapped");
                Vec::new()
            }
        }
    }

    fn on_document_open(&mut self, buffer: &Buffer) -> Vec<PluginUiCommand> {
        self.refill_fuel();
        let Ok(res) = self.push_buffer(buffer) else {
            return Vec::new();
        };
        let borrow = Resource::new_borrow(res.rep());
        if let Err(err) = self
            .bindings
            .call_on_document_open(&mut self.store, borrow)
        {
            tracing::warn!(plugin_id = %self.plugin_id, %err, "on_document_open trapped");
        }
        self.drop_buffer(res);
        self.store.data_mut().drain_ui()
    }

    fn on_document_change(
        &mut self,
        buffer: &Buffer,
        changes: &[CoreTextChange],
    ) -> Vec<PluginUiCommand> {
        self.refill_fuel();
        let Ok(res) = self.push_buffer(buffer) else {
            return Vec::new();
        };
        let borrow = Resource::new_borrow(res.rep());
        let wit_changes: Vec<host_types::TextChange> = changes
            .iter()
            .map(|c| host_types::TextChange {
                start_byte: c.start_byte,
                end_byte: c.end_byte,
                start_point: host_types::Point {
                    line: c.start_point.line,
                    column: c.start_point.column,
                },
                end_point: host_types::Point {
                    line: c.end_point.line,
                    column: c.end_point.column,
                },
                new_text_len: c.new_text_len,
            })
            .collect();
        if let Err(err) =
            self.bindings
                .call_on_document_change(&mut self.store, borrow, &wit_changes)
        {
            tracing::warn!(plugin_id = %self.plugin_id, %err, "on_document_change trapped");
        }
        self.drop_buffer(res);
        self.store.data_mut().drain_ui()
    }

    fn on_command(
        &mut self,
        command_id: &str,
        active_buffer: Option<&Buffer>,
    ) -> Result<Vec<PluginUiCommand>, PluginHostError> {
        self.refill_fuel();
        let pushed = match active_buffer {
            Some(buf) => Some(self.push_buffer(buf)?),
            None => None,
        };
        let borrow = pushed.as_ref().map(|r| Resource::new_borrow(r.rep()));
        let res = self
            .bindings
            .call_on_command(&mut self.store, command_id, borrow)
            .map_err(|e| PluginHostError::Runtime(format!("on_command trap: {e}")))?;
        if let Some(r) = pushed {
            self.drop_buffer(r);
        }
        if let Err(msg) = res {
            return Err(PluginHostError::Runtime(msg));
        }
        Ok(self.store.data_mut().drain_ui())
    }
}
