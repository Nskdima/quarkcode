use std::path::{Path, PathBuf};

use ropey::Rope;

use crate::{CoreError, DocumentId, LineEnding, Point, Range, TextChange};

/// Rope-backed UTF-8 text buffer suitable for large files and zero-copy slicing.
#[derive(Debug, Clone)]
pub struct Buffer {
    id: DocumentId,
    path: Option<PathBuf>,
    language_id: String,
    rope: Rope,
    line_ending: LineEnding,
    version: u64,
    dirty: bool,
}

impl Buffer {
    pub fn empty(id: DocumentId) -> Self {
        Self::from_str(id, "", "plaintext")
    }

    pub fn from_str(id: DocumentId, text: &str, language_id: impl Into<String>) -> Self {
        let line_ending = LineEnding::detect(text);
        Self {
            id,
            path: None,
            language_id: language_id.into(),
            rope: Rope::from_str(text),
            line_ending,
            version: 0,
            dirty: false,
        }
    }

    pub fn open(id: DocumentId, path: impl Into<PathBuf>) -> Result<Self, CoreError> {
        let path = path.into();
        let text = std::fs::read_to_string(&path).map_err(|source| CoreError::Io {
            path: path.clone(),
            source,
        })?;
        let language_id = detect_language(&path);
        let line_ending = LineEnding::detect(&text);
        Ok(Self {
            id,
            path: Some(path),
            language_id,
            rope: Rope::from_str(&text),
            line_ending,
            version: 0,
            dirty: false,
        })
    }

    pub fn save(&mut self) -> Result<(), CoreError> {
        let path = self.path.clone().ok_or(CoreError::NoFilePath)?;
        self.write_to(&path)?;
        self.dirty = false;
        Ok(())
    }

    pub fn save_as(&mut self, path: impl Into<PathBuf>) -> Result<(), CoreError> {
        let path = path.into();
        self.write_to(&path)?;
        self.language_id = detect_language(&path);
        self.path = Some(path);
        self.dirty = false;
        Ok(())
    }

    fn write_to(&self, path: &Path) -> Result<(), CoreError> {
        let mut content = String::with_capacity(self.rope.len_bytes());
        for chunk in self.rope.chunks() {
            content.push_str(chunk);
        }
        std::fs::write(path, content).map_err(|source| CoreError::Io {
            path: path.to_path_buf(),
            source,
        })
    }

    pub fn id(&self) -> DocumentId {
        self.id
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Returns a `file://` URI suitable for LSP and WIT contracts, or `untitled:<id>`.
    pub fn uri(&self) -> String {
        match &self.path {
            Some(path) => path_to_file_uri(path),
            None => format!("untitled:{}", self.id.0),
        }
    }

    pub fn display_name(&self) -> String {
        self.path
            .as_deref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("Untitled-{}", self.id.0))
    }

    pub fn language_id(&self) -> &str {
        &self.language_id
    }

    pub fn set_language_id(&mut self, language_id: impl Into<String>) {
        self.language_id = language_id.into();
    }

    pub fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    pub fn set_line_ending(&mut self, line_ending: LineEnding) {
        self.line_ending = line_ending;
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn byte_len(&self) -> usize {
        self.rope.len_bytes()
    }

    pub fn is_empty(&self) -> bool {
        self.rope.len_bytes() == 0
    }

    pub fn line_count(&self) -> usize {
        self.rope.len_lines()
    }

    pub fn line(&self, line_idx: usize) -> Option<String> {
        if line_idx >= self.rope.len_lines() {
            return None;
        }
        Some(self.rope.line(line_idx).to_string())
    }

    pub fn line_without_newline(&self, line_idx: usize) -> Option<String> {
        let mut s = self.line(line_idx)?;
        if s.ends_with('\n') {
            s.pop();
            if s.ends_with('\r') {
                s.pop();
            }
        }
        Some(s)
    }

    pub fn byte_to_point(&self, byte_idx: usize) -> Point {
        let clamped = byte_idx.min(self.rope.len_bytes());
        let line = self.rope.byte_to_line(clamped);
        let line_start = self.rope.line_to_byte(line);
        let column = clamped.saturating_sub(line_start);
        Point::new(line as u32, column as u32)
    }

    pub fn point_to_byte(&self, point: Point) -> usize {
        let line_count = self.rope.len_lines();
        if line_count == 0 {
            return 0;
        }
        let line = (point.line as usize).min(line_count - 1);
        let line_start = self.rope.line_to_byte(line);
        let line_bytes = self.rope.line(line).len_bytes();
        let target = line_start + (point.column as usize).min(line_bytes);
        self.clamp_to_char_boundary(target)
    }

    pub fn clamp_to_char_boundary(&self, byte_idx: usize) -> usize {
        let clamped = byte_idx.min(self.rope.len_bytes());
        let char_idx = self.rope.byte_to_char(clamped);
        self.rope.char_to_byte(char_idx)
    }

    pub fn byte_slice(&self, start: usize, end: usize) -> Option<String> {
        let len = self.rope.len_bytes();
        if start > end || end > len {
            return None;
        }
        let start_char = self.ensure_char_boundary(start).ok()?;
        let end_char = self.ensure_char_boundary(end).ok()?;
        Some(self.rope.slice(start_char..end_char).to_string())
    }

    fn ensure_char_boundary(&self, byte_idx: usize) -> Result<usize, CoreError> {
        let char_idx = self
            .rope
            .try_byte_to_char(byte_idx)
            .map_err(|_| CoreError::NotCharBoundary { offset: byte_idx })?;
        if self.rope.char_to_byte(char_idx) != byte_idx {
            return Err(CoreError::NotCharBoundary { offset: byte_idx });
        }
        Ok(char_idx)
    }

    pub fn range_text(&self, range: Range) -> Option<String> {
        let start = self.point_to_byte(range.start);
        let end = self.point_to_byte(range.end);
        self.byte_slice(start, end)
    }

    pub fn insert(&mut self, byte_idx: usize, text: &str) -> Result<TextChange, CoreError> {
        self.replace(byte_idx, byte_idx, text)
    }

    pub fn delete(&mut self, start_byte: usize, end_byte: usize) -> Result<TextChange, CoreError> {
        self.replace(start_byte, end_byte, "")
    }

    pub fn replace(
        &mut self,
        start_byte: usize,
        end_byte: usize,
        text: &str,
    ) -> Result<TextChange, CoreError> {
        let len = self.rope.len_bytes();
        if start_byte > end_byte || end_byte > len {
            return Err(CoreError::InvalidByteRange {
                start: start_byte,
                end: end_byte,
                len,
            });
        }

        let start_char = self.ensure_char_boundary(start_byte)?;
        let end_char = self.ensure_char_boundary(end_byte)?;

        let start_point = self.byte_to_point(start_byte);
        let end_point = self.byte_to_point(end_byte);

        if start_char < end_char {
            self.rope.remove(start_char..end_char);
        }
        if !text.is_empty() {
            self.rope.insert(start_char, text);
        }

        self.version += 1;
        self.dirty = true;

        Ok(TextChange {
            start_byte: start_byte as u64,
            end_byte: end_byte as u64,
            start_point,
            end_point,
            new_text_len: text.len() as u64,
        })
    }

    pub fn as_string(&self) -> String {
        self.rope.to_string()
    }
}

pub fn detect_language(path: &Path) -> String {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("rs") => "rust",
        Some("py" | "pyi") => "python",
        Some("js" | "mjs" | "cjs") => "javascript",
        Some("jsx") => "javascriptreact",
        Some("ts" | "mts" | "cts") => "typescript",
        Some("tsx") => "typescriptreact",
        Some("json" | "jsonc") => "json",
        Some("toml") => "toml",
        Some("yaml" | "yml") => "yaml",
        Some("md" | "markdown") => "markdown",
        Some("c" | "h") => "c",
        Some("cpp" | "cc" | "cxx" | "hpp" | "hh") => "cpp",
        Some("go") => "go",
        Some("html" | "htm") => "html",
        Some("css") => "css",
        Some("xml" | "svg") => "xml",
        Some("sh" | "bash") => "shellscript",
        Some("ps1") => "powershell",
        Some("wit") => "wit",
        _ => "plaintext",
    }
    .to_string()
}

fn path_to_file_uri(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    if raw.starts_with('/') {
        format!("file://{raw}")
    } else {
        format!("file:///{raw}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_edits_and_diffs() {
        let mut buf = Buffer::from_str(DocumentId(1), "Привет\nмир", "plaintext");
        assert_eq!(buf.line_count(), 2);
        assert_eq!(buf.line_without_newline(0).as_deref(), Some("Привет"));
        assert_eq!(buf.line_without_newline(1).as_deref(), Some("мир"));

        let insert_at = "Привет".len();
        let change = buf.insert(insert_at, ", Rust").unwrap();
        assert_eq!(change.start_byte, insert_at as u64);
        assert_eq!(change.end_byte, insert_at as u64);
        assert_eq!(change.start_point, Point::new(0, insert_at as u32));
        assert_eq!(change.new_text_len, 6);
        assert_eq!(buf.version(), 1);
        assert!(buf.is_dirty());
        assert_eq!(buf.as_string(), "Привет, Rust\nмир");

        let range = Range::new(Point::new(0, 0), Point::new(0, insert_at as u32));
        assert_eq!(buf.range_text(range).as_deref(), Some("Привет"));
    }

    #[test]
    fn invalid_utf8_boundary_is_rejected() {
        let mut buf = Buffer::from_str(DocumentId(2), "Ж", "plaintext");
        let err = buf.insert(1, "x").unwrap_err();
        assert!(matches!(err, CoreError::NotCharBoundary { offset: 1 }));
    }

    #[test]
    fn detects_crlf_and_language() {
        let buf = Buffer::from_str(DocumentId(3), "a\r\nb\r\n", "rust");
        assert_eq!(buf.line_ending(), LineEnding::CrLf);
        assert_eq!(buf.line_without_newline(0).as_deref(), Some("a"));
        assert_eq!(detect_language(Path::new("src/main.rs")), "rust");
        assert_eq!(detect_language(Path::new("wit/quarkcode.wit")), "wit");
        assert_eq!(detect_language(Path::new("README.md")), "markdown");
    }

    #[test]
    fn open_and_save_roundtrip() {
        let dir = std::env::temp_dir().join(format!("quarkcode_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("sample.rs");
        std::fs::write(&file, "fn main() {}\r\n").unwrap();

        let mut buf = Buffer::open(DocumentId(4), &file).unwrap();
        assert_eq!(buf.language_id(), "rust");
        assert_eq!(buf.line_ending(), LineEnding::CrLf);
        assert!(!buf.is_dirty());

        buf.replace(0, 2, "pub fn").unwrap();
        assert!(buf.is_dirty());
        buf.save().unwrap();
        assert!(!buf.is_dirty());

        let reloaded = std::fs::read_to_string(&file).unwrap();
        assert_eq!(reloaded, "pub fn main() {}\r\n");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
