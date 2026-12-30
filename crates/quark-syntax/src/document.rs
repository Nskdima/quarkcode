use quark_core::{Buffer, Point, SyntaxToken, TextChange};
use streaming_iterator::StreamingIterator;
use tree_sitter::{InputEdit, Parser, Point as TsPoint, QueryCursor, Tree};

use crate::{LanguageRegistry, SyntaxError};

/// Highlighted byte range within a buffer, always aligned to UTF-8 char boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HighlightSpan {
    pub start_byte: usize,
    pub end_byte: usize,
    pub token: SyntaxToken,
}

/// Per-document syntax parser and cached AST supporting incremental edits.
pub struct SyntaxDocument {
    language_id: String,
    parser: Parser,
    tree: Option<Tree>,
}

impl SyntaxDocument {
    pub fn new(registry: &LanguageRegistry, language_id: &str) -> Result<Self, SyntaxError> {
        let spec = registry
            .get(language_id)
            .ok_or_else(|| SyntaxError::UnsupportedLanguage(language_id.to_string()))?;

        let mut parser = Parser::new();
        parser
            .set_language(&spec.language)
            .map_err(|err| SyntaxError::LanguageSetup {
                language: language_id.to_string(),
                details: err.to_string(),
            })?;

        Ok(Self {
            language_id: language_id.to_string(),
            parser,
            tree: None,
        })
    }

    pub fn language_id(&self) -> &str {
        &self.language_id
    }

    pub fn tree(&self) -> Option<&Tree> {
        self.tree.as_ref()
    }

    /// Performs a full parse from the current buffer contents.
    pub fn parse_full(&mut self, buffer: &Buffer) -> Result<(), SyntaxError> {
        let text = buffer.as_string();
        let tree = self
            .parser
            .parse(text.as_bytes(), None)
            .ok_or(SyntaxError::ParseFailed)?;
        self.tree = Some(tree);
        Ok(())
    }

    /// Incrementally updates the syntax tree using a `TextChange` from `quark_core::Buffer`.
    ///
    /// Expects `buffer` to already contain the edited text so `new_end_point` can be computed
    /// directly from the rope.
    pub fn apply_edit(&mut self, buffer: &Buffer, change: &TextChange) -> Result<(), SyntaxError> {
        let old_tree = match self.tree.as_mut() {
            Some(tree) => {
                let edit = to_input_edit(buffer, change);
                tree.edit(&edit);
                Some(&*tree)
            }
            None => None,
        };

        let text = buffer.as_string();
        let new_tree = self
            .parser
            .parse(text.as_bytes(), old_tree)
            .ok_or(SyntaxError::ParseFailed)?;
        self.tree = Some(new_tree);
        Ok(())
    }

    /// Returns highlight spans intersecting the half-open line range `[start_line, end_line)`.
    ///
    /// Only AST nodes touching the requested byte range are visited, making it fast for large files.
    pub fn highlight_lines(
        &self,
        registry: &LanguageRegistry,
        buffer: &Buffer,
        start_line: usize,
        end_line: usize,
    ) -> Vec<HighlightSpan> {
        let Some(tree) = self.tree.as_ref() else {
            return Vec::new();
        };
        let Some(spec) = registry.get(&self.language_id) else {
            return Vec::new();
        };

        let line_count = buffer.line_count();
        if line_count == 0 || start_line >= end_line || start_line >= line_count {
            return Vec::new();
        }

        let start_byte = buffer.point_to_byte(Point::new(start_line as u32, 0));
        let end_byte = if end_line >= line_count {
            buffer.byte_len()
        } else {
            buffer.point_to_byte(Point::new(end_line as u32, 0))
        };
        if start_byte >= end_byte {
            return Vec::new();
        }

        let text = buffer.as_string();
        let mut cursor = QueryCursor::new();
        cursor.set_byte_range(start_byte..end_byte);

        let mut spans = Vec::new();
        let mut captures = cursor.captures(&spec.highlight_query, tree.root_node(), text.as_bytes());
        while let Some((mat, capture_index)) = captures.next() {
            let capture = mat.captures[*capture_index];
            let token = spec.token_for_capture(capture.index);
            if token == SyntaxToken::Plain {
                continue;
            }

            let node_start = capture.node.start_byte().max(start_byte);
            let node_end = capture.node.end_byte().min(end_byte);
            let aligned_start = buffer.clamp_to_char_boundary(node_start);
            let aligned_end = buffer.clamp_to_char_boundary(node_end);
            if aligned_start < aligned_end {
                spans.push(HighlightSpan {
                    start_byte: aligned_start,
                    end_byte: aligned_end,
                    token,
                });
            }
        }

        spans.sort_by_key(|s| (s.start_byte, s.end_byte));
        spans.dedup_by(|a, b| a.start_byte == b.start_byte && a.end_byte == b.end_byte);
        spans
    }
}

fn to_input_edit(buffer: &Buffer, change: &TextChange) -> InputEdit {
    let start_byte = change.start_byte as usize;
    let old_end_byte = change.end_byte as usize;
    let new_end_byte = start_byte.saturating_add(change.new_text_len as usize);
    let new_end_point = buffer.byte_to_point(new_end_byte);

    InputEdit {
        start_byte,
        old_end_byte,
        new_end_byte,
        start_position: TsPoint::new(
            change.start_point.line as usize,
            change.start_point.column as usize,
        ),
        old_end_position: TsPoint::new(
            change.end_point.line as usize,
            change.end_point.column as usize,
        ),
        new_end_position: TsPoint::new(new_end_point.line as usize, new_end_point.column as usize),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quark_core::DocumentId;

    #[test]
    fn incremental_edit_updates_tree_accurately() {
        let registry = LanguageRegistry::with_builtins().unwrap();
        let mut buf = Buffer::from_str(DocumentId(1), "fn main() {\n    let x = 1;\n}\n", "rust");
        let mut doc = SyntaxDocument::new(&registry, "rust").unwrap();
        doc.parse_full(&buf).unwrap();

        let root_before = doc.tree().unwrap().root_node();
        assert!(!root_before.has_error());

        // Replace `1` with `"привет"` incrementally.
        let one_byte = buf.as_string().find('1').unwrap();
        let change = buf.replace(one_byte, one_byte + 1, "\"привет\"").unwrap();
        doc.apply_edit(&buf, &change).unwrap();

        let root_after = doc.tree().unwrap().root_node();
        assert!(!root_after.has_error());
        assert_eq!(root_after.end_byte(), buf.byte_len());

        // Highlight only line 1 and confirm string literal with Cyrillic is detected.
        let spans = doc.highlight_lines(&registry, &buf, 1, 2);
        let text = buf.as_string();
        let strings: Vec<&str> = spans
            .iter()
            .filter(|s| s.token == SyntaxToken::String)
            .map(|s| &text[s.start_byte..s.end_byte])
            .collect();
        assert!(
            strings.contains(&"\"привет\""),
            "expected Cyrillic string literal in highlights, got: {strings:?}"
        );
    }

    #[test]
    fn highlights_only_requested_line_range_with_utf8() {
        let registry = LanguageRegistry::with_builtins().unwrap();
        let source = "\
// Заголовок на русском языке
fn first() { let a = \"строка один\"; }
fn second() { let b = \"строка два\"; }
fn third() { let c = 42; }
";
        let buf = Buffer::from_str(DocumentId(2), source, "rust");
        let mut doc = SyntaxDocument::new(&registry, "rust").unwrap();
        doc.parse_full(&buf).unwrap();

        // Request strictly line 2 (`fn second() ...`).
        let spans = doc.highlight_lines(&registry, &buf, 2, 3);
        assert!(!spans.is_empty());

        let line2_start = buf.point_to_byte(Point::new(2, 0));
        let line3_start = buf.point_to_byte(Point::new(3, 0));
        for span in &spans {
            assert!(span.start_byte >= line2_start);
            assert!(span.end_byte <= line3_start);
            assert!(source.is_char_boundary(span.start_byte));
            assert!(source.is_char_boundary(span.end_byte));
        }

        let has_keyword = spans.iter().any(|s| {
            s.token == SyntaxToken::Keyword && &source[s.start_byte..s.end_byte] == "fn"
        });
        let has_string = spans.iter().any(|s| {
            s.token == SyntaxToken::String && &source[s.start_byte..s.end_byte] == "\"строка два\""
        });
        assert!(has_keyword, "expected `fn` keyword in line 2 highlights");
        assert!(has_string, "expected Cyrillic string in line 2 highlights");
    }

    #[test]
    fn highlights_html_tags_and_attributes() {
        let registry = LanguageRegistry::with_builtins().unwrap();
        let source = "<div class=\"hero\">Привет, мир!</div>\n";
        let buf = Buffer::from_str(DocumentId(3), source, "html");
        let mut doc = SyntaxDocument::new(&registry, "html").unwrap();
        doc.parse_full(&buf).unwrap();
        let spans = doc.highlight_lines(&registry, &buf, 0, 1);
        assert!(!spans.is_empty(), "expected non-empty HTML highlights");
        assert!(
            spans.iter().any(|s| s.token == SyntaxToken::String),
            "expected attribute string highlight in HTML"
        );
    }
}
