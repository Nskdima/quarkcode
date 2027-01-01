# QuarkCode

Быстрый, лёгкий, open-source редактор кода на чистом Rust с нативным GPU-рендерингом (`iced` + `wgpu`) — без Electron, Chromium, Node.js, Tauri и системных WebView.

> **Статус:** `v0.3` — кроссплатформенные релизы под **Windows**, **Linux** и **macOS** (с поддержкой `wasmtime` Component Model).

## Ключевые особенности

- **Полностью нативный стек:** Rust + `iced` (`wgpu`) + `ropey` (rope-буфер для больших файлов).
- **Подсветка 15 языков через `tree-sitter`:** Rust, Python, JSON, TOML, JavaScript/JSX, TypeScript/TSX, HTML/XML, CSS, C, C++, Go, Bash — инкрементальный разбор и подсветка только видимого диапазона строк.
- **Умный ввод и навигация:**
  - автозакрытие скобок и кавычек (`()`, `[]`, `{}`, `""`, `''`) с курсором **строго между парой**, оборачиванием выделения, перешагиванием (overtype) и парным `Backspace`;
  - автоотступ на `Enter` (сохраняет отступ, `+4` пробела после `{` / `:` / `[` / `(`, раскрытие `{|}`);
  - комментирование (`Ctrl+/`), дублирование (`Ctrl+D`), перенос строк (`Alt+↑`/`↓`);
  - Undo/Redo с группировкой по словам, выделение мышью, двойной/тройной клик, скроллбар, Drag & Drop файлов и папок.
- **LSP без лишней обвязки:** хост напрямую запускает нативные языковые серверы (`rust-analyzer`, `pyright`, `clangd`, `gopls`, `typescript-language-server`) по stdio/JSON-RPC; ошибки и предупреждения подчёркиваются прямо в тексте и выводятся в панели **«Проблемы»**.
- **Запуск кода (`F5`) и встроенный терминал (`Ctrl+J`):** запуск Rust, Python, Node.js, Go, Bash, PowerShell и HTML прямо из редактора с выводом в нижнюю панель и строкой ввода команд.
- **Лёгкий Git в UI:** текущая ветка (`git:main`) в статус-баре и цветные метки `M` / `A` / `U` / `D` рядом с файлами в проводнике.
- **Встроенный MCP-сервер (localhost HTTP):** опциональный сервер `http://127.0.0.1:49152/mcp` (по умолчанию **выключен**, включается в Настройках или кликом по `MCP: off` в статус-баре; есть кнопка копирования JSON-конфига). Даёт внешним ИИ-агентам 10 инструментов для живой работы с редактором: буферы (чтение/правка с Undo), вкладки, файлы, поиск, LSP-диагностика и запуск команд в терминале.
- **Плагины `.qkcode` (Wasm):**
  - встроенный **каталог плагинов** прямо в окне «Плагины» (тянет `index.json` с `nskdima.github.io/quarkplugin`, проверяет SHA-256 и ставит в 1 клик);
  - автоматическая загрузка установленных плагинов при старте;
  - zero-copy работа с текстом через WIT `resource buffer-handle` и строго декларативный UI.
- **Темы и настройки:** 5 встроенных тем (`Quark Dark`, `Tokyo Night`, `Nord`, `Dracula`, `Quark Light`), язык интерфейса `Русский` / `English`, масштаб шрифта (`Ctrl+=`/`Ctrl+-`/`Ctrl+0`) — всё сохраняется в `%LOCALAPPDATA%\QuarkCode\config.json`.
- **Дружелюбен к RU/EN раскладкам:** все горячие клавиши привязаны к физическим клавишам (`Code`), а не к символу.

## Структура репозитория

```text
quarkcode/
├── crates/
│   ├── quark-core/         # Буфер (ropey), курсор, undo/redo, вкладки, дерево файлов, команды, диагностика, конфиг, 5 тем
│   ├── quark-syntax/       # tree-sitter: 15 языков, инкрементальный tree.edit, подсветка видимого диапазона
│   ├── quark-lsp/          # Менеджер внешних LSP-процессов (tokio stdio / Content-Length / JSON-RPC)
│   ├── quark-mcp/          # Встроенный localhost HTTP MCP-сервер (JSON-RPC 2.0, 10 инструментов IDE)
│   ├── quark-plugin-api/   # Схема manifest.toml, валидация прав/путей, декларативные UI-команды
│   ├── quark-plugin-host/  # Распаковка .qkcode (ZIP + SHA-256 + zip-slip), каталог index.json, wasmtime (plugins-wasm)
│   ├── quark-ui/           # Нативный GPU-интерфейс (iced/wgpu), i18n, runner, git_status, оверлеи
│   └── quark-app/          # Бинарная точка входа (quark-app.exe)
├── wit/
│   └── quarkcode.wit       # Контракт WIT Component Model для плагинов
├── AGENTS.md               # Инструкции для ИИ-агентов по разработке ядра QuarkCode
└── .github/
    ├── pull_request_template.md
    └── workflows/          # CI и кроссплатформенные релизы (Windows, Linux, macOS)
```

## Быстрый старт (Windows)

### Требования
- Rust (`stable-x86_64-pc-windows-msvc`)
- Visual Studio Build Tools с компонентом **Desktop development with C++**

### Сборка и запуск

```powershell
cargo build -p quark-app --features plugins-wasm
.\target\debug\quark-app.exe c:\path\to\project
```

### Тесты

```powershell
cargo test -p quark-core -p quark-syntax -p quark-lsp -p quark-plugin-api -p quark-plugin-host
```

## Горячие клавиши (EN и RU раскладки)

| Сочетание | Действие |
| :--- | :--- |
| `Ctrl+P` | Быстрое открытие файла по имени (fuzzy finder) |
| `Ctrl+Shift+P` | Палитра команд |
| `Ctrl+F` / `Ctrl+Shift+F` | Поиск по файлу / Поиск по всему проекту |
| `Ctrl+G` | Перейти к строке |
| `Ctrl+O` / `Ctrl+Shift+O` | Открыть файл / папку |
| `Ctrl+S` / `Ctrl+Shift+S` | Сохранить / Сохранить как… |
| `Ctrl+W` / СКМ по вкладке | Закрыть вкладку (с подтверждением при несохранённых изменениях) |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Следующая / предыдущая вкладка |
| `F5` | Запустить активный файл |
| `Ctrl+J` | Показать / скрыть терминал |
| `Ctrl+B` | Показать / скрыть проводник |
| `Ctrl+,` | Настройки (язык, тема, размер шрифта) |
| `Ctrl+=` / `Ctrl+-` / `Ctrl+0` | Масштаб шрифта |
| `Ctrl+/` | Закомментировать / раскомментировать строку |
| `Ctrl+D` | Дублировать строку |
| `Alt+↑` / `Alt+↓` | Переместить строку вверх / вниз |
| `Ctrl+A` / `C` / `X` / `V` | Выделить всё / Копировать / Вырезать / Вставить |
| `Ctrl+Z` / `Ctrl+Shift+Z` / `Ctrl+Y` | Отмена / Повтор (с группировкой по словам) |
| `Ctrl+←` / `Ctrl+→` (`+Shift`) | Переход / выделение по словам |
| `Ctrl+Backspace` / `Ctrl+Delete` | Удалить слово |

## Разработка плагинов (`.qkcode`)

Каталог (GitHub Pages), скилл для ИИ-агентов, спецификация `manifest.toml`, маппинг VS Code API и 6 официальных плагинов находятся в отдельном репозитории: [https://github.com/Nskdima/quarkplugin](https://github.com/Nskdima/quarkplugin) ([сайт каталога](https://nskdima.github.io/quarkplugin/)).

## Лицензия

[MPL-2.0](./LICENSE)
