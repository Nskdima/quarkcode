use quark_core::{Buffer, Point, Range, RgbColor};

pub fn prev_char_boundary(buffer: &Buffer, byte_idx: usize) -> usize {
    if byte_idx == 0 {
        return 0;
    }
    let mut b = byte_idx - 1;
    while b > 0 && buffer.byte_slice(b, byte_idx).is_none() {
        b -= 1;
    }
    b
}

pub fn next_char_boundary(buffer: &Buffer, byte_idx: usize) -> usize {
    let len = buffer.byte_len();
    if byte_idx >= len {
        return len;
    }
    let mut b = byte_idx + 1;
    while b < len && buffer.byte_slice(byte_idx, b).is_none() {
        b += 1;
    }
    b
}

#[inline]
pub fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

pub fn prev_word_boundary(buffer: &Buffer, byte_idx: usize) -> usize {
    let text = buffer.byte_slice(0, byte_idx).unwrap_or_default();
    let mut chars = text.char_indices().rev().peekable();

    // Skip trailing whitespace / newlines
    while let Some(&(_, ch)) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
        } else {
            break;
        }
    }

    let Some((pos, first)) = chars.next() else {
        return 0;
    };
    let word_mode = is_word_char(first);
    let mut start = pos;

    while let Some(&(p, ch)) = chars.peek() {
        if ch.is_whitespace() || is_word_char(ch) != word_mode {
            break;
        }
        start = p;
        chars.next();
    }
    start
}

pub fn next_word_boundary(buffer: &Buffer, byte_idx: usize) -> usize {
    let len = buffer.byte_len();
    let text = buffer.byte_slice(byte_idx, len).unwrap_or_default();
    let mut chars = text.char_indices().peekable();

    // Skip leading whitespace
    while let Some(&(_, ch)) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
        } else {
            break;
        }
    }

    let Some((_, first)) = chars.next() else {
        return len;
    };
    let word_mode = is_word_char(first);
    let mut end_rel = text.len();

    while let Some(&(p, ch)) = chars.peek() {
        if ch.is_whitespace() || is_word_char(ch) != word_mode {
            end_rel = p;
            break;
        }
        chars.next();
    }
    (byte_idx + end_rel).min(len)
}

/// Returns the word range around `point` for double-click selection.
pub fn word_range_at(buffer: &Buffer, point: Point) -> Range {
    let line_idx = point.line as usize;
    let Some(line) = buffer.line_without_newline(line_idx) else {
        return Range::new(point, point);
    };
    let mut col = (point.column as usize).min(line.len());
    while col > 0 && !line.is_char_boundary(col) {
        col -= 1;
    }

    if line.is_empty() {
        return Range::new(Point::new(point.line, 0), Point::new(point.line, 0));
    }

    // Find char under cursor (or immediately before if at end of line)
    let target_ch = line[col..]
        .chars()
        .next()
        .or_else(|| line[..col].chars().next_back());
    let Some(ch) = target_ch else {
        return Range::new(point, point);
    };

    let want_word = is_word_char(ch);
    let want_ws = ch.is_whitespace();

    let mut start = col;
    for (i, c) in line[..col].char_indices().rev() {
        let same = if want_ws {
            c.is_whitespace()
        } else {
            !c.is_whitespace() && is_word_char(c) == want_word
        };
        if same {
            start = i;
        } else {
            break;
        }
    }

    let mut end = col;
    for (i, c) in line[col..].char_indices() {
        let same = if want_ws {
            c.is_whitespace()
        } else {
            !c.is_whitespace() && is_word_char(c) == want_word
        };
        if same {
            end = col + i + c.len_utf8();
        } else {
            break;
        }
    }

    Range::new(
        Point::new(point.line, start as u32),
        Point::new(point.line, end as u32),
    )
}

/// Returns a compact ASCII badge and color for file explorer entries (zero missing-glyph boxes).
pub fn file_badge(file_name: &str) -> (&'static str, RgbColor) {
    let lower = file_name.to_ascii_lowercase();
    if lower == ".gitignore" || lower == ".gitattributes" {
        return ("GI", RgbColor::new(224, 108, 117));
    }
    if lower == "dockerfile" || lower == "makefile" {
        return ("DK", RgbColor::new(86, 182, 194));
    }
    let ext = lower.rsplit('.').next();
    match ext {
        Some("rs") => ("RS", RgbColor::new(222, 130, 82)),
        Some("toml") => ("TM", RgbColor::new(156, 163, 175)),
        Some("lock") => ("LK", RgbColor::new(180, 148, 108)),
        Some("json" | "jsonc") => ("{}", RgbColor::new(229, 192, 123)),
        Some("py" | "pyi") => ("PY", RgbColor::new(97, 175, 239)),
        Some("js" | "mjs" | "cjs") => ("JS", RgbColor::new(241, 212, 92)),
        Some("ts" | "mts" | "cts") => ("TS", RgbColor::new(79, 156, 224)),
        Some("md" | "markdown") => ("MD", RgbColor::new(130, 170, 255)),
        Some("wit") => ("WT", RgbColor::new(198, 120, 221)),
        Some("html" | "htm") => ("HT", RgbColor::new(224, 108, 117)),
        Some("css") => ("CS", RgbColor::new(86, 182, 194)),
        Some("svg" | "xml") => ("XM", RgbColor::new(209, 154, 102)),
        Some("yml" | "yaml") => ("YM", RgbColor::new(209, 154, 102)),
        Some("sh" | "bash") => ("SH", RgbColor::new(152, 195, 121)),
        Some("ps1") => ("PS", RgbColor::new(97, 175, 239)),
        Some("txt") => ("TX", RgbColor::new(148, 158, 174)),
        Some("qkcode") => ("QK", RgbColor::new(198, 120, 221)),
        _ => ("FL", RgbColor::new(118, 128, 144)),
    }
}

/// Finds all case-insensitive occurrences of `query` in `text`, returning UTF-8 byte ranges.
/// Handles Cyrillic and multi-byte characters accurately.
pub fn find_all_matches(text: &str, query: &str) -> Vec<(usize, usize)> {
    let q = query.trim();
    if q.is_empty() {
        return Vec::new();
    }
    let q_lower = q.to_lowercase();
    let q_chars: Vec<char> = q_lower.chars().collect();
    if q_chars.is_empty() {
        return Vec::new();
    }

    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut matches = Vec::new();
    let mut i = 0;

    while i + q_chars.len() <= chars.len() {
        let mut ok = true;
        for (k, &qc) in q_chars.iter().enumerate() {
            let mut lower = chars[i + k].1.to_lowercase();
            if lower.next() != Some(qc) || lower.next().is_some() {
                ok = false;
                break;
            }
        }
        if ok {
            let start = chars[i].0;
            let end = if i + q_chars.len() < chars.len() {
                chars[i + q_chars.len()].0
            } else {
                text.len()
            };
            matches.push((start, end));
            i += q_chars.len();
        } else {
            i += 1;
        }
    }

    matches
}
