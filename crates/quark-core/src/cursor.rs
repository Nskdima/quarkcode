use serde::{Deserialize, Serialize};

use crate::{Buffer, CoreError, Point, Range, TextChange};

/// Active caret and optional selection anchor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Cursor {
    pub head: Point,
    pub anchor: Point,
}

impl Cursor {
    pub const fn new(pos: Point) -> Self {
        Self {
            head: pos,
            anchor: pos,
        }
    }

    pub const fn with_selection(anchor: Point, head: Point) -> Self {
        Self { head, anchor }
    }

    pub fn has_selection(&self) -> bool {
        self.head != self.anchor
    }

    /// Returns normalized selection range `[start, end)` where `start <= end`.
    pub fn selection_range(&self) -> Range {
        if self.anchor <= self.head {
            Range::new(self.anchor, self.head)
        } else {
            Range::new(self.head, self.anchor)
        }
    }

    pub fn move_to(&mut self, pos: Point, extend_selection: bool) {
        self.head = pos;
        if !extend_selection {
            self.anchor = pos;
        }
    }
}

/// Inverse-edit record for memory-efficient undo/redo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditRecord {
    pub start_byte: usize,
    pub old_text: String,
    pub new_text: String,
    pub cursor_before: Cursor,
    pub cursor_after: Cursor,
}

#[derive(Debug, Default)]
pub struct UndoStack {
    undo: Vec<EditRecord>,
    redo: Vec<EditRecord>,
    max_entries: usize,
}

impl UndoStack {
    pub fn new(max_entries: usize) -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            max_entries: max_entries.max(1),
        }
    }

    pub fn push(&mut self, record: EditRecord) {
        self.redo.clear();
        if self.undo.len() >= self.max_entries {
            self.undo.remove(0);
        }
        self.undo.push(record);
    }

    /// Pushes an edit record, coalescing adjacent single-character typing or deletion
    /// within the same word boundary so `Ctrl+Z` undoes logical words instead of 1 char.
    pub fn push_coalesced(&mut self, record: EditRecord, allow_coalesce: bool) {
        self.redo.clear();
        if allow_coalesce
            && let Some(prev) = self.undo.last_mut()
            && can_coalesce(prev, &record)
        {
            if record.old_text.is_empty() && prev.old_text.is_empty() {
                // Consecutive forward inserts
                prev.new_text.push_str(&record.new_text);
                prev.cursor_after = record.cursor_after;
                return;
            }
            if record.new_text.is_empty() && prev.new_text.is_empty() {
                // Consecutive backspaces
                if record.start_byte + record.old_text.len() == prev.start_byte {
                    let mut combined = record.old_text;
                    combined.push_str(&prev.old_text);
                    prev.start_byte = record.start_byte;
                    prev.old_text = combined;
                    prev.cursor_after = record.cursor_after;
                    return;
                }
                // Consecutive forward deletes at the same byte offset
                if record.start_byte == prev.start_byte {
                    prev.old_text.push_str(&record.old_text);
                    prev.cursor_after = record.cursor_after;
                    return;
                }
            }
        }
        self.push(record);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self, buffer: &mut Buffer) -> Result<Option<(TextChange, Cursor)>, CoreError> {
        let Some(rec) = self.undo.pop() else {
            return Ok(None);
        };
        let end_byte = rec.start_byte + rec.new_text.len();
        let change = buffer.replace(rec.start_byte, end_byte, &rec.old_text)?;
        let cursor = rec.cursor_before;
        self.redo.push(rec);
        Ok(Some((change, cursor)))
    }

    pub fn redo(&mut self, buffer: &mut Buffer) -> Result<Option<(TextChange, Cursor)>, CoreError> {
        let Some(rec) = self.redo.pop() else {
            return Ok(None);
        };
        let end_byte = rec.start_byte + rec.old_text.len();
        let change = buffer.replace(rec.start_byte, end_byte, &rec.new_text)?;
        let cursor = rec.cursor_after;
        self.undo.push(rec);
        Ok(Some((change, cursor)))
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
}

fn char_class(ch: char) -> u8 {
    if ch.is_alphanumeric() || ch == '_' {
        1
    } else if ch == ' ' || ch == '\t' {
        2
    } else {
        0
    }
}

fn can_coalesce(prev: &EditRecord, next: &EditRecord) -> bool {
    // Only coalesce pure single-character inserts of matching class (word vs space),
    // never across newlines or punctuation.
    if prev.old_text.is_empty() && next.old_text.is_empty() {
        if prev.start_byte + prev.new_text.len() != next.start_byte {
            return false;
        }
        let mut next_chars = next.new_text.chars();
        let (Some(nch), None) = (next_chars.next(), next_chars.next()) else {
            return false;
        };
        let Some(pch) = prev.new_text.chars().last() else {
            return false;
        };
        let nc = char_class(nch);
        let pc = char_class(pch);
        return nc != 0 && nc == pc;
    }

    // Coalesce consecutive single-char backspaces/deletes on same class.
    if prev.new_text.is_empty() && next.new_text.is_empty() {
        let mut next_chars = next.old_text.chars();
        let (Some(nch), None) = (next_chars.next(), next_chars.next()) else {
            return false;
        };
        let Some(pch) = prev.old_text.chars().next() else {
            return false;
        };
        let nc = char_class(nch);
        let pc = char_class(pch);
        return nc != 0 && nc == pc;
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DocumentId;

    #[test]
    fn coalesces_word_typing_into_single_undo() {
        let mut buf = Buffer::from_str(DocumentId(11), "", "plaintext");
        let mut stack = UndoStack::new(100);

        for (i, ch) in ['п', 'р', 'и', 'в', 'е', 'т'].iter().enumerate() {
            let s = ch.to_string();
            let before = Cursor::new(Point::new(0, buf.byte_len() as u32));
            let pos = buf.byte_len();
            let _ = buf.insert(pos, &s).unwrap();
            let after = Cursor::new(Point::new(0, buf.byte_len() as u32));
            let _ = i;
            stack.push_coalesced(
                EditRecord {
                    start_byte: pos,
                    old_text: String::new(),
                    new_text: s,
                    cursor_before: before,
                    cursor_after: after,
                },
                true,
            );
        }

        assert_eq!(buf.as_string(), "привет");
        stack.undo(&mut buf).unwrap().unwrap();
        assert_eq!(buf.as_string(), "");
    }

    #[test]
    fn undo_and_redo_restore_text_and_cursor() {
        let mut buf = Buffer::from_str(DocumentId(10), "hello", "plaintext");
        let mut stack = UndoStack::new(100);

        let before = Cursor::new(Point::new(0, 5));
        let _ = buf.insert(5, " world").unwrap();
        let after = Cursor::new(Point::new(0, 11));
        stack.push(EditRecord {
            start_byte: 5,
            old_text: String::new(),
            new_text: " world".to_string(),
            cursor_before: before,
            cursor_after: after,
        });

        assert_eq!(buf.as_string(), "hello world");
        let (_, cur) = stack.undo(&mut buf).unwrap().unwrap();
        assert_eq!(buf.as_string(), "hello");
        assert_eq!(cur, before);

        let (_, cur) = stack.redo(&mut buf).unwrap().unwrap();
        assert_eq!(buf.as_string(), "hello world");
        assert_eq!(cur, after);
    }
}
