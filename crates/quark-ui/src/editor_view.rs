use std::cell::Cell;
use std::time::{Duration, Instant};

use iced::advanced::text::{self, Paragraph as _};
use iced::mouse;
use iced::widget::canvas::{self, Event, Frame, Geometry, Path, Stroke, Text};
use iced::{Font, Point as IcedPoint, Rectangle, Renderer, Size, Theme as IcedTheme};
use quark_core::{Buffer, Cursor, Diagnostic, Point, RgbColor, Severity, SyntaxToken, Theme};
use quark_syntax::{HighlightSpan, LanguageRegistry, SyntaxDocument};

use crate::app::Message;
use crate::colors::{to_iced, to_iced_alpha};

pub const LINE_HEIGHT: f32 = 22.0;
pub const GUTTER_WIDTH: f32 = 58.0;
pub const TEXT_PADDING_LEFT: f32 = 14.0;
pub const SCROLLBAR_WIDTH: f32 = 12.0;
const FALLBACK_CHAR_WIDTH: f32 = 8.4;
const DOUBLE_CLICK_MS: u64 = 400;
const CLICK_SLOP_PX: f32 = 5.0;

pub struct EditorState {
    dragging_selection: bool,
    dragging_scrollbar: bool,
    scrollbar_grab_offset: f32,
    last_click_time: Option<Instant>,
    last_click_pos: Option<IcedPoint>,
    click_count: u8,
    measured_char_width: Cell<f32>,
    last_viewport_rows: Cell<usize>,
}

impl Default for EditorState {
    fn default() -> Self {
        Self {
            dragging_selection: false,
            dragging_scrollbar: false,
            scrollbar_grab_offset: 0.0,
            last_click_time: None,
            last_click_pos: None,
            click_count: 0,
            measured_char_width: Cell::new(FALLBACK_CHAR_WIDTH),
            last_viewport_rows: Cell::new(30),
        }
    }
}

pub struct EditorView<'a> {
    pub buffer: &'a Buffer,
    pub syntax: Option<&'a SyntaxDocument>,
    pub registry: &'a LanguageRegistry,
    pub cursor: Cursor,
    pub scroll_line: f32,
    pub theme: &'a Theme,
    pub caret_visible: bool,
    pub shift_held: bool,
    pub find_matches: &'a [(usize, usize)],
    pub active_match: Option<usize>,
    pub font_size: f32,
    pub diagnostics: &'a [Diagnostic],
}

impl<'a> EditorView<'a> {
    fn line_height(&self) -> f32 {
        (self.font_size * 1.57).round().max(14.0)
    }

    fn text_origin_x(&self) -> f32 {
        GUTTER_WIDTH + TEXT_PADDING_LEFT
    }

    fn position_to_point(&self, pos: IcedPoint, char_width: f32) -> Point {
        let lh = self.line_height();
        let line_count = self.buffer.line_count().max(1);
        let clicked_line = ((pos.y / lh) + self.scroll_line).floor().max(0.0) as usize;
        let line = clicked_line.min(line_count - 1);

        let text_x = (pos.x - self.text_origin_x()).max(0.0);
        let target_chars = (text_x / char_width.max(1.0)).round() as usize;

        let line_text = self.buffer.line_without_newline(line).unwrap_or_default();
        let byte_col = char_index_to_byte(&line_text, target_chars);
        Point::new(line as u32, byte_col as u32)
    }

    fn scrollbar_thumb_rect(&self, bounds: Rectangle) -> Option<(f32, f32, f32)> {
        let line_count = self.buffer.line_count().max(1) as f32;
        let visible_rows = (bounds.height / self.line_height()).max(1.0);
        let track_h = bounds.height;
        let ratio = (visible_rows / line_count).min(1.0);
        let thumb_h = (track_h * ratio).max(28.0).min(track_h);
        let max_scroll = (line_count - 1.0).max(1.0);
        let scroll_frac = (self.scroll_line / max_scroll).clamp(0.0, 1.0);
        let max_y = (track_h - thumb_h).max(0.0);
        let thumb_y = scroll_frac * max_y;
        Some((thumb_y, thumb_h, max_y))
    }

    fn scroll_from_thumb_y(&self, thumb_y: f32, max_y: f32) -> f32 {
        if max_y <= f32::EPSILON {
            return 0.0;
        }
        let max_scroll = self.buffer.line_count().saturating_sub(1) as f32;
        (thumb_y / max_y).clamp(0.0, 1.0) * max_scroll
    }
}

impl<'a> canvas::Program<Message> for EditorView<'a> {
    type State = EditorState;

    fn update(
        &self,
        state: &mut Self::State,
        event: Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        let lh = self.line_height();
        let visible_rows = (bounds.height / lh).ceil().max(1.0) as usize;
        state.last_viewport_rows.set(visible_rows);

        match event {
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.dragging_selection || state.dragging_scrollbar {
                    state.dragging_selection = false;
                    state.dragging_scrollbar = false;
                    return (canvas::event::Status::Captured, None);
                }
                (canvas::event::Status::Ignored, None)
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if state.dragging_scrollbar {
                    if let Some(pos) = cursor.position_in(bounds)
                        && let Some((_, _, max_y)) = self.scrollbar_thumb_rect(bounds)
                    {
                        let target_scroll =
                            self.scroll_from_thumb_y(pos.y - state.scrollbar_grab_offset, max_y);
                        return (
                            canvas::event::Status::Captured,
                            Some(Message::EditorScrollTo(target_scroll)),
                        );
                    }
                    // Allow vertical scrollbar dragging slightly outside x bounds
                    if let Some(abs) = cursor.position()
                        && let Some((_, _, max_y)) = self.scrollbar_thumb_rect(bounds)
                    {
                        let rel_y = abs.y - bounds.y;
                        let target_scroll =
                            self.scroll_from_thumb_y(rel_y - state.scrollbar_grab_offset, max_y);
                        return (
                            canvas::event::Status::Captured,
                            Some(Message::EditorScrollTo(target_scroll)),
                        );
                    }
                    return (canvas::event::Status::Captured, None);
                }

                if state.dragging_selection {
                    if let Some(abs) = cursor.position() {
                        let rel = IcedPoint::new(abs.x - bounds.x, abs.y - bounds.y);
                        let clamped_rel = IcedPoint::new(
                            rel.x.clamp(self.text_origin_x(), bounds.width - SCROLLBAR_WIDTH),
                            rel.y.clamp(0.0, bounds.height - 1.0),
                        );
                        let pt = self.position_to_point(clamped_rel, state.measured_char_width.get());
                        let scroll_delta = if rel.y < 0.0 {
                            (rel.y / LINE_HEIGHT).max(-3.0)
                        } else if rel.y > bounds.height {
                            ((rel.y - bounds.height) / LINE_HEIGHT).min(3.0)
                        } else {
                            0.0
                        };
                        return (
                            canvas::event::Status::Captured,
                            Some(Message::EditorDrag {
                                point: pt,
                                scroll_delta,
                            }),
                        );
                    }
                }
                (canvas::event::Status::Ignored, None)
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(pos) = cursor.position_in(bounds) else {
                    return (canvas::event::Status::Ignored, None);
                };

                // Hit-test vertical scrollbar on the right edge
                if pos.x >= bounds.width - SCROLLBAR_WIDTH {
                    if let Some((thumb_y, thumb_h, max_y)) = self.scrollbar_thumb_rect(bounds) {
                        state.dragging_scrollbar = true;
                        if pos.y >= thumb_y && pos.y <= thumb_y + thumb_h {
                            state.scrollbar_grab_offset = pos.y - thumb_y;
                            return (canvas::event::Status::Captured, None);
                        } else {
                            state.scrollbar_grab_offset = thumb_h * 0.5;
                            let target_scroll =
                                self.scroll_from_thumb_y(pos.y - thumb_h * 0.5, max_y);
                            return (
                                canvas::event::Status::Captured,
                                Some(Message::EditorScrollTo(target_scroll)),
                            );
                        }
                    }
                }

                // Multi-click detection (single / double = word / triple = line)
                let now = Instant::now();
                let is_multi = state
                    .last_click_time
                    .zip(state.last_click_pos)
                    .map(|(t, p)| {
                        now.duration_since(t) <= Duration::from_millis(DOUBLE_CLICK_MS)
                            && (pos.x - p.x).abs() <= CLICK_SLOP_PX
                            && (pos.y - p.y).abs() <= CLICK_SLOP_PX
                    })
                    .unwrap_or(false);

                state.click_count = if is_multi {
                    (state.click_count % 3) + 1
                } else {
                    1
                };
                state.last_click_time = Some(now);
                state.last_click_pos = Some(pos);

                let pt = self.position_to_point(pos, state.measured_char_width.get());
                state.dragging_selection = state.click_count == 1;

                (
                    canvas::event::Status::Captured,
                    Some(Message::EditorClick {
                        point: pt,
                        click_count: state.click_count,
                        extend: self.shift_held,
                    }),
                )
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                if cursor.position_in(bounds).is_none() {
                    return (canvas::event::Status::Ignored, None);
                }
                let dy = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => -y * 3.0,
                    mouse::ScrollDelta::Pixels { y, .. } => -y / LINE_HEIGHT,
                };
                if dy.abs() > f32::EPSILON {
                    (
                        canvas::event::Status::Captured,
                        Some(Message::EditorScroll(dy)),
                    )
                } else {
                    (canvas::event::Status::Ignored, None)
                }
            }
            _ => (canvas::event::Status::Ignored, None),
        }
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.dragging_scrollbar {
            return mouse::Interaction::Grabbing;
        }
        if let Some(pos) = cursor.position_in(bounds) {
            if pos.x >= bounds.width - SCROLLBAR_WIDTH {
                return mouse::Interaction::Pointer;
            }
            if pos.x >= GUTTER_WIDTH {
                return mouse::Interaction::Text;
            }
        }
        mouse::Interaction::default()
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &IcedTheme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());

        // Measure the exact monospace glyph width from the actual system font once per draw
        // (100-char sample avoids rounding drift on Consolas / Courier New / Cascadia Mono).
        let lh = self.line_height();
        let sample = "M".repeat(100);
        let char_width = measure_text_width(&sample, self.font_size, lh);
        let exact_cw = if char_width > 1.0 {
            char_width / 100.0
        } else {
            FALLBACK_CHAR_WIDTH
        };
        state.measured_char_width.set(exact_cw);

        let content_width = (bounds.width - SCROLLBAR_WIDTH).max(0.0);

        // Editor background
        frame.fill_rectangle(
            IcedPoint::ORIGIN,
            Size::new(content_width, bounds.height),
            to_iced(self.theme.background),
        );

        // Gutter background & divider
        frame.fill_rectangle(
            IcedPoint::ORIGIN,
            Size::new(GUTTER_WIDTH, bounds.height),
            to_iced(self.theme.sidebar_bg),
        );
        let divider = Path::line(
            IcedPoint::new(GUTTER_WIDTH, 0.0),
            IcedPoint::new(GUTTER_WIDTH, bounds.height),
        );
        frame.stroke(
            &divider,
            Stroke::default()
                .with_color(to_iced(self.theme.border))
                .with_width(1.0),
        );

        let line_count = self.buffer.line_count().max(1);
        let first_line = (self.scroll_line.floor().max(0.0) as usize).min(line_count - 1);
        let visible_rows = (bounds.height / lh).ceil() as usize + 2;
        let last_line = (first_line + visible_rows).min(line_count);
        let sub_offset_y = (self.scroll_line - self.scroll_line.floor()) * lh;

        // Compute syntax spans only for visible lines.
        let spans: Vec<HighlightSpan> = self
            .syntax
            .map(|syn| syn.highlight_lines(self.registry, self.buffer, first_line, last_line))
            .unwrap_or_default();

        let sel_range = if self.cursor.has_selection() {
            Some(self.cursor.selection_range())
        } else {
            None
        };

        let text_origin_x = self.text_origin_x();
        let mut span_idx = 0usize;

        for line_idx in first_line..last_line {
            let y = (line_idx - first_line) as f32 * lh - sub_offset_y;
            let line_start_byte = self.buffer.point_to_byte(Point::new(line_idx as u32, 0));
            let line_text = self.buffer.line_without_newline(line_idx).unwrap_or_default();
            let line_end_byte = line_start_byte + line_text.len();

            // Active line highlight
            if line_idx as u32 == self.cursor.head.line {
                frame.fill_rectangle(
                    IcedPoint::new(GUTTER_WIDTH + 1.0, y),
                    Size::new((content_width - GUTTER_WIDTH - 1.0).max(0.0), lh),
                    to_iced(self.theme.active_line_bg),
                );
            }

            // Find-in-file match highlights for this line
            for (match_idx, &(m_start, m_end)) in self.find_matches.iter().enumerate() {
                if m_end <= line_start_byte || m_start >= line_end_byte {
                    continue;
                }
                let rel_s = m_start.saturating_sub(line_start_byte).min(line_text.len());
                let rel_e = m_end.saturating_sub(line_start_byte).min(line_text.len());
                let sc = byte_to_char_count(&line_text, rel_s);
                let ec = byte_to_char_count(&line_text, rel_e);
                let mx = text_origin_x + sc as f32 * exact_cw;
                let mw = (ec.saturating_sub(sc) as f32 * exact_cw).max(3.0);
                let is_active = self.active_match == Some(match_idx);
                let color = if is_active {
                    to_iced_alpha(self.theme.warning, 0.45)
                } else {
                    to_iced_alpha(self.theme.warning, 0.20)
                };
                frame.fill_rectangle(IcedPoint::new(mx, y + 1.0), Size::new(mw, lh - 2.0), color);
            }

            // Inline LSP diagnostic underlines
            for diag in self.diagnostics {
                let l = line_idx as u32;
                if l < diag.range.start.line || l > diag.range.end.line {
                    continue;
                }
                let start_col = if l == diag.range.start.line {
                    diag.range.start.column as usize
                } else {
                    0
                };
                let end_col = if l == diag.range.end.line {
                    (diag.range.end.column as usize).max(start_col + 1)
                } else {
                    line_text.chars().count().max(start_col + 1)
                };
                let dx = text_origin_x + start_col as f32 * exact_cw;
                let dw = ((end_col.saturating_sub(start_col)) as f32 * exact_cw).max(exact_cw);
                let color = match diag.severity {
                    Severity::Error => self.theme.error,
                    Severity::Warning => self.theme.warning,
                    Severity::Info => self.theme.accent,
                };
                let ul = Path::line(
                    IcedPoint::new(dx, y + lh - 2.0),
                    IcedPoint::new(dx + dw, y + lh - 2.0),
                );
                frame.stroke(
                    &ul,
                    Stroke::default().with_color(to_iced(color)).with_width(1.6),
                );
            }

            // Selection highlight for this line
            if let Some(sel) = sel_range {
                let l = line_idx as u32;
                if l >= sel.start.line && l <= sel.end.line {
                    let start_col_byte = if l == sel.start.line {
                        (sel.start.column as usize).min(line_text.len())
                    } else {
                        0
                    };
                    let end_col_byte = if l == sel.end.line {
                        (sel.end.column as usize).min(line_text.len())
                    } else {
                        line_text.len() + 1
                    };
                    let start_chars = byte_to_char_count(&line_text, start_col_byte);
                    let end_chars = if end_col_byte > line_text.len() {
                        line_text.chars().count() + 1
                    } else {
                        byte_to_char_count(&line_text, end_col_byte)
                    };
                    let sx = text_origin_x + start_chars as f32 * exact_cw;
                    let sw = ((end_chars.saturating_sub(start_chars)) as f32 * exact_cw).max(4.0);
                    frame.fill_rectangle(
                        IcedPoint::new(sx, y),
                        Size::new(sw, LINE_HEIGHT),
                        to_iced_alpha(self.theme.selection_bg, 0.80),
                    );
                }
            }

            // Line number
            let is_active = line_idx as u32 == self.cursor.head.line;
            let num_color = if is_active {
                self.theme.foreground
            } else {
                self.theme.muted
            };
            frame.fill_text(Text {
                content: format!("{:>4}", line_idx + 1),
                position: IcedPoint::new(10.0, y + 3.0),
                color: to_iced(num_color),
                size: self.font_size.into(),
                font: Font::MONOSPACE,
                ..Text::default()
            });

            // Advance span cursor to first span that can touch this line.
            while span_idx < spans.len() && spans[span_idx].end_byte <= line_start_byte {
                span_idx += 1;
            }

            // Render line text split into colored segments aligned to the measured grid.
            let mut local_cursor = 0usize;
            let mut char_col = 0usize;
            let mut scan = span_idx;

            while scan < spans.len() && spans[scan].start_byte < line_end_byte {
                let s = spans[scan];
                scan += 1;
                let rel_start = s
                    .start_byte
                    .saturating_sub(line_start_byte)
                    .min(line_text.len());
                let rel_end = s
                    .end_byte
                    .saturating_sub(line_start_byte)
                    .min(line_text.len());

                if rel_end <= local_cursor {
                    continue;
                }

                if rel_start > local_cursor
                    && line_text.is_char_boundary(local_cursor)
                    && line_text.is_char_boundary(rel_start)
                {
                    let seg = &line_text[local_cursor..rel_start];
                    draw_segment(
                        &mut frame,
                        seg,
                        text_origin_x,
                        char_col,
                        exact_cw,
                        y,
                        self.font_size,
                        self.theme.foreground,
                    );
                    char_col += seg.chars().count();
                    local_cursor = rel_start;
                }

                let clamped_start = rel_start.max(local_cursor);
                if clamped_start < rel_end
                    && line_text.is_char_boundary(clamped_start)
                    && line_text.is_char_boundary(rel_end)
                {
                    let seg = &line_text[clamped_start..rel_end];
                    let color = self.theme.token_color(s.token);
                    draw_segment(
                        &mut frame,
                        seg,
                        text_origin_x,
                        char_col,
                        exact_cw,
                        y,
                        self.font_size,
                        color,
                    );
                    char_col += seg.chars().count();
                    local_cursor = rel_end;
                }
            }

            if local_cursor < line_text.len() && line_text.is_char_boundary(local_cursor) {
                let seg = &line_text[local_cursor..];
                let color = if spans.is_empty() {
                    self.theme.token_color(SyntaxToken::Plain)
                } else {
                    self.theme.foreground
                };
                draw_segment(
                    &mut frame,
                    seg,
                    text_origin_x,
                    char_col,
                    exact_cw,
                    y,
                    self.font_size,
                    color,
                );
            }

            // Blinking caret on active line
            if self.caret_visible && line_idx as u32 == self.cursor.head.line {
                let col_byte = (self.cursor.head.column as usize).min(line_text.len());
                let caret_chars = byte_to_char_count(&line_text, col_byte);
                let cx = text_origin_x + caret_chars as f32 * exact_cw;
                frame.fill_rectangle(
                    IcedPoint::new(cx, y + 2.0),
                    Size::new(2.0, lh - 4.0),
                    to_iced(self.theme.accent),
                );
            }
        }

        // Right-hand vertical scrollbar track + thumb
        let sb_x = bounds.width - SCROLLBAR_WIDTH;
        frame.fill_rectangle(
            IcedPoint::new(sb_x, 0.0),
            Size::new(SCROLLBAR_WIDTH, bounds.height),
            to_iced(self.theme.sidebar_bg),
        );
        let sb_border = Path::line(IcedPoint::new(sb_x, 0.0), IcedPoint::new(sb_x, bounds.height));
        frame.stroke(
            &sb_border,
            Stroke::default()
                .with_color(to_iced(self.theme.border))
                .with_width(1.0),
        );

        if let Some((thumb_y, thumb_h, _)) = self.scrollbar_thumb_rect(bounds) {
            let thumb = Path::rounded_rectangle(
                IcedPoint::new(sb_x + 2.5, thumb_y + 2.0),
                Size::new(SCROLLBAR_WIDTH - 5.0, (thumb_h - 4.0).max(16.0)),
                3.5.into(),
            );
            frame.fill(&thumb, to_iced_alpha(self.theme.muted, 0.55));
        }

        vec![frame.into_geometry()]
    }
}

fn measure_text_width(content: &str, font_size: f32, line_height: f32) -> f32 {
    type P = <Renderer as text::Renderer>::Paragraph;
    let paragraph = P::with_text(text::Text {
        content,
        bounds: Size::INFINITY,
        size: font_size.into(),
        line_height: line_height.into(),
        font: Font::MONOSPACE,
        horizontal_alignment: iced::alignment::Horizontal::Left,
        vertical_alignment: iced::alignment::Vertical::Top,
        shaping: text::Shaping::Basic,
        wrapping: text::Wrapping::None,
    });
    paragraph.min_width()
}

fn draw_segment(
    frame: &mut Frame,
    text: &str,
    origin_x: f32,
    char_col: usize,
    char_width: f32,
    y: f32,
    font_size: f32,
    color: RgbColor,
) {
    if text.is_empty() {
        return;
    }
    let x = origin_x + char_col as f32 * char_width;
    frame.fill_text(Text {
        content: text.to_string(),
        position: IcedPoint::new(x, y + 3.0),
        color: to_iced(color),
        size: font_size.into(),
        font: Font::MONOSPACE,
        ..Text::default()
    });
}

fn char_index_to_byte(line: &str, target_chars: usize) -> usize {
    line.char_indices()
        .nth(target_chars)
        .map(|(idx, _)| idx)
        .unwrap_or(line.len())
}

fn byte_to_char_count(line: &str, byte_offset: usize) -> usize {
    let clamped = byte_offset.min(line.len());
    let mut safe = clamped;
    while safe > 0 && !line.is_char_boundary(safe) {
        safe -= 1;
    }
    line[..safe].chars().count()
}
