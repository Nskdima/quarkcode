//! QuarkCode syntax highlighting and incremental AST management (`tree-sitter`).

pub mod document;
pub mod error;
pub mod language;

pub use document::{HighlightSpan, SyntaxDocument};
pub use error::SyntaxError;
pub use language::{LanguageRegistry, LanguageSpec, capture_name_to_token};
