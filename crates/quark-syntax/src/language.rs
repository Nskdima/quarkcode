use std::collections::HashMap;

use quark_core::SyntaxToken;
use tree_sitter::{Language, Query};

use crate::SyntaxError;

/// Compiled tree-sitter language metadata and pre-mapped highlight query.
pub struct LanguageSpec {
    pub id: String,
    pub language: Language,
    pub highlight_query: Query,
    capture_tokens: Vec<SyntaxToken>,
}

impl LanguageSpec {
    pub fn new(
        id: impl Into<String>,
        language: Language,
        highlight_query_src: &str,
    ) -> Result<Self, SyntaxError> {
        let id = id.into();
        let highlight_query = Query::new(&language, highlight_query_src).map_err(|err| {
            SyntaxError::QueryCompile {
                language: id.clone(),
                details: err.to_string(),
            }
        })?;

        let capture_tokens = highlight_query
            .capture_names()
            .iter()
            .map(|name| capture_name_to_token(name))
            .collect();

        Ok(Self {
            id,
            language,
            highlight_query,
            capture_tokens,
        })
    }

    pub fn token_for_capture(&self, capture_index: u32) -> SyntaxToken {
        self.capture_tokens
            .get(capture_index as usize)
            .copied()
            .unwrap_or(SyntaxToken::Plain)
    }
}

/// Registry of built-in languages and their highlight queries.
pub struct LanguageRegistry {
    languages: HashMap<String, LanguageSpec>,
}

impl Default for LanguageRegistry {
    fn default() -> Self {
        Self::with_builtins().expect("built-in tree-sitter grammars must compile")
    }
}

impl LanguageRegistry {
    pub fn new() -> Self {
        Self {
            languages: HashMap::new(),
        }
    }

    /// Initializes the built-in grammars: Rust, Python, JSON, TOML, JavaScript,
    /// TypeScript, TSX, HTML, CSS, C, C++, Go, and Bash.
    pub fn with_builtins() -> Result<Self, SyntaxError> {
        let mut reg = Self::new();
        reg.register(LanguageSpec::new(
            "rust",
            tree_sitter_rust::LANGUAGE.into(),
            tree_sitter_rust::HIGHLIGHTS_QUERY,
        )?)?;
        reg.register(LanguageSpec::new(
            "python",
            tree_sitter_python::LANGUAGE.into(),
            tree_sitter_python::HIGHLIGHTS_QUERY,
        )?)?;
        reg.register(LanguageSpec::new(
            "json",
            tree_sitter_json::LANGUAGE.into(),
            tree_sitter_json::HIGHLIGHTS_QUERY,
        )?)?;
        reg.register(LanguageSpec::new(
            "toml",
            tree_sitter_toml_ng::LANGUAGE.into(),
            tree_sitter_toml_ng::HIGHLIGHTS_QUERY,
        )?)?;
        reg.register(LanguageSpec::new(
            "javascript",
            tree_sitter_javascript::LANGUAGE.into(),
            tree_sitter_javascript::HIGHLIGHT_QUERY,
        )?)?;
        reg.register(LanguageSpec::new(
            "javascriptreact",
            tree_sitter_javascript::LANGUAGE.into(),
            tree_sitter_javascript::HIGHLIGHT_QUERY,
        )?)?;
        reg.register(LanguageSpec::new(
            "typescript",
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            tree_sitter_typescript::HIGHLIGHTS_QUERY,
        )?)?;
        reg.register(LanguageSpec::new(
            "typescriptreact",
            tree_sitter_typescript::LANGUAGE_TSX.into(),
            tree_sitter_typescript::HIGHLIGHTS_QUERY,
        )?)?;
        reg.register(LanguageSpec::new(
            "html",
            tree_sitter_html::LANGUAGE.into(),
            tree_sitter_html::HIGHLIGHTS_QUERY,
        )?)?;
        reg.register(LanguageSpec::new(
            "xml",
            tree_sitter_html::LANGUAGE.into(),
            tree_sitter_html::HIGHLIGHTS_QUERY,
        )?)?;
        reg.register(LanguageSpec::new(
            "css",
            tree_sitter_css::LANGUAGE.into(),
            tree_sitter_css::HIGHLIGHTS_QUERY,
        )?)?;
        reg.register(LanguageSpec::new(
            "c",
            tree_sitter_c::LANGUAGE.into(),
            tree_sitter_c::HIGHLIGHT_QUERY,
        )?)?;
        reg.register(LanguageSpec::new(
            "cpp",
            tree_sitter_cpp::LANGUAGE.into(),
            tree_sitter_cpp::HIGHLIGHT_QUERY,
        )?)?;
        reg.register(LanguageSpec::new(
            "go",
            tree_sitter_go::LANGUAGE.into(),
            tree_sitter_go::HIGHLIGHTS_QUERY,
        )?)?;
        reg.register(LanguageSpec::new(
            "shellscript",
            tree_sitter_bash::LANGUAGE.into(),
            tree_sitter_bash::HIGHLIGHT_QUERY,
        )?)?;
        Ok(reg)
    }

    pub fn register(&mut self, spec: LanguageSpec) -> Result<(), SyntaxError> {
        self.languages.insert(spec.id.clone(), spec);
        Ok(())
    }

    pub fn get(&self, language_id: &str) -> Option<&LanguageSpec> {
        self.languages.get(language_id)
    }

    pub fn supports(&self, language_id: &str) -> bool {
        self.languages.contains_key(language_id)
    }
}

/// Maps standard tree-sitter highlight capture names (including dotted variants)
/// to QuarkCode's semantic `SyntaxToken`.
pub fn capture_name_to_token(name: &str) -> SyntaxToken {
    let head = name.split('.').next().unwrap_or(name);
    match head {
        "comment" => SyntaxToken::Comment,
        "keyword" | "include" | "conditional" | "repeat" | "exception" | "storageclass" => {
            SyntaxToken::Keyword
        }
        "string" | "character" | "escape" | "label" => SyntaxToken::String,
        "number" | "float" | "boolean" => SyntaxToken::Number,
        "function" | "method" | "constructor" | "macro" => SyntaxToken::Function,
        "type" | "namespace" | "module" => SyntaxToken::Type,
        "variable" | "parameter" | "field" | "property" => SyntaxToken::Variable,
        "operator" => SyntaxToken::Operator,
        "punctuation" | "delimiter" | "bracket" => SyntaxToken::Punctuation,
        "attribute" | "decorator" | "tag" => SyntaxToken::Attribute,
        "constant" => SyntaxToken::Constant,
        _ => SyntaxToken::Plain,
    }
}
