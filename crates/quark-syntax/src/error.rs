use thiserror::Error;

#[derive(Debug, Error)]
pub enum SyntaxError {
    #[error("unsupported language '{0}'")]
    UnsupportedLanguage(String),

    #[error("failed to set tree-sitter language '{language}': {details}")]
    LanguageSetup { language: String, details: String },

    #[error("failed to compile highlight query for '{language}': {details}")]
    QueryCompile { language: String, details: String },

    #[error("tree-sitter failed to produce a syntax tree")]
    ParseFailed,
}
