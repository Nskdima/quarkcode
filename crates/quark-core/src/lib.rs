//! Core editor models, rope-backed text buffers, undo/redo, workspace tree, tabs, and UI data types.
//!
//! This crate intentionally has no GUI, LSP process, or Wasm runtime dependencies
//! so it compiles fast and can be unit-tested in isolation.

pub mod buffer;
pub mod commands;
pub mod config;
pub mod cursor;
pub mod diagnostics;
pub mod error;
pub mod id;
pub mod position;
pub mod tabs;
pub mod theme;
pub mod ui_model;
pub mod workspace;

pub use buffer::{Buffer, detect_language};
pub use commands::{CommandRegistry, PaletteCommand};
pub use config::EditorConfig;
pub use cursor::{Cursor, EditRecord, UndoStack};
pub use diagnostics::{Diagnostic, DiagnosticStore, Severity};
pub use error::CoreError;
pub use id::{DocumentId, TabId};
pub use position::{LineEnding, Point, Range, TextChange};
pub use tabs::{Tab, TabManager};
pub use theme::{RgbColor, SyntaxToken, Theme};
pub use ui_model::{StatusBarItem, TreeItem};
pub use workspace::{FileNode, Workspace};
