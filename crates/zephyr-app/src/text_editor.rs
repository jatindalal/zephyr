use std::ops::Range;

use gpui::{
    App, AvailableSpace, Bounds, ClipboardItem, Context, CursorStyle, Element, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    GlobalElementId, Hsla, InspectorElementId, IntoElement, LayoutId, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PaintQuad, ParentElement, Pixels, Point, Render, ScrollHandle,
    SharedString, Style, Styled, TextAlign, TextRun, UTF16Selection, Window, WrappedLine, actions,
    div, fill, point, prelude::*, px, relative, rgb, rgba, size,
};
use unicode_segmentation::UnicodeSegmentation;

actions!(
    editor,
    [
        Backspace,
        Delete,
        Left,
        Right,
        Up,
        Down,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        SelectAll,
        Home,
        End,
        Paste,
        Cut,
        Copy,
        Enter,
    ]
);

#[cfg(target_os = "macos")]
actions!(editor, [ShowCharacterPalette]);

#[derive(Clone, Debug)]
pub enum TextEditorEvent {
    Changed,
    Submitted,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TextMode {
    SingleLine,
    MultiLine,
}

struct Paragraph {
    start: usize,
    line: WrappedLine,
}

struct LayoutSnapshot {
    content: SharedString,
    is_placeholder: bool,
    paragraphs: Vec<Paragraph>,
    bounds: Bounds<Pixels>,
    line_height: Pixels,
}

impl LayoutSnapshot {
    fn rows(paragraph: &Paragraph) -> usize {
        paragraph.line.wrap_boundaries().len() + 1
    }

    fn paragraph_offset_y(&self, index: usize) -> Pixels {
        self.paragraphs[..index]
            .iter()
            .map(|p| self.line_height * Self::rows(p) as f32)
            .sum()
    }

    fn total_height(&self) -> Pixels {
        self.paragraphs
            .iter()
            .map(|p| self.line_height * Self::rows(p) as f32)
            .sum()
    }

    fn paragraph_at_offset(&self, offset: usize) -> Option<usize> {
        if self.paragraphs.is_empty() {
            return None;
        }
        Some(
            self.paragraphs
                .partition_point(|p| p.start <= offset)
                .saturating_sub(1),
        )
    }

    fn point_for_offset(&self, offset: usize) -> Point<Pixels> {
        if self.is_placeholder {
            return point(px(0.), px(0.));
        }
        let Some(ix) = self.paragraph_at_offset(offset) else {
            return point(px(0.), px(0.));
        };
        let paragraph = &self.paragraphs[ix];
        let local = offset
            .saturating_sub(paragraph.start)
            .min(paragraph.line.len());
        let y = self.paragraph_offset_y(ix);
        let local_point = paragraph
            .line
            .position_for_index(local, self.line_height)
            .unwrap_or_else(|| {
                let last_row = paragraph.line.wrap_boundaries().len();
                point(px(0.), self.line_height * last_row as f32)
            });
        point(local_point.x, y + local_point.y)
    }

    fn offset_for_position(&self, position: Point<Pixels>) -> usize {
        if self.is_placeholder || self.paragraphs.is_empty() {
            return 0;
        }
        let local = position - self.bounds.origin;
        let mut y = px(0.);
        let paragraph_count = self.paragraphs.len();
        for (ix, paragraph) in self.paragraphs.iter().enumerate() {
            let height = self.line_height * Self::rows(paragraph) as f32;
            if local.y < y + height {
                let within = point(local.x, (local.y - y).max(px(0.)));
                let index = match paragraph
                    .line
                    .closest_index_for_position(within, self.line_height)
                {
                    Ok(index) | Err(index) => index.min(paragraph.line.len()),
                };
                return paragraph.start + index;
            }
            if ix + 1 == paragraph_count {
                return paragraph.start + paragraph.line.len();
            }
            y += height;
        }
        0
    }

    fn row_bounds(&self, offset: usize) -> (usize, usize) {
        let Some(start_ix) = self.paragraph_at_offset(offset) else {
            return (0, 0);
        };
        for (ix, paragraph) in self.paragraphs.iter().enumerate().skip(start_ix) {
            let paragraph_start = paragraph.start;
            let paragraph_end = paragraph_start + paragraph.line.len();
            if offset > paragraph_end && ix + 1 < self.paragraphs.len() {
                continue;
            }
            let rows = Self::rows(paragraph);
            let mut row_start = paragraph_start;
            for row in 0..rows {
                let row_end = if row + 1 < rows {
                    let boundary = paragraph.line.wrap_boundaries()[row];
                    let run = &paragraph.line.runs()[boundary.run_ix];
                    paragraph_start + run.glyphs[boundary.glyph_ix].index
                } else {
                    paragraph_end
                };
                if offset < row_end || row + 1 == rows {
                    return (row_start, row_end);
                }
                row_start = row_end;
            }
        }
        (offset, offset)
    }

    fn selection_quads(&self, selection: &Range<usize>, color: Hsla) -> Vec<PaintQuad> {
        let mut quads = Vec::new();
        if selection.is_empty() || self.is_placeholder {
            return quads;
        }
        let content_len = self.content.len();
        for (ix, paragraph) in self.paragraphs.iter().enumerate() {
            let paragraph_start = paragraph.start;
            let paragraph_end = paragraph_start + paragraph.line.len();
            let includes_newline = paragraph_end < content_len
                && selection.start <= paragraph_end
                && selection.end > paragraph_end;
            if selection.end <= paragraph_start
                || (selection.start >= paragraph_end && !includes_newline)
            {
                continue;
            }

            let inner_start =
                selection.start.clamp(paragraph_start, paragraph_end) - paragraph_start;
            let inner_end = selection.end.clamp(paragraph_start, paragraph_end) - paragraph_start;

            let rows = Self::rows(paragraph);
            let mut row_y = self.bounds.top() + self.paragraph_offset_y(ix);
            let mut row_start = 0;
            for row in 0..rows {
                let row_end = if row + 1 < rows {
                    let boundary = paragraph.line.wrap_boundaries()[row];
                    let run = &paragraph.line.runs()[boundary.run_ix];
                    run.glyphs[boundary.glyph_ix].index
                } else {
                    paragraph.line.len()
                };
                let row_x = paragraph.line.unwrapped_layout.x_for_index(row_start);
                let row_width = paragraph.line.unwrapped_layout.x_for_index(row_end) - row_x;

                let a = inner_start.max(row_start).min(row_end);
                let b = inner_end.max(row_start).min(row_end);
                let is_last_row = row + 1 == rows;

                let mut x1 = if inner_start <= row_start {
                    px(0.)
                } else {
                    paragraph.line.unwrapped_layout.x_for_index(a) - row_x
                };
                let mut x2 = if inner_end >= row_end {
                    row_width
                } else {
                    paragraph.line.unwrapped_layout.x_for_index(b) - row_x
                };
                if includes_newline && is_last_row {
                    x1 = paragraph.line.unwrapped_layout.x_for_index(inner_start) - row_x;
                    x2 = row_width;
                }
                if x2 > x1 {
                    quads.push(fill(
                        Bounds::new(
                            point(self.bounds.left() + x1, row_y),
                            size(x2 - x1, self.line_height),
                        ),
                        color,
                    ));
                }

                row_y += self.line_height;
                row_start = row_end;
            }
        }
        quads
    }

    fn cursor_quad(&self, cursor: usize, color: Hsla) -> PaintQuad {
        let local = self.point_for_offset(cursor);
        fill(
            Bounds::new(
                point(self.bounds.left() + local.x, self.bounds.top() + local.y),
                size(px(2.), self.line_height),
            ),
            color,
        )
    }
}

pub struct TextEditor {
    focus_handle: FocusHandle,
    element_id: ElementId,
    content: SharedString,
    placeholder: SharedString,
    mode: TextMode,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    is_selecting: bool,
    scroll_handle: ScrollHandle,
    last_layout: Option<LayoutSnapshot>,
}

impl EventEmitter<TextEditorEvent> for TextEditor {}

impl TextEditor {
    pub fn new(
        mode: TextMode,
        placeholder: impl Into<SharedString>,
        element_id: impl Into<ElementId>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            element_id: element_id.into(),
            content: "".into(),
            placeholder: placeholder.into(),
            mode,
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            is_selecting: false,
            scroll_handle: ScrollHandle::new(),
            last_layout: None,
        }
    }

    pub fn handle(&self) -> FocusHandle {
        self.focus_handle.clone()
    }

    pub fn content(&self) -> &SharedString {
        &self.content
    }

    pub fn set_content(
        &mut self,
        content: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.content = content.into();
        self.selected_range = 0..0;
        self.selection_reversed = false;
        self.marked_range = None;
        self.is_selecting = false;
        self.last_layout = None;
        self.scroll_handle.set_offset(point(px(0.), px(0.)));
        window.notify_text_input_changed(&self.focus_handle);
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        if self.selection_reversed {
            self.selected_range.start = offset;
        } else {
            self.selected_range.end = offset;
        }
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;
        for ch in self.content.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }
        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;
        for ch in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += ch.len_utf8();
            utf16_offset += ch.len_utf16();
        }
        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range_utf16.start)..self.offset_from_utf16(range_utf16.end)
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .rev()
            .find_map(|(idx, _)| (idx < offset).then_some(idx))
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .find_map(|(idx, _)| (idx > offset).then_some(idx))
            .unwrap_or(self.content.len())
    }

    fn offset_for_position(&self, position: Point<Pixels>) -> usize {
        self.last_layout
            .as_ref()
            .map(|layout| layout.offset_for_position(position))
            .unwrap_or(0)
    }

    fn move_vertical(&mut self, delta: i32, extend: bool, window: &Window, cx: &mut Context<Self>) {
        let target = if self.mode == TextMode::SingleLine {
            if delta < 0 { 0 } else { self.content.len() }
        } else {
            let Some(layout) = self.last_layout.as_ref() else {
                return;
            };
            let cursor = self.cursor_offset();
            let current = layout.point_for_offset(cursor);
            let next_y = current.y + layout.line_height * delta as f32;
            if next_y < px(0.) {
                0
            } else if next_y >= layout.total_height() {
                self.content.len()
            } else {
                let position = point(
                    layout.bounds.left() + current.x,
                    layout.bounds.top() + next_y,
                );
                layout.offset_for_position(position)
            }
        };
        if extend {
            self.select_to(target, window, cx);
        } else {
            self.move_to(target, window, cx);
        }
    }

    fn reveal_cursor(&mut self) -> bool {
        let Some(layout) = self.last_layout.as_ref() else {
            return false;
        };
        let viewport = self.scroll_handle.bounds();
        if viewport.size.height <= px(0.) {
            return false;
        }
        let cursor = self.cursor_offset();
        let local = layout.point_for_offset(cursor);
        let cursor_top = layout.bounds.top() + local.y;
        let cursor_bottom = cursor_top + layout.line_height;
        let offset = self.scroll_handle.offset();
        let max = self.scroll_handle.max_offset();
        let margin = px(8.);
        let mut next_y = offset.y;
        if cursor_top < viewport.top() + margin {
            next_y = offset.y + (viewport.top() + margin - cursor_top);
        } else if cursor_bottom > viewport.bottom() - margin {
            next_y = offset.y - (cursor_bottom - (viewport.bottom() - margin));
        }
        next_y = next_y.clamp(-max.y, px(0.));
        if next_y != offset.y {
            self.scroll_handle.set_offset(point(offset.x, next_y));
            true
        } else {
            false
        }
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let prev = self.previous_boundary(self.cursor_offset());
            if self.cursor_offset() == prev {
                window.play_system_bell();
                return;
            }
            self.select_to(prev, window, cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let next = self.next_boundary(self.cursor_offset());
            if self.cursor_offset() == next {
                window.play_system_bell();
                return;
            }
            self.select_to(next, window, cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let prev = self.previous_boundary(self.cursor_offset());
            self.move_to(prev, window, cx);
        } else {
            let start = self.selected_range.start;
            self.move_to(start, window, cx);
        }
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let next = self.next_boundary(self.cursor_offset());
            self.move_to(next, window, cx);
        } else {
            let end = self.selected_range.end;
            self.move_to(end, window, cx);
        }
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        let prev = self.previous_boundary(self.cursor_offset());
        self.select_to(prev, window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        let next = self.next_boundary(self.cursor_offset());
        self.select_to(next, window, cx);
    }

    fn up(&mut self, _: &Up, window: &mut Window, cx: &mut Context<Self>) {
        self.move_vertical(-1, false, window, cx);
    }

    fn down(&mut self, _: &Down, window: &mut Window, cx: &mut Context<Self>) {
        self.move_vertical(1, false, window, cx);
    }

    fn select_up(&mut self, _: &SelectUp, window: &mut Window, cx: &mut Context<Self>) {
        self.move_vertical(-1, true, window, cx);
    }

    fn select_down(&mut self, _: &SelectDown, window: &mut Window, cx: &mut Context<Self>) {
        self.move_vertical(1, true, window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
        let end = self.content.len();
        self.select_to(end, window, cx);
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        let offset = self.cursor_offset();
        let target = match (self.mode, self.last_layout.as_ref()) {
            (TextMode::MultiLine, Some(layout)) => layout.row_bounds(offset).0,
            _ => 0,
        };
        self.move_to(target, window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        let offset = self.cursor_offset();
        let target = match (self.mode, self.last_layout.as_ref()) {
            (TextMode::MultiLine, Some(layout)) => layout.row_bounds(offset).1,
            _ => self.content.len(),
        };
        self.move_to(target, window, cx);
    }

    fn enter(&mut self, _: &Enter, window: &mut Window, cx: &mut Context<Self>) {
        match self.mode {
            TextMode::SingleLine => cx.emit(TextEditorEvent::Submitted),
            TextMode::MultiLine => self.replace_text_in_range(None, "\n", window, cx),
        }
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let text = match self.mode {
                TextMode::SingleLine => text.replace(['\n', '\r'], " "),
                TextMode::MultiLine => text.replace('\r', ""),
            };
            self.replace_text_in_range(None, &text, window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            let text = self.content[self.selected_range.clone()].to_string();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            let text = self.content[self.selected_range.clone()].to_string();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.replace_text_in_range(None, "", window, cx);
        }
    }

    #[cfg(target_os = "macos")]
    fn show_character_palette(
        &mut self,
        _: &ShowCharacterPalette,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        window.show_character_palette();
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.is_selecting = true;
        window.focus(&self.focus_handle, cx);
        window.request_virtual_keyboard();
        let offset = self.offset_for_position(event.position);
        if event.modifiers.shift {
            self.select_to(offset, window, cx);
        } else {
            self.move_to(offset, window, cx);
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, _cx: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_selecting {
            let offset = self.offset_for_position(event.position);
            self.select_to(offset, window, cx);
        }
    }

    fn replace_in_range(&mut self, range: Range<usize>, new_text: &str, cx: &mut Context<Self>) {
        let new_content = format!(
            "{}{}{}",
            &self.content[..range.start],
            new_text,
            &self.content[range.end..]
        );
        let end = range.start + new_text.len();
        if new_content != self.content.as_ref() {
            self.content = new_content.into();
            cx.emit(TextEditorEvent::Changed);
        }
        self.selected_range = end..end;
        self.selection_reversed = false;
        self.marked_range.take();
    }
}

impl EntityInputHandler for TextEditor {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());
        self.replace_in_range(range, new_text, cx);
        window.notify_text_input_changed(&self.focus_handle);
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());
        let insertion_start = range.start;
        self.replace_in_range(range, new_text, cx);
        if !new_text.is_empty() {
            self.marked_range = Some(insertion_start..insertion_start + new_text.len());
        }
        if let Some(selected) = new_selected_range_utf16 {
            let insertion_start_utf16 = self.offset_to_utf16(insertion_start);
            let inserted_length_utf16 = new_text.encode_utf16().count();
            self.selected_range = self.range_from_utf16(
                &(insertion_start_utf16 + selected.start.min(inserted_length_utf16)
                    ..insertion_start_utf16 + selected.end.min(inserted_length_utf16)),
            );
        }
        window.notify_text_input_changed(&self.focus_handle);
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let layout = self.last_layout.as_ref()?;
        if layout.content != self.content {
            return None;
        }
        let range = self.range_from_utf16(&range_utf16);
        let local = layout.point_for_offset(range.start);
        Some(Bounds::new(
            point(bounds.left() + local.x, bounds.top() + local.y),
            size(px(2.), layout.line_height),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let layout = self.last_layout.as_ref()?;
        if layout.content != self.content {
            return None;
        }
        let offset = layout.offset_for_position(point);
        Some(self.offset_to_utf16(offset))
    }
}

impl Focusable for TextEditor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

struct TextElement {
    editor: Entity<TextEditor>,
}

struct PrepaintState {
    snapshot: LayoutSnapshot,
    cursor: Option<PaintQuad>,
    selection: Vec<PaintQuad>,
}

impl TextElement {
    fn shape(
        &self,
        editor: &TextEditor,
        bounds: Bounds<Pixels>,
        line_height: Pixels,
        window: &mut Window,
    ) -> PrepaintState {
        let is_placeholder = editor.content.is_empty();
        let text: SharedString = if is_placeholder {
            editor.placeholder.clone()
        } else {
            editor.content.clone()
        };
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let color = if is_placeholder {
            rgb(0xa6a6a0).into()
        } else {
            style.color
        };
        let run = TextRun {
            len: text.len(),
            font: style.font(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = [run];
        let wrap_width = match editor.mode {
            TextMode::MultiLine => Some(bounds.size.width),
            TextMode::SingleLine => None,
        };
        let lines = window
            .text_system()
            .shape_text(text.clone(), font_size, &runs, wrap_width, None)
            .unwrap_or_default();
        let mut paragraphs = Vec::with_capacity(lines.len());
        let mut start = 0;
        for line in lines {
            let len = line.len();
            paragraphs.push(Paragraph { start, line });
            start += len + 1;
        }
        let snapshot = LayoutSnapshot {
            content: editor.content.clone(),
            is_placeholder,
            paragraphs,
            bounds,
            line_height,
        };
        let selection = snapshot.selection_quads(&editor.selected_range, rgba(0x3b6fd430).into());
        let cursor = if editor.selected_range.is_empty() && !is_placeholder {
            Some(snapshot.cursor_quad(editor.cursor_offset(), rgb(0x2f6fed).into()))
        } else {
            None
        };
        PrepaintState {
            snapshot,
            cursor,
            selection,
        }
    }
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let editor = self.editor.read(cx);
        let text: SharedString = if editor.content.is_empty() {
            editor.placeholder.clone()
        } else {
            editor.content.clone()
        };
        let multiline = editor.mode == TextMode::MultiLine;
        let line_height = window.line_height();
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let layout_id =
            window.request_measured_layout(style, move |known, available, window, _cx| {
                let width = known.width.unwrap_or(match available.width {
                    AvailableSpace::Definite(width) => width,
                    _ => px(600.),
                });
                let text_style = window.text_style();
                let font_size = text_style.font_size.to_pixels(window.rem_size());
                let run = TextRun {
                    len: text.len(),
                    font: text_style.font(),
                    color: text_style.color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let runs = [run];
                let wrap_width = multiline.then_some(width);
                let rows = window
                    .text_system()
                    .shape_text(text.clone(), font_size, &runs, wrap_width, None)
                    .map(|lines| {
                        lines
                            .iter()
                            .map(|line| line.wrap_boundaries().len() + 1)
                            .sum::<usize>()
                    })
                    .unwrap_or(1)
                    .max(1);
                size(width, line_height * rows as f32)
            });
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let line_height = window.line_height();
        let editor = self.editor.read(cx);
        self.shape(editor, bounds, line_height, window)
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.editor.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.editor.clone()),
            cx,
        );

        for quad in prepaint.selection.drain(..) {
            window.paint_quad(quad);
        }

        let mut y = bounds.top();
        for paragraph in &prepaint.snapshot.paragraphs {
            let _ = paragraph.line.paint(
                point(bounds.left(), y),
                prepaint.snapshot.line_height,
                TextAlign::Left,
                None,
                window,
                cx,
            );
            y +=
                prepaint.snapshot.line_height * (paragraph.line.wrap_boundaries().len() + 1) as f32;
        }

        if focus_handle.is_focused(window)
            && let Some(cursor) = prepaint.cursor.take()
        {
            window.paint_quad(cursor);
        }

        let snapshot = std::mem::replace(
            &mut prepaint.snapshot,
            LayoutSnapshot {
                content: "".into(),
                is_placeholder: true,
                paragraphs: Vec::new(),
                bounds,
                line_height: px(0.),
            },
        );
        let focused = focus_handle.is_focused(window);
        self.editor.update(cx, |editor, cx| {
            editor.last_layout = Some(snapshot);
            if focused && editor.reveal_cursor() {
                cx.notify();
            }
        });
    }
}

impl Render for TextEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let base = div()
            .key_context("TextEditor")
            .track_focus(&self.focus_handle)
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_up))
            .on_action(cx.listener(Self::select_down))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::enter))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move));
        #[cfg(target_os = "macos")]
        let base = base.on_action(cx.listener(Self::show_character_palette));

        let multiline = self.mode == TextMode::MultiLine;
        base.id(self.element_id.clone())
            .when(multiline, |element| {
                element
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll_handle)
            })
            .when(!multiline, |element| element.w_full())
            .child(TextElement {
                editor: cx.entity(),
            })
    }
}
