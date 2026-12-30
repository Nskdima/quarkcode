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
            ],
        }
    }
}
