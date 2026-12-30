# QuarkCode

Быстрый, лёгкий, open-source редактор кода на чистом Rust с нативным GPU-рендерингом (`iced` + `wgpu`) — без Electron, Chromium, Node.js, Tauri и системных WebView.

> **Статус:** ранний MVP (сборка и локальное тестирование под Windows; архитектура кроссплатформенная — Linux и macOS будут добавлены позже).

## Ключевые особенности

- **Полностью нативный стек:** Rust + `iced` (`wgpu`) + `ropey` (rope-буфер для больших файлов).
- **Быстрая подсветка:** встроенный инкрементальный `tree-sitter` (Rust, Python, JSON, TOML, JavaScript) — подсвечивается только видимый диапазон строк.
- **LSP без лишней обвязки:** хост напрямую запускает нативные языковые серверы (`rust-analyzer`, `pyright`, `clangd` и др.) по stdio/JSON-RPC.
- **Плагины `.qkcode` (Wasm):** пакет = обычный ZIP-архив с `manifest.toml`, `plugin.wasm` (Component Model / WIT) и опциональными `icon.svg` / ассетами. Доступ к UI строго декларативный, работа с буферами — через `resource` (дескрипторы без копирования всего файла).
- **Agent-first экосистема:** скилл, шаблоны и каталог плагинов вынесены в отдельный репозиторий [Nskdima/quarkplugin](https://github.com/Nskdima/quarkplugin) — чтобы быстро писать новые `.qkcode` плагины и портировать open-source расширения от VS Code.
- **Двуязычный UI:** встроенное переключение интерфейса `Русский` / `English` (`Ctrl+,`).
- **Дружелюбен к RU/EN раскладкам:** все горячие клавиши привязаны к физическим клавишам (`Code`), а не к символу.

## Структура репозитория

```text
quarkcode/
├── crates/
│   ├── quark-core/         # Текстовый буфер (ropey), курсор, undo/redo по словам, вкладки, дерево файлов, команды, диагностика, темы
│   ├── quark-syntax/       # tree-sitter: реестр языков, инкрементальный tree.edit, подсветка видимого диапазона
│   ├── quark-lsp/          # Менеджер внешних LSP-процессов (tokio stdio / Content-Length / JSON-RPC)
│   ├── quark-plugin-api/   # Схема manifest.toml, валидация прав/путей, декларативные UI-команды
│   ├── quark-plugin-host/  # Распаковка и проверка .qkcode (ZIP + SHA-256 + защита от zip-slip), трейт PluginRuntime
│   ├── quark-ui/           # Нативный GPU-интерфейс (iced/wgpu), виртуализированный редактор, i18n, оверлеи
│   └── quark-app/          # Бинарная точка входа (quark-app.exe)
├── wit/
│   └── quarkcode.wit       # Контракт WIT Component Model для плагинов
├── AGENTS.md               # Инструкции для ИИ-агентов по разработке ядра QuarkCode
└── .github/
    └── pull_request_template.md
```

## Быстрый старт (Windows)

### Требования
- Rust (`stable-x86_64-pc-windows-msvc`)
- Visual Studio Build Tools с компонентом **Desktop development with C++** (для линкера `link.exe` и компиляции грамматик `tree-sitter`)

### Сборка и запуск

```powershell
cargo build -p quark-app
.\target\debug\quark-app.exe c:\path\to\project
```

### Тесты

```powershell
cargo test -p quark-core -p quark-syntax -p quark-lsp -p quark-plugin-api -p quark-plugin-host
```

## Горячие клавиши (EN и RU раскладки)

| Сочетание | Действие |
| :--- | :--- |
| `Ctrl+O` / `Ctrl+Shift+O` | Открыть файл / папку |
| `Ctrl+S` / `Ctrl+Shift+S` | Сохранить / Сохранить как… |
| `Ctrl+W` / СКМ по вкладке | Закрыть вкладку |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Следующая / предыдущая вкладка |
| `Ctrl+F` | Поиск по файлу (`Enter` / `Shift+Enter`) |
| `Ctrl+P` / `Ctrl+Shift+P` | Палитра команд |
| `Ctrl+B` | Показать / скрыть проводник |
| `Ctrl+,` | Настройки (язык интерфейса `Русский` / `English`) |
| `Ctrl+A` / `C` / `X` / `V` | Выделить всё / Копировать / Вырезать / Вставить |
| `Ctrl+Z` / `Ctrl+Shift+Z` / `Ctrl+Y` | Отмена / Повтор (с группировкой по словам) |
| `Ctrl+←` / `Ctrl+→` (`+Shift`) | Переход / выделение по словам |
| `Ctrl+Backspace` / `Ctrl+Delete` | Удалить слово |

## Разработка плагинов (`.qkcode`)

Скилл, спецификация `manifest.toml`, маппинг VS Code API, шаблоны и будущий каталог плагинов находятся в отдельном репозитории: [https://github.com/Nskdima/quarkplugin](https://github.com/Nskdima/quarkplugin).

## Лицензия

[MPL-2.0](./LICENSE)
