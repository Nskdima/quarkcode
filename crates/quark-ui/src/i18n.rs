#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UiLang {
    #[default]
    Ru,
    En,
}

impl UiLang {
    pub fn code(self) -> &'static str {
        match self {
            Self::Ru => "ru",
            Self::En => "en",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Ru => "Русский",
            Self::En => "English",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Strings {
    pub lang: UiLang,
}

impl Strings {
    pub const fn new(lang: UiLang) -> Self {
        Self { lang }
    }

    pub fn btn_folder(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Папка",
            UiLang::En => "Folder",
        }
    }

    pub fn btn_file(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Файл",
            UiLang::En => "File",
        }
    }

    pub fn btn_find(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Поиск",
            UiLang::En => "Find",
        }
    }

    pub fn btn_commands(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Команды",
            UiLang::En => "Commands",
        }
    }

    pub fn btn_plugins(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Плагины",
            UiLang::En => "Plugins",
        }
    }

    pub fn btn_settings(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Настройки",
            UiLang::En => "Settings",
        }
    }

    pub fn explorer_title(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "ПРОВОДНИК",
            UiLang::En => "EXPLORER",
        }
    }

    pub fn open_folder_ellipsis(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Открыть папку…",
            UiLang::En => "Open Folder…",
        }
    }

    pub fn empty_state(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Откройте файл или папку, чтобы начать работу",
            UiLang::En => "Open a file or folder to get started",
        }
    }

    pub fn find_placeholder(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Поиск…",
            UiLang::En => "Find…",
        }
    }

    pub fn palette_placeholder(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Введите команду…",
            UiLang::En => "Type a command…",
        }
    }

    pub fn status_line_col(self, line: u32, col: u32) -> String {
        match self.lang {
            UiLang::Ru => format!("Стр {line}, Стб {col}"),
            UiLang::En => format!("Ln {line}, Col {col}"),
        }
    }

    pub fn status_saved(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Сохранено",
            UiLang::En => "Saved",
        }
    }

    pub fn err_open(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Ошибка открытия",
            UiLang::En => "Open error",
        }
    }

    pub fn err_save(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Ошибка сохранения",
            UiLang::En => "Save error",
        }
    }

    pub fn plugins_title(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Плагины (.qkcode)",
            UiLang::En => "Plugins (.qkcode)",
        }
    }

    pub fn install_qkcode_btn(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Установить .qkcode…",
            UiLang::En => "Install .qkcode…",
        }
    }

    pub fn plugins_empty(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Пока нет установленных плагинов. Выберите пакет .qkcode.",
            UiLang::En => "No plugins installed yet. Select a .qkcode package.",
        }
    }

    pub fn plugins_installed_ok(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Плагин установлен (stub-режим)",
            UiLang::En => "Plugin installed (stub mode)",
        }
    }

    pub fn plugins_install_err(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Ошибка установки плагина",
            UiLang::En => "Plugin install error",
        }
    }

    pub fn plugins_hint(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Каталог кэша: %LOCALAPPDATA%\\QuarkCode\\plugins",
            UiLang::En => "Cache dir: %LOCALAPPDATA%\\QuarkCode\\plugins",
        }
    }

    pub fn settings_title(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Настройки",
            UiLang::En => "Settings",
        }
    }

    pub fn settings_language(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Язык интерфейса",
            UiLang::En => "Interface language",
        }
    }

    pub fn settings_close(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Закрыть",
            UiLang::En => "Close",
        }
    }

    pub fn cmd_remove(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Выгрузить",
            UiLang::En => "Unload",
        }
    }

    pub fn goto_placeholder(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Номер строки…",
            UiLang::En => "Line number…",
        }
    }

    pub fn problems_title(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "ПРОБЛЕМЫ",
            UiLang::En => "PROBLEMS",
        }
    }

    pub fn problems_empty(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Ошибок и предупреждений нет",
            UiLang::En => "No errors or warnings",
        }
    }

    pub fn catalog_load_btn(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Каталог",
            UiLang::En => "Catalog",
        }
    }

    pub fn catalog_install_btn(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Установить",
            UiLang::En => "Install",
        }
    }

    pub fn catalog_installed_badge(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Установлено",
            UiLang::En => "Installed",
        }
    }

    pub fn catalog_installed_tab(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Установленные",
            UiLang::En => "Installed",
        }
    }

    pub fn catalog_loading(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Загрузка каталога…",
            UiLang::En => "Loading catalog…",
        }
    }

    pub fn settings_font_size(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Размер шрифта",
            UiLang::En => "Font size",
        }
    }

    pub fn settings_theme(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Тема оформления",
            UiLang::En => "Theme",
        }
    }

    pub fn settings_mcp(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "MCP-сервер (localhost)",
            UiLang::En => "MCP Server (localhost)",
        }
    }

    pub fn mcp_enable_btn(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Включить",
            UiLang::En => "Enable",
        }
    }

    pub fn mcp_disable_btn(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Выключить",
            UiLang::En => "Disable",
        }
    }

    pub fn mcp_copy_config_btn(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Скопировать MCP-конфиг",
            UiLang::En => "Copy MCP Config",
        }
    }

    pub fn mcp_copied_notice(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "MCP-конфиг скопирован в буфер обмена",
            UiLang::En => "MCP config copied to clipboard",
        }
    }

    pub fn mcp_started_notice(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "MCP-сервер запущен",
            UiLang::En => "MCP server started",
        }
    }

    pub fn mcp_stopped_notice(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "MCP-сервер остановлен",
            UiLang::En => "MCP server stopped",
        }
    }

    pub fn quick_open_placeholder(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Открыть файл по имени…",
            UiLang::En => "Open file by name…",
        }
    }

    pub fn project_search_placeholder(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Поиск по всему проекту…",
            UiLang::En => "Search in workspace…",
        }
    }

    pub fn new_file_placeholder(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Имя нового файла (Enter)…",
            UiLang::En => "New file name (Enter)…",
        }
    }

    pub fn new_folder_placeholder(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Имя новой папки (Enter)…",
            UiLang::En => "New folder name (Enter)…",
        }
    }

    pub fn close_confirm_title(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Несохранённые изменения",
            UiLang::En => "Unsaved Changes",
        }
    }

    pub fn close_confirm_save(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Сохранить",
            UiLang::En => "Save",
        }
    }

    pub fn close_confirm_discard(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Не сохранять",
            UiLang::En => "Don't Save",
        }
    }

    pub fn close_confirm_cancel(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Отмена",
            UiLang::En => "Cancel",
        }
    }

    pub fn btn_run(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Запуск",
            UiLang::En => "Run",
        }
    }

    pub fn btn_terminal(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Терминал",
            UiLang::En => "Terminal",
        }
    }

    pub fn terminal_title(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "ТЕРМИНАЛ / ВЫВОД",
            UiLang::En => "TERMINAL / OUTPUT",
        }
    }

    pub fn terminal_placeholder(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Введите команду (например, cargo test, python --version)…",
            UiLang::En => "Type a command (e.g. cargo test, python --version)…",
        }
    }

    pub fn terminal_clear(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Очистить",
            UiLang::En => "Clear",
        }
    }

    pub fn terminal_running(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Выполняется…",
            UiLang::En => "Running…",
        }
    }

    pub fn run_no_file(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Сначала сохраните файл на диск, чтобы его запустить.",
            UiLang::En => "Save the file to disk before running it.",
        }
    }

    pub fn run_unsupported(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Нет встроенного раннера для языка",
            UiLang::En => "No built-in runner for language",
        }
    }

    pub fn catalog_empty(self) -> &'static str {
        match self.lang {
            UiLang::Ru => "Каталог пуст или ещё не загружен.",
            UiLang::En => "Catalog is empty or not loaded yet.",
        }
    }

    pub fn builtin_commands(self) -> &'static [(&'static str, &'static str, &'static str)] {
        match self.lang {
            UiLang::Ru => &[
                ("core.openFolder", "Открыть папку…", "Файл"),
                ("core.openFile", "Открыть файл…", "Файл"),
                ("core.save", "Сохранить", "Файл"),
                ("core.saveAs", "Сохранить как…", "Файл"),
                ("core.closeTab", "Закрыть вкладку", "Файл"),
                ("core.nextTab", "Следующая вкладка", "Вид"),
                ("core.toggleSidebar", "Показать/скрыть проводник", "Вид"),
                ("core.find", "Поиск по файлу", "Правка"),
                ("core.selectAll", "Выделить всё", "Правка"),
                ("core.undo", "Отменить", "Правка"),
                ("core.redo", "Повторить", "Правка"),
                ("core.plugins", "Управление плагинами…", "Расширения"),
                ("core.settings", "Открыть настройки…", "Настройки"),
                ("core.gotoLine", "Перейти к строке…", "Правка"),
                ("core.toggleProblems", "Показать/скрыть проблемы", "Вид"),
                ("core.zoomIn", "Увеличить шрифт", "Вид"),
                ("core.zoomOut", "Уменьшить шрифт", "Вид"),
                ("core.zoomReset", "Сбросить масштаб шрифта", "Вид"),
                ("core.runFile", "Запустить текущий файл (F5)", "Запуск"),
                ("core.toggleTerminal", "Показать/скрыть терминал (Ctrl+J)", "Вид"),
                ("core.toggleComment", "Закомментировать/раскомментировать (Ctrl+/)", "Правка"),
                ("core.duplicateLine", "Дублировать строку (Ctrl+D)", "Правка"),
                ("core.moveLineUp", "Переместить строку вверх (Alt+Up)", "Правка"),
                ("core.moveLineDown", "Переместить строку вниз (Alt+Down)", "Правка"),
                ("core.toggleMcp", "Включить/выключить MCP-сервер", "Расширения"),
            ],
            UiLang::En => &[
                ("core.openFolder", "Open Folder…", "File"),
                ("core.openFile", "Open File…", "File"),
                ("core.save", "Save", "File"),
                ("core.saveAs", "Save As…", "File"),
                ("core.closeTab", "Close Tab", "File"),
                ("core.nextTab", "Next Tab", "View"),
                ("core.toggleSidebar", "Toggle Explorer", "View"),
                ("core.find", "Find in File", "Edit"),
                ("core.selectAll", "Select All", "Edit"),
                ("core.undo", "Undo", "Edit"),
                ("core.redo", "Redo", "Edit"),
                ("core.plugins", "Manage Plugins…", "Extensions"),
                ("core.settings", "Open Settings…", "Settings"),
                ("core.gotoLine", "Go to Line…", "Edit"),
                ("core.toggleProblems", "Toggle Problems", "View"),
                ("core.zoomIn", "Zoom In", "View"),
                ("core.zoomOut", "Zoom Out", "View"),
                ("core.zoomReset", "Reset Font Size", "View"),
                ("core.runFile", "Run Active File (F5)", "Run"),
                ("core.toggleTerminal", "Toggle Terminal (Ctrl+J)", "View"),
                ("core.toggleComment", "Toggle Line Comment (Ctrl+/)", "Edit"),
                ("core.duplicateLine", "Duplicate Line (Ctrl+D)", "Edit"),
                ("core.moveLineUp", "Move Line Up (Alt+Up)", "Edit"),
                ("core.moveLineDown", "Move Line Down (Alt+Down)", "Edit"),
                ("core.toggleMcp", "Toggle MCP Server", "Extensions"),
            ],
        }
    }
}
