# AGENTS.md — Инструкции для ИИ-агентов (QuarkCode)

Этот файл задаёт правила работы над основным репозиторием **QuarkCode**.

## Архитектурные инварианты

1. **Никакого WebView / Electron / Chromium / Node.js / JS в UI ядра.** Интерфейс строится исключительно на нативном Rust + GPU (`iced` / `wgpu`).
2. **Строгое разделение слоёв:**
   - `quark-core` **не зависит** от GUI (`iced`), `tokio::process` и Wasm-рантайма.
   - `quark-syntax` зависит только от `quark-core` и `tree-sitter`.
   - `quark-lsp` зависит от `quark-core`, `tokio`, `lsp-types`.
   - `quark-plugin-api` содержит только контракт/схемы (`manifest.toml`, декларативные команды UI, `PluginLspSpec`).
   - `quark-plugin-host` изолирует загрузчик `.qkcode` (ZIP + SHA-256 + защита от zip-slip) и будущий `wasmtime` Component Model (feature `plugins-wasm`). Не тяните `wasmtime` в дефолтную сборку UI без необходимости.
3. **Кроссплатформенный код, фокус сборки — Windows.** Не привязывайтесь к Windows-only API без `#[cfg(windows)]`. Для путей используйте `std::path` и `dirs`.
4. **Безопасность UTF-8 и кириллицы:**
   - Все байтовые операции над `quark_core::Buffer` должны проходить через проверку границ символов (`ensure_char_boundary` / `clamp_to_char_boundary`).
   - Горячие клавиши в `quark-ui` привязываются к **физическим клавишам** (`keyboard::key::Physical::Code`), а не к `Key::Character`, чтобы всё одинаково работало в EN и RU раскладках.
5. **UI и локализация:**
   - Не используйте редкие Unicode-символы (стрелки/крестики/эмодзи) в `iced::widget::text`, которые дают квадратики (`□`) в стандартных шрифтах Windows. Используйте ASCII или векторные контейнеры.
   - Все пользовательские строки интерфейса добавляйте в `crates/quark-ui/src/i18n.rs` (для `UiLang::Ru` и `UiLang::En`).
6. **Плагины и LSP:**
   - Wasm-плагины **не запускают** процессы и не обращаются к GUI-виджетам напрямую.
   - Канонический контракт плагинов — `wit/quarkcode.wit`. Любое изменение контракта синхронизируйте с `crates/quark-plugin-api`, `crates/quark-plugin-host` и отдельным репозиторием плагинов (`Nskdima/quarkplugin`).
7. **Безопасность пакетов `.qkcode`:**
   - Все пути из `manifest.toml` и ZIP-архива обязаны проходить `is_safe_relative_path`.
   - Права в `[permissions]` по умолчанию `false` (принцип минимальных привилегий).

## Проверка перед завершением задачи

- `cargo build -p quark-app`
- `cargo test -p quark-core -p quark-syntax -p quark-lsp -p quark-plugin-api -p quark-plugin-host`
- Для изменений в `quark-ui` — проверить отсутствие новых предупреждений компилятора.

## Git и коммиты

- **Перед каждым коммитом обязательно обновляйте `README.md`** (и другую затронутую документацию), чтобы описание фич, горячих клавиш и структуры всегда соответствовало коду.
- **Не запускайте `git` / `gh` команды без явного указания пользователя.**
- При создании git-коммитов (только по команде пользователя) добавляйте в конец сообщения трейлер (через пустую строку):
  ```text
  Co-authored-by: gemini-code-assist[bot] <176961590+gemini-code-assist[bot]@users.noreply.github.com>
  ```
