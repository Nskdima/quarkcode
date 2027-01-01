use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use iced::keyboard::{
    self, Key, Modifiers,
    key::{Code, Named, Physical},
};
use iced::widget::{
    Canvas, button, column, container, horizontal_rule, mouse_area, row, scrollable, stack, text,
    text_input, vertical_rule,
};
use iced::{
    Alignment, Border, Element, Event, Length, Shadow, Subscription, Task, Theme as IcedTheme,
    Vector, clipboard, event, time,
};
use quark_core::{
    Buffer, CommandRegistry, Cursor, DiagnosticStore, DocumentId, EditRecord, EditorConfig,
    FileNode, PaletteCommand, Point, Severity, StatusBarItem, TabId, TabManager, Theme, UndoStack,
    Workspace,
};
use quark_lsp::{LspClient, LspEvent, LspServerSpec};
use quark_mcp::{McpRequest, McpServerHandle, client_config_snippet};
use quark_plugin_api::{PluginLspSpec, PluginUiCommand};
use quark_plugin_host::{
    CatalogEntry, DEFAULT_CATALOG_URL, PluginHost, default_plugins_dir, fetch_catalog,
    install_from_catalog,
};
use quark_syntax::{LanguageRegistry, SyntaxDocument};
use tokio::sync::mpsc;

use crate::colors::{to_iced, to_iced_alpha};
use crate::editor_view::EditorView;
use crate::git_status::{GitSnapshot, query_git_snapshot};
use crate::i18n::{Strings, UiLang};
use crate::runner::{RunOutput, build_run_command, run_shell_command};
use crate::text_utils::{
    file_badge, find_all_matches, next_char_boundary, next_word_boundary, prev_char_boundary,
    prev_word_boundary, word_range_at,
};

struct OpenDoc {
    buffer: Buffer,
    syntax: Option<SyntaxDocument>,
    cursor: Cursor,
    undo: UndoStack,
}

const PALETTE_INPUT_ID: &str = "quark-palette-input";
const FIND_INPUT_ID: &str = "quark-find-input";
const GOTO_INPUT_ID: &str = "quark-goto-input";
const TERMINAL_INPUT_ID: &str = "quark-terminal-input";
const QUICK_OPEN_INPUT_ID: &str = "quark-quick-open-input";
const PROJECT_SEARCH_INPUT_ID: &str = "quark-project-search-input";
const NEW_ENTRY_INPUT_ID: &str = "quark-new-entry-input";
const DEFAULT_VIEWPORT_ROWS: f32 = 28.0;

fn config_file_path() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("QuarkCode").join("config.json"))
}

#[derive(Clone)]
pub struct McpStartResult(
    Arc<Mutex<Option<(McpServerHandle, mpsc::UnboundedReceiver<McpRequest>)>>>,
);

impl std::fmt::Debug for McpStartResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("McpStartResult")
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    OpenFolderDialog,
    OpenFileDialog,
    OpenPath(PathBuf),
    ToggleFolder(PathBuf),
    ActivateTab(TabId),
    CloseTab(TabId),
    SaveActive,
    SaveActiveAs,
    ToggleSidebar,
    TogglePalette,
    PaletteQueryChanged(String),
    RunCommand(String),
    ToggleFind,
    FindQueryChanged(String),
    FindNext,
    FindPrev,
    CloseFind,
    TogglePlugins,
    InstallPluginDialog,
    UnloadPlugin(String),
    ShowPluginsCatalog(bool),
    LoadCatalog,
    CatalogLoaded(Result<Vec<CatalogEntry>, String>),
    InstallCatalogEntry(CatalogEntry),
    CatalogInstalled(Result<quark_plugin_host::InstalledPlugin, String>),
    ToggleSettings,
    SetLanguage(UiLang),
    SetTheme(String),
    SetFontSize(f32),
    ToggleGotoLine,
    GotoQueryChanged(String),
    GotoSubmit,
    ToggleProblems,
    JumpToDiagnostic {
        uri: String,
        line: u32,
        column: u32,
    },
    ToggleTerminal,
    TerminalInputChanged(String),
    TerminalSubmit,
    TerminalClear,
    RunActiveFile,
    CommandFinished(RunOutput),
    ToggleQuickOpen,
    QuickOpenQueryChanged(String),
    ToggleProjectSearch,
    ProjectSearchQueryChanged(String),
    ProjectSearchSubmit,
    JumpToProjectMatch {
        path: PathBuf,
        line: u32,
    },
    StartNewFile,
    StartNewFolder,
    NewEntryInputChanged(String),
    NewEntrySubmit,
    CancelNewEntry,
    ConfirmCloseSave(TabId),
    ConfirmCloseDiscard(TabId),
    ConfirmCloseCancel,
    GitUpdated(GitSnapshot),
    ToggleMcp,
    StartMcp,
    McpStarted(Result<McpStartResult, String>),
    PollMcp,
    CopyMcpConfig,
    EditorClick {
        point: Point,
        click_count: u8,
        extend: bool,
    },
    EditorDrag {
        point: Point,
        scroll_delta: f32,
    },
    EditorScroll(f32),
    EditorScrollTo(f32),
    ClipboardPasted(Option<String>),
    CaretBlink,
    EventOccurred(Event),
}

pub struct QuarkApp {
    theme_id: String,
    theme: Theme,
    registry: LanguageRegistry,
    workspace: Option<Workspace>,
    expanded_dirs: HashSet<PathBuf>,
    tabs: TabManager,
    docs: HashMap<DocumentId, OpenDoc>,
    commands: CommandRegistry,
    diagnostics: DiagnosticStore,
    plugin_status_items: Vec<StatusBarItem>,
    scroll_line: f32,
    sidebar_visible: bool,
    palette_open: bool,
    palette_query: String,
    palette_selected: usize,
    find_open: bool,
    find_query: String,
    find_matches: Vec<(usize, usize)>,
    find_active_idx: Option<usize>,
    plugins_open: bool,
    plugins_show_catalog: bool,
    catalog_loading: bool,
    catalog_error: Option<String>,
    catalog_entries: Vec<CatalogEntry>,
    settings_open: bool,
    goto_open: bool,
    goto_query: String,
    problems_open: bool,
    terminal_open: bool,
    terminal_focused: bool,
    terminal_input: String,
    terminal_log: String,
    terminal_running: bool,
    quick_open: bool,
    quick_open_query: String,
    quick_open_files: Vec<PathBuf>,
    project_search_open: bool,
    project_search_query: String,
    project_search_results: Vec<(PathBuf, u32, String)>,
    new_entry_mode: Option<bool>, // Some(true)=dir, Some(false)=file
    new_entry_name: String,
    pending_close_tab: Option<TabId>,
    git: GitSnapshot,
    font_size: f32,
    lang: UiLang,
    plugin_host: Option<PluginHost>,
    lsp_specs: Vec<LspServerSpec>,
    lsp_clients: HashMap<String, LspClient>,
    lsp_receivers: Vec<mpsc::UnboundedReceiver<LspEvent>>,
    mcp_enabled: bool,
    mcp_port: u16,
    mcp_handle: Option<McpServerHandle>,
    mcp_rx: Option<mpsc::UnboundedReceiver<McpRequest>>,
    caret_visible: bool,
    shift_held: bool,
    status_notice: Option<String>,
}

impl QuarkApp {
    pub fn new(initial_path: Option<PathBuf>) -> (Self, Task<Message>) {
        let cfg = config_file_path()
            .map(|p| EditorConfig::load_from_path(&p))
            .unwrap_or_default();
        let lang = if cfg.language.eq_ignore_ascii_case("en") {
            UiLang::En
        } else {
            UiLang::Ru
        };
        let mut commands = CommandRegistry::new();
        register_builtin_commands(&mut commands, lang);

        let mut app = Self {
            theme_id: cfg.theme.clone(),
            theme: Theme::by_id(&cfg.theme),
            registry: LanguageRegistry::default(),
            workspace: None,
            expanded_dirs: HashSet::new(),
            tabs: TabManager::new(),
            docs: HashMap::new(),
            commands,
            diagnostics: DiagnosticStore::new(),
            plugin_status_items: Vec::new(),
            scroll_line: 0.0,
            sidebar_visible: true,
            palette_open: false,
            palette_query: String::new(),
            palette_selected: 0,
            find_open: false,
            find_query: String::new(),
            find_matches: Vec::new(),
            find_active_idx: None,
            plugins_open: false,
            plugins_show_catalog: false,
            catalog_loading: false,
            catalog_error: None,
            catalog_entries: Vec::new(),
            settings_open: false,
            goto_open: false,
            goto_query: String::new(),
            problems_open: false,
            terminal_open: false,
            terminal_focused: false,
            terminal_input: String::new(),
            terminal_log: String::new(),
            terminal_running: false,
            quick_open: false,
            quick_open_query: String::new(),
            quick_open_files: Vec::new(),
            project_search_open: false,
            project_search_query: String::new(),
            project_search_results: Vec::new(),
            new_entry_mode: None,
            new_entry_name: String::new(),
            pending_close_tab: None,
            git: GitSnapshot::default(),
            font_size: cfg.clamped_font_size(),
            lang,
            plugin_host: PluginHost::with_default_dir(),
            lsp_specs: Vec::new(),
            lsp_clients: HashMap::new(),
            lsp_receivers: Vec::new(),
            mcp_enabled: cfg.mcp_enabled,
            mcp_port: cfg.mcp_port,
            mcp_handle: None,
            mcp_rx: None,
            caret_visible: true,
            shift_held: false,
            status_notice: None,
        };

        if let Some(path) = initial_path {
            if path.is_dir() {
                app.open_workspace(path);
            } else if path.is_file() {
                app.open_file(path);
            }
        } else {
            if let Some(last_ws) = cfg.last_workspace
                && last_ws.is_dir()
            {
                app.workspace = Some(Workspace::open(last_ws));
            }
            let doc_id = DocumentId::next();
            let welcome = "\
// Добро пожаловать в QuarkCode!
// Быстрый нативный редактор кода на Rust (iced + wgpu + tree-sitter).
//
// Горячие клавиши (работают в EN и RU раскладке):
//   Ctrl+O          — открыть файл
//   Ctrl+Shift+O    — открыть папку
//   Ctrl+S          — сохранить
//   Ctrl+F          — поиск по файлу
//   Ctrl+P / +Sh+P  — палитра команд
//   Ctrl+A / C / X / V — выделить / копировать / вырезать / вставить
//   Ctrl+Z / Y      — отменить / повторить (по словам)
//   Ctrl+Left/Right — переход по словам
//   Ctrl+B          — показать/скрыть проводник

fn main() {
    let greeting = \"Привет, QuarkCode!\";
    println!(\"{greeting}\");
}
";
            let buffer = Buffer::from_str(doc_id, welcome, "rust");
            let syntax = SyntaxDocument::new(&app.registry, "rust")
                .ok()
                .and_then(|mut s| {
                    s.parse_full(&buffer).ok()?;
                    Some(s)
                });
            app.tabs.open_or_focus(doc_id, "welcome.rs", None);
            app.docs.insert(
                doc_id,
                OpenDoc {
                    buffer,
                    syntax,
                    cursor: Cursor::new(Point::new(14, 0)),
                    undo: UndoStack::new(500),
                },
            );
        }

        // Auto-load previously installed .qkcode plugins from cache dir.
        let discovered: Vec<String> = app
            .plugin_host
            .as_mut()
            .map(|h| h.discover_installed())
            .unwrap_or_default();
        for pid in discovered {
            let loaded = app.plugin_host.as_mut().and_then(|h| h.load_plugin(&pid).ok());
            if let Some((ui_cmds, lsp_specs)) = loaded {
                app.apply_plugin_ui(ui_cmds);
                app.register_plugin_lsp_specs(lsp_specs);
            }
        }

        if let Some(root) = app.workspace.as_ref().map(|ws| ws.root().to_path_buf()) {
            app.git = query_git_snapshot(&root);
        }

        let init_task = if app.mcp_enabled {
            Task::done(Message::StartMcp)
        } else {
            Task::none()
        };

        (app, init_task)
    }

    pub fn title(&self) -> String {
        match self.tabs.active_tab() {
            Some(tab) => {
                let dirty = if tab.dirty { "● " } else { "" };
                format!("{dirty}{} — QuarkCode", tab.title)
            }
            None => "QuarkCode".to_string(),
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            event::listen().map(Message::EventOccurred),
            time::every(Duration::from_millis(530)).map(|_| Message::CaretBlink),
        ];
        if self.mcp_rx.is_some() {
            subs.push(time::every(Duration::from_millis(50)).map(|_| Message::PollMcp));
        }
        Subscription::batch(subs)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::OpenFolderDialog => {
                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                    self.open_workspace(folder);
                }
            }
            Message::OpenFileDialog => {
                if let Some(file) = rfd::FileDialog::new().pick_file() {
                    self.open_file(file);
                }
            }
            Message::OpenPath(path) => {
                if path.is_dir() {
                    self.open_workspace(path);
                } else {
                    self.open_file(path);
                }
            }
            Message::ToggleFolder(path) => {
                if !self.expanded_dirs.remove(&path) {
                    self.expanded_dirs.insert(path);
                }
            }
            Message::ActivateTab(id) => {
                if self.tabs.activate(id).is_ok() {
                    self.scroll_line = 0.0;
                    self.refresh_find_matches();
                    self.reset_caret_blink();
                }
            }
            Message::CloseTab(id) => {
                let is_dirty = self
                    .tabs
                    .tabs()
                    .iter()
                    .find(|t| t.id == id)
                    .map(|t| t.dirty)
                    .unwrap_or(false);
                if is_dirty {
                    self.pending_close_tab = Some(id);
                } else if let Ok(tab) = self.tabs.close(id) {
                    self.docs.remove(&tab.document_id);
                    self.refresh_find_matches();
                }
            }
            Message::ConfirmCloseSave(id) => {
                self.pending_close_tab = None;
                let _ = self.tabs.activate(id);
                self.save_active_doc(false);
                if let Ok(tab) = self.tabs.close(id) {
                    self.docs.remove(&tab.document_id);
                    self.refresh_find_matches();
                }
            }
            Message::ConfirmCloseDiscard(id) => {
                self.pending_close_tab = None;
                if let Ok(tab) = self.tabs.close(id) {
                    self.docs.remove(&tab.document_id);
                    self.refresh_find_matches();
                }
            }
            Message::ConfirmCloseCancel => {
                self.pending_close_tab = None;
            }
            Message::GitUpdated(snap) => {
                self.git = snap;
            }
            Message::ToggleMcp => {
                let s = Strings::new(self.lang);
                if self.mcp_handle.is_some() {
                    self.mcp_handle = None;
                    self.mcp_rx = None;
                    self.mcp_enabled = false;
                    self.save_config();
                    self.status_notice = Some(s.mcp_stopped_notice().to_string());
                } else {
                    self.mcp_enabled = true;
                    self.save_config();
                    return Task::done(Message::StartMcp);
                }
            }
            Message::StartMcp => {
                if self.mcp_handle.is_some() {
                    return Task::none();
                }
                let port = self.mcp_port;
                return Task::perform(
                    async move {
                        quark_mcp::start_server(port)
                            .await
                            .map(|pair| McpStartResult(Arc::new(Mutex::new(Some(pair)))))
                            .map_err(|e| e.to_string())
                    },
                    Message::McpStarted,
                );
            }
            Message::McpStarted(res) => match res {
                Ok(payload) => {
                    if let Some((handle, rx)) =
                        payload.0.lock().ok().and_then(|mut g| g.take())
                    {
                        let url = handle.url();
                        self.mcp_port = handle.port();
                        self.mcp_handle = Some(handle);
                        self.mcp_rx = Some(rx);
                        let s = Strings::new(self.lang);
                        self.status_notice =
                            Some(format!("{}: {url}", s.mcp_started_notice()));
                    }
                }
                Err(err) => {
                    self.mcp_enabled = false;
                    self.save_config();
                    self.status_notice = Some(err);
                }
            },
            Message::PollMcp => {
                let mut pending = Vec::new();
                if let Some(rx) = self.mcp_rx.as_mut() {
                    while let Ok(req) = rx.try_recv() {
                        pending.push(req);
                    }
                }
                let mut tasks = Vec::new();
                for req in pending {
                    if let Some(task) = self.handle_mcp_request(req) {
                        tasks.push(task);
                    }
                }
                if !tasks.is_empty() {
                    return Task::batch(tasks);
                }
            }
            Message::CopyMcpConfig => {
                let s = Strings::new(self.lang);
                self.status_notice = Some(s.mcp_copied_notice().to_string());
                return clipboard::write(client_config_snippet(self.mcp_port));
            }
            Message::ToggleQuickOpen => {
                self.quick_open = !self.quick_open;
                self.quick_open_query.clear();
                if self.quick_open {
                    self.palette_open = false;
                    self.project_search_open = false;
                    self.quick_open_files = self.collect_workspace_files();
                    return text_input::focus(text_input::Id::new(QUICK_OPEN_INPUT_ID));
                }
            }
            Message::QuickOpenQueryChanged(q) => {
                self.quick_open_query = q;
            }
            Message::ToggleProjectSearch => {
                self.project_search_open = !self.project_search_open;
                if self.project_search_open {
                    self.palette_open = false;
                    self.quick_open = false;
                    return text_input::focus(text_input::Id::new(PROJECT_SEARCH_INPUT_ID));
                }
            }
            Message::ProjectSearchQueryChanged(q) => {
                self.project_search_query = q;
            }
            Message::ProjectSearchSubmit => {
                self.project_search_results = self.search_workspace(&self.project_search_query);
            }
            Message::JumpToProjectMatch { path, line } => {
                self.project_search_open = false;
                self.open_file(path);
                if let Some(doc) = self.active_doc_mut() {
                    let max = doc.buffer.line_count().saturating_sub(1) as u32;
                    doc.cursor = Cursor::new(Point::new(line.min(max), 0));
                }
                self.ensure_cursor_visible();
                self.reset_caret_blink();
            }
            Message::StartNewFile => {
                self.new_entry_mode = Some(false);
                self.new_entry_name.clear();
                return text_input::focus(text_input::Id::new(NEW_ENTRY_INPUT_ID));
            }
            Message::StartNewFolder => {
                self.new_entry_mode = Some(true);
                self.new_entry_name.clear();
                return text_input::focus(text_input::Id::new(NEW_ENTRY_INPUT_ID));
            }
            Message::NewEntryInputChanged(v) => {
                self.new_entry_name = v;
            }
            Message::NewEntrySubmit => {
                if let (Some(is_dir), Some(ws)) = (self.new_entry_mode, self.workspace.as_mut()) {
                    let name = self.new_entry_name.trim();
                    if !name.is_empty() {
                        let target = ws.root().join(name);
                        let res = if is_dir {
                            std::fs::create_dir_all(&target)
                        } else {
                            if let Some(p) = target.parent() {
                                let _ = std::fs::create_dir_all(p);
                            }
                            std::fs::write(&target, "")
                        };
                        match res {
                            Ok(()) => {
                                ws.refresh();
                                if !is_dir {
                                    self.open_file(target);
                                }
                            }
                            Err(err) => {
                                self.status_notice = Some(format!("Create error: {err}"));
                            }
                        }
                    }
                }
                self.new_entry_mode = None;
                self.new_entry_name.clear();
            }
            Message::CancelNewEntry => {
                self.new_entry_mode = None;
                self.new_entry_name.clear();
            }
            Message::SaveActive => {
                self.save_active_doc(false);
                return self.refresh_git_async();
            }
            Message::SaveActiveAs => {
                self.save_active_doc(true);
                return self.refresh_git_async();
            }
            Message::ToggleSidebar => self.sidebar_visible = !self.sidebar_visible,
            Message::TogglePalette => {
                self.palette_open = !self.palette_open;
                self.palette_query.clear();
                self.palette_selected = 0;
                if self.palette_open {
                    self.find_open = false;
                    self.plugins_open = false;
                    self.settings_open = false;
                    return text_input::focus(text_input::Id::new(PALETTE_INPUT_ID));
                }
            }
            Message::PaletteQueryChanged(q) => {
                self.palette_query = q;
                self.palette_selected = 0;
            }
            Message::RunCommand(cmd_id) => {
                self.palette_open = false;
                self.palette_query.clear();
                self.palette_selected = 0;
                return self.execute_command(&cmd_id);
            }
            Message::ToggleFind => {
                self.find_open = !self.find_open;
                if self.pending_close_tab.is_some() {
                self.pending_close_tab = None;
                return Task::none();
            }
            if self.quick_open {
                self.quick_open = false;
                return Task::none();
            }
            if self.project_search_open {
                self.project_search_open = false;
                return Task::none();
            }
            if self.new_entry_mode.is_some() {
                self.new_entry_mode = None;
                self.new_entry_name.clear();
                return Task::none();
            }
            if self.goto_open {
                self.goto_open = false;
                self.goto_query.clear();
                return Task::none();
            }
            if self.find_open {
                    self.palette_open = false;
                    self.plugins_open = false;
                    self.settings_open = false;
                    self.refresh_find_matches();
                    return text_input::focus(text_input::Id::new(FIND_INPUT_ID));
                } else {
                    self.find_matches.clear();
                    self.find_active_idx = None;
                }
            }
            Message::FindQueryChanged(q) => {
                self.find_query = q;
                self.refresh_find_matches();
                self.jump_to_active_match();
            }
            Message::FindNext => self.step_find_match(true),
            Message::FindPrev => self.step_find_match(false),
            Message::CloseFind => {
                self.find_open = false;
                self.find_matches.clear();
                self.find_active_idx = None;
            }
            Message::TogglePlugins => {
                self.plugins_open = !self.plugins_open;
                if self.plugins_open {
                    self.settings_open = false;
                    self.palette_open = false;
                }
            }
            Message::InstallPluginDialog => {
                let s = Strings::new(self.lang);
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("QuarkCode Plugin", &["qkcode"])
                    .pick_file()
                {
                    let install_res = self.plugin_host.as_mut().map(|host| {
                        let pkg = host.install_package(&path, None)?;
                        let id = pkg.manifest.id.clone();
                        let name = pkg.manifest.name.clone();
                        let (ui_cmds, lsp_specs) = host.load_plugin(&id)?;
                        Ok::<_, quark_plugin_host::PluginHostError>((name, ui_cmds, lsp_specs))
                    });
                    if let Some(res) = install_res {
                        match res {
                            Ok((name, ui_cmds, lsp_specs)) => {
                                self.apply_plugin_ui(ui_cmds);
                                self.register_plugin_lsp_specs(lsp_specs);
                                let mode = if PluginHost::is_wasm_enabled() {
                                    "Wasm"
                                } else {
                                    "stub"
                                };
                                self.status_notice =
                                    Some(format!("{} ({mode}): {name}", s.plugins_installed_ok()));
                            }
                            Err(err) => {
                                self.status_notice =
                                    Some(format!("{}: {err}", s.plugins_install_err()));
                            }
                        }
                    }
                }
            }
            Message::UnloadPlugin(id) => {
                if let Some(host) = self.plugin_host.as_mut() {
                    host.unload(&id);
                }
                self.commands.remove_with_prefix(&format!("{id}."));
            }
            Message::ShowPluginsCatalog(show) => {
                self.plugins_show_catalog = show;
                if show && self.catalog_entries.is_empty() && !self.catalog_loading {
                    return self.start_load_catalog();
                }
            }
            Message::LoadCatalog => {
                self.plugins_show_catalog = true;
                return self.start_load_catalog();
            }
            Message::CatalogLoaded(res) => {
                self.catalog_loading = false;
                match res {
                    Ok(entries) => {
                        self.catalog_entries = entries;
                        self.catalog_error = None;
                        self.status_notice = None;
                    }
                    Err(err) => {
                        self.catalog_error = Some(err.clone());
                        self.status_notice = Some(err);
                    }
                }
            }
            Message::InstallCatalogEntry(entry) => {
                let Some(dir) = default_plugins_dir() else {
                    return Task::none();
                };
                self.status_notice = Some(format!("Downloading {}...", entry.name));
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || install_from_catalog(&entry, &dir))
                            .await
                            .map_err(|e| e.to_string())?
                            .map_err(|e| e.to_string())
                    },
                    Message::CatalogInstalled,
                );
            }
            Message::CatalogInstalled(res) => {
                let s = Strings::new(self.lang);
                match res {
                    Ok(pkg) => {
                        let id = pkg.manifest.id.clone();
                        let name = pkg.manifest.name.clone();
                        if let Some(host) = self.plugin_host.as_mut() {
                            host.register_installed(pkg);
                            match host.load_plugin(&id) {
                                Ok((ui_cmds, lsp_specs)) => {
                                    self.apply_plugin_ui(ui_cmds);
                                    self.register_plugin_lsp_specs(lsp_specs);
                                    let mode = if PluginHost::is_wasm_enabled() {
                                        "Wasm"
                                    } else {
                                        "stub"
                                    };
                                    self.status_notice = Some(format!(
                                        "{} ({mode}): {name}",
                                        s.plugins_installed_ok()
                                    ));
                                }
                                Err(err) => {
                                    self.status_notice =
                                        Some(format!("{}: {err}", s.plugins_install_err()));
                                }
                            }
                        }
                    }
                    Err(err) => {
                        self.status_notice = Some(format!("{}: {err}", s.plugins_install_err()));
                    }
                }
            }
            Message::ToggleSettings => {
                self.settings_open = !self.settings_open;
                if self.settings_open {
                    self.plugins_open = false;
                    self.palette_open = false;
                }
            }
            Message::SetLanguage(lang) => {
                self.lang = lang;
                self.commands.remove_with_prefix("core.");
                register_builtin_commands(&mut self.commands, lang);
                self.save_config();
            }
            Message::SetTheme(theme_id) => {
                self.theme = Theme::by_id(&theme_id);
                self.theme_id = theme_id;
                self.save_config();
            }
            Message::SetFontSize(size) => {
                self.font_size = size.clamp(10.0, 32.0);
                self.save_config();
            }
            Message::ToggleGotoLine => {
                self.goto_open = !self.goto_open;
                self.goto_query.clear();
                if self.pending_close_tab.is_some() {
                self.pending_close_tab = None;
                return Task::none();
            }
            if self.quick_open {
                self.quick_open = false;
                return Task::none();
            }
            if self.project_search_open {
                self.project_search_open = false;
                return Task::none();
            }
            if self.new_entry_mode.is_some() {
                self.new_entry_mode = None;
                self.new_entry_name.clear();
                return Task::none();
            }
            if self.goto_open {
                    self.palette_open = false;
                    self.find_open = false;
                    return text_input::focus(text_input::Id::new(GOTO_INPUT_ID));
                }
            }
            Message::GotoQueryChanged(q) => {
                self.goto_query = q;
            }
            Message::GotoSubmit => {
                if let Ok(line_1based) = self.goto_query.trim().parse::<usize>() {
                    let target = line_1based.saturating_sub(1);
                    if let Some(doc) = self.active_doc_mut() {
                        let max = doc.buffer.line_count().saturating_sub(1);
                        let clamped = target.min(max);
                        doc.cursor = Cursor::new(Point::new(clamped as u32, 0));
                    }
                    self.ensure_cursor_visible();
                }
                self.goto_open = false;
                self.goto_query.clear();
                self.reset_caret_blink();
            }
            Message::ToggleProblems => {
                self.problems_open = !self.problems_open;
                if self.problems_open {
                    self.terminal_open = false;
                }
            }
            Message::ToggleTerminal => {
                self.terminal_open = !self.terminal_open;
                self.terminal_focused = self.terminal_open;
                if self.terminal_open {
                    self.problems_open = false;
                    return text_input::focus(text_input::Id::new(TERMINAL_INPUT_ID));
                }
            }
            Message::TerminalInputChanged(val) => {
                self.terminal_focused = true;
                self.terminal_input = val;
            }
            Message::TerminalSubmit => {
                let cmd = self.terminal_input.trim().to_string();
                if cmd.is_empty() {
                    return Task::none();
                }
                self.terminal_input.clear();
                return self.spawn_shell_task(cmd);
            }
            Message::TerminalClear => {
                self.terminal_log.clear();
            }
            Message::RunActiveFile => {
                return self.run_active_file();
            }
            Message::CommandFinished(res) => {
                self.terminal_running = false;
                if !self.terminal_log.is_empty() {
                    self.terminal_log.push_str("\n\n");
                }
                self.terminal_log
                    .push_str(&format!("> {}\n{}", res.command_label, res.output));
                self.terminal_open = true;
                self.problems_open = false;
                self.status_notice = if res.success {
                    None
                } else {
                    Some(format!("Command failed: {}", res.command_label))
                };
            }
            Message::JumpToDiagnostic { uri, line, column } => {
                if let Some(path_str) = uri.strip_prefix("file:///") {
                    let path = PathBuf::from(path_str.replace('/', std::path::MAIN_SEPARATOR_STR));
                    if path.is_file() {
                        self.open_file(path);
                    }
                }
                if let Some(doc) = self.active_doc_mut() {
                    let max = doc.buffer.line_count().saturating_sub(1) as u32;
                    doc.cursor = Cursor::new(Point::new(line.min(max), column));
                }
                self.ensure_cursor_visible();
                self.reset_caret_blink();
            }
            Message::EditorClick {
                point,
                click_count,
                extend,
            } => {
                self.terminal_focused = false;
                if let Some(doc) = self.active_doc_mut() {
                    match click_count {
                        2 => {
                            let r = word_range_at(&doc.buffer, point);
                            doc.cursor = Cursor::with_selection(r.start, r.end);
                        }
                        3 => {
                            let line_len = doc
                                .buffer
                                .line_without_newline(point.line as usize)
                                .map(|s| s.len())
                                .unwrap_or(0) as u32;
                            doc.cursor = Cursor::with_selection(
                                Point::new(point.line, 0),
                                Point::new(point.line, line_len),
                            );
                        }
                        _ => doc.cursor.move_to(point, extend),
                    }
                }
                self.reset_caret_blink();
            }
            Message::EditorDrag {
                point,
                scroll_delta,
            } => {
                if scroll_delta.abs() > f32::EPSILON {
                    self.scroll_by(scroll_delta);
                }
                if let Some(doc) = self.active_doc_mut() {
                    doc.cursor.move_to(point, true);
                }
                self.reset_caret_blink();
            }
            Message::EditorScroll(delta) => {
                self.scroll_by(delta);
            }
            Message::EditorScrollTo(target) => {
                let max_line = self
                    .active_doc()
                    .map(|d| d.buffer.line_count().saturating_sub(1) as f32)
                    .unwrap_or(0.0);
                self.scroll_line = target.clamp(0.0, max_line);
            }
            Message::ClipboardPasted(content) => {
                if let Some(text) = content
                    && !text.is_empty()
                {
                    let normalized = text.replace("\r\n", "\n");
                    let eol = self
                        .active_doc()
                        .map(|d| d.buffer.line_ending().as_str())
                        .unwrap_or("\n");
                    let final_text = if eol == "\r\n" {
                        normalized.replace('\n', "\r\n")
                    } else {
                        normalized
                    };
                    self.insert_text_at_cursor(&final_text, false);
                    self.ensure_cursor_visible();
                }
            }
            Message::CaretBlink => {
                self.caret_visible = !self.caret_visible;
                self.drain_lsp_events();
            }
            Message::EventOccurred(Event::Keyboard(keyboard::Event::ModifiersChanged(mods))) => {
                self.shift_held = mods.shift();
            }
            Message::EventOccurred(Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                physical_key,
                modifiers,
                text,
                ..
            })) => {
                self.shift_held = modifiers.shift();
                return self.handle_key_press(key, physical_key, modifiers, text.as_deref());
            }
            Message::EventOccurred(Event::Window(iced::window::Event::FileDropped(path))) => {
                if path.is_dir() {
                    self.open_workspace(path);
                } else if path.is_file() {
                    self.open_file(path);
                }
            }
            Message::EventOccurred(_) => {}
        }

        Task::none()
    }

    pub fn view(&self) -> Element<'_, Message> {
        let theme = &self.theme;

        let top_bar = self.view_top_bar();
        let top_divider = container(horizontal_rule(1)).style(move |_| container::Style {
            background: Some(to_iced(theme.border).into()),
            ..Default::default()
        });

        let mut editor_layers: Vec<Element<'_, Message>> = vec![self.view_editor()];
        if self.find_open {
            editor_layers.push(self.view_find_overlay());
        }
        let editor_stack = stack(editor_layers)
            .width(Length::Fill)
            .height(Length::Fill);

        let main_area = {
            let mut r = row![].height(Length::Fill).width(Length::Fill);
            if self.sidebar_visible {
                r = r.push(self.view_sidebar()).push(vertical_rule(1));
            }
            r = r.push(editor_stack);
            r
        };

        let bottom_divider = container(horizontal_rule(1)).style(move |_| container::Style {
            background: Some(to_iced(theme.border).into()),
            ..Default::default()
        });

        let mut main_col = column![top_bar, top_divider, main_area].height(Length::Fill);
        if self.problems_open {
            main_col = main_col
                .push(horizontal_rule(1))
                .push(self.view_problems_panel());
        } else if self.terminal_open {
            main_col = main_col
                .push(horizontal_rule(1))
                .push(self.view_terminal_panel());
        }

        let base_layout = main_col
            .push(bottom_divider)
            .push(self.view_status_bar())
            .width(Length::Fill)
            .height(Length::Fill);

        let mut root_layers: Vec<Element<'_, Message>> = vec![
            container(base_layout)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(to_iced(theme.background).into()),
                    text_color: Some(to_iced(theme.foreground)),
                    ..Default::default()
                })
                .into(),
        ];

        if self.palette_open {
            root_layers.push(self.view_palette_overlay());
        }
        if self.plugins_open {
            root_layers.push(self.view_plugins_overlay());
        }
        if self.settings_open {
            root_layers.push(self.view_settings_overlay());
        }
        if self.goto_open {
            root_layers.push(self.view_goto_overlay());
        }
        if self.quick_open {
            root_layers.push(self.view_quick_open_overlay());
        }
        if self.project_search_open {
            root_layers.push(self.view_project_search_overlay());
        }
        if let Some(tab_id) = self.pending_close_tab {
            root_layers.push(self.view_close_confirm_overlay(tab_id));
        }

        stack(root_layers)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_top_bar(&self) -> Element<'_, Message> {
        let theme = &self.theme;
        let s = Strings::new(self.lang);
        let active_id = self.tabs.active_id();

        let actions = row![
            toolbar_button(s.btn_folder(), Message::OpenFolderDialog, theme),
            toolbar_button(s.btn_file(), Message::OpenFileDialog, theme),
            toolbar_button(s.btn_run(), Message::RunActiveFile, theme),
            toolbar_button(s.btn_terminal(), Message::ToggleTerminal, theme),
            toolbar_button(s.btn_find(), Message::ToggleFind, theme),
            toolbar_button(s.btn_commands(), Message::TogglePalette, theme),
            toolbar_button(s.btn_plugins(), Message::TogglePlugins, theme),
            toolbar_button(s.btn_settings(), Message::ToggleSettings, theme),
        ]
        .spacing(4)
        .padding([0, 6])
        .align_y(Alignment::Center);

        let mut tabs_row = row![].spacing(1).align_y(Alignment::Center);

        for tab in self.tabs.tabs() {
            let is_active = Some(tab.id) == active_id;
            let tab_id = tab.id;
            let bg = if is_active {
                theme.background
            } else {
                theme.tab_bar_bg
            };
            let hover_bg = if is_active {
                theme.background
            } else {
                theme.active_line_bg
            };
            let fg = if is_active {
                theme.foreground
            } else {
                theme.muted
            };
            let accent = theme.accent;
            let border = theme.border;
            let dirty_color = theme.warning;

            let title_row = if tab.dirty {
                row![
                    text("●").size(10).color(to_iced(dirty_color)),
                    text(&tab.title).size(12).color(to_iced(fg)),
                ]
                .spacing(5)
                .align_y(Alignment::Center)
            } else {
                row![text(&tab.title).size(12).color(to_iced(fg))]
                    .spacing(4)
                    .align_y(Alignment::Center)
            };

            let close_fg = theme.muted;
            let close_hover_bg = theme.border;
            let close_btn = button(text("×").size(13).color(to_iced(close_fg)))
                .padding([0, 5])
                .style(move |_, status| button::Style {
                    background: match status {
                        button::Status::Hovered | button::Status::Pressed => {
                            Some(to_iced(close_hover_bg).into())
                        }
                        _ => None,
                    },
                    text_color: to_iced(close_fg),
                    border: Border::default().rounded(3),
                    ..Default::default()
                })
                .on_press(Message::CloseTab(tab_id));

            let accent_bar = container(text(""))
                .width(Length::Fill)
                .height(2)
                .style(move |_| container::Style {
                    background: if is_active {
                        Some(to_iced(accent).into())
                    } else {
                        None
                    },
                    ..Default::default()
                });

            let tab_inner = button(
                row![title_row, close_btn]
                    .spacing(8)
                    .align_y(Alignment::Center),
            )
            .padding([6, 10])
            .style(move |_, status| button::Style {
                background: Some(
                    to_iced(match status {
                        button::Status::Hovered => hover_bg,
                        _ => bg,
                    })
                    .into(),
                ),
                text_color: to_iced(fg),
                border: Border {
                    color: to_iced(border),
                    width: if is_active { 1.0 } else { 0.0 },
                    radius: 0.0.into(),
                },
                ..Default::default()
            })
            .on_press(Message::ActivateTab(tab_id));

            let tab_widget = mouse_area(column![accent_bar, tab_inner].width(Length::Shrink))
                .on_middle_press(Message::CloseTab(tab_id));
            tabs_row = tabs_row.push(tab_widget);
        }

        let bar = row![
            actions,
            container(vertical_rule(1)).height(24),
            scrollable(tabs_row)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(0).scroller_width(0),
                ))
                .width(Length::Fill),
        ]
        .align_y(Alignment::Center);

        container(bar)
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(to_iced(theme.tab_bar_bg).into()),
                ..Default::default()
            })
            .into()
    }

    fn view_sidebar(&self) -> Element<'_, Message> {
        let theme = &self.theme;
        let s = Strings::new(self.lang);
        let header_title = match &self.workspace {
            Some(ws) => ws
                .root()
                .file_name()
                .map(|n| n.to_string_lossy().to_uppercase())
                .unwrap_or_else(|| ws.root().display().to_string()),
            None => s.explorer_title().to_string(),
        };

        let active_path = self.tabs.active_tab().and_then(|t| t.path.as_deref());
        let mut items: Vec<Element<'_, Message>> = vec![
            row![
                text(header_title).size(11).color(to_iced(theme.muted)),
                container(text("")).width(Length::Fill),
                toolbar_button("+F", Message::StartNewFile, theme),
                toolbar_button("+D", Message::StartNewFolder, theme),
            ]
            .padding([4, 6])
            .align_y(Alignment::Center)
            .into(),
        ];

        if let Some(is_dir) = self.new_entry_mode {
            let ph = if is_dir {
                s.new_folder_placeholder()
            } else {
                s.new_file_placeholder()
            };
            items.push(
                container(
                    text_input(ph, &self.new_entry_name)
                        .id(text_input::Id::new(NEW_ENTRY_INPUT_ID))
                        .on_input(Message::NewEntryInputChanged)
                        .on_submit(Message::NewEntrySubmit)
                        .size(12)
                        .padding([4, 6]),
                )
                .padding([2, 6])
                .into(),
            );
        }

        if let Some(ws) = &self.workspace {
            self.push_tree_nodes(ws.tree(), 0, active_path, &mut items);
        } else {
            items.push(
                container(
                    toolbar_button(s.open_folder_ellipsis(), Message::OpenFolderDialog, theme),
                )
                .padding([6, 8])
                .into(),
            );
        }

        let list = column(items).spacing(1).padding([2, 4]);

        container(scrollable(list).height(Length::Fill))
            .width(240)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(to_iced(theme.sidebar_bg).into()),
                text_color: Some(to_iced(theme.foreground)),
                ..Default::default()
            })
            .into()
    }

    fn push_tree_nodes<'a>(
        &'a self,
        nodes: &'a [FileNode],
        depth: usize,
        active_path: Option<&'a std::path::Path>,
        out: &mut Vec<Element<'a, Message>>,
    ) {
        let pad_left = 8.0 + depth as f32 * 12.0;
        let hover_bg = self.theme.active_line_bg;
        let sel_bg = to_iced_alpha(self.theme.accent, 0.16);
        let fg = self.theme.foreground;
        let muted = self.theme.muted;

        for node in nodes {
            if node.is_dir {
                let expanded = self.expanded_dirs.contains(&node.path);
                let chevron = if expanded { "v" } else { ">" };
                let path = node.path.clone();
                let folder_color = if expanded {
                    quark_core::RgbColor::new(229, 192, 123)
                } else {
                    quark_core::RgbColor::new(196, 162, 101)
                };
                // Crisp vector folder icon built with pure containers (zero missing-glyph boxes).
                let folder_icon = column![
                    container(text(""))
                        .width(6)
                        .height(3)
                        .style(move |_| container::Style {
                            background: Some(to_iced(folder_color).into()),
                            border: Border {
                                radius: iced::border::Radius {
                                    top_left: 1.5,
                                    top_right: 1.5,
                                    bottom_right: 0.0,
                                    bottom_left: 0.0,
                                },
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                    container(text(""))
                        .width(13)
                        .height(8)
                        .style(move |_| container::Style {
                            background: Some(to_iced(folder_color).into()),
                            border: Border {
                                radius: iced::border::Radius {
                                    top_left: 0.0,
                                    top_right: 2.0,
                                    bottom_right: 2.0,
                                    bottom_left: 2.0,
                                },
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                ]
                .spacing(0);

                let content = row![
                    container(text(chevron).size(10).color(to_iced(muted))).width(9),
                    folder_icon,
                    text(&node.name).size(12).color(to_iced(fg)),
                ]
                .spacing(5)
                .align_y(Alignment::Center);

                out.push(
                    button(content)
                        .padding(iced::Padding {
                            top: 3.0,
                            right: 6.0,
                            bottom: 3.0,
                            left: pad_left,
                        })
                        .width(Length::Fill)
                        .style(move |_, status| button::Style {
                            background: match status {
                                button::Status::Hovered | button::Status::Pressed => {
                                    Some(to_iced(hover_bg).into())
                                }
                                _ => None,
                            },
                            text_color: to_iced(fg),
                            border: Border::default().rounded(4),
                            ..Default::default()
                        })
                        .on_press(Message::ToggleFolder(path))
                        .into(),
                );
                if expanded {
                    self.push_tree_nodes(&node.children, depth + 1, active_path, out);
                }
            } else {
                let is_active = active_path == Some(node.path.as_path());
                let (badge, badge_color) = file_badge(&node.name);
                let path = node.path.clone();
                let name_color = if is_active {
                    self.theme.accent
                } else {
                    fg
                };

                let content = row![
                    container(text(badge).size(9).color(to_iced(badge_color))).width(18),
                    text(&node.name).size(12).color(to_iced(name_color)),
                    container(text("")).width(Length::Fill),
                ]
                .spacing(5)
                .align_y(Alignment::Center);

                let content = if let Some(git_code) = self.git.files.get(&node.path) {
                    let gcol = match *git_code {
                        "A" | "U" => quark_core::RgbColor::new(152, 195, 121),
                        "D" => self.theme.error,
                        _ => self.theme.warning,
                    };
                    content.push(text(*git_code).size(10).color(to_iced(gcol)))
                } else {
                    content
                };

                out.push(
                    button(content)
                        .padding(iced::Padding {
                            top: 3.0,
                            right: 6.0,
                            bottom: 3.0,
                            left: pad_left + 10.0,
                        })
                        .width(Length::Fill)
                        .style(move |_, status| button::Style {
                            background: if is_active {
                                Some(sel_bg.into())
                            } else {
                                match status {
                                    button::Status::Hovered | button::Status::Pressed => {
                                        Some(to_iced(hover_bg).into())
                                    }
                                    _ => None,
                                }
                            },
                            text_color: to_iced(name_color),
                            border: Border::default().rounded(4),
                            ..Default::default()
                        })
                        .on_press(Message::OpenPath(path))
                        .into(),
                );
            }
        }
    }

    fn view_editor(&self) -> Element<'_, Message> {
        let Some(doc) = self.active_doc() else {
            let s = Strings::new(self.lang);
            return container(
                column![
                    text("QuarkCode").size(22).color(to_iced(self.theme.foreground)),
                    text(s.empty_state())
                        .size(13)
                        .color(to_iced(self.theme.muted)),
                ]
                .spacing(8)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into();
        };

        let uri = doc.buffer.uri();
        Canvas::new(EditorView {
            buffer: &doc.buffer,
            syntax: doc.syntax.as_ref(),
            registry: &self.registry,
            cursor: doc.cursor,
            scroll_line: self.scroll_line,
            theme: &self.theme,
            caret_visible: self.caret_visible,
            shift_held: self.shift_held,
            find_matches: &self.find_matches,
            active_match: self.find_active_idx,
            font_size: self.font_size,
            diagnostics: self.diagnostics.for_uri(&uri),
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_find_overlay(&self) -> Element<'_, Message> {
        let theme = &self.theme;
        let count_label = if self.find_query.trim().is_empty() {
            String::new()
        } else if self.find_matches.is_empty() {
            "0 / 0".to_string()
        } else {
            format!(
                "{} / {}",
                self.find_active_idx.map(|i| i + 1).unwrap_or(0),
                self.find_matches.len()
            )
        };

        let s = Strings::new(self.lang);
        let box_bg = theme.sidebar_bg;
        let border_c = theme.border;
        let find_bar = container(
            row![
                text_input(s.find_placeholder(), &self.find_query)
                    .id(text_input::Id::new(FIND_INPUT_ID))
                    .on_input(Message::FindQueryChanged)
                    .on_submit(Message::FindNext)
                    .size(12)
                    .padding([4, 8])
                    .width(210),
                text(count_label).size(11).color(to_iced(theme.muted)),
                toolbar_button("^", Message::FindPrev, theme),
                toolbar_button("v", Message::FindNext, theme),
                toolbar_button("x", Message::CloseFind, theme),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding(6)
        .style(move |_| container::Style {
            background: Some(to_iced(box_bg).into()),
            border: Border {
                color: to_iced(border_c),
                width: 1.0,
                radius: 6.0.into(),
            },
            shadow: Shadow {
                color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.45),
                offset: Vector::new(0.0, 4.0),
                blur_radius: 12.0,
            },
            ..Default::default()
        });

        container(find_bar)
            .width(Length::Fill)
            .padding(iced::Padding {
                top: 8.0,
                right: 20.0,
                bottom: 0.0,
                left: 0.0,
            })
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Top)
            .into()
    }

    fn view_palette_overlay(&self) -> Element<'_, Message> {
        let theme = &self.theme;
        let matches = self.commands.search(&self.palette_query);
        let selected_idx = self.palette_selected.min(matches.len().saturating_sub(1));
        let selected_cmd = matches.get(selected_idx).map(|c| c.id.clone());

        let s = Strings::new(self.lang);
        let mut input = text_input(s.palette_placeholder(), &self.palette_query)
            .id(text_input::Id::new(PALETTE_INPUT_ID))
            .on_input(Message::PaletteQueryChanged)
            .padding([8, 10])
            .size(13);
        if let Some(id) = selected_cmd {
            input = input.on_submit(Message::RunCommand(id));
        }

        let mut results = column![].spacing(2);
        for (idx, cmd) in matches.into_iter().take(9).enumerate() {
            let is_selected = idx == selected_idx;
            let title = match &cmd.category {
                Some(cat) => format!("{cat}: {}", cmd.title),
                None => cmd.title.clone(),
            };
            let id = cmd.id.clone();
            let sel_bg = to_iced_alpha(theme.accent, 0.24);
            let hover_bg = theme.active_line_bg;
            let fg = if is_selected {
                theme.foreground
            } else {
                theme.muted
            };

            results = results.push(
                button(text(title).size(12).color(to_iced(fg)))
                    .padding([6, 10])
                    .width(Length::Fill)
                    .style(move |_, status| button::Style {
                        background: if is_selected {
                            Some(sel_bg.into())
                        } else {
                            match status {
                                button::Status::Hovered | button::Status::Pressed => {
                                    Some(to_iced(hover_bg).into())
                                }
                                _ => None,
                            }
                        },
                        text_color: to_iced(fg),
                        border: Border::default().rounded(4),
                        ..Default::default()
                    })
                    .on_press(Message::RunCommand(id)),
            );
        }

        let card_bg = theme.sidebar_bg;
        let card_border = theme.border;
        let card = container(column![input, results].spacing(6).padding(8))
            .width(560)
            .style(move |_| container::Style {
                background: Some(to_iced(card_bg).into()),
                border: Border {
                    color: to_iced(card_border),
                    width: 1.0,
                    radius: 8.0.into(),
                },
                shadow: Shadow {
                    color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.55),
                    offset: Vector::new(0.0, 10.0),
                    blur_radius: 28.0,
                },
                ..Default::default()
            });

        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 44.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
            })
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Top)
            .into()
    }

    fn view_plugins_overlay(&self) -> Element<'_, Message> {
        let theme = &self.theme;
        let s = Strings::new(self.lang);
        let card_bg = theme.sidebar_bg;
        let card_border = theme.border;
        let accent = theme.accent;

        let top_row = row![
            text(s.plugins_title())
                .size(15)
                .color(to_iced(theme.foreground)),
            container(text("")).width(Length::Fill),
            toolbar_button("x", Message::TogglePlugins, theme),
        ]
        .align_y(Alignment::Center);

        let tab_btn = |label: &'static str, active: bool, msg: Message| -> Element<'_, Message> {
            let fg = if active {
                theme.foreground
            } else {
                theme.muted
            };
            let bg = if active {
                to_iced_alpha(accent, 0.22)
            } else {
                to_iced(theme.background)
            };
            let bcol = if active { accent } else { card_border };
            button(text(label).size(12).color(to_iced(fg)))
                .padding([5, 10])
                .style(move |_, _| button::Style {
                    background: Some(bg.into()),
                    text_color: to_iced(fg),
                    border: Border {
                        color: to_iced(bcol),
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    ..Default::default()
                })
                .on_press(msg)
                .into()
        };

        let tabs_row = row![
            tab_btn(
                s.catalog_installed_tab(),
                !self.plugins_show_catalog,
                Message::ShowPluginsCatalog(false),
            ),
            tab_btn(
                s.catalog_load_btn(),
                self.plugins_show_catalog,
                Message::LoadCatalog,
            ),
            container(text("")).width(Length::Fill),
            toolbar_button(s.install_qkcode_btn(), Message::InstallPluginDialog, theme),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let mut list = column![].spacing(6).width(Length::Fill);
        if self.plugins_show_catalog {
            if self.catalog_loading {
                list = list.push(
                    text(s.catalog_loading())
                        .size(12)
                        .color(to_iced(theme.muted)),
                );
            } else if let Some(err) = &self.catalog_error {
                list = list.push(text(err.as_str()).size(12).color(to_iced(theme.error)));
            } else if self.catalog_entries.is_empty() {
                list = list.push(
                    text(s.catalog_empty())
                        .size(12)
                        .color(to_iced(theme.muted)),
                );
            } else {
                let installed_ids: HashSet<String> = self
                    .plugin_host
                    .as_ref()
                    .map(|h| h.installed().map(|p| p.manifest.id.clone()).collect())
                    .unwrap_or_default();

                for entry in &self.catalog_entries {
                    let meta = format!("{} v{}  ({})", entry.name, entry.version, entry.id);
                    let is_installed = installed_ids.contains(&entry.id);
                    let action: Element<'_, Message> = if is_installed {
                        let ok_color = quark_core::RgbColor::new(152, 195, 121);
                        container(
                            text(s.catalog_installed_badge())
                                .size(11)
                                .color(to_iced(ok_color)),
                        )
                        .padding([4, 10])
                        .style(move |_| container::Style {
                            background: Some(to_iced_alpha(ok_color, 0.14).into()),
                            border: Border {
                                color: to_iced(ok_color),
                                width: 1.0,
                                radius: 4.0.into(),
                            },
                            ..Default::default()
                        })
                        .into()
                    } else {
                        let e_clone = entry.clone();
                        toolbar_button(
                            s.catalog_install_btn(),
                            Message::InstallCatalogEntry(e_clone),
                            theme,
                        )
                    };

                    list = list.push(
                        container(
                            row![
                                column![
                                    text(meta).size(12).color(to_iced(theme.foreground)),
                                    text(&entry.description)
                                        .size(11)
                                        .color(to_iced(theme.muted)),
                                ]
                                .spacing(2)
                                .width(Length::Fill),
                                action,
                            ]
                            .spacing(10)
                            .align_y(Alignment::Center),
                        )
                        .padding(10)
                        .width(Length::Fill)
                        .style(move |_| container::Style {
                            background: Some(to_iced(theme.background).into()),
                            border: Border {
                                color: to_iced(card_border),
                                width: 1.0,
                                radius: 5.0.into(),
                            },
                            ..Default::default()
                        }),
                    );
                }
            }
        } else {
            let installed: Vec<_> = self
                .plugin_host
                .as_ref()
                .map(|h| h.installed().collect())
                .unwrap_or_default();

            if installed.is_empty() {
                list = list.push(
                    text(s.plugins_empty())
                        .size(12)
                        .color(to_iced(theme.muted)),
                );
            } else {
                for pkg in installed {
                    let id = pkg.manifest.id.clone();
                    let meta = format!(
                        "{} v{}  ({})",
                        pkg.manifest.name, pkg.manifest.version, pkg.manifest.id
                    );
                    list = list.push(
                        container(
                            row![
                                column![
                                    text(meta).size(12).color(to_iced(theme.foreground)),
                                    text(&pkg.manifest.description)
                                        .size(11)
                                        .color(to_iced(theme.muted)),
                                ]
                                .spacing(2)
                                .width(Length::Fill),
                                toolbar_button(s.cmd_remove(), Message::UnloadPlugin(id), theme),
                            ]
                            .spacing(10)
                            .align_y(Alignment::Center),
                        )
                        .padding(10)
                        .width(Length::Fill)
                        .style(move |_| container::Style {
                            background: Some(to_iced(theme.background).into()),
                            border: Border {
                                color: to_iced(card_border),
                                width: 1.0,
                                radius: 5.0.into(),
                            },
                            ..Default::default()
                        }),
                    );
                }
            }
        }

        let card = container(
            column![
                top_row,
                tabs_row,
                horizontal_rule(1),
                scrollable(list)
                    .width(Length::Fill)
                    .height(Length::Fixed(280.0)),
                text(s.plugins_hint()).size(11).color(to_iced(theme.muted)),
            ]
            .spacing(10)
            .padding(16),
        )
        .width(680)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(to_iced(card_bg).into()),
            border: Border {
                color: to_iced(card_border),
                width: 1.0,
                radius: 8.0.into(),
            },
            shadow: Shadow {
                color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.65),
                offset: Vector::new(0.0, 12.0),
                blur_radius: 32.0,
            },
            ..Default::default()
        });

        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 56.0,
                right: 16.0,
                bottom: 16.0,
                left: 16.0,
            })
            .style(|_| container::Style {
                background: Some(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.50).into()),
                ..Default::default()
            })
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Top)
            .into()
    }

    fn view_settings_overlay(&self) -> Element<'_, Message> {
        let theme = &self.theme;
        let s = Strings::new(self.lang);
        let card_bg = theme.sidebar_bg;
        let card_border = theme.border;
        let accent = theme.accent;

        let header = row![
            text(s.settings_title()).size(15).color(to_iced(theme.foreground)),
            container(text("")).width(Length::Fill),
            toolbar_button(s.settings_close(), Message::ToggleSettings, theme),
        ]
        .align_y(Alignment::Center);

        let lang_row = {
            let mut r = row![
                text(s.settings_language()).size(13).color(to_iced(theme.foreground)),
                container(text("")).width(Length::Fill),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            for option in [UiLang::Ru, UiLang::En] {
                let active = self.lang == option;
                let bg = if active {
                    to_iced_alpha(accent, 0.25)
                } else {
                    to_iced(theme.background)
                };
                let b_color = if active { accent } else { card_border };
                let fg = if active {
                    theme.foreground
                } else {
                    theme.muted
                };
                r = r.push(
                    button(text(option.display_name()).size(12).color(to_iced(fg)))
                        .padding([6, 14])
                        .style(move |_, _| button::Style {
                            background: Some(bg.into()),
                            text_color: to_iced(fg),
                            border: Border {
                                color: to_iced(b_color),
                                width: 1.0,
                                radius: 5.0.into(),
                            },
                            ..Default::default()
                        })
                        .on_press(Message::SetLanguage(option)),
                );
            }
            r
        };

        let font_row = row![
            text(s.settings_font_size())
                .size(13)
                .color(to_iced(theme.foreground)),
            container(text("")).width(Length::Fill),
            toolbar_button("-", Message::SetFontSize(self.font_size - 1.0), theme),
            text(format!("{:.0} px", self.font_size))
                .size(12)
                .color(to_iced(theme.foreground)),
            toolbar_button("+", Message::SetFontSize(self.font_size + 1.0), theme),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let theme_row = {
            let mut r = row![].spacing(6).align_y(Alignment::Center);
            for &(tid, tlabel) in Theme::PRESETS {
                let active = self.theme_id == tid;
                let bg = if active {
                    to_iced_alpha(accent, 0.25)
                } else {
                    to_iced(theme.background)
                };
                let b_color = if active { accent } else { card_border };
                let fg = if active {
                    theme.foreground
                } else {
                    theme.muted
                };
                r = r.push(
                    button(text(tlabel).size(11).color(to_iced(fg)))
                        .padding([5, 10])
                        .style(move |_, _| button::Style {
                            background: Some(bg.into()),
                            text_color: to_iced(fg),
                            border: Border {
                                color: to_iced(b_color),
                                width: 1.0,
                                radius: 5.0.into(),
                            },
                            ..Default::default()
                        })
                        .on_press(Message::SetTheme(tid.to_string())),
                );
            }
            column![
                text(s.settings_theme())
                    .size(13)
                    .color(to_iced(theme.foreground)),
                r
            ]
            .spacing(8)
        };

        let mcp_row = {
            let is_on = self.mcp_handle.is_some();
            let status_color = if is_on {
                quark_core::RgbColor::new(152, 195, 121)
            } else {
                theme.muted
            };
            let status_text = if is_on {
                format!("http://127.0.0.1:{}/mcp", self.mcp_port)
            } else {
                "off".to_string()
            };
            let toggle_label = if is_on {
                s.mcp_disable_btn()
            } else {
                s.mcp_enable_btn()
            };
            let toggle_bg = if is_on {
                to_iced_alpha(theme.error, 0.20)
            } else {
                to_iced_alpha(accent, 0.22)
            };
            let toggle_border = if is_on { theme.error } else { accent };
            let fg = theme.foreground;

            column![
                row![
                    text(s.settings_mcp()).size(13).color(to_iced(fg)),
                    container(text("")).width(Length::Fill),
                    text(status_text).size(11).color(to_iced(status_color)),
                ]
                .align_y(Alignment::Center),
                row![
                    button(text(toggle_label).size(12).color(to_iced(fg)))
                        .padding([5, 12])
                        .style(move |_, _| button::Style {
                            background: Some(toggle_bg.into()),
                            text_color: to_iced(fg),
                            border: Border {
                                color: to_iced(toggle_border),
                                width: 1.0,
                                radius: 5.0.into(),
                            },
                            ..Default::default()
                        })
                        .on_press(Message::ToggleMcp),
                    button(text(s.mcp_copy_config_btn()).size(12).color(to_iced(fg)))
                        .padding([5, 12])
                        .style(move |_, _| button::Style {
                            background: Some(to_iced(theme.background).into()),
                            text_color: to_iced(fg),
                            border: Border {
                                color: to_iced(card_border),
                                width: 1.0,
                                radius: 5.0.into(),
                            },
                            ..Default::default()
                        })
                        .on_press(Message::CopyMcpConfig),
                ]
                .spacing(8),
            ]
            .spacing(8)
        };

        let card = container(
            column![
                header,
                horizontal_rule(1),
                lang_row,
                font_row,
                theme_row,
                horizontal_rule(1),
                mcp_row,
            ]
            .spacing(14)
            .padding(16),
        )
        .width(520)
        .style(move |_| container::Style {
            background: Some(to_iced(card_bg).into()),
            border: Border {
                color: to_iced(card_border),
                width: 1.0,
                radius: 8.0.into(),
            },
            shadow: Shadow {
                color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.58),
                offset: Vector::new(0.0, 10.0),
                blur_radius: 28.0,
            },
            ..Default::default()
        });

        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 84.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
            })
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Top)
            .into()
    }

    fn view_goto_overlay(&self) -> Element<'_, Message> {
        let theme = &self.theme;
        let s = Strings::new(self.lang);
        let card_bg = theme.sidebar_bg;
        let card_border = theme.border;

        let card = container(
            text_input(s.goto_placeholder(), &self.goto_query)
                .id(text_input::Id::new(GOTO_INPUT_ID))
                .on_input(Message::GotoQueryChanged)
                .on_submit(Message::GotoSubmit)
                .padding([8, 10])
                .size(13),
        )
        .width(320)
        .padding(8)
        .style(move |_| container::Style {
            background: Some(to_iced(card_bg).into()),
            border: Border {
                color: to_iced(card_border),
                width: 1.0,
                radius: 8.0.into(),
            },
            shadow: Shadow {
                color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.55),
                offset: Vector::new(0.0, 8.0),
                blur_radius: 24.0,
            },
            ..Default::default()
        });

        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 44.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
            })
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Top)
            .into()
    }

    fn view_terminal_panel(&self) -> Element<'_, Message> {
        let theme = &self.theme;
        let s = Strings::new(self.lang);
        let status = if self.terminal_running {
            s.terminal_running()
        } else {
            ""
        };

        let header = row![
            text(s.terminal_title())
                .size(11)
                .color(to_iced(theme.muted)),
            text(status).size(11).color(to_iced(theme.accent)),
            container(text("")).width(Length::Fill),
            toolbar_button(s.btn_run(), Message::RunActiveFile, theme),
            toolbar_button(s.terminal_clear(), Message::TerminalClear, theme),
            toolbar_button("x", Message::ToggleTerminal, theme),
        ]
        .spacing(8)
        .padding([4, 10])
        .align_y(Alignment::Center);

        let log_view = scrollable(
            container(
                text(if self.terminal_log.is_empty() {
                    ""
                } else {
                    self.terminal_log.as_str()
                })
                .font(iced::Font::MONOSPACE)
                .size(12)
                .color(to_iced(theme.foreground)),
            )
            .padding([4, 10])
            .width(Length::Fill),
        )
        .height(Length::Fill);

        let input_row = container(
            row![
                text(">").font(iced::Font::MONOSPACE).size(12).color(to_iced(theme.accent)),
                text_input(s.terminal_placeholder(), &self.terminal_input)
                    .id(text_input::Id::new(TERMINAL_INPUT_ID))
                    .on_input(Message::TerminalInputChanged)
                    .on_submit(Message::TerminalSubmit)
                    .font(iced::Font::MONOSPACE)
                    .size(12)
                    .padding([4, 8])
                    .width(Length::Fill),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([4, 10]);

        container(column![header, log_view, input_row])
            .width(Length::Fill)
            .height(210)
            .style(move |_| container::Style {
                background: Some(to_iced(theme.sidebar_bg).into()),
                ..Default::default()
            })
            .into()
    }

    fn view_quick_open_overlay(&self) -> Element<'_, Message> {
        let theme = &self.theme;
        let s = Strings::new(self.lang);
        let q = self.quick_open_query.trim().to_lowercase();
        let ws_root = self.workspace.as_ref().map(|w| w.root());

        let matches: Vec<&PathBuf> = self
            .quick_open_files
            .iter()
            .filter(|p| q.is_empty() || p.to_string_lossy().to_lowercase().contains(&q))
            .take(12)
            .collect();
        let first_path = matches.first().map(|p| (*p).clone());

        let mut input = text_input(s.quick_open_placeholder(), &self.quick_open_query)
            .id(text_input::Id::new(QUICK_OPEN_INPUT_ID))
            .on_input(Message::QuickOpenQueryChanged)
            .padding([8, 10])
            .size(13);
        if let Some(p) = first_path {
            input = input.on_submit(Message::OpenPath(p));
        }

        let mut list = column![].spacing(2);
        for path in matches {
            let display = ws_root
                .and_then(|r| path.strip_prefix(r).ok())
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned());
            let fg = theme.foreground;
            let hover_bg = theme.active_line_bg;
            list = list.push(
                button(text(display).size(12).color(to_iced(fg)))
                    .padding([5, 10])
                    .width(Length::Fill)
                    .style(move |_, status| button::Style {
                        background: match status {
                            button::Status::Hovered => Some(to_iced(hover_bg).into()),
                            _ => None,
                        },
                        text_color: to_iced(fg),
                        border: Border::default().rounded(4),
                        ..Default::default()
                    })
                    .on_press(Message::OpenPath(path.clone())),
            );
        }

        let card_bg = theme.sidebar_bg;
        let card_border = theme.border;
        let card = container(column![input, list].spacing(6).padding(8))
            .width(560)
            .style(move |_| container::Style {
                background: Some(to_iced(card_bg).into()),
                border: Border {
                    color: to_iced(card_border),
                    width: 1.0,
                    radius: 8.0.into(),
                },
                shadow: Shadow {
                    color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.58),
                    offset: Vector::new(0.0, 10.0),
                    blur_radius: 28.0,
                },
                ..Default::default()
            });

        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 44.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
            })
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Top)
            .into()
    }

    fn view_project_search_overlay(&self) -> Element<'_, Message> {
        let theme = &self.theme;
        let s = Strings::new(self.lang);
        let ws_root = self.workspace.as_ref().map(|w| w.root());

        let input = text_input(s.project_search_placeholder(), &self.project_search_query)
            .id(text_input::Id::new(PROJECT_SEARCH_INPUT_ID))
            .on_input(Message::ProjectSearchQueryChanged)
            .on_submit(Message::ProjectSearchSubmit)
            .padding([8, 10])
            .size(13);

        let mut list = column![].spacing(2);
        for (path, line, snippet) in self.project_search_results.iter().take(40) {
            let rel = ws_root
                .and_then(|r| path.strip_prefix(r).ok())
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned());
            let label = format!("{rel}:{line}  {snippet}");
            let fg = theme.foreground;
            let hover_bg = theme.active_line_bg;
            list = list.push(
                button(text(label).size(11).color(to_iced(fg)))
                    .padding([4, 8])
                    .width(Length::Fill)
                    .style(move |_, status| button::Style {
                        background: match status {
                            button::Status::Hovered => Some(to_iced(hover_bg).into()),
                            _ => None,
                        },
                        text_color: to_iced(fg),
                        border: Border::default().rounded(3),
                        ..Default::default()
                    })
                    .on_press(Message::JumpToProjectMatch {
                        path: path.clone(),
                        line: line.saturating_sub(1),
                    }),
            );
        }

        let card_bg = theme.sidebar_bg;
        let card_border = theme.border;
        let card = container(
            column![
                input,
                scrollable(list)
                    .width(Length::Fill)
                    .height(Length::Fixed(260.0)),
            ]
            .spacing(6)
            .padding(10),
        )
        .width(660)
        .style(move |_| container::Style {
            background: Some(to_iced(card_bg).into()),
            border: Border {
                color: to_iced(card_border),
                width: 1.0,
                radius: 8.0.into(),
            },
            shadow: Shadow {
                color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.62),
                offset: Vector::new(0.0, 10.0),
                blur_radius: 28.0,
            },
            ..Default::default()
        });

        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 44.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
            })
            .style(|_| container::Style {
                background: Some(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.45).into()),
                ..Default::default()
            })
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Top)
            .into()
    }

    fn view_close_confirm_overlay(&self, tab_id: TabId) -> Element<'_, Message> {
        let theme = &self.theme;
        let s = Strings::new(self.lang);
        let tab_name = self
            .tabs
            .tabs()
            .iter()
            .find(|t| t.id == tab_id)
            .map(|t| t.title.clone())
            .unwrap_or_default();

        let card_bg = theme.sidebar_bg;
        let card_border = theme.border;
        let card = container(
            column![
                text(s.close_confirm_title())
                    .size(15)
                    .color(to_iced(theme.foreground)),
                text(tab_name).size(12).color(to_iced(theme.muted)),
                row![
                    container(text("")).width(Length::Fill),
                    toolbar_button(
                        s.close_confirm_cancel(),
                        Message::ConfirmCloseCancel,
                        theme,
                    ),
                    toolbar_button(
                        s.close_confirm_discard(),
                        Message::ConfirmCloseDiscard(tab_id),
                        theme,
                    ),
                    toolbar_button(
                        s.close_confirm_save(),
                        Message::ConfirmCloseSave(tab_id),
                        theme,
                    ),
                ]
                .spacing(8),
            ]
            .spacing(12)
            .padding(16),
        )
        .width(420)
        .style(move |_| container::Style {
            background: Some(to_iced(card_bg).into()),
            border: Border {
                color: to_iced(card_border),
                width: 1.0,
                radius: 8.0.into(),
            },
            shadow: Shadow {
                color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.65),
                offset: Vector::new(0.0, 12.0),
                blur_radius: 30.0,
            },
            ..Default::default()
        });

        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                background: Some(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.50).into()),
                ..Default::default()
            })
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center)
            .into()
    }

    fn collect_workspace_files(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        if let Some(ws) = &self.workspace {
            collect_nodes(ws.tree(), &mut out);
        }
        out
    }

    fn search_workspace(&self, query: &str) -> Vec<(PathBuf, u32, String)> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let mut results = Vec::new();
        for path in self.collect_workspace_files() {
            if results.len() >= 100 {
                break;
            }
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            for (idx, line) in content.lines().enumerate() {
                if line.to_lowercase().contains(&q) {
                    let snippet: String = line.trim().chars().take(90).collect();
                    results.push((path.clone(), (idx + 1) as u32, snippet));
                    if results.len() >= 100 {
                        break;
                    }
                }
            }
        }
        results
    }

    fn view_problems_panel(&self) -> Element<'_, Message> {
        let theme = &self.theme;
        let s = Strings::new(self.lang);
        let header = row![
            text(s.problems_title()).size(11).color(to_iced(theme.muted)),
            container(text("")).width(Length::Fill),
            toolbar_button("x", Message::ToggleProblems, theme),
        ]
        .padding([4, 10])
        .align_y(Alignment::Center);

        let mut rows = column![].spacing(2).padding([2, 8]);
        let all: Vec<_> = self.diagnostics.all().collect();
        if all.is_empty() {
            rows = rows.push(
                text(s.problems_empty())
                    .size(12)
                    .color(to_iced(theme.muted)),
            );
        } else {
            for diag in all.into_iter().take(100) {
                let color = match diag.severity {
                    Severity::Error => theme.error,
                    Severity::Warning => theme.warning,
                    Severity::Info => theme.accent,
                };
                let sev_tag = match diag.severity {
                    Severity::Error => "E",
                    Severity::Warning => "W",
                    Severity::Info => "I",
                };
                let label = format!(
                    "[{sev_tag}] {} ({}:{})",
                    diag.message,
                    diag.range.start.line + 1,
                    diag.range.start.column + 1
                );
                let hover_bg = theme.active_line_bg;
                rows = rows.push(
                    button(text(label).size(11).color(to_iced(color)))
                        .width(Length::Fill)
                        .padding([3, 6])
                        .style(move |_, status| button::Style {
                            background: match status {
                                button::Status::Hovered => Some(to_iced(hover_bg).into()),
                                _ => None,
                            },
                            text_color: to_iced(color),
                            border: Border::default().rounded(3),
                            ..Default::default()
                        })
                        .on_press(Message::JumpToDiagnostic {
                            uri: diag.uri.clone(),
                            line: diag.range.start.line,
                            column: diag.range.start.column,
                        }),
                );
            }
        }

        container(column![header, scrollable(rows).height(Length::Fill)])
            .width(Length::Fill)
            .height(150)
            .style(move |_| container::Style {
                background: Some(to_iced(theme.sidebar_bg).into()),
                ..Default::default()
            })
            .into()
    }

    fn view_status_bar(&self) -> Element<'_, Message> {
        let theme = &self.theme;
        let s = Strings::new(self.lang);
        let (errors, warnings) = self.diagnostics.counts();

        let (pos_label, lang_label, eol_label) = match self.active_doc() {
            Some(doc) => {
                let line = doc.cursor.head.line + 1;
                let col = doc.cursor.head.column + 1;
                (
                    s.status_line_col(line, col),
                    doc.buffer.language_id().to_string(),
                    doc.buffer.line_ending().display_name().to_string(),
                )
            }
            None => (String::new(), "plaintext".to_string(), "LF".to_string()),
        };

        let problems_btn = button(
            row![
                text(format!("E: {errors}")).size(11).color(to_iced(if errors > 0 {
                    theme.error
                } else {
                    theme.muted
                })),
                text(format!("W: {warnings}")).size(11).color(to_iced(if warnings > 0 {
                    theme.warning
                } else {
                    theme.muted
                })),
            ]
            .spacing(10),
        )
        .padding([0, 4])
        .style(|_, _| button::Style {
            background: None,
            ..Default::default()
        })
        .on_press(Message::ToggleProblems);

        let mcp_running = self.mcp_handle.is_some();
        let mcp_label = if mcp_running {
            format!("MCP: :{}", self.mcp_port)
        } else {
            "MCP: off".to_string()
        };
        let mcp_color = if mcp_running {
            quark_core::RgbColor::new(152, 195, 121)
        } else {
            theme.muted
        };
        let mcp_btn = button(text(mcp_label).size(11).color(to_iced(mcp_color)))
            .padding([0, 4])
            .style(|_, _| button::Style {
                background: None,
                ..Default::default()
            })
            .on_press(Message::ToggleMcp);

        let mut left = row![problems_btn, container(vertical_rule(1)).height(12), mcp_btn]
            .spacing(10)
            .align_y(Alignment::Center);

        if let Some(branch) = &self.git.branch {
            left = left.push(container(vertical_rule(1)).height(12));
            left = left.push(
                text(format!("git:{branch}"))
                    .size(11)
                    .color(to_iced(theme.accent)),
            );
        }

        if let Some(msg) = &self.status_notice {
            left = left.push(container(vertical_rule(1)).height(12));
            left = left.push(text(msg.as_str()).size(11).color(to_iced(theme.accent)));
        }

        for item in self.plugin_status_items.iter().filter(|i| !i.alignment_right) {
            left = left.push(text(item.text.as_str()).size(11));
        }

        let mut right = row![
            text(pos_label).size(11),
            container(vertical_rule(1)).height(12),
            text(lang_label).size(11).color(to_iced(theme.foreground)),
            container(vertical_rule(1)).height(12),
            text(eol_label).size(11),
            container(vertical_rule(1)).height(12),
            text("UTF-8").size(11),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        for item in self.plugin_status_items.iter().filter(|i| i.alignment_right) {
            right = right.push(text(item.text.as_str()).size(11));
        }

        let bar = row![left, container(text("")).width(Length::Fill), right]
            .align_y(Alignment::Center);

        container(bar)
            .width(Length::Fill)
            .padding([4, 12])
            .style(move |_| container::Style {
                background: Some(to_iced(theme.status_bar_bg).into()),
                text_color: Some(to_iced(theme.muted)),
                ..Default::default()
            })
            .into()
    }

    fn open_workspace(&mut self, root: PathBuf) {
        self.expanded_dirs.clear();
        self.git = query_git_snapshot(&root);
        self.workspace = Some(Workspace::open(root));
        self.sidebar_visible = true;
        self.save_config();
    }

    fn refresh_git_async(&self) -> Task<Message> {
        let Some(root) = self.workspace.as_ref().map(|ws| ws.root().to_path_buf()) else {
            return Task::none();
        };
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || query_git_snapshot(&root))
                    .await
                    .unwrap_or_default()
            },
            Message::GitUpdated,
        )
    }

    fn save_config(&self) {
        if let Some(path) = config_file_path() {
            let cfg = EditorConfig {
                language: self.lang.code().to_string(),
                theme: self.theme_id.clone(),
                font_size: self.font_size,
                last_workspace: self.workspace.as_ref().map(|ws| ws.root().to_path_buf()),
                mcp_enabled: self.mcp_enabled,
                mcp_port: self.mcp_port,
            };
            let _ = cfg.save_to_path(&path);
        }
    }

    fn start_load_catalog(&mut self) -> Task<Message> {
        self.catalog_loading = true;
        self.catalog_error = None;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(|| fetch_catalog(DEFAULT_CATALOG_URL))
                    .await
                    .map_err(|e| e.to_string())?
                    .map(|idx| idx.plugins)
                    .map_err(|e| e.to_string())
            },
            Message::CatalogLoaded,
        )
    }

    fn spawn_shell_task(&mut self, cmd_line: String) -> Task<Message> {
        let cwd = self
            .workspace
            .as_ref()
            .map(|ws| ws.root().to_path_buf())
            .or_else(|| {
                self.active_doc()
                    .and_then(|d| d.buffer.path())
                    .and_then(|p| p.parent())
                    .map(|p| p.to_path_buf())
            })
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        self.terminal_open = true;
        self.problems_open = false;
        self.terminal_running = true;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || run_shell_command(&cmd_line, &cwd))
                    .await
                    .unwrap_or_else(|e| RunOutput {
                        command_label: String::new(),
                        output: format!("Task error: {e}"),
                        success: false,
                    })
            },
            Message::CommandFinished,
        )
    }

    fn run_active_file(&mut self) -> Task<Message> {
        let s = Strings::new(self.lang);
        let Some((path, lang_id)) = self
            .active_doc()
            .and_then(|d| d.buffer.path().map(|p| (p.to_path_buf(), d.buffer.language_id().to_string())))
        else {
            self.terminal_open = true;
            self.terminal_log = s.run_no_file().to_string();
            return Task::none();
        };

        // Auto-save before running.
        self.save_active_doc(false);

        let ws_root = self.workspace.as_ref().map(|ws| ws.root());
        let Some(cmd_line) = build_run_command(&path, &lang_id, ws_root) else {
            self.terminal_open = true;
            self.terminal_log = format!("{}: {lang_id}", s.run_unsupported());
            return Task::none();
        };

        self.spawn_shell_task(cmd_line)
    }

    fn open_file(&mut self, path: PathBuf) {
        if let Some(existing) = self.tabs.find_by_path(&path) {
            let id = existing.id;
            let _ = self.tabs.activate(id);
            self.scroll_line = 0.0;
            self.refresh_find_matches();
            self.reset_caret_blink();
            return;
        }

        let doc_id = DocumentId::next();
        match Buffer::open(doc_id, &path) {
            Ok(buffer) => {
                let title = buffer.display_name();
                let syntax = SyntaxDocument::new(&self.registry, buffer.language_id())
                    .ok()
                    .and_then(|mut s| {
                        s.parse_full(&buffer).ok()?;
                        Some(s)
                    });
                let doc_clone = buffer.clone();
                let lang_id = buffer.language_id().to_string();
                let doc_uri = buffer.uri();
                let doc_text = buffer.as_string();
                self.tabs.open_or_focus(doc_id, title, Some(path));
                self.docs.insert(
                    doc_id,
                    OpenDoc {
                        buffer,
                        syntax,
                        cursor: Cursor::new(Point::new(0, 0)),
                        undo: UndoStack::new(500),
                    },
                );
                self.scroll_line = 0.0;
                self.status_notice = None;
                self.notify_plugins_open(&doc_clone);
                self.ensure_lsp_for_document(&lang_id, &doc_uri, &doc_text);
                self.refresh_find_matches();
                self.reset_caret_blink();
            }
            Err(err) => {
                let s = Strings::new(self.lang);
                self.status_notice = Some(format!("{}: {err}", s.err_open()));
            }
        }
    }

    fn save_active_doc(&mut self, force_dialog: bool) {
        let Some(doc_id) = self.tabs.active_tab().map(|t| t.document_id) else {
            return;
        };
        let needs_path =
            force_dialog || self.docs.get(&doc_id).and_then(|d| d.buffer.path()).is_none();

        let target_path = if needs_path {
            match rfd::FileDialog::new().save_file() {
                Some(p) => Some(p),
                None => return,
            }
        } else {
            None
        };

        let result = if let Some(doc) = self.docs.get_mut(&doc_id) {
            if let Some(p) = target_path {
                doc.buffer.save_as(p)
            } else {
                doc.buffer.save()
            }
        } else {
            return;
        };

        let s = Strings::new(self.lang);
        match result {
            Ok(()) => {
                self.tabs.set_dirty(doc_id, false);
                if let Some(doc) = self.docs.get(&doc_id) {
                    let lang = doc.buffer.language_id().to_string();
                    let uri = doc.buffer.uri();
                    self.notify_lsp_save(&lang, &uri);
                }
                self.status_notice = Some(s.status_saved().to_string());
            }
            Err(err) => {
                self.status_notice = Some(format!("{}: {err}", s.err_save()));
            }
        }
    }

    fn execute_command(&mut self, cmd_id: &str) -> Task<Message> {
        match cmd_id {
            "core.openFolder" => {
                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                    self.open_workspace(folder);
                }
            }
            "core.openFile" => {
                if let Some(file) = rfd::FileDialog::new().pick_file() {
                    self.open_file(file);
                }
            }
            "core.save" => self.save_active_doc(false),
            "core.saveAs" => self.save_active_doc(true),
            "core.toggleSidebar" => self.sidebar_visible = !self.sidebar_visible,
            "core.find" => {
                self.find_open = true;
                self.refresh_find_matches();
                return text_input::focus(text_input::Id::new(FIND_INPUT_ID));
            }
            "core.nextTab" => {
                self.tabs.cycle_next();
                self.scroll_line = 0.0;
                self.refresh_find_matches();
            }
            "core.closeTab" => {
                if let Some(id) = self.tabs.active_id()
                    && let Ok(tab) = self.tabs.close(id)
                {
                    self.docs.remove(&tab.document_id);
                    self.refresh_find_matches();
                }
            }
            "core.undo" => self.undo_active(),
            "core.redo" => self.redo_active(),
            "core.selectAll" => self.select_all(),
            "core.plugins" => {
                self.plugins_open = true;
                self.settings_open = false;
            }
            "core.settings" => {
                self.settings_open = true;
                self.plugins_open = false;
            }
            "core.gotoLine" => {
                self.goto_open = true;
                self.goto_query.clear();
                return text_input::focus(text_input::Id::new(GOTO_INPUT_ID));
            }
            "core.toggleProblems" => self.problems_open = !self.problems_open,
            "core.zoomIn" => {
                self.font_size = (self.font_size + 1.0).min(32.0);
                self.save_config();
            }
            "core.zoomOut" => {
                self.font_size = (self.font_size - 1.0).max(10.0);
                self.save_config();
            }
            "core.zoomReset" => {
                self.font_size = 14.0;
                self.save_config();
            }
            "core.runFile" => return self.run_active_file(),
            "core.toggleTerminal" => {
                self.terminal_open = !self.terminal_open;
                if self.terminal_open {
                    self.problems_open = false;
                    return text_input::focus(text_input::Id::new(TERMINAL_INPUT_ID));
                }
            }
            "core.toggleComment" => self.toggle_line_comment(),
            "core.duplicateLine" => self.duplicate_line_or_selection(),
            "core.moveLineUp" => self.move_lines(-1),
            "core.moveLineDown" => self.move_lines(1),
            "core.toggleMcp" => return Task::done(Message::ToggleMcp),
            other => {
                let active_buf = self.active_doc().map(|d| d.buffer.clone());
                let dispatched = self
                    .plugin_host
                    .as_mut()
                    .and_then(|h| h.dispatch_command(other, active_buf.as_ref()));
                match dispatched {
                    Some(Ok(cmds)) => self.apply_plugin_ui(cmds),
                    Some(Err(err)) => {
                        self.status_notice = Some(format!("Plugin error: {err}"));
                    }
                    None => {
                        self.status_notice = Some(format!("Команда '{other}' пока не привязана"));
                    }
                }
            }
        }
        Task::none()
    }

    fn handle_key_press(
        &mut self,
        key: Key,
        physical_key: Physical,
        modifiers: Modifiers,
        text_in: Option<&str>,
    ) -> Task<Message> {
        // Command palette navigation takes priority when open.
        if self.palette_open {
            match key {
                Key::Named(Named::Escape) => {
                    self.palette_open = false;
                    self.palette_query.clear();
                    self.palette_selected = 0;
                    return Task::none();
                }
                Key::Named(Named::ArrowDown) => {
                    let count = self.commands.search(&self.palette_query).len().min(9);
                    if count > 0 {
                        self.palette_selected = (self.palette_selected + 1) % count;
                    }
                    return Task::none();
                }
                Key::Named(Named::ArrowUp) => {
                    let count = self.commands.search(&self.palette_query).len().min(9);
                    if count > 0 {
                        self.palette_selected = if self.palette_selected == 0 {
                            count - 1
                        } else {
                            self.palette_selected - 1
                        };
                    }
                    return Task::none();
                }
                _ => {}
            }
        }

        // Escape closes overlays (find / plugins / settings) when open.
        if key == Key::Named(Named::Escape) {
            if self.plugins_open {
                self.plugins_open = false;
                return Task::none();
            }
            if self.settings_open {
                self.settings_open = false;
                return Task::none();
            }
            if self.pending_close_tab.is_some() {
                self.pending_close_tab = None;
                return Task::none();
            }
            if self.quick_open {
                self.quick_open = false;
                return Task::none();
            }
            if self.project_search_open {
                self.project_search_open = false;
                return Task::none();
            }
            if self.new_entry_mode.is_some() {
                self.new_entry_mode = None;
                self.new_entry_name.clear();
                return Task::none();
            }
            if self.goto_open {
                self.goto_open = false;
                self.goto_query.clear();
                return Task::none();
            }
            if self.find_open {
                self.find_open = false;
                self.find_matches.clear();
                self.find_active_idx = None;
                return Task::none();
            }
        }

        // Global shortcuts matched by PHYSICAL key code — works identically in EN and RU!
        if modifiers.command()
            && let Physical::Code(code) = physical_key
        {
            match code {
                Code::KeyS => {
                    self.save_active_doc(modifiers.shift());
                    return Task::none();
                }
                Code::KeyO => {
                    if modifiers.shift() {
                        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                            self.open_workspace(folder);
                        }
                    } else if let Some(file) = rfd::FileDialog::new().pick_file() {
                        self.open_file(file);
                    }
                    return Task::none();
                }
                Code::KeyW => {
                    return self.execute_command("core.closeTab");
                }
                Code::KeyB => {
                    self.sidebar_visible = !self.sidebar_visible;
                    return Task::none();
                }
                Code::KeyP => {
                    if modifiers.shift() {
                        self.palette_open = !self.palette_open;
                        self.palette_query.clear();
                        self.palette_selected = 0;
                        if self.palette_open {
                            self.find_open = false;
                            self.quick_open = false;
                            self.project_search_open = false;
                            return text_input::focus(text_input::Id::new(PALETTE_INPUT_ID));
                        }
                    } else {
                        self.quick_open = !self.quick_open;
                        self.quick_open_query.clear();
                        if self.quick_open {
                            self.palette_open = false;
                            self.project_search_open = false;
                            self.quick_open_files = self.collect_workspace_files();
                            return text_input::focus(text_input::Id::new(QUICK_OPEN_INPUT_ID));
                        }
                    }
                    return Task::none();
                }
                Code::Comma => {
                    self.settings_open = !self.settings_open;
                    self.plugins_open = false;
                    self.palette_open = false;
                    return Task::none();
                }
                Code::KeyJ => {
                    self.terminal_open = !self.terminal_open;
                    if self.terminal_open {
                        self.problems_open = false;
                        return text_input::focus(text_input::Id::new(TERMINAL_INPUT_ID));
                    }
                    return Task::none();
                }
                Code::KeyG => {
                    self.goto_open = true;
                    self.goto_query.clear();
                    self.palette_open = false;
                    self.find_open = false;
                    return text_input::focus(text_input::Id::new(GOTO_INPUT_ID));
                }
                Code::Equal | Code::NumpadAdd => {
                    self.font_size = (self.font_size + 1.0).min(32.0);
                    self.save_config();
                    return Task::none();
                }
                Code::Minus | Code::NumpadSubtract => {
                    self.font_size = (self.font_size - 1.0).max(10.0);
                    self.save_config();
                    return Task::none();
                }
                Code::Digit0 => {
                    self.font_size = 14.0;
                    self.save_config();
                    return Task::none();
                }
                Code::KeyF => {
                    if modifiers.shift() {
                        self.project_search_open = true;
                        self.find_open = false;
                        self.palette_open = false;
                        self.quick_open = false;
                        return text_input::focus(text_input::Id::new(PROJECT_SEARCH_INPUT_ID));
                    }
                    self.find_open = true;
                    self.palette_open = false;
                    self.quick_open = false;
                    self.project_search_open = false;
                    self.refresh_find_matches();
                    return text_input::focus(text_input::Id::new(FIND_INPUT_ID));
                }
                Code::KeyA if !self.palette_open && !self.find_open => {
                    self.select_all();
                    return Task::none();
                }
                Code::KeyC if !self.palette_open && !self.find_open => {
                    if let Some(sel) = self.selected_text() {
                        return clipboard::write(sel);
                    }
                    return Task::none();
                }
                Code::KeyX if !self.palette_open && !self.find_open => {
                    if let Some(sel) = self.selected_text() {
                        self.insert_text_at_cursor("", false);
                        self.ensure_cursor_visible();
                        return clipboard::write(sel);
                    }
                    return Task::none();
                }
                Code::KeyV if !self.palette_open && !self.find_open => {
                    return clipboard::read().map(Message::ClipboardPasted);
                }
                Code::KeyZ if !self.palette_open && !self.find_open => {
                    if modifiers.shift() {
                        self.redo_active();
                    } else {
                        self.undo_active();
                    }
                    self.ensure_cursor_visible();
                    return Task::none();
                }
                Code::KeyY if !self.palette_open && !self.find_open => {
                    self.redo_active();
                    self.ensure_cursor_visible();
                    return Task::none();
                }
                Code::Tab => {
                    if modifiers.shift() {
                        self.cycle_tab_prev();
                    } else {
                        self.tabs.cycle_next();
                    }
                    self.scroll_line = 0.0;
                    self.refresh_find_matches();
                    return Task::none();
                }
                Code::ArrowLeft if !self.palette_open && !self.find_open => {
                    self.move_cursor_word(false, modifiers.shift());
                    self.ensure_cursor_visible();
                    return Task::none();
                }
                Code::ArrowRight if !self.palette_open && !self.find_open => {
                    self.move_cursor_word(true, modifiers.shift());
                    self.ensure_cursor_visible();
                    return Task::none();
                }
                Code::Backspace if !self.palette_open && !self.find_open => {
                    self.delete_word(false);
                    self.ensure_cursor_visible();
                    return Task::none();
                }
                Code::Slash if !self.palette_open && !self.find_open && !self.goto_open => {
                    self.toggle_line_comment();
                    return Task::none();
                }
                Code::KeyD if !self.palette_open && !self.find_open && !self.goto_open => {
                    self.duplicate_line_or_selection();
                    self.ensure_cursor_visible();
                    return Task::none();
                }
                Code::Delete if !self.palette_open && !self.find_open => {
                    self.delete_word(true);
                    self.ensure_cursor_visible();
                    return Task::none();
                }
                _ => {}
            }
        }

        // F5 runs active file
        if key == Key::Named(Named::F5) && !self.palette_open {
            return self.run_active_file();
        }

        // Do not send typing into editor while an overlay text input is open.
        if self.palette_open
            || self.find_open
            || self.goto_open
            || self.quick_open
            || self.project_search_open
            || self.new_entry_mode.is_some()
            || self.pending_close_tab.is_some()
            || (self.terminal_open && self.terminal_focused)
        {
            if self.find_open && key == Key::Named(Named::Enter) && modifiers.shift() {
                self.step_find_match(false);
            }
            return Task::none();
        }

        // Alt+ArrowUp / Alt+ArrowDown moves the current line (or selected lines).
        if modifiers.alt() && !modifiers.command() {
            match key {
                Key::Named(Named::ArrowUp) => {
                    self.move_lines(-1);
                    self.ensure_cursor_visible();
                    return Task::none();
                }
                Key::Named(Named::ArrowDown) => {
                    self.move_lines(1);
                    self.ensure_cursor_visible();
                    return Task::none();
                }
                _ => {}
            }
        }

        match key {
            Key::Named(Named::ArrowLeft) => self.move_cursor_horizontal(-1, modifiers.shift()),
            Key::Named(Named::ArrowRight) => self.move_cursor_horizontal(1, modifiers.shift()),
            Key::Named(Named::ArrowUp) => self.move_cursor_vertical(-1, modifiers.shift()),
            Key::Named(Named::ArrowDown) => self.move_cursor_vertical(1, modifiers.shift()),
            Key::Named(Named::Home) => self.move_cursor_line_edge(false, modifiers.shift()),
            Key::Named(Named::End) => self.move_cursor_line_edge(true, modifiers.shift()),
            Key::Named(Named::PageUp) => self.move_cursor_vertical(-20, modifiers.shift()),
            Key::Named(Named::PageDown) => self.move_cursor_vertical(20, modifiers.shift()),
            Key::Named(Named::Enter) => self.insert_smart_newline(),
            Key::Named(Named::Tab) => self.insert_text_at_cursor("    ", false),
            Key::Named(Named::Backspace) => self.backspace(),
            Key::Named(Named::Delete) => self.delete_forward(),
            Key::Named(Named::Space) => self.insert_text_at_cursor(" ", true),
            _ => {
                if !modifiers.command()
                    && !modifiers.alt()
                    && let Some(s) = text_in
                    && !s.is_empty()
                    && !s.chars().all(|c| c.is_control())
                {
                    self.insert_with_autopairs(s);
                }
            }
        }

        self.ensure_cursor_visible();
        self.reset_caret_blink();
        Task::none()
    }

    fn selected_text(&self) -> Option<String> {
        let doc = self.active_doc()?;
        if !doc.cursor.has_selection() {
            return None;
        }
        doc.buffer.range_text(doc.cursor.selection_range())
    }

    fn select_all(&mut self) {
        if let Some(doc) = self.active_doc_mut() {
            let last_line = doc.buffer.line_count().saturating_sub(1);
            let last_col = doc
                .buffer
                .line_without_newline(last_line)
                .map(|s| s.len())
                .unwrap_or(0);
            doc.cursor = Cursor::with_selection(
                Point::new(0, 0),
                Point::new(last_line as u32, last_col as u32),
            );
            self.reset_caret_blink();
        }
    }

    fn insert_text_at_cursor(&mut self, text_to_insert: &str, coalesce: bool) {
        let Some(doc_id) = self.tabs.active_tab().map(|t| t.document_id) else {
            return;
        };
        if let Some(doc) = self.docs.get_mut(&doc_id) {
            let before = doc.cursor;
            let (start_byte, end_byte) = if doc.cursor.has_selection() {
                let r = doc.cursor.selection_range();
                (
                    doc.buffer.point_to_byte(r.start),
                    doc.buffer.point_to_byte(r.end),
                )
            } else {
                let b = doc.buffer.point_to_byte(doc.cursor.head);
                (b, b)
            };

            let old_text = doc
                .buffer
                .byte_slice(start_byte, end_byte)
                .unwrap_or_default();
            if let Ok(change) = doc.buffer.replace(start_byte, end_byte, text_to_insert) {
                let new_pos = doc.buffer.byte_to_point(start_byte + text_to_insert.len());
                doc.cursor = Cursor::new(new_pos);
                doc.undo.push_coalesced(
                    EditRecord {
                        start_byte,
                        old_text,
                        new_text: text_to_insert.to_string(),
                        cursor_before: before,
                        cursor_after: doc.cursor,
                    },
                    coalesce && start_byte == end_byte,
                );
                if let Some(syn) = doc.syntax.as_mut() {
                    let _ = syn.apply_edit(&doc.buffer, &change);
                }
                self.tabs.set_dirty(doc_id, doc.buffer.is_dirty());
            }
        }
        if self.find_open {
            self.refresh_find_matches();
        }
    }

    fn backspace(&mut self) {
        let Some(doc_id) = self.tabs.active_tab().map(|t| t.document_id) else {
            return;
        };
        if let Some(doc) = self.docs.get_mut(&doc_id) {
            if doc.cursor.has_selection() {
                self.insert_text_at_cursor("", false);
                return;
            }
            let head_byte = doc.buffer.point_to_byte(doc.cursor.head);
            if head_byte == 0 {
                return;
            }
            let prev_byte = prev_char_boundary(&doc.buffer, head_byte);
            let next_byte = next_char_boundary(&doc.buffer, head_byte);
            let prev_ch = doc.buffer.byte_slice(prev_byte, head_byte);
            let next_ch = doc.buffer.byte_slice(head_byte, next_byte);
            // Paired Backspace: deleting opening bracket/quote inside an empty pair deletes both.
            let delete_end = match (prev_ch.as_deref(), next_ch.as_deref()) {
                (Some("("), Some(")"))
                | (Some("["), Some("]"))
                | (Some("{"), Some("}"))
                | (Some("\""), Some("\""))
                | (Some("'"), Some("'")) => next_byte,
                _ => head_byte,
            };
            let before = doc.cursor;
            let old_text = doc
                .buffer
                .byte_slice(prev_byte, delete_end)
                .unwrap_or_default();
            if let Ok(change) = doc.buffer.delete(prev_byte, delete_end) {
                doc.cursor = Cursor::new(doc.buffer.byte_to_point(prev_byte));
                doc.undo.push_coalesced(
                    EditRecord {
                        start_byte: prev_byte,
                        old_text,
                        new_text: String::new(),
                        cursor_before: before,
                        cursor_after: doc.cursor,
                    },
                    delete_end == head_byte,
                );
                if let Some(syn) = doc.syntax.as_mut() {
                    let _ = syn.apply_edit(&doc.buffer, &change);
                }
                self.tabs.set_dirty(doc_id, doc.buffer.is_dirty());
            }
        }
        if self.find_open {
            self.refresh_find_matches();
        }
    }

    fn delete_forward(&mut self) {
        let Some(doc_id) = self.tabs.active_tab().map(|t| t.document_id) else {
            return;
        };
        if let Some(doc) = self.docs.get_mut(&doc_id) {
            if doc.cursor.has_selection() {
                self.insert_text_at_cursor("", false);
                return;
            }
            let head_byte = doc.buffer.point_to_byte(doc.cursor.head);
            if head_byte >= doc.buffer.byte_len() {
                return;
            }
            let next_byte = next_char_boundary(&doc.buffer, head_byte);
            let before = doc.cursor;
            let old_text = doc
                .buffer
                .byte_slice(head_byte, next_byte)
                .unwrap_or_default();
            if let Ok(change) = doc.buffer.delete(head_byte, next_byte) {
                doc.undo.push_coalesced(
                    EditRecord {
                        start_byte: head_byte,
                        old_text,
                        new_text: String::new(),
                        cursor_before: before,
                        cursor_after: doc.cursor,
                    },
                    true,
                );
                if let Some(syn) = doc.syntax.as_mut() {
                    let _ = syn.apply_edit(&doc.buffer, &change);
                }
                self.tabs.set_dirty(doc_id, doc.buffer.is_dirty());
            }
        }
        if self.find_open {
            self.refresh_find_matches();
        }
    }

    fn delete_word(&mut self, forward: bool) {
        let Some(doc_id) = self.tabs.active_tab().map(|t| t.document_id) else {
            return;
        };
        if let Some(doc) = self.docs.get_mut(&doc_id) {
            if doc.cursor.has_selection() {
                self.insert_text_at_cursor("", false);
                return;
            }
            let head_byte = doc.buffer.point_to_byte(doc.cursor.head);
            let (start, end) = if forward {
                (head_byte, next_word_boundary(&doc.buffer, head_byte))
            } else {
                (prev_word_boundary(&doc.buffer, head_byte), head_byte)
            };
            if start >= end {
                return;
            }
            let before = doc.cursor;
            let old_text = doc.buffer.byte_slice(start, end).unwrap_or_default();
            if let Ok(change) = doc.buffer.delete(start, end) {
                doc.cursor = Cursor::new(doc.buffer.byte_to_point(start));
                doc.undo.push(EditRecord {
                    start_byte: start,
                    old_text,
                    new_text: String::new(),
                    cursor_before: before,
                    cursor_after: doc.cursor,
                });
                if let Some(syn) = doc.syntax.as_mut() {
                    let _ = syn.apply_edit(&doc.buffer, &change);
                }
                self.tabs.set_dirty(doc_id, doc.buffer.is_dirty());
            }
        }
        if self.find_open {
            self.refresh_find_matches();
        }
    }

    fn undo_active(&mut self) {
        let Some(doc_id) = self.tabs.active_tab().map(|t| t.document_id) else {
            return;
        };
        if let Some(doc) = self.docs.get_mut(&doc_id)
            && let Ok(Some((change, cur))) = doc.undo.undo(&mut doc.buffer)
        {
            doc.cursor = cur;
            if let Some(syn) = doc.syntax.as_mut() {
                let _ = syn.apply_edit(&doc.buffer, &change);
            }
            self.tabs.set_dirty(doc_id, doc.buffer.is_dirty());
        }
        if self.find_open {
            self.refresh_find_matches();
        }
    }

    fn redo_active(&mut self) {
        let Some(doc_id) = self.tabs.active_tab().map(|t| t.document_id) else {
            return;
        };
        if let Some(doc) = self.docs.get_mut(&doc_id)
            && let Ok(Some((change, cur))) = doc.undo.redo(&mut doc.buffer)
        {
            doc.cursor = cur;
            if let Some(syn) = doc.syntax.as_mut() {
                let _ = syn.apply_edit(&doc.buffer, &change);
            }
            self.tabs.set_dirty(doc_id, doc.buffer.is_dirty());
        }
        if self.find_open {
            self.refresh_find_matches();
        }
    }

    fn move_cursor_horizontal(&mut self, dir: isize, extend: bool) {
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let head_byte = doc.buffer.point_to_byte(doc.cursor.head);
        let new_byte = if dir < 0 {
            prev_char_boundary(&doc.buffer, head_byte)
        } else {
            next_char_boundary(&doc.buffer, head_byte)
        };
        let new_pos = doc.buffer.byte_to_point(new_byte);
        doc.cursor.move_to(new_pos, extend);
    }

    fn move_cursor_word(&mut self, forward: bool, extend: bool) {
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let head_byte = doc.buffer.point_to_byte(doc.cursor.head);
        let new_byte = if forward {
            next_word_boundary(&doc.buffer, head_byte)
        } else {
            prev_word_boundary(&doc.buffer, head_byte)
        };
        let new_pos = doc.buffer.byte_to_point(new_byte);
        doc.cursor.move_to(new_pos, extend);
        self.reset_caret_blink();
    }

    fn move_cursor_vertical(&mut self, delta: isize, extend: bool) {
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let line_count = doc.buffer.line_count().max(1);
        let target_line =
            (doc.cursor.head.line as isize + delta).clamp(0, line_count as isize - 1) as usize;
        let line_len = doc
            .buffer
            .line_without_newline(target_line)
            .map(|s| s.len())
            .unwrap_or(0);
        let col = (doc.cursor.head.column as usize).min(line_len);
        let target_byte = doc
            .buffer
            .point_to_byte(Point::new(target_line as u32, col as u32));
        doc.cursor
            .move_to(doc.buffer.byte_to_point(target_byte), extend);
    }

    fn move_cursor_line_edge(&mut self, to_end: bool, extend: bool) {
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let line = doc.cursor.head.line;
        let col = if to_end {
            doc.buffer
                .line_without_newline(line as usize)
                .map(|s| s.len())
                .unwrap_or(0) as u32
        } else {
            0
        };
        doc.cursor.move_to(Point::new(line, col), extend);
    }

    fn cycle_tab_prev(&mut self) {
        let count = self.tabs.tabs().len();
        if count == 0 {
            return;
        }
        let idx = self
            .tabs
            .active_id()
            .and_then(|id| self.tabs.tabs().iter().position(|t| t.id == id))
            .unwrap_or(0);
        let prev = if idx == 0 { count - 1 } else { idx - 1 };
        let prev_id = self.tabs.tabs()[prev].id;
        let _ = self.tabs.activate(prev_id);
    }

    fn refresh_find_matches(&mut self) {
        if !self.find_open || self.find_query.trim().is_empty() {
            self.find_matches.clear();
            self.find_active_idx = None;
            return;
        }
        let Some(doc) = self.active_doc() else {
            self.find_matches.clear();
            self.find_active_idx = None;
            return;
        };
        let text = doc.buffer.as_string();
        let caret_byte = doc.buffer.point_to_byte(doc.cursor.head);
        self.find_matches = find_all_matches(&text, &self.find_query);
        self.find_active_idx = if self.find_matches.is_empty() {
            None
        } else {
            let idx = self
                .find_matches
                .iter()
                .position(|&(s, _)| s >= caret_byte)
                .unwrap_or(0);
            Some(idx)
        };
    }

    fn step_find_match(&mut self, forward: bool) {
        if self.find_matches.is_empty() {
            return;
        }
        let len = self.find_matches.len();
        let next = match self.find_active_idx {
            Some(i) if forward => (i + 1) % len,
            Some(i) => {
                if i == 0 {
                    len - 1
                } else {
                    i - 1
                }
            }
            None => 0,
        };
        self.find_active_idx = Some(next);
        self.jump_to_active_match();
    }

    fn jump_to_active_match(&mut self) {
        let Some(idx) = self.find_active_idx else {
            return;
        };
        let Some(&(start, end)) = self.find_matches.get(idx) else {
            return;
        };
        if let Some(doc) = self.active_doc_mut() {
            let s = doc.buffer.byte_to_point(start);
            let e = doc.buffer.byte_to_point(end);
            doc.cursor = Cursor::with_selection(s, e);
        }
        self.ensure_cursor_visible();
        self.reset_caret_blink();
    }

    fn scroll_by(&mut self, delta: f32) {
        let max_line = self
            .active_doc()
            .map(|d| d.buffer.line_count().saturating_sub(1) as f32)
            .unwrap_or(0.0);
        self.scroll_line = (self.scroll_line + delta).clamp(0.0, max_line);
    }

    fn ensure_cursor_visible(&mut self) {
        let Some(doc) = self.active_doc() else {
            return;
        };
        let line = doc.cursor.head.line as f32;
        let max_line = doc.buffer.line_count().saturating_sub(1) as f32;
        let margin = 2.0;

        if line < self.scroll_line + margin {
            self.scroll_line = (line - margin).max(0.0);
        } else if line >= self.scroll_line + DEFAULT_VIEWPORT_ROWS - margin {
            self.scroll_line = (line - DEFAULT_VIEWPORT_ROWS + margin + 1.0).clamp(0.0, max_line);
        }
    }

    fn reset_caret_blink(&mut self) {
        self.caret_visible = true;
    }

    /// Inserts typed text with smart auto-closing pairs (`()`, `[]`, `{}`, `""`, `''`).
    /// Always places the caret strictly BETWEEN the opening and closing characters.
    fn insert_with_autopairs(&mut self, s: &str) {
        let mut chars = s.chars();
        let (Some(ch), None) = (chars.next(), chars.next()) else {
            self.insert_text_at_cursor(s, true);
            return;
        };

        let closing = match ch {
            '(' => Some(')'),
            '[' => Some(']'),
            '{' => Some('}'),
            '"' => Some('"'),
            '\'' => Some('\''),
            _ => None,
        };

        let is_closing = matches!(ch, ')' | ']' | '}' | '"' | '\'');

        // Overtype: if the user types the closing char that is already directly after the caret,
        // just advance past it without duplicating.
        if is_closing
            && let Some(doc) = self.active_doc_mut()
            && !doc.cursor.has_selection()
        {
            let head_byte = doc.buffer.point_to_byte(doc.cursor.head);
            let next_byte = next_char_boundary(&doc.buffer, head_byte);
            if next_byte > head_byte
                && doc.buffer.byte_slice(head_byte, next_byte).as_deref() == Some(s)
            {
                doc.cursor.move_to(doc.buffer.byte_to_point(next_byte), false);
                return;
            }
        }

        if let Some(close_ch) = closing {
            let Some(doc_id) = self.tabs.active_tab().map(|t| t.document_id) else {
                return;
            };
            if let Some(doc) = self.docs.get_mut(&doc_id) {
                let before = doc.cursor;
                if doc.cursor.has_selection() {
                    // Wrap the active selection in the pair and keep it selected inside.
                    let r = doc.cursor.selection_range();
                    let start_byte = doc.buffer.point_to_byte(r.start);
                    let end_byte = doc.buffer.point_to_byte(r.end);
                    let old_text = doc
                        .buffer
                        .byte_slice(start_byte, end_byte)
                        .unwrap_or_default();
                    let wrapped = format!("{ch}{old_text}{close_ch}");
                    if let Ok(change) = doc.buffer.replace(start_byte, end_byte, &wrapped) {
                        let inner_start = doc.buffer.byte_to_point(start_byte + ch.len_utf8());
                        let inner_end =
                            doc.buffer.byte_to_point(start_byte + ch.len_utf8() + old_text.len());
                        doc.cursor = Cursor::with_selection(inner_start, inner_end);
                        doc.undo.push(EditRecord {
                            start_byte,
                            old_text,
                            new_text: wrapped,
                            cursor_before: before,
                            cursor_after: doc.cursor,
                        });
                        if let Some(syn) = doc.syntax.as_mut() {
                            let _ = syn.apply_edit(&doc.buffer, &change);
                        }
                        self.tabs.set_dirty(doc_id, doc.buffer.is_dirty());
                    }
                } else {
                    // Empty caret: insert pair and place caret EXACTLY between them.
                    let pos = doc.buffer.point_to_byte(doc.cursor.head);
                    let pair = format!("{ch}{close_ch}");
                    if let Ok(change) = doc.buffer.insert(pos, &pair) {
                        let middle = doc.buffer.byte_to_point(pos + ch.len_utf8());
                        doc.cursor = Cursor::new(middle);
                        doc.undo.push(EditRecord {
                            start_byte: pos,
                            old_text: String::new(),
                            new_text: pair,
                            cursor_before: before,
                            cursor_after: doc.cursor,
                        });
                        if let Some(syn) = doc.syntax.as_mut() {
                            let _ = syn.apply_edit(&doc.buffer, &change);
                        }
                        self.tabs.set_dirty(doc_id, doc.buffer.is_dirty());
                    }
                }
            }
            if self.find_open {
                self.refresh_find_matches();
            }
            return;
        }

        self.insert_text_at_cursor(s, true);
    }

    fn insert_smart_newline(&mut self) {
        let Some(doc_id) = self.tabs.active_tab().map(|t| t.document_id) else {
            return;
        };
        let Some(doc) = self.docs.get_mut(&doc_id) else {
            return;
        };
        let eol = doc.buffer.line_ending().as_str().to_string();
        let line_idx = doc.cursor.head.line as usize;
        let line_text = doc.buffer.line_without_newline(line_idx).unwrap_or_default();
        let indent: String = line_text
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();

        let head_byte = doc.buffer.point_to_byte(doc.cursor.head);
        let line_start_byte = doc.buffer.point_to_byte(Point::new(line_idx as u32, 0));
        let before_caret = doc
            .buffer
            .byte_slice(line_start_byte, head_byte)
            .unwrap_or_default();
        let trimmed_before = before_caret.trim_end();
        let extra = if matches!(
            trimmed_before.chars().last(),
            Some('{' | ':' | '[' | '(')
        ) {
            "    "
        } else {
            ""
        };

        let next_byte = next_char_boundary(&doc.buffer, head_byte);
        let after_ch = doc.buffer.byte_slice(head_byte, next_byte);
        let expand_block = trimmed_before.ends_with('{') && after_ch.as_deref() == Some("}");

        let before = doc.cursor;
        if expand_block {
            let insert_str = format!("{eol}{indent}    {eol}{indent}");
            if let Ok(change) = doc.buffer.insert(head_byte, &insert_str) {
                let mid = doc
                    .buffer
                    .byte_to_point(head_byte + eol.len() + indent.len() + 4);
                doc.cursor = Cursor::new(mid);
                doc.undo.push(EditRecord {
                    start_byte: head_byte,
                    old_text: String::new(),
                    new_text: insert_str,
                    cursor_before: before,
                    cursor_after: doc.cursor,
                });
                if let Some(syn) = doc.syntax.as_mut() {
                    let _ = syn.apply_edit(&doc.buffer, &change);
                }
                self.tabs.set_dirty(doc_id, doc.buffer.is_dirty());
            }
        } else {
            let insert_str = format!("{eol}{indent}{extra}");
            let start_byte = if doc.cursor.has_selection() {
                doc.buffer.point_to_byte(doc.cursor.selection_range().start)
            } else {
                head_byte
            };
            let end_byte = if doc.cursor.has_selection() {
                doc.buffer.point_to_byte(doc.cursor.selection_range().end)
            } else {
                head_byte
            };
            let old_text = doc
                .buffer
                .byte_slice(start_byte, end_byte)
                .unwrap_or_default();
            if let Ok(change) = doc.buffer.replace(start_byte, end_byte, &insert_str) {
                let new_pos = doc.buffer.byte_to_point(start_byte + insert_str.len());
                doc.cursor = Cursor::new(new_pos);
                doc.undo.push(EditRecord {
                    start_byte,
                    old_text,
                    new_text: insert_str,
                    cursor_before: before,
                    cursor_after: doc.cursor,
                });
                if let Some(syn) = doc.syntax.as_mut() {
                    let _ = syn.apply_edit(&doc.buffer, &change);
                }
                self.tabs.set_dirty(doc_id, doc.buffer.is_dirty());
            }
        }
    }

    fn toggle_line_comment(&mut self) {
        let Some(doc_id) = self.tabs.active_tab().map(|t| t.document_id) else {
            return;
        };
        let Some(doc) = self.docs.get_mut(&doc_id) else {
            return;
        };
        let lang = doc.buffer.language_id();
        let (prefix, suffix) = match lang {
            "python" | "toml" | "shellscript" | "powershell" | "yaml" => ("# ", ""),
            "html" | "xml" => ("<!-- ", " -->"),
            _ => ("// ", ""),
        };
        let (start_line, end_line) = if doc.cursor.has_selection() {
            let r = doc.cursor.selection_range();
            (r.start.line as usize, r.end.line as usize)
        } else {
            let l = doc.cursor.head.line as usize;
            (l, l)
        };

        let start_byte = doc.buffer.point_to_byte(Point::new(start_line as u32, 0));
        let end_line_len = doc
            .buffer
            .line_without_newline(end_line)
            .map(|s| s.len())
            .unwrap_or(0);
        let end_byte = doc
            .buffer
            .point_to_byte(Point::new(end_line as u32, end_line_len as u32));
        let eol = doc.buffer.line_ending().as_str();

        let lines: Vec<String> = (start_line..=end_line)
            .map(|l| doc.buffer.line_without_newline(l).unwrap_or_default())
            .collect();
        let all_commented = lines.iter().all(|l| {
            let t = l.trim_start();
            t.starts_with(prefix.trim_end()) && (suffix.is_empty() || t.ends_with(suffix.trim_start()))
        });

        let transformed: Vec<String> = lines
            .into_iter()
            .map(|l| {
                if all_commented {
                    let lead_len = l.len() - l.trim_start().len();
                    let lead = &l[..lead_len];
                    let body = l[lead_len..].strip_prefix(prefix)
                        .or_else(|| l[lead_len..].strip_prefix(prefix.trim_end()))
                        .unwrap_or(&l[lead_len..]);
                    let body = if !suffix.is_empty() {
                        body.strip_suffix(suffix)
                            .or_else(|| body.strip_suffix(suffix.trim_start()))
                            .unwrap_or(body)
                    } else {
                        body
                    };
                    format!("{lead}{body}")
                } else {
                    format!("{prefix}{l}{suffix}")
                }
            })
            .collect();

        let new_text = transformed.join(eol);
        let old_text = doc
            .buffer
            .byte_slice(start_byte, end_byte)
            .unwrap_or_default();
        let before = doc.cursor;
        if let Ok(change) = doc.buffer.replace(start_byte, end_byte, &new_text) {
            doc.undo.push(EditRecord {
                start_byte,
                old_text,
                new_text,
                cursor_before: before,
                cursor_after: doc.cursor,
            });
            if let Some(syn) = doc.syntax.as_mut() {
                let _ = syn.apply_edit(&doc.buffer, &change);
            }
            self.tabs.set_dirty(doc_id, doc.buffer.is_dirty());
        }
    }

    fn duplicate_line_or_selection(&mut self) {
        let Some(doc_id) = self.tabs.active_tab().map(|t| t.document_id) else {
            return;
        };
        let Some(doc) = self.docs.get_mut(&doc_id) else {
            return;
        };
        let eol = doc.buffer.line_ending().as_str().to_string();
        let before = doc.cursor;
        let line_idx = doc.cursor.head.line as usize;
        let line_text = doc.buffer.line_without_newline(line_idx).unwrap_or_default();
        let insert_at = doc
            .buffer
            .point_to_byte(Point::new(line_idx as u32, line_text.len() as u32));
        let dup = format!("{eol}{line_text}");
        if let Ok(change) = doc.buffer.insert(insert_at, &dup) {
            doc.cursor = Cursor::new(Point::new((line_idx + 1) as u32, doc.cursor.head.column));
            doc.undo.push(EditRecord {
                start_byte: insert_at,
                old_text: String::new(),
                new_text: dup,
                cursor_before: before,
                cursor_after: doc.cursor,
            });
            if let Some(syn) = doc.syntax.as_mut() {
                let _ = syn.apply_edit(&doc.buffer, &change);
            }
            self.tabs.set_dirty(doc_id, doc.buffer.is_dirty());
        }
    }

    fn move_lines(&mut self, dir: isize) {
        let Some(doc_id) = self.tabs.active_tab().map(|t| t.document_id) else {
            return;
        };
        let Some(doc) = self.docs.get_mut(&doc_id) else {
            return;
        };
        let line_count = doc.buffer.line_count();
        let cur_line = doc.cursor.head.line as usize;
        let target_line = cur_line as isize + dir;
        if target_line < 0 || target_line >= line_count as isize {
            return;
        }
        let target_line = target_line as usize;
        let (a, b) = if cur_line < target_line {
            (cur_line, target_line)
        } else {
            (target_line, cur_line)
        };
        let eol = doc.buffer.line_ending().as_str().to_string();
        let la = doc.buffer.line_without_newline(a).unwrap_or_default();
        let lb = doc.buffer.line_without_newline(b).unwrap_or_default();
        let start_byte = doc.buffer.point_to_byte(Point::new(a as u32, 0));
        let end_byte = doc
            .buffer
            .point_to_byte(Point::new(b as u32, lb.len() as u32));
        let old_text = doc
            .buffer
            .byte_slice(start_byte, end_byte)
            .unwrap_or_default();
        let new_text = format!("{lb}{eol}{la}");
        let before = doc.cursor;
        if let Ok(change) = doc.buffer.replace(start_byte, end_byte, &new_text) {
            doc.cursor = Cursor::new(Point::new(target_line as u32, doc.cursor.head.column));
            doc.undo.push(EditRecord {
                start_byte,
                old_text,
                new_text,
                cursor_before: before,
                cursor_after: doc.cursor,
            });
            if let Some(syn) = doc.syntax.as_mut() {
                let _ = syn.apply_edit(&doc.buffer, &change);
            }
            self.tabs.set_dirty(doc_id, doc.buffer.is_dirty());
        }
    }

    fn active_doc(&self) -> Option<&OpenDoc> {
        let id = self.tabs.active_tab()?.document_id;
        self.docs.get(&id)
    }

    fn active_doc_mut(&mut self) -> Option<&mut OpenDoc> {
        let id = self.tabs.active_tab()?.document_id;
        self.docs.get_mut(&id)
    }

    fn apply_plugin_ui(&mut self, commands: Vec<PluginUiCommand>) {
        for cmd in commands {
            match cmd {
                PluginUiCommand::RegisterCommand(c) => {
                    self.commands.register(c);
                }
                PluginUiCommand::SetStatusBarItem(item) => {
                    self.plugin_status_items.retain(|i| i.id != item.id);
                    self.plugin_status_items.push(item);
                }
                PluginUiCommand::RemoveStatusBarItem { id } => {
                    self.plugin_status_items.retain(|i| i.id != id);
                }
                PluginUiCommand::SetDiagnostics { uri, items } => {
                    self.diagnostics.set(uri, items);
                }
                PluginUiCommand::SetTreeItems { .. } => {
                    // Tree view rendering for plugin panels will be added next.
                }
                PluginUiCommand::Notify { message, .. } => {
                    self.status_notice = Some(message);
                }
            }
        }
    }

    fn register_plugin_lsp_specs(&mut self, specs: Vec<PluginLspSpec>) {
        for spec in specs {
            self.lsp_specs.retain(|s| s.id != spec.id);
            self.lsp_specs.push(LspServerSpec {
                id: spec.id,
                language_ids: spec.language_ids,
                command: spec.command,
                args: spec.args,
                env: spec.env,
                download_url: spec.download_url,
            });
        }
    }

    fn notify_plugins_open(&mut self, buffer: &Buffer) {
        let cmds = self
            .plugin_host
            .as_mut()
            .map(|h| h.notify_document_open(buffer))
            .unwrap_or_default();
        self.apply_plugin_ui(cmds);
    }

    fn ensure_lsp_for_document(&mut self, language_id: &str, uri: &str, text: &str) {
        let Some(spec) = self
            .lsp_specs
            .iter()
            .find(|s| s.matches_language(language_id))
            .cloned()
        else {
            return;
        };

        if !self.lsp_clients.contains_key(&spec.id) {
            let root_uri = self
                .workspace
                .as_ref()
                .map(|ws| format!("file:///{}", ws.root().to_string_lossy().replace('\\', "/")));
            match LspClient::spawn(&spec) {
                Ok((client, rx)) => {
                    client.initialize_and_open_bg(
                        root_uri,
                        uri.to_string(),
                        language_id.to_string(),
                        text.to_string(),
                    );
                    self.lsp_receivers.push(rx);
                    self.lsp_clients.insert(spec.id.clone(), client);
                    return;
                }
                Err(err) => {
                    self.status_notice = Some(format!("LSP '{}': {err}", spec.id));
                    return;
                }
            }
        }

        if let Some(client) = self.lsp_clients.get(&spec.id) {
            let _ = client.did_open(uri, language_id, 0, text);
        }
    }

    fn notify_lsp_save(&mut self, language_id: &str, uri: &str) {
        if let Some(spec) = self
            .lsp_specs
            .iter()
            .find(|s| s.matches_language(language_id))
            && let Some(client) = self.lsp_clients.get(&spec.id)
        {
            let _ = client.did_save(uri);
        }
    }

    fn drain_lsp_events(&mut self) {
        let mut exited = Vec::new();
        for rx in &mut self.lsp_receivers {
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    LspEvent::Diagnostics { uri, items } => {
                        self.diagnostics.set(uri, items);
                    }
                    LspEvent::ServerExited { server_id } => {
                        exited.push(server_id);
                    }
                    LspEvent::Notification { .. } => {}
                }
            }
        }
        for id in exited {
            self.lsp_clients.remove(&id);
        }
    }

    fn resolve_workspace_path(&self, raw: &str) -> Result<PathBuf, String> {
        let candidate = Path::new(raw);
        let ws_root = self.workspace.as_ref().map(|w| w.root());
        let joined = if candidate.is_absolute() {
            candidate.to_path_buf()
        } else if let Some(root) = ws_root {
            root.join(candidate)
        } else {
            return Err("No workspace is currently open".to_string());
        };

        if let Some(root) = ws_root {
            let root_canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
            let target_canon = joined
                .canonicalize()
                .map_err(|e| format!("Cannot resolve path '{}': {e}", joined.display()))?;
            if !target_canon.starts_with(&root_canon) {
                return Err(format!(
                    "Path '{}' is outside the workspace root",
                    raw
                ));
            }
            return Ok(target_canon);
        }

        Ok(joined)
    }

    fn handle_mcp_request(&mut self, req: McpRequest) -> Option<Task<Message>> {
        use serde_json::json;

        let McpRequest {
            tool_name,
            arguments,
            respond,
        } = req;

        if tool_name == "run_terminal_command" {
            let cmd = arguments
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if cmd.is_empty() {
                let _ = respond.send(Err("Missing non-empty 'command' argument".to_string()));
                return None;
            }
            let cwd = self
                .workspace
                .as_ref()
                .map(|ws| ws.root().to_path_buf())
                .or_else(|| {
                    self.active_doc()
                        .and_then(|d| d.buffer.path())
                        .and_then(|p| p.parent())
                        .map(|p| p.to_path_buf())
                })
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
            self.terminal_open = true;
            self.problems_open = false;
            self.terminal_running = true;

            let respond = Arc::new(Mutex::new(Some(respond)));
            let cmd_for_reply = cmd.clone();
            return Some(Task::perform(
                async move {
                    let res = tokio::task::spawn_blocking(move || run_shell_command(&cmd, &cwd))
                        .await
                        .unwrap_or_else(|e| RunOutput {
                            command_label: cmd_for_reply.clone(),
                            output: format!("Task error: {e}"),
                            success: false,
                        });
                    if let Some(tx) = respond.lock().ok().and_then(|mut g| g.take()) {
                        let _ = tx.send(Ok(json!({
                            "command": res.command_label,
                            "success": res.success,
                            "output": res.output,
                        })));
                    }
                    res
                },
                Message::CommandFinished,
            ));
        }

        let result: Result<serde_json::Value, String> = match tool_name.as_str() {
            "get_workspace_info" => {
                let (errors, warnings) = self.diagnostics.counts();
                let active_tab = self.tabs.active_tab().map(|t| {
                    json!({
                        "title": t.title,
                        "path": t.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
                        "dirty": t.dirty,
                    })
                });
                Ok(json!({
                    "workspace": self.workspace.as_ref().map(|w| w.root().to_string_lossy().into_owned()),
                    "git_branch": self.git.branch,
                    "open_tab_count": self.tabs.tabs().len(),
                    "active_tab": active_tab,
                    "diagnostics": { "errors": errors, "warnings": warnings },
                }))
            }
            "list_open_tabs" => {
                let active_id = self.tabs.active_id();
                let tabs: Vec<_> = self
                    .tabs
                    .tabs()
                    .iter()
                    .map(|t| {
                        json!({
                            "id": t.id.0,
                            "title": t.title,
                            "path": t.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
                            "dirty": t.dirty,
                            "active": Some(t.id) == active_id,
                        })
                    })
                    .collect();
                Ok(json!({ "tabs": tabs }))
            }
            "read_active_buffer" => {
                let Some(doc) = self.active_doc() else {
                    return {
                        let _ = respond.send(Err("No active editor buffer".to_string()));
                        None
                    };
                };
                let total_lines = doc.buffer.line_count();
                let start_line = arguments
                    .get("start_line")
                    .and_then(|v| v.as_u64())
                    .map(|n| n.max(1) as usize);
                let end_line = arguments
                    .get("end_line")
                    .and_then(|v| v.as_u64())
                    .map(|n| n.max(1) as usize);
                let content = match (start_line, end_line) {
                    (Some(s), Some(e)) => {
                        let s0 = s.saturating_sub(1).min(total_lines);
                        let e0 = e.min(total_lines);
                        let mut out = String::new();
                        for l in s0..e0 {
                            if let Some(line_str) = doc.buffer.line(l) {
                                out.push_str(&line_str);
                            }
                        }
                        out
                    }
                    _ => doc.buffer.as_string(),
                };
                Ok(json!({
                    "path": doc.buffer.path().map(|p| p.to_string_lossy().into_owned()),
                    "language_id": doc.buffer.language_id(),
                    "dirty": doc.buffer.is_dirty(),
                    "total_lines": total_lines,
                    "content": content,
                }))
            }
            "edit_active_buffer" => {
                let replacement = arguments
                    .get("replacement")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "Missing 'replacement' string".to_string());
                match replacement {
                    Err(e) => Err(e),
                    Ok(replacement) => {
                        let Some(doc_id) = self.tabs.active_tab().map(|t| t.document_id) else {
                            let _ = respond.send(Err("No active editor buffer".to_string()));
                            return None;
                        };
                        let Some(doc) = self.docs.get_mut(&doc_id) else {
                            let _ = respond.send(Err("Active document not found".to_string()));
                            return None;
                        };

                        let target = arguments.get("target").and_then(|v| v.as_str());
                        let start_line = arguments
                            .get("start_line")
                            .and_then(|v| v.as_u64())
                            .map(|n| n as usize);
                        let end_line = arguments
                            .get("end_line")
                            .and_then(|v| v.as_u64())
                            .map(|n| n as usize);

                        let range_res: Result<(usize, usize), String> = if let Some(t) = target {
                            let full = doc.buffer.as_string();
                            match full.find(t) {
                                Some(start) => Ok((start, start + t.len())),
                                None => Err("Target substring not found in active buffer".to_string()),
                            }
                        } else if let (Some(s1), Some(e1)) = (start_line, end_line) {
                            let total = doc.buffer.line_count();
                            if s1 < 1 || e1 < s1 || e1 > total {
                                Err(format!(
                                    "Invalid line range {s1}..={e1} (buffer has {total} lines)"
                                ))
                            } else {
                                let start_byte =
                                    doc.buffer.point_to_byte(Point::new((s1 - 1) as u32, 0));
                                let end_line_len = doc
                                    .buffer
                                    .line_without_newline(e1 - 1)
                                    .map(|s| s.len())
                                    .unwrap_or(0);
                                let end_byte = doc.buffer.point_to_byte(Point::new(
                                    (e1 - 1) as u32,
                                    end_line_len as u32,
                                ));
                                Ok((start_byte, end_byte))
                            }
                        } else {
                            Err("Provide either 'target' or both 'start_line' and 'end_line'".to_string())
                        };

                        match range_res {
                            Err(e) => Err(e),
                            Ok((start_byte, end_byte)) => {
                                let before = doc.cursor;
                                let old_text = doc
                                    .buffer
                                    .byte_slice(start_byte, end_byte)
                                    .unwrap_or_default();
                                match doc.buffer.replace(start_byte, end_byte, replacement) {
                                    Ok(change) => {
                                        let new_pos =
                                            doc.buffer.byte_to_point(start_byte + replacement.len());
                                        doc.cursor = Cursor::new(new_pos);
                                        doc.undo.push(EditRecord {
                                            start_byte,
                                            old_text,
                                            new_text: replacement.to_string(),
                                            cursor_before: before,
                                            cursor_after: doc.cursor,
                                        });
                                        if let Some(syn) = doc.syntax.as_mut() {
                                            let _ = syn.apply_edit(&doc.buffer, &change);
                                        }
                                        let line_count = doc.buffer.line_count();
                                        let dirty = doc.buffer.is_dirty();
                                        self.tabs.set_dirty(doc_id, dirty);
                                        if self.find_open {
                                            self.refresh_find_matches();
                                        }
                                        self.reset_caret_blink();
                                        Ok(json!({
                                            "ok": true,
                                            "line_count": line_count,
                                            "dirty": dirty,
                                        }))
                                    }
                                    Err(err) => Err(err.to_string()),
                                }
                            }
                        }
                    }
                }
            }
            "open_file" => {
                let raw = arguments
                    .get("path")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if raw.is_empty() {
                    Err("Missing 'path' argument".to_string())
                } else {
                    match self.resolve_workspace_path(raw) {
                        Err(e) => Err(e),
                        Ok(path) => {
                            if !path.is_file() {
                                Err(format!("Not a file: '{}'", path.display()))
                            } else {
                                self.open_file(path.clone());
                                if let Some(line_1) =
                                    arguments.get("line").and_then(|v| v.as_u64())
                                {
                                    let target = line_1.saturating_sub(1) as u32;
                                    if let Some(doc) = self.active_doc_mut() {
                                        let max = doc.buffer.line_count().saturating_sub(1) as u32;
                                        doc.cursor = Cursor::new(Point::new(target.min(max), 0));
                                    }
                                    self.ensure_cursor_visible();
                                    self.reset_caret_blink();
                                }
                                Ok(json!({
                                    "opened": true,
                                    "path": path.to_string_lossy().into_owned(),
                                }))
                            }
                        }
                    }
                }
            }
            "save_active_file" => {
                let Some(doc_id) = self.tabs.active_tab().map(|t| t.document_id) else {
                    let _ = respond.send(Err("No active editor buffer".to_string()));
                    return None;
                };
                let path = self
                    .docs
                    .get(&doc_id)
                    .and_then(|d| d.buffer.path().map(|p| p.to_path_buf()));
                let Some(path) = path else {
                    let _ = respond.send(Err(
                        "Active buffer has no file path yet (use Save As in UI)".to_string(),
                    ));
                    return None;
                };
                self.save_active_doc(false);
                let _ = respond.send(Ok(json!({
                    "saved": true,
                    "path": path.to_string_lossy().into_owned(),
                })));
                return Some(self.refresh_git_async());
            }
            "read_file" => {
                let raw = arguments
                    .get("path")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if raw.is_empty() {
                    Err("Missing 'path' argument".to_string())
                } else {
                    match self.resolve_workspace_path(raw) {
                        Err(e) => Err(e),
                        Ok(path) => match std::fs::read_to_string(&path) {
                            Ok(full) => {
                                let lines: Vec<&str> = full.lines().collect();
                                let total_lines = lines.len();
                                let start_line = arguments
                                    .get("start_line")
                                    .and_then(|v| v.as_u64())
                                    .map(|n| n.max(1) as usize);
                                let end_line = arguments
                                    .get("end_line")
                                    .and_then(|v| v.as_u64())
                                    .map(|n| n.max(1) as usize);
                                let content = match (start_line, end_line) {
                                    (Some(s), Some(e)) => {
                                        let s0 = s.saturating_sub(1).min(total_lines);
                                        let e0 = e.min(total_lines);
                                        lines[s0..e0].join("\n")
                                    }
                                    _ => full,
                                };
                                Ok(json!({
                                    "path": path.to_string_lossy().into_owned(),
                                    "total_lines": total_lines,
                                    "content": content,
                                }))
                            }
                            Err(err) => Err(format!("Failed to read '{}': {err}", path.display())),
                        },
                    }
                }
            }
            "get_diagnostics" => {
                let items: Vec<_> = self
                    .diagnostics
                    .all()
                    .map(|d| {
                        let severity = match d.severity {
                            Severity::Error => "error",
                            Severity::Warning => "warning",
                            Severity::Info => "info",
                        };
                        json!({
                            "uri": d.uri,
                            "line": d.range.start.line + 1,
                            "column": d.range.start.column + 1,
                            "severity": severity,
                            "message": d.message,
                            "source": d.source,
                        })
                    })
                    .collect();
                Ok(json!({ "diagnostics": items }))
            }
            "search_workspace" => {
                let query = arguments
                    .get("query")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if query.trim().is_empty() {
                    Err("Missing non-empty 'query' argument".to_string())
                } else {
                    let matches: Vec<_> = self
                        .search_workspace(query)
                        .into_iter()
                        .map(|(path, line, snippet)| {
                            json!({
                                "path": path.to_string_lossy().into_owned(),
                                "line": line,
                                "snippet": snippet,
                            })
                        })
                        .collect();
                    Ok(json!({ "query": query, "matches": matches }))
                }
            }
            other => Err(format!("Unknown MCP tool: '{other}'")),
        };

        let _ = respond.send(result);
        None
    }
}

fn toolbar_button<'a>(label: &'a str, msg: Message, theme: &Theme) -> Element<'a, Message> {
    let fg = theme.foreground;
    let hover_bg = theme.active_line_bg;
    button(text(label).size(12).color(to_iced(fg)))
        .padding([4, 8])
        .style(move |_, status| button::Style {
            background: match status {
                button::Status::Hovered | button::Status::Pressed => {
                    Some(to_iced(hover_bg).into())
                }
                _ => None,
            },
            text_color: to_iced(fg),
            border: Border::default().rounded(4),
            ..Default::default()
        })
        .on_press(msg)
        .into()
}

fn collect_nodes(nodes: &[FileNode], out: &mut Vec<PathBuf>) {
    for n in nodes {
        if n.is_dir {
            collect_nodes(&n.children, out);
        } else {
            out.push(n.path.clone());
        }
    }
}

fn register_builtin_commands(reg: &mut CommandRegistry, lang: UiLang) {
    let s = Strings::new(lang);
    for &(id, title, cat) in s.builtin_commands() {
        reg.register(PaletteCommand {
            id: id.to_string(),
            title: title.to_string(),
            category: Some(cat.to_string()),
        });
    }
}

pub fn run(initial_path: Option<PathBuf>) -> iced::Result {
    iced::application(QuarkApp::title, QuarkApp::update, QuarkApp::view)
        .subscription(QuarkApp::subscription)
        .theme(|_| IcedTheme::Dark)
        .window_size((1320.0, 820.0))
        .run_with(move || QuarkApp::new(initial_path.clone()))
}
