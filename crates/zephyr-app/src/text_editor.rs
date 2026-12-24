use std::collections::BTreeMap;
use std::ops::Range;

use gpui::{
    App, AvailableSpace, Bounds, ClipboardItem, Context, CursorStyle, Element, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    GlobalElementId, Hsla, InspectorElementId, IntoElement, LayoutId, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PaintQuad, ParentElement, Pixels, Point, Render, ScrollHandle,
    SharedString, Style, Styled, TextAlign, TextRun, UTF16Selection, Window, WrappedLine, actions,
    div, fill, point, prelude::*, px, relative, size,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::theme::{self, Palette};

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
        Escape,
        Undo,
        Redo,
    ]
);

#[cfg(target_os = "macos")]
actions!(editor, [ShowCharacterPalette]);

#[derive(Clone, Debug)]
pub enum TextEditorEvent {
    Changed,
    Submitted,
    ModeChanged,
    Cancelled,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TextMode {
    SingleLine,
    MultiLine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VimMode {
    Insert,
    Normal,
    Visual,
    VisualLine,
}

impl VimMode {
    pub fn label(self) -> &'static str {
        match self {
            VimMode::Insert => "-- INSERT --",
            VimMode::Normal => "-- NORMAL --",
            VimMode::Visual => "-- VISUAL --",
            VimMode::VisualLine => "-- VISUAL LINE --",
        }
    }
}

#[derive(Clone, Debug)]
pub struct VimKeymap {
    pub move_left: Vec<char>,
    pub move_down: Vec<char>,
    pub move_up: Vec<char>,
    pub move_right: Vec<char>,
    pub word_next: Vec<char>,
    pub word_back: Vec<char>,
    pub word_end: Vec<char>,
    pub line_start: Vec<char>,
    pub line_first: Vec<char>,
    pub line_end: Vec<char>,
    pub doc_start: Vec<char>,
    pub doc_end: Vec<char>,
    pub find_next: Vec<char>,
    pub find_prev: Vec<char>,
    pub till_next: Vec<char>,
    pub till_prev: Vec<char>,
    pub insert: Vec<char>,
    pub append: Vec<char>,
    pub insert_line_start: Vec<char>,
    pub append_line_end: Vec<char>,
    pub open_below: Vec<char>,
    pub open_above: Vec<char>,
    pub delete_char: Vec<char>,
    pub delete_char_back: Vec<char>,
    pub delete: Vec<char>,
    pub change: Vec<char>,
    pub yank: Vec<char>,
    pub paste_after: Vec<char>,
    pub paste_before: Vec<char>,
    pub undo: Vec<char>,
    pub visual: Vec<char>,
    pub visual_line: Vec<char>,
    pub replace_char: Vec<char>,
    pub join_lines: Vec<char>,
}

fn chars(keys: &str) -> Vec<char> {
    keys.chars().filter(|ch| !ch.is_whitespace()).collect()
}

impl Default for VimKeymap {
    fn default() -> Self {
        Self {
            move_left: chars("h"),
            move_down: chars("j"),
            move_up: chars("k"),
            move_right: chars("l"),
            word_next: chars("w"),
            word_back: chars("b"),
            word_end: chars("e"),
            line_start: chars("0"),
            line_first: chars("^"),
            line_end: chars("$"),
            doc_start: chars("gg"),
            doc_end: chars("G"),
            find_next: chars("f"),
            find_prev: chars("F"),
            till_next: chars("t"),
            till_prev: chars("T"),
            insert: chars("i"),
            append: chars("a"),
            insert_line_start: chars("I"),
            append_line_end: chars("A"),
            open_below: chars("o"),
            open_above: chars("O"),
            delete_char: chars("x"),
            delete_char_back: chars("X"),
            delete: chars("d"),
            change: chars("c"),
            yank: chars("y"),
            paste_after: chars("p"),
            paste_before: chars("P"),
            undo: chars("u"),
            visual: chars("v"),
            visual_line: chars("V"),
            replace_char: chars("r"),
            join_lines: chars("J"),
        }
    }
}

impl VimKeymap {
    pub fn from_config(overrides: &BTreeMap<String, String>) -> Self {
        let mut keymap = Self::default();
        for (name, keys) in overrides {
            let parsed = chars(keys);
            if parsed.is_empty() {
                eprintln!("zephyr: ignoring empty vim key binding {name:?}");
                continue;
            }
            match name.as_str() {
                "move_left" => keymap.move_left = parsed,
                "move_down" => keymap.move_down = parsed,
                "move_up" => keymap.move_up = parsed,
                "move_right" => keymap.move_right = parsed,
                "word_next" => keymap.word_next = parsed,
                "word_back" => keymap.word_back = parsed,
                "word_end" => keymap.word_end = parsed,
                "line_start" => keymap.line_start = parsed,
                "line_first" => keymap.line_first = parsed,
                "line_end" => keymap.line_end = parsed,
                "doc_start" => keymap.doc_start = parsed,
                "doc_end" => keymap.doc_end = parsed,
                "find_next" => keymap.find_next = parsed,
                "find_prev" => keymap.find_prev = parsed,
                "till_next" => keymap.till_next = parsed,
                "till_prev" => keymap.till_prev = parsed,
                "insert" => keymap.insert = parsed,
                "append" => keymap.append = parsed,
                "insert_line_start" => keymap.insert_line_start = parsed,
                "append_line_end" => keymap.append_line_end = parsed,
                "open_below" => keymap.open_below = parsed,
                "open_above" => keymap.open_above = parsed,
                "delete_char" => keymap.delete_char = parsed,
                "delete_char_back" => keymap.delete_char_back = parsed,
                "delete" => keymap.delete = parsed,
                "change" => keymap.change = parsed,
                "yank" => keymap.yank = parsed,
                "paste_after" => keymap.paste_after = parsed,
                "paste_before" => keymap.paste_before = parsed,
                "undo" => keymap.undo = parsed,
                "visual" => keymap.visual = parsed,
                "visual_line" => keymap.visual_line = parsed,
                "replace_char" => keymap.replace_char = parsed,
                "join_lines" => keymap.join_lines = parsed,
                other => eprintln!("zephyr: unknown vim key binding {other:?}"),
            }
        }
        keymap
    }

    fn commands(&self) -> [(&'static str, &[char]); 34] {
        [
            ("move_left", &self.move_left),
            ("move_down", &self.move_down),
            ("move_up", &self.move_up),
            ("move_right", &self.move_right),
            ("word_next", &self.word_next),
            ("word_back", &self.word_back),
            ("word_end", &self.word_end),
            ("line_start", &self.line_start),
            ("line_first", &self.line_first),
            ("line_end", &self.line_end),
            ("doc_start", &self.doc_start),
            ("doc_end", &self.doc_end),
            ("find_next", &self.find_next),
            ("find_prev", &self.find_prev),
            ("till_next", &self.till_next),
            ("till_prev", &self.till_prev),
            ("insert", &self.insert),
            ("append", &self.append),
            ("insert_line_start", &self.insert_line_start),
            ("append_line_end", &self.append_line_end),
            ("open_below", &self.open_below),
            ("open_above", &self.open_above),
            ("delete_char", &self.delete_char),
            ("delete_char_back", &self.delete_char_back),
            ("delete", &self.delete),
            ("change", &self.change),
            ("yank", &self.yank),
            ("paste_after", &self.paste_after),
            ("paste_before", &self.paste_before),
            ("undo", &self.undo),
            ("visual", &self.visual),
            ("visual_line", &self.visual_line),
            ("replace_char", &self.replace_char),
            ("join_lines", &self.join_lines),
        ]
    }
}

enum Resolution {
    None,
    Prefix,
    Command(&'static str),
}

fn resolve_command(keymap: &VimKeymap, candidate: &[char]) -> Resolution {
    if candidate.is_empty() {
        return Resolution::None;
    }
    let mut exact = None;
    let mut longer = false;
    for (name, keys) in keymap.commands() {
        if keys == candidate {
            exact = Some(name);
        } else if keys.starts_with(candidate) {
            longer = true;
        }
    }
    if let Some(name) = exact {
        Resolution::Command(name)
    } else if longer {
        Resolution::Prefix
    } else {
        Resolution::None
    }
}

fn is_motion(name: &str) -> bool {
    matches!(
        name,
        "move_left"
            | "move_down"
            | "move_up"
            | "move_right"
            | "word_next"
            | "word_back"
            | "word_end"
            | "line_start"
            | "line_first"
            | "line_end"
            | "doc_start"
            | "doc_end"
            | "find_next"
            | "find_prev"
            | "till_next"
            | "till_prev"
    )
}

fn motion_needs_char(name: &str) -> bool {
    matches!(name, "find_next" | "find_prev" | "till_next" | "till_prev")
}

#[derive(Clone, Copy, Debug)]
struct Motion {
    target: usize,
    inclusive: bool,
    linewise: bool,
}

impl Motion {
    fn chars(target: usize, inclusive: bool) -> Self {
        Self {
            target,
            inclusive,
            linewise: false,
        }
    }

    fn line(target: usize) -> Self {
        Self {
            target,
            inclusive: false,
            linewise: true,
        }
    }
}

#[derive(Clone, Debug)]
struct VimState {
    mode: VimMode,
    pending: Vec<char>,
    count: Option<usize>,
    operator: Option<&'static str>,
    op_count: Option<usize>,
    awaiting_char: Option<&'static str>,
    visual_anchor: usize,
    visual_cursor: usize,
    register: String,
    register_linewise: bool,
}

impl Default for VimState {
    fn default() -> Self {
        Self {
            mode: VimMode::Insert,
            pending: Vec::new(),
            count: None,
            operator: None,
            op_count: None,
            awaiting_char: None,
            visual_anchor: 0,
            visual_cursor: 0,
            register: String::new(),
            register_linewise: false,
        }
    }
}

#[derive(Clone)]
struct Snapshot {
    content: SharedString,
    selection: Range<usize>,
}

fn char_kind(ch: char) -> u8 {
    if ch.is_whitespace() {
        0
    } else if ch.is_alphanumeric() || ch == '_' {
        1
    } else {
        2
    }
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

    fn cursor_quad(&self, cursor: usize, color: Hsla, block: bool) -> PaintQuad {
        let local = self.point_for_offset(cursor);
        let width = if block {
            let end = cursor.min(self.content.len());
            if end >= self.content.len() {
                px(8.)
            } else {
                match self.content[end..].chars().next() {
                    Some(ch) if ch != '\n' => {
                        let next = self.point_for_offset(end + ch.len_utf8());
                        (next.x - local.x).max(px(6.))
                    }
                    _ => px(8.),
                }
            }
        } else {
            px(2.)
        };
        fill(
            Bounds::new(
                point(self.bounds.left() + local.x, self.bounds.top() + local.y),
                size(width.max(px(2.)), self.line_height),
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
    vim_keymap: Option<VimKeymap>,
    vim: VimState,
    undo_stack: Vec<Snapshot>,
    redo_stack: Vec<Snapshot>,
    undo_group_open: bool,
}

impl EventEmitter<TextEditorEvent> for TextEditor {}

impl TextEditor {
    pub fn new(
        mode: TextMode,
        placeholder: impl Into<SharedString>,
        element_id: impl Into<ElementId>,
        vim_keymap: Option<VimKeymap>,
        cx: &mut Context<Self>,
    ) -> Self {
        let vim = VimState {
            mode: if vim_keymap.is_some() {
                VimMode::Normal
            } else {
                VimMode::Insert
            },
            ..Default::default()
        };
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
            vim_keymap,
            vim,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            undo_group_open: false,
        }
    }

    pub fn handle(&self) -> FocusHandle {
        self.focus_handle.clone()
    }

    pub fn content(&self) -> &SharedString {
        &self.content
    }

    pub fn vim_mode(&self) -> VimMode {
        if self.vim_keymap.is_some() {
            self.vim.mode
        } else {
            VimMode::Insert
        }
    }

    pub fn has_vim(&self) -> bool {
        self.vim_keymap.is_some()
    }

    pub fn set_vim_mode(&mut self, mode: VimMode, cx: &mut Context<Self>) {
        if self.vim_keymap.is_none() {
            return;
        }
        self.vim.mode = mode;
        self.vim_reset_pending();
        cx.emit(TextEditorEvent::ModeChanged);
        cx.notify();
    }

    pub fn set_content(
        &mut self,
        content: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mode_changed = self.vim_keymap.is_some() && self.vim.mode != VimMode::Normal;
        self.content = content.into();
        self.selected_range = 0..0;
        self.selection_reversed = false;
        self.marked_range = None;
        self.is_selecting = false;
        self.last_layout = None;
        self.scroll_handle.set_offset(point(px(0.), px(0.)));
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.undo_group_open = false;
        self.vim_reset_pending();
        if self.vim_keymap.is_some() {
            self.vim.mode = VimMode::Normal;
        }
        window.notify_text_input_changed(&self.focus_handle);
        window.notify_text_selection_changed(&self.focus_handle);
        if mode_changed {
            cx.emit(TextEditorEvent::ModeChanged);
        }
        cx.notify();
    }

    fn vim_reset_pending(&mut self) {
        self.vim.pending.clear();
        self.vim.count = None;
        self.vim.operator = None;
        self.vim.op_count = None;
        self.vim.awaiting_char = None;
    }

    fn break_undo_group(&mut self) {
        self.undo_group_open = false;
    }

    fn record_undo(&mut self) {
        if !self.undo_group_open {
            self.undo_stack.push(Snapshot {
                content: self.content.clone(),
                selection: self.selected_range.clone(),
            });
            if self.undo_stack.len() > 200 {
                self.undo_stack.remove(0);
            }
            self.redo_stack.clear();
            self.undo_group_open = true;
        }
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        let offset = offset.min(self.content.len());
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        self.break_undo_group();
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        let offset = offset.min(self.content.len());
        if self.selected_range.is_empty() {
            let cursor = self.cursor_offset();
            if offset >= cursor {
                self.selected_range = cursor..offset;
                self.selection_reversed = false;
            } else {
                self.selected_range = offset..cursor;
                self.selection_reversed = true;
            }
        } else if self.selection_reversed {
            if offset > self.selected_range.end {
                self.selected_range = self.selected_range.end..offset;
                self.selection_reversed = false;
            } else {
                self.selected_range.start = offset;
            }
        } else if offset < self.selected_range.start {
            self.selected_range = offset..self.selected_range.start;
            self.selection_reversed = true;
        } else {
            self.selected_range.end = offset;
        }
        self.break_undo_group();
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

    fn char_at(&self, offset: usize) -> Option<char> {
        self.content.get(offset..)?.chars().next()
    }

    fn line_start_for(&self, offset: usize) -> usize {
        let offset = offset.min(self.content.len());
        self.content[..offset]
            .rfind('\n')
            .map(|index| index + 1)
            .unwrap_or(0)
    }

    fn line_end_for(&self, offset: usize) -> usize {
        let offset = offset.min(self.content.len());
        self.content[offset..]
            .find('\n')
            .map(|index| offset + index)
            .unwrap_or(self.content.len())
    }

    fn line_count(&self) -> usize {
        self.content.split('\n').count()
    }

    fn line_index_at(&self, offset: usize) -> usize {
        let offset = offset.min(self.content.len());
        self.content.as_bytes()[..offset]
            .iter()
            .filter(|byte| **byte == b'\n')
            .count()
    }

    fn line_bounds_at_index(&self, index: usize) -> (usize, usize) {
        let mut line = 0;
        let mut start = 0;
        for (offset, ch) in self.content.char_indices() {
            if ch == '\n' {
                if line == index {
                    return (start, offset);
                }
                line += 1;
                start = offset + 1;
            }
        }
        (start, self.content.len())
    }

    fn first_non_blank(&self, line_start: usize, line_end: usize) -> usize {
        let slice = &self.content[line_start..line_end];
        let offset = slice
            .find(|ch: char| !ch.is_whitespace())
            .unwrap_or(slice.len());
        line_start + offset
    }

    fn vertical_target(&self, from: usize, delta: isize, count: usize) -> usize {
        if self.mode == TextMode::SingleLine {
            return from;
        }
        let total = self.line_count();
        let current = self.line_index_at(from);
        let (line_start, _) = self.line_bounds_at_index(current);
        let column = from.saturating_sub(line_start);
        let target_index = if delta < 0 {
            current.saturating_sub(count)
        } else {
            (current + count).min(total.saturating_sub(1))
        };
        let (target_start, target_end) = self.line_bounds_at_index(target_index);
        (target_start + column).min(target_end)
    }

    fn word_next(&self, from: usize, count: usize) -> usize {
        let len = self.content.len();
        let mut index = from;
        for _ in 0..count {
            if index >= len {
                break;
            }
            let kind = self.char_at(index).map(char_kind).unwrap_or(0);
            if kind != 0 {
                while index < len && self.char_at(index).map(char_kind) == Some(kind) {
                    index = self.next_boundary(index);
                }
            }
            while index < len && self.char_at(index).map(char_kind) == Some(0) {
                index = self.next_boundary(index);
            }
        }
        index
    }

    fn word_back(&self, from: usize, count: usize) -> usize {
        let mut index = from;
        for _ in 0..count {
            if index == 0 {
                break;
            }
            let mut previous = self.previous_boundary(index);
            while previous > 0 && self.char_at(previous).map(char_kind) == Some(0) {
                previous = self.previous_boundary(previous);
            }
            let kind = self.char_at(previous).map(char_kind).unwrap_or(0);
            if kind == 0 {
                index = previous;
                continue;
            }
            while previous > 0 {
                let before = self.previous_boundary(previous);
                if self.char_at(before).map(char_kind) == Some(kind) {
                    previous = before;
                } else {
                    break;
                }
            }
            index = previous;
        }
        index
    }

    fn word_end(&self, from: usize, count: usize) -> usize {
        let len = self.content.len();
        let mut index = from;
        for _ in 0..count {
            if index >= len.saturating_sub(1) {
                break;
            }
            index = self.next_boundary(index).min(len);
            while index < len && self.char_at(index).map(char_kind) == Some(0) {
                index = self.next_boundary(index).min(len);
            }
            if index >= len {
                index = self.previous_boundary(len);
                break;
            }
            let kind = self.char_at(index).map(char_kind).unwrap_or(0);
            if kind == 0 {
                break;
            }
            while {
                let next = self.next_boundary(index);
                next < len && self.char_at(next).map(char_kind) == Some(kind)
            } {
                index = self.next_boundary(index);
            }
        }
        index
    }

    fn find_char_in_line(
        &self,
        from: usize,
        ch: char,
        forward: bool,
        count: usize,
    ) -> Option<usize> {
        let line_start = self.line_start_for(from);
        let line_end = self.line_end_for(from);
        let mut offset = from;
        let mut found = None;
        for _ in 0..count {
            if forward {
                let search_start = self.next_boundary(offset).min(line_end);
                if search_start >= line_end {
                    return None;
                }
                let slice = &self.content[search_start..line_end];
                let index = slice.find(ch)?;
                offset = search_start + index;
                found = Some(offset);
            } else {
                if line_start >= offset {
                    return None;
                }
                let slice = &self.content[line_start..offset];
                let index = slice.rfind(ch)?;
                offset = line_start + index;
                found = Some(offset);
            }
        }
        found
    }

    fn vim_motion(
        &self,
        from: usize,
        name: &'static str,
        count: usize,
        target_char: Option<char>,
        for_operator: bool,
    ) -> Option<Motion> {
        let count = count.max(1);
        let single = self.mode == TextMode::SingleLine;
        match name {
            "move_left" => {
                let line_start = self.line_start_for(from);
                let mut index = from;
                for _ in 0..count {
                    if index <= line_start {
                        break;
                    }
                    index = self.previous_boundary(index).max(line_start);
                }
                Some(Motion::chars(index, false))
            }
            "move_right" => {
                let line_end = self.line_end_for(from);
                let mut index = from;
                for _ in 0..count {
                    if index >= line_end {
                        break;
                    }
                    index = self.next_boundary(index).min(line_end);
                }
                Some(Motion::chars(index, false))
            }
            "move_down" => {
                if single {
                    return None;
                }
                Some(Motion::line(self.vertical_target(from, 1, count)))
            }
            "move_up" => {
                if single {
                    return None;
                }
                Some(Motion::line(self.vertical_target(from, -1, count)))
            }
            "word_next" => Some(Motion::chars(self.word_next(from, count), false)),
            "word_back" => Some(Motion::chars(self.word_back(from, count), false)),
            "word_end" => Some(Motion::chars(self.word_end(from, count), true)),
            "line_start" => Some(Motion::chars(self.line_start_for(from), false)),
            "line_first" => {
                let line_start = self.line_start_for(from);
                let line_end = self.line_end_for(from);
                Some(Motion::chars(
                    self.first_non_blank(line_start, line_end),
                    false,
                ))
            }
            "line_end" => {
                let line_start = self.line_start_for(from);
                let line_end = self.line_end_for(from);
                let target = if line_end > line_start {
                    self.previous_boundary(line_end).max(line_start)
                } else {
                    line_start
                };
                Some(Motion::chars(target, true))
            }
            "doc_start" => Some(Motion {
                target: 0,
                inclusive: false,
                linewise: !single,
            }),
            "doc_end" => {
                let (start, end) = self.line_bounds_at_index(self.line_count().saturating_sub(1));
                let target = if single && end > start {
                    self.previous_boundary(end).max(start)
                } else {
                    start
                };
                Some(Motion {
                    target,
                    inclusive: false,
                    linewise: !single,
                })
            }
            "find_next" | "find_prev" | "till_next" | "till_prev" => {
                let ch = target_char?;
                let forward = matches!(name, "find_next" | "till_next");
                let found = self.find_char_in_line(from, ch, forward, count)?;
                match name {
                    "find_next" => Some(Motion::chars(found, true)),
                    "find_prev" => Some(Motion::chars(found, false)),
                    "till_next" => {
                        if for_operator {
                            Some(Motion::chars(found, false))
                        } else {
                            Some(Motion::chars(self.previous_boundary(found), false))
                        }
                    }
                    "till_prev" => Some(Motion::chars(
                        self.next_boundary(found).min(self.content.len()),
                        false,
                    )),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn vim_apply_motion(&mut self, motion: Motion, window: &mut Window, cx: &mut Context<Self>) {
        match self.vim.mode {
            VimMode::Visual => {
                self.select_to(motion.target, window, cx);
            }
            VimMode::VisualLine => {
                self.vim.visual_cursor = motion.target;
                self.vim_update_visual_line(window, cx);
            }
            _ => {
                self.move_to(motion.target, window, cx);
            }
        }
    }

    fn vim_update_visual_line(&mut self, window: &Window, cx: &mut Context<Self>) {
        let (low, high) = if self.vim.visual_anchor <= self.vim.visual_cursor {
            (self.vim.visual_anchor, self.vim.visual_cursor)
        } else {
            (self.vim.visual_cursor, self.vim.visual_anchor)
        };
        let start = self.line_start_for(low);
        let end_of_line = self.line_end_for(high);
        let end = if end_of_line < self.content.len() {
            end_of_line + 1
        } else {
            self.content.len()
        };
        self.selected_range = start..end.max(start);
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn vim_enter_insert_mode(&mut self, window: &Window, cx: &mut Context<Self>) {
        window.notify_text_selection_changed(&self.focus_handle);
        self.set_mode(VimMode::Insert, cx);
    }

    fn set_mode(&mut self, mode: VimMode, cx: &mut Context<Self>) {
        if self.vim.mode == mode {
            return;
        }
        self.vim.mode = mode;
        cx.emit(TextEditorEvent::ModeChanged);
        cx.notify();
    }

    fn vim_start_insert(
        &mut self,
        offset: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.break_undo_group();
        if let Some(offset) = offset {
            let offset = offset.min(self.content.len());
            self.selected_range = offset..offset;
            self.selection_reversed = false;
            window.notify_text_selection_changed(&self.focus_handle);
        }
        self.vim.pending.clear();
        self.vim.awaiting_char = None;
        self.set_mode(VimMode::Insert, cx);
    }

    fn vim_apply_line_range(
        &mut self,
        operator: &'static str,
        start_line: usize,
        end_line: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (line_start, _) = self.line_bounds_at_index(start_line);
        let (_, last_line_end) = self.line_bounds_at_index(end_line);
        let end = if last_line_end < self.content.len() {
            last_line_end + 1
        } else {
            last_line_end
        };
        match operator {
            "delete" => {
                let start = if end == self.content.len()
                    && line_start > 0
                    && self.content[..line_start].ends_with('\n')
                {
                    line_start - 1
                } else {
                    line_start
                };
                let removed = self.content[start..end].to_string();
                self.break_undo_group();
                self.apply_edit(start..end, "", window, cx);
                self.vim.register = removed;
                self.vim.register_linewise = true;
            }
            "change" => {
                let removed = self.content[line_start..last_line_end].to_string();
                self.break_undo_group();
                self.apply_edit(line_start..last_line_end, "", window, cx);
                self.vim.register = removed;
                self.vim.register_linewise = true;
                self.vim_enter_insert_mode(window, cx);
            }
            "yank" => {
                let removed = self.content[line_start..end].to_string();
                self.vim.register = removed;
                self.vim.register_linewise = true;
                self.move_to(line_start, window, cx);
            }
            _ => {}
        }
    }

    fn vim_apply_linewise(
        &mut self,
        operator: &'static str,
        lines: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let start_line = self.line_index_at(self.cursor_offset());
        let end_line = (start_line + lines.max(1) - 1).min(self.line_count().saturating_sub(1));
        self.vim_apply_line_range(operator, start_line, end_line, window, cx);
    }

    fn vim_apply_operator(
        &mut self,
        operator: &'static str,
        motion: Motion,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cursor = self.cursor_offset();
        if motion.linewise {
            let low = self.line_index_at(cursor.min(motion.target));
            let high = self.line_index_at(cursor.max(motion.target));
            self.vim_apply_line_range(operator, low, high, window, cx);
            return;
        }
        let (start, end) = if motion.target >= cursor {
            let end = if motion.inclusive {
                self.next_boundary(motion.target).min(self.content.len())
            } else {
                motion.target
            };
            (cursor, end)
        } else {
            (motion.target, cursor)
        };
        if end <= start {
            if operator == "change" {
                self.break_undo_group();
                self.selected_range = start..start;
                self.selection_reversed = false;
                self.vim_enter_insert_mode(window, cx);
            }
            return;
        }
        let removed = self.content[start..end].to_string();
        match operator {
            "delete" => {
                self.break_undo_group();
                self.apply_edit(start..end, "", window, cx);
                self.vim.register = removed;
                self.vim.register_linewise = false;
            }
            "change" => {
                self.break_undo_group();
                self.apply_edit(start..end, "", window, cx);
                self.vim.register = removed;
                self.vim.register_linewise = false;
                self.vim_enter_insert_mode(window, cx);
            }
            "yank" => {
                self.vim.register = removed;
                self.vim.register_linewise = false;
                self.move_to(start, window, cx);
            }
            _ => {}
        }
    }

    fn vim_delete_chars(
        &mut self,
        count: usize,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cursor = self.cursor_offset();
        if forward {
            let line_end = self.line_end_for(cursor);
            let mut end = cursor;
            for _ in 0..count {
                if end >= line_end {
                    break;
                }
                end = self.next_boundary(end).min(line_end);
            }
            if end > cursor {
                let removed = self.content[cursor..end].to_string();
                self.break_undo_group();
                self.apply_edit(cursor..end, "", window, cx);
                self.vim.register = removed;
                self.vim.register_linewise = false;
            }
        } else {
            let line_start = self.line_start_for(cursor);
            let mut start = cursor;
            for _ in 0..count {
                if start <= line_start {
                    break;
                }
                start = self.previous_boundary(start).max(line_start);
            }
            if start < cursor {
                let removed = self.content[start..cursor].to_string();
                self.break_undo_group();
                self.apply_edit(start..cursor, "", window, cx);
                self.vim.register = removed;
                self.vim.register_linewise = false;
            }
        }
    }

    fn vim_join_lines(&mut self, count: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == TextMode::SingleLine {
            return;
        }
        let mut cursor = self.cursor_offset();
        for _ in 0..count.max(1) {
            let line_end = self.line_end_for(cursor);
            if line_end >= self.content.len() {
                break;
            }
            let after_newline = line_end + 1;
            let rest = &self.content[after_newline..];
            let trim = rest
                .find(|ch: char| !ch.is_whitespace())
                .unwrap_or(rest.len());
            self.break_undo_group();
            self.apply_edit(line_end..after_newline + trim, " ", window, cx);
            cursor = line_end;
        }
        self.move_to(cursor.min(self.content.len()), window, cx);
    }

    fn vim_paste(&mut self, after: bool, window: &mut Window, cx: &mut Context<Self>) {
        let mut text = self.vim.register.clone();
        if text.is_empty()
            && let Some(clipboard) = cx.read_from_clipboard().and_then(|item| item.text())
        {
            text = clipboard;
        }
        if text.is_empty() {
            return;
        }
        if self.mode == TextMode::SingleLine {
            let text = text.replace(['\n', '\r'], " ");
            let cursor = self.cursor_offset();
            self.break_undo_group();
            self.apply_edit(cursor..cursor, &text, window, cx);
            self.move_to(cursor, window, cx);
            return;
        }
        let linewise = self.vim.register_linewise;
        self.break_undo_group();
        if linewise {
            let body = text.trim_end_matches('\n');
            let cursor = self.cursor_offset();
            let (line_start, line_end) = (self.line_start_for(cursor), self.line_end_for(cursor));
            let (insert_at, insert_text, new_cursor) = if after {
                if line_end < self.content.len() {
                    (line_end + 1, format!("{body}\n"), line_end + 1)
                } else {
                    (
                        self.content.len(),
                        format!("\n{body}"),
                        self.content.len() + 1,
                    )
                }
            } else {
                (line_start, format!("{body}\n"), line_start)
            };
            self.apply_edit(insert_at..insert_at, &insert_text, window, cx);
            self.move_to(new_cursor, window, cx);
        } else {
            let cursor = self.cursor_offset();
            let line_end = self.line_end_for(cursor);
            let insert_at = if after {
                if cursor < line_end {
                    self.next_boundary(cursor).min(line_end)
                } else {
                    cursor
                }
            } else {
                cursor
            };
            self.apply_edit(insert_at..insert_at, &text, window, cx);
        }
    }

    fn vim_apply_selection(
        &mut self,
        operation: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let linewise = self.vim.mode == VimMode::VisualLine;
        let mut start = self.selected_range.start;
        let mut end = self.selected_range.end;
        if end <= start {
            if linewise {
                let line = self.line_index_at(start);
                let (line_start, line_end) = self.line_bounds_at_index(line);
                start = line_start;
                end = if line_end < self.content.len() {
                    line_end + 1
                } else {
                    line_end
                };
            } else {
                self.vim_exit_visual(window, cx);
                return;
            }
        }
        let removed = self.content[start..end].to_string();
        match operation {
            "yank" => {
                self.vim.register = removed;
                self.vim.register_linewise = linewise;
                self.vim_exit_visual(window, cx);
            }
            "delete" => {
                let mut delete_start = start;
                if linewise
                    && end == self.content.len()
                    && delete_start > 0
                    && self.content[..delete_start].ends_with('\n')
                {
                    delete_start -= 1;
                }
                self.break_undo_group();
                self.apply_edit(delete_start..end, "", window, cx);
                self.vim.register = removed;
                self.vim.register_linewise = linewise;
                self.vim.mode = VimMode::Normal;
                cx.emit(TextEditorEvent::ModeChanged);
                cx.notify();
            }
            "change" => {
                self.break_undo_group();
                self.apply_edit(start..end, "", window, cx);
                self.vim.register = removed;
                self.vim.register_linewise = linewise;
                self.vim_enter_insert_mode(window, cx);
            }
            _ => {}
        }
    }

    fn vim_exit_visual(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.selected_range.start;
        self.vim.visual_anchor = 0;
        self.vim.visual_cursor = 0;
        self.vim_reset_pending();
        self.vim.mode = VimMode::Normal;
        self.move_to(target, window, cx);
        cx.emit(TextEditorEvent::ModeChanged);
    }

    fn vim_resolve_target(
        &mut self,
        kind: &'static str,
        ch: char,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if kind == "replace_char" {
            let count = self.vim.count.take().unwrap_or(1).max(1);
            self.vim.pending.clear();
            let cursor = self.cursor_offset();
            let line_end = self.line_end_for(cursor);
            let mut end = cursor;
            for _ in 0..count {
                if end >= line_end {
                    break;
                }
                end = self.next_boundary(end).min(line_end);
            }
            if end > cursor {
                let replaced = self.content[cursor..end].chars().count();
                let replacement: String = std::iter::repeat_n(ch, replaced).collect();
                self.break_undo_group();
                self.apply_edit(cursor..end, &replacement, window, cx);
                self.move_to(cursor, window, cx);
            }
            return;
        }
        let for_operator = self.vim.operator.is_some();
        let from = if self.vim.mode == VimMode::VisualLine {
            self.vim.visual_cursor
        } else {
            self.cursor_offset()
        };
        let total =
            self.vim.count.take().unwrap_or(1).max(1) * self.vim.op_count.unwrap_or(1).max(1);
        let motion = self.vim_motion(from, kind, total, Some(ch), for_operator);
        if let Some(operator) = self.vim.operator.take() {
            self.vim_reset_pending();
            if let Some(motion) = motion {
                self.vim_apply_operator(operator, motion, window, cx);
            }
        } else {
            self.vim.pending.clear();
            self.vim.count = None;
            if let Some(motion) = motion {
                self.vim_apply_motion(motion, window, cx);
            }
        }
    }

    fn vim_input_char(&mut self, ch: char, window: &mut Window, cx: &mut Context<Self>) {
        let Some(keymap) = self.vim_keymap.clone() else {
            return;
        };
        if self.vim.mode == VimMode::Insert {
            return;
        }
        if let Some(kind) = self.vim.awaiting_char.take() {
            self.vim_resolve_target(kind, ch, window, cx);
            return;
        }
        if ch.is_ascii_digit() && (ch != '0' || self.vim.count.is_some()) {
            let digit = ch.to_digit(10).unwrap_or(0) as usize;
            let count = self.vim.count.unwrap_or(0);
            self.vim.count = Some(count.saturating_mul(10).saturating_add(digit));
            return;
        }
        self.vim.pending.push(ch);
        let candidate = self.vim.pending.clone();
        match resolve_command(&keymap, &candidate) {
            Resolution::Prefix => {}
            Resolution::None => {
                self.vim_reset_pending();
                cx.notify();
            }
            Resolution::Command(name) => {
                self.vim.pending.clear();
                self.vim_execute(name, &keymap, window, cx);
            }
        }
    }

    fn vim_execute(
        &mut self,
        name: &'static str,
        _keymap: &VimKeymap,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.vim.mode, VimMode::Visual | VimMode::VisualLine) {
            match name {
                "delete" | "delete_char" => {
                    self.vim_apply_selection("delete", window, cx);
                }
                "change" => {
                    self.vim_apply_selection("change", window, cx);
                }
                "yank" => {
                    self.vim_apply_selection("yank", window, cx);
                }
                "visual" => {
                    if self.vim.mode == VimMode::Visual {
                        self.vim_exit_visual(window, cx);
                    } else {
                        let cursor = self.vim.visual_cursor;
                        self.selected_range = cursor..cursor;
                        self.selection_reversed = false;
                        self.vim_reset_pending();
                        self.vim.mode = VimMode::Visual;
                        window.notify_text_selection_changed(&self.focus_handle);
                        cx.emit(TextEditorEvent::ModeChanged);
                        cx.notify();
                    }
                }
                "visual_line" => {
                    if self.vim.mode == VimMode::VisualLine {
                        self.vim_exit_visual(window, cx);
                    } else {
                        let cursor = self.cursor_offset();
                        self.vim.visual_anchor = cursor;
                        self.vim.visual_cursor = cursor;
                        self.vim_reset_pending();
                        self.vim.mode = VimMode::VisualLine;
                        self.vim_update_visual_line(window, cx);
                        cx.emit(TextEditorEvent::ModeChanged);
                    }
                }
                _ if is_motion(name) => {
                    if motion_needs_char(name) {
                        self.vim.awaiting_char = Some(name);
                        return;
                    }
                    let count = self.vim.count.take().unwrap_or(1).max(1);
                    let from = if self.vim.mode == VimMode::VisualLine {
                        self.vim.visual_cursor
                    } else {
                        self.cursor_offset()
                    };
                    let motion = self.vim_motion(from, name, count, None, false);
                    self.vim.pending.clear();
                    if let Some(motion) = motion {
                        self.vim_apply_motion(motion, window, cx);
                    }
                }
                _ => {
                    self.vim_reset_pending();
                }
            }
            return;
        }

        if let Some(operator) = self.vim.operator {
            if name == operator {
                let lines =
                    self.vim.op_count.unwrap_or(1).max(1) * self.vim.count.unwrap_or(1).max(1);
                self.vim_reset_pending();
                self.vim_apply_linewise(operator, lines, window, cx);
                return;
            }
            if is_motion(name) {
                if motion_needs_char(name) {
                    self.vim.awaiting_char = Some(name);
                    return;
                }
                let total =
                    self.vim.op_count.unwrap_or(1).max(1) * self.vim.count.unwrap_or(1).max(1);
                let from = self.cursor_offset();
                let motion = self.vim_motion(from, name, total, None, true);
                self.vim_reset_pending();
                if let Some(motion) = motion {
                    self.vim_apply_operator(operator, motion, window, cx);
                }
                return;
            }
            self.vim_reset_pending();
            return;
        }

        if matches!(name, "delete" | "change" | "yank") {
            self.vim.operator = Some(name);
            self.vim.op_count = self.vim.count.take();
            self.vim.pending.clear();
            cx.notify();
            return;
        }

        let count = self.vim.count.take().unwrap_or(1).max(1);
        self.vim.pending.clear();
        match name {
            _ if is_motion(name) => {
                if motion_needs_char(name) {
                    self.vim.count = Some(count);
                    self.vim.awaiting_char = Some(name);
                    return;
                }
                let from = self.cursor_offset();
                if let Some(motion) = self.vim_motion(from, name, count, None, false) {
                    self.vim_apply_motion(motion, window, cx);
                }
            }
            "insert" => {
                let target = self.cursor_offset();
                self.vim_start_insert(Some(target), window, cx);
            }
            "append" => {
                let cursor = self.cursor_offset();
                let line_end = self.line_end_for(cursor);
                let target = if cursor < line_end {
                    self.next_boundary(cursor).min(line_end)
                } else {
                    cursor
                };
                self.vim_start_insert(Some(target), window, cx);
            }
            "insert_line_start" => {
                let cursor = self.cursor_offset();
                let (line_start, line_end) =
                    (self.line_start_for(cursor), self.line_end_for(cursor));
                let target = self.first_non_blank(line_start, line_end);
                self.vim_start_insert(Some(target), window, cx);
            }
            "append_line_end" => {
                let target = self.line_end_for(self.cursor_offset());
                self.vim_start_insert(Some(target), window, cx);
            }
            "open_below" => {
                if self.mode == TextMode::SingleLine {
                    let target = self.content.len();
                    self.vim_start_insert(Some(target), window, cx);
                } else {
                    let line_end = self.line_end_for(self.cursor_offset());
                    self.break_undo_group();
                    self.apply_edit(line_end..line_end, "\n", window, cx);
                    self.vim_enter_insert_mode(window, cx);
                }
            }
            "open_above" => {
                if self.mode == TextMode::SingleLine {
                    self.vim_start_insert(Some(0), window, cx);
                } else {
                    let line_start = self.line_start_for(self.cursor_offset());
                    self.break_undo_group();
                    self.apply_edit(line_start..line_start, "\n", window, cx);
                    self.selected_range = line_start..line_start;
                    self.selection_reversed = false;
                    self.vim_enter_insert_mode(window, cx);
                }
            }
            "delete_char" => {
                self.vim_delete_chars(count, true, window, cx);
            }
            "delete_char_back" => {
                self.vim_delete_chars(count, false, window, cx);
            }
            "undo" => {
                self.perform_undo(window, cx);
            }
            "replace_char" => {
                self.vim.count = Some(count);
                self.vim.awaiting_char = Some("replace_char");
            }
            "join_lines" => {
                self.vim_join_lines(count, window, cx);
            }
            "find_next" | "find_prev" | "till_next" | "till_prev" => {
                self.vim.count = Some(count);
                self.vim.awaiting_char = Some(name);
            }
            "paste_after" => {
                self.vim_paste(true, window, cx);
            }
            "paste_before" => {
                self.vim_paste(false, window, cx);
            }
            "visual" => {
                self.vim.visual_anchor = self.cursor_offset();
                self.set_mode(VimMode::Visual, cx);
            }
            "visual_line" => {
                let cursor = self.cursor_offset();
                self.vim.visual_anchor = cursor;
                self.vim.visual_cursor = cursor;
                self.set_mode(VimMode::VisualLine, cx);
                self.vim_update_visual_line(window, cx);
            }
            _ => {}
        }
    }

    fn offset_for_position(&self, position: Point<Pixels>) -> usize {
        self.last_layout
            .as_ref()
            .map(|layout| layout.offset_for_position(position))
            .unwrap_or(0)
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
        match self.vim_mode() {
            VimMode::Insert => {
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
            mode => {
                let motion = self.vim_motion(self.cursor_offset(), "move_left", 1, None, false);
                if let Some(motion) = motion {
                    if mode == VimMode::Normal {
                        self.move_to(motion.target, window, cx);
                    } else {
                        self.vim_apply_motion(motion, window, cx);
                    }
                }
            }
        }
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        match self.vim_mode() {
            VimMode::Insert => {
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
            VimMode::Normal => self.vim_delete_chars(1, true, window, cx),
            VimMode::Visual | VimMode::VisualLine => self.vim_apply_selection("delete", window, cx),
        }
    }

    fn arrow_motion(&mut self, name: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if self.vim_mode() == VimMode::Insert {
            return;
        }
        let from = if self.vim_mode() == VimMode::VisualLine {
            self.vim.visual_cursor
        } else {
            self.cursor_offset()
        };
        if let Some(motion) = self.vim_motion(from, name, 1, None, false) {
            self.vim_apply_motion(motion, window, cx);
        }
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        match self.vim_mode() {
            VimMode::Insert => {
                if self.selected_range.is_empty() {
                    let prev = self.previous_boundary(self.cursor_offset());
                    self.move_to(prev, window, cx);
                } else {
                    let start = self.selected_range.start;
                    self.move_to(start, window, cx);
                }
            }
            _ => self.arrow_motion("move_left", window, cx),
        }
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        match self.vim_mode() {
            VimMode::Insert => {
                if self.selected_range.is_empty() {
                    let next = self.next_boundary(self.cursor_offset());
                    self.move_to(next, window, cx);
                } else {
                    let end = self.selected_range.end;
                    self.move_to(end, window, cx);
                }
            }
            _ => self.arrow_motion("move_right", window, cx),
        }
    }

    fn up(&mut self, _: &Up, window: &mut Window, cx: &mut Context<Self>) {
        match self.vim_mode() {
            VimMode::Insert => self.move_vertical(-1, false, window, cx),
            _ => self.arrow_motion("move_up", window, cx),
        }
    }

    fn down(&mut self, _: &Down, window: &mut Window, cx: &mut Context<Self>) {
        match self.vim_mode() {
            VimMode::Insert => self.move_vertical(1, false, window, cx),
            _ => self.arrow_motion("move_down", window, cx),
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

    fn select_up(&mut self, _: &SelectUp, window: &mut Window, cx: &mut Context<Self>) {
        self.move_vertical(-1, true, window, cx);
    }

    fn select_down(&mut self, _: &SelectDown, window: &mut Window, cx: &mut Context<Self>) {
        self.move_vertical(1, true, window, cx);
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

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
        let end = self.content.len();
        self.select_to(end, window, cx);
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        if self.vim_mode() != VimMode::Insert {
            self.arrow_motion("line_start", window, cx);
            return;
        }
        let offset = self.cursor_offset();
        let target = match (self.mode, self.last_layout.as_ref()) {
            (TextMode::MultiLine, Some(layout)) => layout.row_bounds(offset).0,
            _ => 0,
        };
        self.move_to(target, window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        if self.vim_mode() != VimMode::Insert {
            self.arrow_motion("line_end", window, cx);
            return;
        }
        let offset = self.cursor_offset();
        let target = match (self.mode, self.last_layout.as_ref()) {
            (TextMode::MultiLine, Some(layout)) => layout.row_bounds(offset).1,
            _ => self.content.len(),
        };
        self.move_to(target, window, cx);
    }

    fn enter(&mut self, _: &Enter, window: &mut Window, cx: &mut Context<Self>) {
        let vim_mode = self.vim_mode();
        if self.mode == TextMode::SingleLine {
            match vim_mode {
                VimMode::Insert | VimMode::Normal => cx.emit(TextEditorEvent::Submitted),
                _ => {}
            }
            return;
        }
        match vim_mode {
            VimMode::Insert => self.replace_text_in_range(None, "\n", window, cx),
            VimMode::Normal => {
                let next = self.vertical_target(self.cursor_offset(), 1, 1);
                let (line_start, line_end) = {
                    let index = self.line_index_at(next);
                    self.line_bounds_at_index(index)
                };
                let target = self.first_non_blank(line_start, line_end);
                self.move_to(target, window, cx);
            }
            VimMode::Visual | VimMode::VisualLine => {}
        }
    }

    fn escape(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<Self>) {
        if self.vim_keymap.is_none() {
            cx.emit(TextEditorEvent::Cancelled);
            return;
        }
        match self.vim.mode {
            VimMode::Insert => {
                self.vim.mode = VimMode::Normal;
                self.vim_reset_pending();
                self.break_undo_group();
                let cursor = self.cursor_offset();
                let line_start = self.line_start_for(cursor);
                let target = if cursor > line_start {
                    self.previous_boundary(cursor).max(line_start)
                } else {
                    cursor
                };
                self.move_to(target, window, cx);
                cx.emit(TextEditorEvent::ModeChanged);
            }
            VimMode::Visual | VimMode::VisualLine => {
                self.vim_exit_visual(window, cx);
            }
            VimMode::Normal => {
                self.vim_reset_pending();
                cx.notify();
            }
        }
    }

    fn undo(&mut self, _: &Undo, window: &mut Window, cx: &mut Context<Self>) {
        self.perform_undo(window, cx);
    }

    fn redo(&mut self, _: &Redo, window: &mut Window, cx: &mut Context<Self>) {
        self.perform_redo(window, cx);
    }

    fn perform_undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(snapshot) = self.undo_stack.pop() else {
            window.play_system_bell();
            return;
        };
        self.redo_stack.push(Snapshot {
            content: self.content.clone(),
            selection: self.selected_range.clone(),
        });
        self.restore_snapshot(snapshot, window, cx);
    }

    fn perform_redo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(snapshot) = self.redo_stack.pop() else {
            window.play_system_bell();
            return;
        };
        self.undo_stack.push(Snapshot {
            content: self.content.clone(),
            selection: self.selected_range.clone(),
        });
        self.restore_snapshot(snapshot, window, cx);
    }

    fn restore_snapshot(
        &mut self,
        snapshot: Snapshot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.content = snapshot.content;
        let len = self.content.len();
        let start = snapshot.selection.start.min(len);
        let end = snapshot.selection.end.min(len).max(start);
        self.selected_range = start..end;
        self.selection_reversed = false;
        self.marked_range = None;
        self.undo_group_open = false;
        self.vim_reset_pending();
        window.notify_text_input_changed(&self.focus_handle);
        window.notify_text_selection_changed(&self.focus_handle);
        cx.emit(TextEditorEvent::Changed);
        cx.notify();
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return;
        };
        if self.vim_keymap.is_some() && self.vim.mode != VimMode::Insert {
            let text = match self.mode {
                TextMode::SingleLine => text.replace(['\n', '\r'], " "),
                TextMode::MultiLine => text.replace('\r', ""),
            };
            let cursor = self.cursor_offset();
            self.break_undo_group();
            self.apply_edit(cursor..cursor, &text, window, cx);
            return;
        }
        let text = match self.mode {
            TextMode::SingleLine => text.replace(['\n', '\r'], " "),
            TextMode::MultiLine => text.replace('\r', ""),
        };
        self.replace_text_in_range(None, &text, window, cx);
    }

    fn copy(&mut self, _: &Copy, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            let text = self.content[self.selected_range.clone()].to_string();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            return;
        }
        let range = self.selected_range.clone();
        let text = self.content[range.clone()].to_string();
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        if self.vim_keymap.is_some() && self.vim.mode != VimMode::Insert {
            self.break_undo_group();
            self.apply_edit(range, "", window, cx);
        } else {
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
            self.record_undo();
            self.content = new_content.into();
            self.undo_group_open = true;
            cx.emit(TextEditorEvent::Changed);
        }
        self.selected_range = end..end;
        self.selection_reversed = false;
        self.marked_range.take();
    }

    fn apply_edit(
        &mut self,
        range: Range<usize>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace_in_range(range, new_text, cx);
        window.notify_text_input_changed(&self.focus_handle);
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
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
        if self.vim_keymap.is_some()
            && self.vim.mode != VimMode::Insert
            && self.marked_range.is_none()
        {
            for ch in new_text.chars() {
                self.vim_input_char(ch, window, cx);
            }
            return;
        }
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
        if self.vim_keymap.is_some() && self.vim.mode != VimMode::Insert {
            return;
        }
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
        palette: &Palette,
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
            palette.placeholder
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
        let selection = snapshot.selection_quads(&editor.selected_range, palette.selection);
        let block_cursor = editor.vim_keymap.is_some() && editor.vim.mode != VimMode::Insert;
        let cursor = if editor.selected_range.is_empty() {
            let color = if block_cursor {
                palette.cursor.opacity(0.45)
            } else {
                palette.cursor
            };
            Some(snapshot.cursor_quad(editor.cursor_offset(), color, block_cursor))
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
        let palette = theme::current(cx);
        let editor = self.editor.read(cx);
        self.shape(editor, bounds, line_height, &palette, window)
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
            .on_action(cx.listener(Self::escape))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move));
        #[cfg(target_os = "macos")]
        let base = base.on_action(cx.listener(Self::show_character_palette));

        let multiline = self.mode == TextMode::MultiLine;
        let inner_context = match (self.vim_keymap.is_some(), self.vim.mode) {
            (true, VimMode::Insert) => "VimInsert",
            (true, _) => "VimNormal",
            (false, _) => "VimOther",
        };
        base.id(self.element_id.clone())
            .when(multiline, |element| {
                element
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll_handle)
            })
            .when(!multiline, |element| element.w_full())
            .child(
                div()
                    .key_context(inner_context)
                    .flex()
                    .flex_col()
                    .w_full()
                    .child(TextElement {
                        editor: cx.entity(),
                    }),
            )
    }
}
