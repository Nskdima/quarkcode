use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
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
    Buffer, CommandRegistry, Cursor, DiagnosticStore, DocumentId, EditRecord, FileNode,
    PaletteCommand, Point, StatusBarItem, TabId, TabManager, Theme, UndoStack, Workspace,
};
use quark_lsp::{LspClient, LspEvent, LspServerSpec};
use quark_plugin_api::{PluginLspSpec, PluginUiCommand};
use quark_plugin_host::PluginHost;
use quark_syntax::{LanguageRegistry, SyntaxDocument};
use tokio::sync::mpsc;

use crate::colors::{to_iced, to_iced_alpha};
use crate::editor_view::EditorView;
use crate::i18n::{Strings, UiLang};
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
const DEFAULT_VIEWPORT_ROWS: f32 = 28.0;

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
    ToggleSettings,
    SetLanguage(UiLang),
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
    settings_open: bool,
    lang: UiLang,
    plugin_host: Option<PluginHost>,
    lsp_specs: Vec<LspServerSpec>,
    lsp_clients: HashMap<String, LspClient>,
    lsp_receivers: Vec<mpsc::UnboundedReceiver<LspEvent>>,
    caret_visible: bool,
    shift_held: bool,
    status_notice: Option<String>,
}

impl QuarkApp {
    pub fn new(initial_path: Option<PathBuf>) -> (Self, Task<Message>) {
        let lang = UiLang::default();
        let mut commands = CommandRegistry::new();
        register_builtin_commands(&mut commands, lang);

        let mut app = Self {
            theme: Theme::quark_dark(),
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
            settings_open: false,
            lang,
            plugin_host: PluginHost::with_default_dir(),
            lsp_specs: Vec::new(),
            lsp_clients: HashMap::new(),
            lsp_receivers: Vec::new(),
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

        (app, Task::none())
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
        Subscription::batch([
            event::listen().map(Message::EventOccurred),
            time::every(Duration::from_millis(530)).map(|_| Message::CaretBlink),
        ])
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
                if let Ok(tab) = self.tabs.close(id) {
                    self.docs.remove(&tab.document_id);
                    self.refresh_find_matches();
                }
            }
            Message::SaveActive => self.save_active_doc(false),
            Message::SaveActiveAs => self.save_active_doc(true),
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
            }
            Message::EditorClick {
                point,
                click_count,
                extend,
            } => {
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

        let base_layout = column![
            top_bar,
            top_divider,
            main_area,
            bottom_divider,
            self.view_status_bar()
        ]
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
            container(text(header_title).size(11).color(to_iced(theme.muted)))
                .padding([6, 8])
                .into(),
        ];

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
                ]
                .spacing(5)
                .align_y(Alignment::Center);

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

        let header = row![
            text(s.plugins_title()).size(15).color(to_iced(theme.foreground)),
            container(text("")).width(Length::Fill),
            toolbar_button(s.install_qkcode_btn(), Message::InstallPluginDialog, theme),
            toolbar_button("x", Message::TogglePlugins, theme),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let mut list = column![].spacing(6);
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
                let meta = format!("{} v{}  ({})", pkg.manifest.name, pkg.manifest.version, pkg.manifest.id);
                list = list.push(
                    container(
                        row![
                            column![
                                text(meta).size(12).color(to_iced(theme.foreground)),
                                text(&pkg.manifest.description)
                                    .size(11)
                                    .color(to_iced(theme.muted)),
                            ]
                            .spacing(2),
                            container(text("")).width(Length::Fill),
                            toolbar_button(s.cmd_remove(), Message::UnloadPlugin(id), theme),
                        ]
                        .align_y(Alignment::Center),
                    )
                    .padding(8)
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

        let card = container(
            column![
                header,
                horizontal_rule(1),
                scrollable(list).height(Length::Shrink),
                text(s.plugins_hint()).size(11).color(to_iced(theme.muted)),
            ]
            .spacing(10)
            .padding(14),
        )
        .width(580)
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
                top: 64.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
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

        let card = container(
            column![header, horizontal_rule(1), lang_row]
                .spacing(14)
                .padding(16),
        )
        .width(460)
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

        let mut left = row![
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
        .spacing(10)
        .align_y(Alignment::Center);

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
        self.workspace = Some(Workspace::open(root));
        self.sidebar_visible = true;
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
                    self.palette_open = !self.palette_open;
                    self.palette_query.clear();
                    self.palette_selected = 0;
                    if self.palette_open {
                        self.find_open = false;
                        return text_input::focus(text_input::Id::new(PALETTE_INPUT_ID));
                    }
                    return Task::none();
                }
                Code::Comma => {
                    self.settings_open = !self.settings_open;
                    self.plugins_open = false;
                    self.palette_open = false;
                    return Task::none();
                }
                Code::KeyF => {
                    self.find_open = true;
                    self.palette_open = false;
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
                Code::Delete if !self.palette_open && !self.find_open => {
                    self.delete_word(true);
                    self.ensure_cursor_visible();
                    return Task::none();
                }
                _ => {}
            }
        }

        // Do not send typing into editor while an overlay text input is open.
        if self.palette_open || self.find_open {
            if self.find_open && key == Key::Named(Named::Enter) && modifiers.shift() {
                self.step_find_match(false);
            }
            return Task::none();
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
            Key::Named(Named::Enter) => {
                let eol = self
                    .active_doc()
                    .map(|d| d.buffer.line_ending().as_str())
                    .unwrap_or("\n");
                self.insert_text_at_cursor(eol, false);
            }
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
                    self.insert_text_at_cursor(s, true);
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
            let before = doc.cursor;
            let old_text = doc
                .buffer
                .byte_slice(prev_byte, head_byte)
                .unwrap_or_default();
            if let Ok(change) = doc.buffer.delete(prev_byte, head_byte) {
                doc.cursor = Cursor::new(doc.buffer.byte_to_point(prev_byte));
                doc.undo.push_coalesced(
                    EditRecord {
                        start_byte: prev_byte,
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
