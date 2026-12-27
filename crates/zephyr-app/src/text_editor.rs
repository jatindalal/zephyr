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
        DeleteWordBack,
        DeleteToLineStart,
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
    Replace,
}

impl VimMode {
    pub fn label(self) -> &'static str {
        match self {
            VimMode::Insert => "-- INSERT --",
            VimMode::Normal => "-- NORMAL --",
            VimMode::Visual => "-- VISUAL --",
            VimMode::VisualLine => "-- VISUAL LINE --",
            VimMode::Replace => "-- REPLACE --",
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
    pub word_next_big: Vec<char>,
    pub word_back_big: Vec<char>,
    pub word_end_big: Vec<char>,
    pub word_end_back: Vec<char>,
    pub word_end_back_big: Vec<char>,
    pub paragraph_next: Vec<char>,
    pub paragraph_prev: Vec<char>,
    pub match_bracket: Vec<char>,
    pub line_down: Vec<char>,
    pub line_up: Vec<char>,
    pub line_last_nonblank: Vec<char>,
    pub repeat_find: Vec<char>,
    pub repeat_find_reverse: Vec<char>,
    pub search_forward: Vec<char>,
    pub search_backward: Vec<char>,
    pub search_next: Vec<char>,
    pub search_prev: Vec<char>,
    pub delete_to_end: Vec<char>,
    pub change_to_end: Vec<char>,
    pub yank_line: Vec<char>,
    pub substitute_char: Vec<char>,
    pub change_line: Vec<char>,
    pub toggle_case: Vec<char>,
    pub lowercase: Vec<char>,
    pub uppercase: Vec<char>,
    pub toggle_case_operator: Vec<char>,
    pub indent: Vec<char>,
    pub dedent: Vec<char>,
    pub join_lines_no_space: Vec<char>,
    pub swap_anchor: Vec<char>,
    pub reselect_visual: Vec<char>,
    pub search_word_forward: Vec<char>,
    pub search_word_backward: Vec<char>,
    pub replace_mode: Vec<char>,
    pub register_prefix: Vec<char>,
    pub repeat_change: Vec<char>,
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
            word_next_big: chars("W"),
            word_back_big: chars("B"),
            word_end_big: chars("E"),
            word_end_back: chars("ge"),
            word_end_back_big: chars("gE"),
            paragraph_next: chars("}"),
            paragraph_prev: chars("{"),
            match_bracket: chars("%"),
            line_down: chars("+"),
            line_up: chars("-"),
            line_last_nonblank: chars("g_"),
            repeat_find: chars(";"),
            repeat_find_reverse: chars(","),
            search_forward: chars("/"),
            search_backward: chars("?"),
            search_next: chars("n"),
            search_prev: chars("N"),
            delete_to_end: chars("D"),
            change_to_end: chars("C"),
            yank_line: chars("Y"),
            substitute_char: chars("s"),
            change_line: chars("S"),
            toggle_case: chars("~"),
            lowercase: chars("gu"),
            uppercase: chars("gU"),
            toggle_case_operator: chars("g~"),
            indent: chars(">"),
            dedent: chars("<"),
            join_lines_no_space: chars("gJ"),
            swap_anchor: chars("o"),
            reselect_visual: chars("gv"),
            search_word_forward: chars("*"),
            search_word_backward: chars("#"),
            replace_mode: chars("R"),
            register_prefix: chars("\""),
            repeat_change: chars("."),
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
                "word_next_big" => keymap.word_next_big = parsed,
                "word_back_big" => keymap.word_back_big = parsed,
                "word_end_big" => keymap.word_end_big = parsed,
                "word_end_back" => keymap.word_end_back = parsed,
                "word_end_back_big" => keymap.word_end_back_big = parsed,
                "paragraph_next" => keymap.paragraph_next = parsed,
                "paragraph_prev" => keymap.paragraph_prev = parsed,
                "match_bracket" => keymap.match_bracket = parsed,
                "line_down" => keymap.line_down = parsed,
                "line_up" => keymap.line_up = parsed,
                "line_last_nonblank" => keymap.line_last_nonblank = parsed,
                "repeat_find" => keymap.repeat_find = parsed,
                "repeat_find_reverse" => keymap.repeat_find_reverse = parsed,
                "search_forward" => keymap.search_forward = parsed,
                "search_backward" => keymap.search_backward = parsed,
                "search_next" => keymap.search_next = parsed,
                "search_prev" => keymap.search_prev = parsed,
                "delete_to_end" => keymap.delete_to_end = parsed,
                "change_to_end" => keymap.change_to_end = parsed,
                "yank_line" => keymap.yank_line = parsed,
                "substitute_char" => keymap.substitute_char = parsed,
                "change_line" => keymap.change_line = parsed,
                "toggle_case" => keymap.toggle_case = parsed,
                "lowercase" => keymap.lowercase = parsed,
                "uppercase" => keymap.uppercase = parsed,
                "toggle_case_operator" => keymap.toggle_case_operator = parsed,
                "indent" => keymap.indent = parsed,
                "dedent" => keymap.dedent = parsed,
                "join_lines_no_space" => keymap.join_lines_no_space = parsed,
                "swap_anchor" => keymap.swap_anchor = parsed,
                "reselect_visual" => keymap.reselect_visual = parsed,
                "search_word_forward" => keymap.search_word_forward = parsed,
                "search_word_backward" => keymap.search_word_backward = parsed,
                "replace_mode" => keymap.replace_mode = parsed,
                "register_prefix" => keymap.register_prefix = parsed,
                "repeat_change" => keymap.repeat_change = parsed,
                other => eprintln!("zephyr: unknown vim key binding {other:?}"),
            }
        }
        keymap
    }

    fn commands(&self) -> Vec<(&'static str, &[char])> {
        vec![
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
            ("word_next_big", &self.word_next_big),
            ("word_back_big", &self.word_back_big),
            ("word_end_big", &self.word_end_big),
            ("word_end_back", &self.word_end_back),
            ("word_end_back_big", &self.word_end_back_big),
            ("paragraph_next", &self.paragraph_next),
            ("paragraph_prev", &self.paragraph_prev),
            ("match_bracket", &self.match_bracket),
            ("line_down", &self.line_down),
            ("line_up", &self.line_up),
            ("line_last_nonblank", &self.line_last_nonblank),
            ("repeat_find", &self.repeat_find),
            ("repeat_find_reverse", &self.repeat_find_reverse),
            ("search_forward", &self.search_forward),
            ("search_backward", &self.search_backward),
            ("search_next", &self.search_next),
            ("search_prev", &self.search_prev),
            ("delete_to_end", &self.delete_to_end),
            ("change_to_end", &self.change_to_end),
            ("yank_line", &self.yank_line),
            ("substitute_char", &self.substitute_char),
            ("change_line", &self.change_line),
            ("toggle_case", &self.toggle_case),
            ("lowercase", &self.lowercase),
            ("uppercase", &self.uppercase),
            ("toggle_case_operator", &self.toggle_case_operator),
            ("indent", &self.indent),
            ("dedent", &self.dedent),
            ("join_lines_no_space", &self.join_lines_no_space),
            ("swap_anchor", &self.swap_anchor),
            ("reselect_visual", &self.reselect_visual),
            ("search_word_forward", &self.search_word_forward),
            ("search_word_backward", &self.search_word_backward),
            ("replace_mode", &self.replace_mode),
            ("register_prefix", &self.register_prefix),
            ("repeat_change", &self.repeat_change),
        ]
    }
}

enum Resolution {
    None,
    Prefix,
    Command(&'static str),
}

fn resolve_command(keymap: &VimKeymap, candidate: &[char], visual: bool) -> Resolution {
    if candidate.is_empty() {
        return Resolution::None;
    }
    let mut exact: Vec<&'static str> = Vec::new();
    let mut longer = false;
    for (name, keys) in keymap.commands() {
        if keys == candidate {
            exact.push(name);
        } else if keys.starts_with(candidate) {
            longer = true;
        }
    }
    if !exact.is_empty() {
        if visual && let Some(name) = exact.iter().find(|name| **name == "swap_anchor") {
            return Resolution::Command(name);
        }
        if let Some(name) = exact.iter().find(|name| **name != "swap_anchor") {
            return Resolution::Command(name);
        }
        return Resolution::Command(exact[0]);
    }
    if longer {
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
            | "word_next_big"
            | "word_back_big"
            | "word_end_big"
            | "word_end_back"
            | "word_end_back_big"
            | "line_start"
            | "line_first"
            | "line_end"
            | "doc_start"
            | "doc_end"
            | "find_next"
            | "find_prev"
            | "till_next"
            | "till_prev"
            | "repeat_find"
            | "repeat_find_reverse"
            | "paragraph_next"
            | "paragraph_prev"
            | "match_bracket"
            | "line_down"
            | "line_up"
            | "line_last_nonblank"
    )
}

fn motion_needs_char(name: &str) -> bool {
    matches!(name, "find_next" | "find_prev" | "till_next" | "till_prev")
}

fn is_operator(name: &str) -> bool {
    matches!(
        name,
        "delete"
            | "change"
            | "yank"
            | "indent"
            | "dedent"
            | "lowercase"
            | "uppercase"
            | "toggle_case_operator"
    )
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
enum Repeat {
    OperatorMotion {
        operator: &'static str,
        motion: &'static str,
        count: usize,
        target: Option<char>,
    },
    OperatorLine {
        operator: &'static str,
        lines: usize,
    },
    OperatorObject {
        operator: &'static str,
        around: bool,
        object: char,
    },
    Insert {
        start: &'static str,
        text: String,
    },
    ChangeInsert {
        base: Box<Repeat>,
        text: String,
    },
    Simple {
        name: &'static str,
        count: usize,
        target: Option<char>,
    },
}

#[derive(Clone, Debug)]
enum InsertOrigin {
    Start(&'static str),
    Change(Box<Repeat>),
}

#[derive(Clone, Debug)]
struct SearchPrompt {
    forward: bool,
    input: String,
}

enum ObjectRange {
    Chars(usize, usize),
    Lines(usize, usize),
}

#[derive(Clone, Debug)]
struct VimState {
    mode: VimMode,
    pending: Vec<char>,
    count: Option<usize>,
    operator: Option<&'static str>,
    op_count: Option<usize>,
    awaiting_char: Option<&'static str>,
    awaiting_object: Option<bool>,
    awaiting_register: bool,
    pending_register: Option<char>,
    registers: BTreeMap<char, (String, bool)>,
    visual_anchor: usize,
    visual_cursor: usize,
    register: String,
    register_linewise: bool,
    last_find: Option<(&'static str, char)>,
    last_search: Option<(String, bool)>,
    search_prompt: Option<SearchPrompt>,
    last_visual: Option<(Range<usize>, VimMode)>,
    insert_origin: Option<InsertOrigin>,
    insert_typed: String,
    last_change: Option<Repeat>,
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
            awaiting_object: None,
            awaiting_register: false,
            pending_register: None,
            registers: BTreeMap::new(),
            visual_anchor: 0,
            visual_cursor: 0,
            register: String::new(),
            register_linewise: false,
            last_find: None,
            last_search: None,
            search_prompt: None,
            last_visual: None,
            insert_origin: None,
            insert_typed: String::new(),
            last_change: None,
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

    pub fn vim_status(&self) -> String {
        if let Some(prompt) = &self.vim.search_prompt {
            let prefix = if prompt.forward { '/' } else { '?' };
            return format!("{prefix}{}", prompt.input);
        }
        self.vim_mode().label().to_owned()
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

    pub fn set_vim_enabled(&mut self, enabled: bool, keymap: VimKeymap, cx: &mut Context<Self>) {
        if enabled {
            let was_enabled = self.vim_keymap.is_some();
            self.vim_keymap = Some(keymap);
            if !was_enabled {
                self.vim.mode = VimMode::Normal;
            }
        } else {
            self.vim_keymap = None;
            self.vim.mode = VimMode::Insert;
        }
        self.vim_reset_pending();
        self.break_undo_group();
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
        self.vim.search_prompt = None;
        self.vim.pending_register = None;
        self.vim.insert_origin = None;
        self.vim.insert_typed.clear();
        self.vim.last_visual = None;
        self.vim.last_change = None;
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
        self.vim.awaiting_object = None;
        self.vim.awaiting_register = false;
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

    fn kind_of(&self, ch: char, big: bool) -> u8 {
        if big {
            if ch.is_whitespace() { 0 } else { 1 }
        } else {
            char_kind(ch)
        }
    }

    fn word_next_kind(&self, from: usize, count: usize, big: bool) -> usize {
        let len = self.content.len();
        let kind_at = |i: usize| self.char_at(i).map(|ch| self.kind_of(ch, big)).unwrap_or(0);
        let mut index = from;
        for _ in 0..count {
            if index >= len {
                break;
            }
            let kind = kind_at(index);
            if kind != 0 {
                while index < len && kind_at(index) == kind {
                    index = self.next_boundary(index);
                }
            }
            while index < len && kind_at(index) == 0 {
                index = self.next_boundary(index);
            }
        }
        index
    }

    fn word_back_kind(&self, from: usize, count: usize, big: bool) -> usize {
        let kind_at = |i: usize| self.char_at(i).map(|ch| self.kind_of(ch, big)).unwrap_or(0);
        let mut index = from;
        for _ in 0..count {
            if index == 0 {
                break;
            }
            let mut previous = self.previous_boundary(index);
            while previous > 0 && kind_at(previous) == 0 {
                previous = self.previous_boundary(previous);
            }
            let kind = kind_at(previous);
            if kind == 0 {
                index = previous;
                continue;
            }
            while previous > 0 {
                let before = self.previous_boundary(previous);
                if kind_at(before) == kind {
                    previous = before;
                } else {
                    break;
                }
            }
            index = previous;
        }
        index
    }

    fn word_end_kind(&self, from: usize, count: usize, big: bool) -> usize {
        let len = self.content.len();
        let kind_at = |i: usize| self.char_at(i).map(|ch| self.kind_of(ch, big)).unwrap_or(0);
        let mut index = from;
        for _ in 0..count {
            if index >= len.saturating_sub(1) {
                break;
            }
            index = self.next_boundary(index).min(len);
            while index < len && kind_at(index) == 0 {
                index = self.next_boundary(index).min(len);
            }
            if index >= len {
                index = self.previous_boundary(len);
                break;
            }
            let kind = kind_at(index);
            if kind == 0 {
                break;
            }
            while {
                let next = self.next_boundary(index);
                next < len && kind_at(next) == kind
            } {
                index = self.next_boundary(index);
            }
        }
        index
    }

    fn word_end_back(&self, from: usize, count: usize, big: bool) -> usize {
        let kind_at = |i: usize| self.char_at(i).map(|ch| self.kind_of(ch, big)).unwrap_or(0);
        let mut index = from;
        for _ in 0..count {
            if index == 0 {
                break;
            }
            let mut current = self.previous_boundary(index);
            let kind = kind_at(current);
            if kind != 0 {
                while current > 0 && kind_at(self.previous_boundary(current)) == kind {
                    current = self.previous_boundary(current);
                }
                if current == 0 {
                    index = 0;
                    break;
                }
                current = self.previous_boundary(current);
            }
            while current > 0 && kind_at(current) == 0 {
                current = self.previous_boundary(current);
            }
            index = current;
        }
        index
    }

    fn word_back(&self, from: usize, count: usize) -> usize {
        self.word_back_kind(from, count, false)
    }

    fn paragraph_next(&self, from: usize, count: usize) -> usize {
        let total = self.line_count();
        let mut index = from.min(self.content.len());
        for _ in 0..count {
            let mut line = self.line_index_at(index) + 1;
            let mut found = None;
            while line < total {
                let (line_start, line_end) = self.line_bounds_at_index(line);
                if self.content[line_start..line_end].trim().is_empty() {
                    found = Some(line_start);
                    break;
                }
                line += 1;
            }
            index = found.unwrap_or(self.content.len());
            if index >= self.content.len() {
                break;
            }
        }
        index
    }

    fn paragraph_prev(&self, from: usize, count: usize) -> usize {
        let mut index = from.min(self.content.len());
        for _ in 0..count {
            let current_line = self.line_index_at(index);
            if current_line == 0 {
                index = 0;
                break;
            }
            let mut line = current_line - 1;
            let mut found = None;
            loop {
                let (line_start, line_end) = self.line_bounds_at_index(line);
                if self.content[line_start..line_end].trim().is_empty() {
                    found = Some(line_start);
                    break;
                }
                if line == 0 {
                    break;
                }
                line -= 1;
            }
            index = found.unwrap_or(0);
            if index == 0 {
                break;
            }
        }
        index
    }

    fn match_bracket(&self, from: usize) -> Option<usize> {
        let line_end = self.line_end_for(from);
        let mut offset = from.min(self.content.len());
        let mut found = None;
        while offset < line_end {
            if let Some(ch) = self.char_at(offset)
                && matches!(ch, '(' | ')' | '[' | ']' | '{' | '}')
            {
                found = Some((offset, ch));
                break;
            }
            let next = self.next_boundary(offset);
            if next <= offset {
                break;
            }
            offset = next;
        }
        let (offset, ch) = found?;
        let (open, close, forward) = match ch {
            '(' => ('(', ')', true),
            ')' => ('(', ')', false),
            '[' => ('[', ']', true),
            ']' => ('[', ']', false),
            '{' => ('{', '}', true),
            '}' => ('{', '}', false),
            _ => return None,
        };
        let mut depth = 0i32;
        if forward {
            let mut index = offset;
            loop {
                let current = self.char_at(index)?;
                if current == open {
                    depth += 1;
                } else if current == close {
                    depth -= 1;
                    if depth == 0 {
                        return Some(index);
                    }
                }
                let next = self.next_boundary(index);
                if next <= index {
                    break;
                }
                index = next;
                if index >= self.content.len() {
                    break;
                }
            }
        } else {
            let mut index = offset;
            loop {
                let current = self.char_at(index)?;
                if current == close {
                    depth += 1;
                } else if current == open {
                    depth -= 1;
                    if depth == 0 {
                        return Some(index);
                    }
                }
                if index == 0 {
                    break;
                }
                index = self.previous_boundary(index);
            }
        }
        None
    }

    fn line_last_nonblank(&self, line_start: usize, line_end: usize) -> usize {
        let slice = &self.content[line_start..line_end];
        match slice.rfind(|ch: char| !ch.is_whitespace()) {
            Some(index) => line_start + index,
            None => line_start,
        }
    }

    fn enclosing_bracket(
        &self,
        offset: usize,
        open: char,
        close: char,
        around: bool,
    ) -> Option<(usize, usize)> {
        let len = self.content.len();
        if len == 0 {
            return None;
        }
        let anchor = if offset >= len {
            self.previous_boundary(len)
        } else {
            offset
        };
        let mut depth = 0i32;
        let mut open_index = None;
        let mut index = anchor;
        loop {
            let ch = self.char_at(index)?;
            if ch == close {
                depth += 1;
            } else if ch == open {
                if depth == 0 {
                    open_index = Some(index);
                    break;
                }
                depth -= 1;
            }
            if index == 0 {
                break;
            }
            index = self.previous_boundary(index);
        }
        let open_index = open_index?;
        let mut depth = 0i32;
        let mut index = open_index;
        let close_index = loop {
            let ch = self.char_at(index)?;
            if ch == open {
                depth += 1;
            } else if ch == close {
                depth -= 1;
                if depth == 0 {
                    break index;
                }
            }
            let next = self.next_boundary(index);
            if next <= index || next >= len {
                return None;
            }
            index = next;
        };
        if around {
            Some((open_index, close_index + close.len_utf8()))
        } else {
            Some((open_index + open.len_utf8(), close_index))
        }
    }

    fn text_object_range(&self, offset: usize, around: bool, object: char) -> Option<ObjectRange> {
        let len = self.content.len();
        if len == 0 {
            return None;
        }
        match object {
            'w' | 'W' => {
                let big = object == 'W';
                let kind_at =
                    |i: usize| self.char_at(i).map(|ch| self.kind_of(ch, big)).unwrap_or(0);
                let offset = offset.min(len);
                let anchor = if offset >= len {
                    self.previous_boundary(len)
                } else if self.char_at(offset) == Some('\n') {
                    self.previous_boundary(offset)
                } else {
                    offset
                };
                let kind = kind_at(anchor);
                let line_start = self.line_start_for(anchor);
                let line_end = self.line_end_for(anchor);
                let mut start = anchor;
                let mut end = self.next_boundary(anchor).min(len);
                while start > line_start {
                    let prev = self.previous_boundary(start);
                    if kind_at(prev) == kind {
                        start = prev;
                    } else {
                        break;
                    }
                }
                while end < line_end && kind_at(end) == kind {
                    end = self.next_boundary(end).min(len);
                }
                if around {
                    if kind == 0 {
                        if end < line_end && end < len {
                            let next_kind = kind_at(end);
                            while end < line_end && kind_at(end) == next_kind {
                                end = self.next_boundary(end).min(len);
                            }
                        }
                    } else {
                        while end < line_end && kind_at(end) == 0 {
                            end = self.next_boundary(end).min(len);
                        }
                        if end == line_end && end < len && self.char_at(end) == Some('\n') {
                            end += 1;
                        }
                    }
                }
                Some(ObjectRange::Chars(start, end))
            }
            '"' | '\'' | '`' => {
                let line_start = self.line_start_for(offset);
                let line_end = self.line_end_for(offset);
                let slice = &self.content[line_start..line_end];
                let positions: Vec<usize> = slice
                    .char_indices()
                    .filter(|(_, ch)| *ch == object)
                    .map(|(index, _)| line_start + index)
                    .collect();
                let cursor = offset.min(line_end);
                for pair in positions.chunks(2) {
                    if pair.len() == 2 && cursor >= pair[0] && cursor <= pair[1] {
                        return if around {
                            Some(ObjectRange::Chars(pair[0], pair[1] + object.len_utf8()))
                        } else {
                            Some(ObjectRange::Chars(pair[0] + object.len_utf8(), pair[1]))
                        };
                    }
                }
                None
            }
            '(' | ')' | 'b' | '[' | ']' | '{' | '}' | 'B' | '<' | '>' => {
                let (open, close) = match object {
                    '(' | ')' | 'b' => ('(', ')'),
                    '[' | ']' => ('[', ']'),
                    '{' | '}' | 'B' => ('{', '}'),
                    '<' | '>' => ('<', '>'),
                    _ => return None,
                };
                self.enclosing_bracket(offset, open, close, around)
                    .map(|(start, end)| ObjectRange::Chars(start, end))
            }
            'p' => {
                let line = self.line_index_at(offset);
                let total = self.line_count();
                let blank = |i: usize| {
                    let (line_start, line_end) = self.line_bounds_at_index(i);
                    self.content[line_start..line_end].trim().is_empty()
                };
                let current_blank = blank(line);
                let mut first = line;
                let mut last = line;
                if current_blank {
                    while first > 0 && blank(first - 1) {
                        first -= 1;
                    }
                    while last + 1 < total && blank(last + 1) {
                        last += 1;
                    }
                } else {
                    while first > 0 && !blank(first - 1) {
                        first -= 1;
                    }
                    while last + 1 < total && !blank(last + 1) {
                        last += 1;
                    }
                    if around {
                        while last + 1 < total && blank(last + 1) {
                            last += 1;
                        }
                    }
                }
                Some(ObjectRange::Lines(first, last))
            }
            _ => None,
        }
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

    fn vim_effective_motion(
        &self,
        name: &'static str,
        target_char: Option<char>,
    ) -> Option<(&'static str, Option<char>)> {
        if matches!(name, "repeat_find" | "repeat_find_reverse") {
            let (last_name, ch) = self.vim.last_find?;
            let flip = name == "repeat_find_reverse";
            let effective = match (last_name, flip) {
                ("find_next", false) => "find_next",
                ("find_next", true) => "find_prev",
                ("find_prev", false) => "find_prev",
                ("find_prev", true) => "find_next",
                ("till_next", false) => "till_next",
                ("till_next", true) => "till_prev",
                ("till_prev", false) => "till_prev",
                ("till_prev", true) => "till_next",
                _ => return None,
            };
            Some((effective, Some(ch)))
        } else {
            Some((name, target_char))
        }
    }

    fn vim_motion(
        &self,
        from: usize,
        name: &'static str,
        count: usize,
        target_char: Option<char>,
        for_operator: bool,
        explicit_count: Option<usize>,
    ) -> Option<Motion> {
        let (name, target_char) = self.vim_effective_motion(name, target_char)?;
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
            "word_next" => Some(Motion::chars(
                self.word_next_kind(from, count, false),
                false,
            )),
            "word_back" => Some(Motion::chars(
                self.word_back_kind(from, count, false),
                false,
            )),
            "word_end" => Some(Motion::chars(self.word_end_kind(from, count, false), true)),
            "word_next_big" => Some(Motion::chars(self.word_next_kind(from, count, true), false)),
            "word_back_big" => Some(Motion::chars(self.word_back_kind(from, count, true), false)),
            "word_end_big" => Some(Motion::chars(self.word_end_kind(from, count, true), true)),
            "word_end_back" => Some(Motion::chars(self.word_end_back(from, count, false), true)),
            "word_end_back_big" => Some(Motion::chars(self.word_end_back(from, count, true), true)),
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
            "line_last_nonblank" => {
                let line_start = self.line_start_for(from);
                let line_end = self.line_end_for(from);
                Some(Motion::chars(
                    self.line_last_nonblank(line_start, line_end),
                    true,
                ))
            }
            "doc_start" => {
                let (start, end) = self.line_bounds_at_index(0);
                let target = match explicit_count {
                    Some(line_no) if !single => {
                        let index = line_no
                            .saturating_sub(1)
                            .min(self.line_count().saturating_sub(1));
                        self.line_bounds_at_index(index).0
                    }
                    Some(_) => {
                        if end > start {
                            self.previous_boundary(end).max(start)
                        } else {
                            start
                        }
                    }
                    None => 0,
                };
                Some(Motion {
                    target,
                    inclusive: false,
                    linewise: !single,
                })
            }
            "doc_end" => {
                let last_index = self.line_count().saturating_sub(1);
                let target_index = match explicit_count {
                    Some(line_no) => line_no.saturating_sub(1).min(last_index),
                    None => last_index,
                };
                let (start, end) = self.line_bounds_at_index(target_index);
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
            "paragraph_next" => Some(Motion::chars(self.paragraph_next(from, count), false)),
            "paragraph_prev" => Some(Motion::chars(self.paragraph_prev(from, count), false)),
            "match_bracket" => {
                let target = self.match_bracket(from)?;
                Some(Motion::chars(target, true))
            }
            "line_down" => {
                if single {
                    return None;
                }
                let target = self.vertical_target(from, 1, count);
                let index = self.line_index_at(target);
                let (line_start, line_end) = self.line_bounds_at_index(index);
                Some(Motion::line(self.first_non_blank(line_start, line_end)))
            }
            "line_up" => {
                if single {
                    return None;
                }
                let target = self.vertical_target(from, -1, count);
                let index = self.line_index_at(target);
                let (line_start, line_end) = self.line_bounds_at_index(index);
                Some(Motion::line(self.first_non_blank(line_start, line_end)))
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
        self.vim.awaiting_object = None;
        self.set_mode(VimMode::Insert, cx);
    }

    fn vim_remember_visual(&mut self) {
        if matches!(self.vim.mode, VimMode::Visual | VimMode::VisualLine) {
            self.vim.last_visual = Some((self.selected_range.clone(), self.vim.mode));
        }
    }

    fn vim_leave_visual(&mut self, cx: &mut Context<Self>) {
        self.vim.visual_anchor = 0;
        self.vim.visual_cursor = 0;
        self.vim_reset_pending();
        self.set_mode(VimMode::Normal, cx);
    }

    fn vim_store_register(&mut self, text: String, linewise: bool, cx: &mut Context<Self>) {
        self.vim.register = text.clone();
        self.vim.register_linewise = linewise;
        match self.vim.pending_register.take() {
            Some('_') => {}
            Some('+' | '*') => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
            Some(name @ 'a'..='z') => {
                self.vim.registers.insert(name, (text, linewise));
            }
            Some(name @ 'A'..='Z') => {
                let lower = name.to_ascii_lowercase();
                let entry = self
                    .vim
                    .registers
                    .entry(lower)
                    .or_insert((String::new(), linewise));
                entry.0.push_str(&text);
                entry.1 = linewise;
            }
            _ => {}
        }
    }

    fn vim_read_register(&mut self, cx: &Context<Self>) -> (String, bool) {
        if let Some(name) = self.vim.pending_register.take() {
            match name {
                '_' => return (String::new(), false),
                '+' | '*' => {
                    return (
                        cx.read_from_clipboard()
                            .and_then(|item| item.text())
                            .unwrap_or_default(),
                        false,
                    );
                }
                'a'..='z' => {
                    if let Some(entry) = self.vim.registers.get(&name) {
                        return entry.clone();
                    }
                }
                'A'..='Z' => {
                    if let Some(entry) = self.vim.registers.get(&name.to_ascii_lowercase()) {
                        return entry.clone();
                    }
                }
                _ => {}
            }
        }
        if !self.vim.register.is_empty() {
            (self.vim.register.clone(), self.vim.register_linewise)
        } else {
            (
                cx.read_from_clipboard()
                    .and_then(|item| item.text())
                    .unwrap_or_default(),
                false,
            )
        }
    }

    fn transform_text(operator: &str, text: &str) -> String {
        match operator {
            "lowercase" => text.to_lowercase(),
            "uppercase" => text.to_uppercase(),
            "toggle_case_operator" | "toggle_case" => text
                .chars()
                .map(|ch| {
                    if ch.is_uppercase() {
                        ch.to_lowercase().collect::<String>()
                    } else {
                        ch.to_uppercase().collect::<String>()
                    }
                })
                .collect(),
            _ => text.to_owned(),
        }
    }

    fn vim_apply_line_indent(
        &mut self,
        indent: bool,
        start_line: usize,
        end_line: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let start_line = start_line.min(self.line_count().saturating_sub(1));
        let end_line = end_line
            .min(self.line_count().saturating_sub(1))
            .max(start_line);
        let (start, _) = self.line_bounds_at_index(start_line);
        let (_, last_line_end) = self.line_bounds_at_index(end_line);
        let original = self.content[start..last_line_end].to_string();
        let mut lines: Vec<String> = Vec::new();
        for line in original.split('\n') {
            if indent {
                if line.is_empty() {
                    lines.push(String::new());
                } else {
                    lines.push(format!("    {line}"));
                }
            } else {
                let mut chars = line.chars().peekable();
                let mut removed = 0;
                while removed < 4 {
                    match chars.peek() {
                        Some(' ') => {
                            chars.next();
                            removed += 1;
                        }
                        Some('\t') if removed == 0 => {
                            chars.next();
                            removed = 4;
                        }
                        _ => break,
                    }
                }
                lines.push(chars.collect());
            }
        }
        let replacement = lines.join("\n");
        if replacement != original {
            self.break_undo_group();
            self.apply_edit(start..last_line_end, &replacement, window, cx);
        }
        let (line_start, line_end) = self.line_bounds_at_index(start_line);
        let target = self.first_non_blank(line_start, line_end);
        self.move_to(target, window, cx);
    }

    fn vim_apply_text_range(
        &mut self,
        operator: &'static str,
        start: usize,
        end: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(operator, "indent" | "dedent") {
            let start_line = self.line_index_at(start);
            let end_line = self.line_index_at(end.saturating_sub(1).max(start));
            self.vim_apply_line_indent(operator == "indent", start_line, end_line, window, cx);
            return;
        }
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
                self.vim_store_register(removed, false, cx);
            }
            "change" => {
                self.break_undo_group();
                self.apply_edit(start..end, "", window, cx);
                self.vim_store_register(removed, false, cx);
                self.vim_enter_insert_mode(window, cx);
            }
            "yank" => {
                self.vim_store_register(removed, false, cx);
                self.move_to(start, window, cx);
            }
            "lowercase" | "uppercase" | "toggle_case_operator" => {
                let replaced = Self::transform_text(operator, &removed);
                if replaced != removed {
                    self.break_undo_group();
                    self.apply_edit(start..end, &replaced, window, cx);
                }
                self.move_to(start, window, cx);
            }
            _ => {}
        }
    }

    fn vim_apply_line_range(
        &mut self,
        operator: &'static str,
        start_line: usize,
        end_line: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let start_line = start_line.min(self.line_count().saturating_sub(1));
        let end_line = end_line
            .min(self.line_count().saturating_sub(1))
            .max(start_line);
        if matches!(operator, "indent" | "dedent") {
            self.vim_apply_line_indent(operator == "indent", start_line, end_line, window, cx);
            return;
        }
        let (line_start, _) = self.line_bounds_at_index(start_line);
        let (_, last_line_end) = self.line_bounds_at_index(end_line);
        let end_with_newline = if last_line_end < self.content.len() {
            last_line_end + 1
        } else {
            last_line_end
        };
        match operator {
            "delete" => {
                let mut start = line_start;
                let end = end_with_newline;
                if end == self.content.len() && start > 0 && self.content[..start].ends_with('\n') {
                    start -= 1;
                }
                let removed = self.content[start..end].to_string();
                self.break_undo_group();
                self.apply_edit(start..end, "", window, cx);
                self.vim_store_register(removed, true, cx);
            }
            "change" => {
                let removed = self.content[line_start..last_line_end].to_string();
                self.break_undo_group();
                self.apply_edit(line_start..last_line_end, "", window, cx);
                self.vim_store_register(removed, true, cx);
                self.vim_enter_insert_mode(window, cx);
            }
            "yank" => {
                let removed = self.content[line_start..end_with_newline].to_string();
                self.vim_store_register(removed, true, cx);
                self.move_to(line_start, window, cx);
            }
            "lowercase" | "uppercase" | "toggle_case_operator" => {
                let removed = self.content[line_start..last_line_end].to_string();
                let replaced = Self::transform_text(operator, &removed);
                if replaced != removed {
                    self.break_undo_group();
                    self.apply_edit(line_start..last_line_end, &replaced, window, cx);
                }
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
        self.vim_apply_text_range(operator, start, end, window, cx);
    }

    fn vim_apply_object_char(
        &mut self,
        around: bool,
        object: char,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if matches!(self.vim.mode, VimMode::Visual | VimMode::VisualLine) {
            let Some(range) = self.text_object_range(self.cursor_offset(), around, object) else {
                self.vim_reset_pending();
                return false;
            };
            self.vim_remember_visual();
            match range {
                ObjectRange::Chars(start, end) => {
                    self.selected_range = start..end.max(start);
                    self.selection_reversed = false;
                    self.vim.mode = VimMode::Visual;
                }
                ObjectRange::Lines(first, last) => {
                    let (line_start, _) = self.line_bounds_at_index(first);
                    let (_, last_line_end) = self.line_bounds_at_index(last);
                    let end = if last_line_end < self.content.len() {
                        last_line_end + 1
                    } else {
                        last_line_end
                    };
                    self.selected_range = line_start..end.max(line_start);
                    self.selection_reversed = false;
                    self.vim.visual_anchor = line_start;
                    self.vim.visual_cursor = end;
                    self.vim.mode = VimMode::VisualLine;
                }
            }
            window.notify_text_selection_changed(&self.focus_handle);
            cx.emit(TextEditorEvent::ModeChanged);
            cx.notify();
            return true;
        }
        let Some(operator) = self.vim.operator.take() else {
            return false;
        };
        let Some(range) = self.text_object_range(self.cursor_offset(), around, object) else {
            self.vim_reset_pending();
            return false;
        };
        self.vim_reset_pending();
        let base = Repeat::OperatorObject {
            operator,
            around,
            object,
        };
        if operator == "change" {
            self.vim.insert_origin = Some(InsertOrigin::Change(Box::new(base)));
            self.vim.insert_typed.clear();
        } else {
            self.vim.last_change = Some(base);
        }
        match range {
            ObjectRange::Chars(start, end) => {
                self.vim_apply_text_range(operator, start, end, window, cx)
            }
            ObjectRange::Lines(first, last) => {
                self.vim_apply_line_range(operator, first, last, window, cx)
            }
        }
        true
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
                self.vim_store_register(removed, false, cx);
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
                self.vim_store_register(removed, false, cx);
            }
        }
    }

    fn vim_replace_chars(
        &mut self,
        count: usize,
        ch: char,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
    }

    fn vim_toggle_case(&mut self, count: usize, window: &mut Window, cx: &mut Context<Self>) {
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
            let original = self.content[cursor..end].to_string();
            let replaced = Self::transform_text("toggle_case", &original);
            self.break_undo_group();
            self.apply_edit(cursor..end, &replaced, window, cx);
            let new_end = (cursor + replaced.len()).min(self.content.len());
            self.move_to(new_end, window, cx);
        }
    }

    fn vim_join_lines(
        &mut self,
        count: usize,
        no_space: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mode == TextMode::SingleLine {
            return;
        }
        let separator = if no_space { "" } else { " " };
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
            self.apply_edit(line_end..after_newline + trim, separator, window, cx);
            cursor = line_end;
        }
        self.move_to(cursor.min(self.content.len()), window, cx);
    }

    fn vim_paste(&mut self, after: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (text, linewise) = self.vim_read_register(cx);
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
            } else if operation != "change" {
                self.vim_exit_visual(window, cx);
                return;
            }
        }
        match operation {
            "yank" => {
                let removed = self.content[start..end].to_string();
                self.vim_remember_visual();
                self.vim_store_register(removed, linewise, cx);
                self.vim_exit_visual(window, cx);
            }
            "delete" | "change" => {
                let removed = self.content[start..end].to_string();
                let mut delete_start = start;
                let delete_end = end;
                if linewise
                    && delete_end == self.content.len()
                    && delete_start > 0
                    && self.content[..delete_start].ends_with('\n')
                {
                    delete_start -= 1;
                }
                self.vim_remember_visual();
                self.break_undo_group();
                if operation == "change" && linewise {
                    let last_line = self
                        .line_index_at(end.saturating_sub(1).max(start).min(self.content.len()));
                    let (_, last_line_end) = self.line_bounds_at_index(last_line);
                    let range_end = last_line_end.max(delete_start);
                    self.apply_edit(delete_start..range_end, "", window, cx);
                } else {
                    self.apply_edit(delete_start..delete_end, "", window, cx);
                }
                self.vim_store_register(removed, linewise, cx);
                if operation == "change" {
                    self.vim.insert_origin = None;
                    self.vim.insert_typed.clear();
                    self.vim.visual_anchor = 0;
                    self.vim.visual_cursor = 0;
                    self.vim_reset_pending();
                    self.set_mode(VimMode::Insert, cx);
                } else {
                    self.vim_leave_visual(cx);
                }
            }
            "indent" | "dedent" => {
                let first = self.line_index_at(start);
                let last = self.line_index_at(end.saturating_sub(1).max(start));
                self.vim_remember_visual();
                self.break_undo_group();
                self.vim_apply_line_indent(operation == "indent", first, last, window, cx);
                self.vim.last_change = Some(Repeat::OperatorLine {
                    operator: if operation == "indent" {
                        "indent"
                    } else {
                        "dedent"
                    },
                    lines: last - first + 1,
                });
                self.vim_leave_visual(cx);
            }
            "lowercase" | "uppercase" | "toggle_case" => {
                let removed = self.content[start..end].to_string();
                let transformed = Self::transform_text(operation, &removed);
                self.vim_remember_visual();
                self.break_undo_group();
                if transformed != removed {
                    self.apply_edit(start..end, &transformed, window, cx);
                    let new_end = (start + transformed.len()).min(self.content.len());
                    self.selected_range = start..new_end;
                }
                self.vim_leave_visual(cx);
            }
            "paste" => {
                let (text, _) = self.vim_read_register(cx);
                if text.is_empty() {
                    self.vim_exit_visual(window, cx);
                    return;
                }
                let removed = self.content[start..end].to_string();
                self.vim_remember_visual();
                self.break_undo_group();
                self.apply_edit(start..end, &text, window, cx);
                self.vim_store_register(removed, linewise, cx);
                self.vim_leave_visual(cx);
            }
            "join" => {
                let removed = self.content[start..end].to_string();
                let joined = removed
                    .lines()
                    .map(str::trim_start)
                    .collect::<Vec<_>>()
                    .join(" ");
                self.vim_remember_visual();
                self.break_undo_group();
                self.apply_edit(start..end, &joined, window, cx);
                self.vim_leave_visual(cx);
            }
            _ => {}
        }
    }

    fn vim_exit_visual(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.vim_remember_visual();
        let target = self.selected_range.start.min(self.content.len());
        self.vim.visual_anchor = 0;
        self.vim.visual_cursor = 0;
        self.vim_reset_pending();
        self.mode_before_visual_normal(cx);
        self.move_to(target, window, cx);
    }

    fn mode_before_visual_normal(&mut self, cx: &mut Context<Self>) {
        if self.vim.mode != VimMode::Normal {
            self.vim.mode = VimMode::Normal;
            cx.emit(TextEditorEvent::ModeChanged);
            cx.notify();
        }
    }

    fn find_occurrence(
        &self,
        query: &str,
        from: usize,
        forward: bool,
        include_from: bool,
    ) -> Option<usize> {
        let len = self.content.len();
        if forward {
            let start = if include_from {
                from.min(len)
            } else {
                self.next_boundary(from.min(len)).min(len)
            };
            self.content[start..]
                .find(query)
                .map(|index| start + index)
                .or_else(|| self.content.find(query))
        } else {
            let end = from.min(len);
            self.content[..end]
                .rfind(query)
                .or_else(|| self.content.rfind(query))
        }
    }

    fn vim_search(
        &mut self,
        forward: bool,
        query: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cursor = self.cursor_offset();
        self.vim_search_from(forward, query, cursor, false, window, cx);
    }

    fn vim_search_from(
        &mut self,
        forward: bool,
        query: &str,
        origin: usize,
        include_origin: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if query.is_empty() {
            return;
        }
        let found = self.find_occurrence(query, origin, forward, include_origin);
        match found {
            Some(target) => match self.vim.mode {
                VimMode::Visual => self.select_to(target, window, cx),
                VimMode::VisualLine => {
                    self.vim.visual_cursor = target;
                    self.vim_update_visual_line(window, cx);
                }
                _ => self.move_to(target, window, cx),
            },
            None => window.play_system_bell(),
        }
    }

    fn vim_finish_search_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prompt) = self.vim.search_prompt.take() else {
            return;
        };
        if prompt.input.is_empty() {
            cx.emit(TextEditorEvent::ModeChanged);
            cx.notify();
            return;
        }
        self.vim.last_search = Some((prompt.input.clone(), prompt.forward));
        self.vim_search(prompt.forward, &prompt.input, window, cx);
        cx.emit(TextEditorEvent::ModeChanged);
        cx.notify();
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
            self.vim_replace_chars(count, ch, window, cx);
            self.vim.last_change = Some(Repeat::Simple {
                name: "replace_char",
                count,
                target: Some(ch),
            });
            return;
        }
        if kind == "visual_replace_char" {
            self.vim.count = None;
            self.vim.pending.clear();
            let range = self.selected_range.clone();
            if !range.is_empty() {
                let replacement: String = self.content[range.clone()]
                    .chars()
                    .map(|c| if c == '\n' { '\n' } else { ch })
                    .collect();
                self.vim_remember_visual();
                self.break_undo_group();
                self.apply_edit(range, &replacement, window, cx);
                self.vim_leave_visual(cx);
            }
            return;
        }
        if matches!(kind, "find_next" | "find_prev" | "till_next" | "till_prev") {
            self.vim.last_find = Some((kind, ch));
        }
        let for_operator = self.vim.operator.is_some();
        let from = if self.vim.mode == VimMode::VisualLine {
            self.vim.visual_cursor
        } else {
            self.cursor_offset()
        };
        let total =
            self.vim.count.take().unwrap_or(1).max(1) * self.vim.op_count.unwrap_or(1).max(1);
        let motion = self.vim_motion(from, kind, total, Some(ch), for_operator, None);
        if let Some(operator) = self.vim.operator.take() {
            self.vim_reset_pending();
            if let Some(motion) = motion {
                self.vim_record_operator_motion(operator, kind, total, Some(ch));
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

    fn vim_record_operator_motion(
        &mut self,
        operator: &'static str,
        motion: &'static str,
        count: usize,
        target: Option<char>,
    ) {
        let base = Repeat::OperatorMotion {
            operator,
            motion,
            count,
            target,
        };
        if operator == "change" {
            self.vim.insert_origin = Some(InsertOrigin::Change(Box::new(base)));
            self.vim.insert_typed.clear();
        } else {
            self.vim.last_change = Some(base);
        }
    }

    fn vim_record_operator_line(&mut self, operator: &'static str, lines: usize) {
        let base = Repeat::OperatorLine { operator, lines };
        if operator == "change" {
            self.vim.insert_origin = Some(InsertOrigin::Change(Box::new(base)));
            self.vim.insert_typed.clear();
        } else {
            self.vim.last_change = Some(base);
        }
    }

    fn vim_execute_insert_start(
        &mut self,
        name: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match name {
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
                let line_start = self.line_start_for(cursor);
                let line_end = self.line_end_for(cursor);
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
            _ => {}
        }
    }

    fn vim_execute_visual(
        &mut self,
        name: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match name {
            "delete" | "delete_char" => self.vim_apply_selection("delete", window, cx),
            "change" | "substitute_char" => self.vim_apply_selection("change", window, cx),
            "yank" => self.vim_apply_selection("yank", window, cx),
            "indent" => self.vim_apply_selection("indent", window, cx),
            "dedent" => self.vim_apply_selection("dedent", window, cx),
            "lowercase" => self.vim_apply_selection("lowercase", window, cx),
            "uppercase" => self.vim_apply_selection("uppercase", window, cx),
            "toggle_case" | "toggle_case_operator" => {
                self.vim_apply_selection("toggle_case", window, cx)
            }
            "paste_after" | "paste_before" => self.vim_apply_selection("paste", window, cx),
            "join_lines" | "join_lines_no_space" => self.vim_apply_selection("join", window, cx),
            "swap_anchor" => match self.vim.mode {
                VimMode::VisualLine => {
                    std::mem::swap(&mut self.vim.visual_anchor, &mut self.vim.visual_cursor);
                    self.vim_update_visual_line(window, cx);
                }
                _ => {
                    self.selection_reversed = !self.selection_reversed;
                    window.notify_text_selection_changed(&self.focus_handle);
                    cx.notify();
                }
            },
            "visual" => {
                if self.vim.mode == VimMode::Visual {
                    self.vim_exit_visual(window, cx);
                } else {
                    let cursor = self.vim.visual_cursor;
                    self.selected_range = cursor..cursor;
                    self.selection_reversed = false;
                    self.vim_reset_pending();
                    self.set_mode(VimMode::Visual, cx);
                    window.notify_text_selection_changed(&self.focus_handle);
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
                    self.set_mode(VimMode::VisualLine, cx);
                    self.vim_update_visual_line(window, cx);
                }
            }
            "replace_char" => {
                self.vim.awaiting_char = Some("visual_replace_char");
            }
            "repeat_change" => {
                self.vim_exit_visual(window, cx);
                self.vim_repeat_last(window, cx);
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
                let motion = self.vim_motion(from, name, count, None, false, None);
                self.vim.pending.clear();
                if let Some(motion) = motion {
                    self.vim_apply_motion(motion, window, cx);
                }
            }
            _ => self.vim_reset_pending(),
        }
    }

    fn vim_execute_operator(
        &mut self,
        operator: &'static str,
        name: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if name == operator {
            let lines = self.vim.op_count.unwrap_or(1).max(1) * self.vim.count.unwrap_or(1).max(1);
            self.vim_reset_pending();
            self.vim_record_operator_line(operator, lines);
            self.vim_apply_linewise(operator, lines, window, cx);
            return;
        }
        if is_motion(name) {
            if motion_needs_char(name) {
                self.vim.awaiting_char = Some(name);
                return;
            }
            let total = self.vim.op_count.unwrap_or(1).max(1) * self.vim.count.unwrap_or(1).max(1);
            let from = self.cursor_offset();
            let motion = self.vim_motion(from, name, total, None, true, None);
            self.vim_reset_pending();
            if let Some(motion) = motion {
                self.vim_record_operator_motion(operator, name, total, None);
                self.vim_apply_operator(operator, motion, window, cx);
            }
            return;
        }
        self.vim_reset_pending();
    }

    fn vim_repeat_last(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repeat) = self.vim.last_change.clone() else {
            return;
        };
        let keymap = self.vim_keymap.clone();
        self.vim.insert_origin = None;
        self.vim.insert_typed.clear();
        self.break_undo_group();
        match repeat {
            Repeat::OperatorMotion {
                operator,
                motion: name,
                count,
                target,
            } => {
                let from = self.cursor_offset();
                if let Some(motion) = self.vim_motion(from, name, count, target, true, None) {
                    self.vim_apply_operator(operator, motion, window, cx);
                }
            }
            Repeat::OperatorLine { operator, lines } => {
                self.vim_apply_linewise(operator, lines, window, cx);
            }
            Repeat::OperatorObject {
                operator,
                around,
                object,
            } => {
                self.vim.operator = Some(operator);
                self.vim_apply_object_char(around, object, window, cx);
            }
            Repeat::Insert { start, text } => {
                self.vim_execute_insert_start(start, window, cx);
                let cursor = self.cursor_offset();
                if !text.is_empty() {
                    self.apply_edit(cursor..cursor, &text, window, cx);
                }
                self.vim_finish_insert(window, cx);
            }
            Repeat::ChangeInsert { base, text } => {
                match *base {
                    Repeat::OperatorMotion {
                        operator,
                        motion: name,
                        count,
                        target,
                    } => {
                        let from = self.cursor_offset();
                        if let Some(motion) = self.vim_motion(from, name, count, target, true, None)
                        {
                            self.vim_apply_operator(operator, motion, window, cx);
                        }
                    }
                    Repeat::OperatorLine { operator, lines } => {
                        self.vim_apply_linewise(operator, lines, window, cx);
                    }
                    Repeat::OperatorObject {
                        operator,
                        around,
                        object,
                    } => {
                        self.vim.operator = Some(operator);
                        self.vim_apply_object_char(around, object, window, cx);
                    }
                    _ => {}
                }
                let cursor = self.cursor_offset();
                if !text.is_empty() {
                    self.apply_edit(cursor..cursor, &text, window, cx);
                }
                self.vim_finish_insert(window, cx);
            }
            Repeat::Simple {
                name,
                count,
                target,
            } => match name {
                "delete_char" => self.vim_delete_chars(count, true, window, cx),
                "delete_char_back" => self.vim_delete_chars(count, false, window, cx),
                "replace_char" => {
                    if let Some(ch) = target {
                        self.vim_replace_chars(count, ch, window, cx);
                    }
                }
                "toggle_case" => self.vim_toggle_case(count, window, cx),
                "join_lines" | "join_lines_no_space" => {
                    self.vim_join_lines(count, name == "join_lines_no_space", window, cx)
                }
                "paste_after" => self.vim_paste(true, window, cx),
                "paste_before" => self.vim_paste(false, window, cx),
                _ => {}
            },
        }
        let _ = keymap;
    }

    fn vim_finish_insert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(origin) = self.vim.insert_origin.take() else {
            self.vim_insert_exit_move(window, cx);
            return;
        };
        let text = std::mem::take(&mut self.vim.insert_typed);
        match origin {
            InsertOrigin::Start(start) => {
                if !text.is_empty() || matches!(start, "open_below" | "open_above") {
                    self.vim.last_change = Some(Repeat::Insert { start, text });
                }
            }
            InsertOrigin::Change(base) => {
                self.vim.last_change = Some(Repeat::ChangeInsert { base, text });
            }
        }
        self.vim_insert_exit_move(window, cx);
    }

    fn vim_insert_exit_move(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.vim_reset_pending();
        self.break_undo_group();
        let cursor = self.cursor_offset();
        let line_start = self.line_start_for(cursor);
        let target = if cursor > line_start {
            self.previous_boundary(cursor).max(line_start)
        } else {
            cursor
        };
        self.selected_range = target..target;
        self.selection_reversed = false;
        self.vim.mode = VimMode::Normal;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.emit(TextEditorEvent::ModeChanged);
        cx.notify();
    }

    fn vim_input_char(&mut self, ch: char, window: &mut Window, cx: &mut Context<Self>) {
        let Some(keymap) = self.vim_keymap.clone() else {
            return;
        };
        if matches!(self.vim.mode, VimMode::Insert | VimMode::Replace) {
            return;
        }
        if let Some(prompt) = self.vim.search_prompt.as_mut() {
            prompt.input.push(ch);
            cx.emit(TextEditorEvent::ModeChanged);
            cx.notify();
            return;
        }
        if self.vim.awaiting_register {
            self.vim.awaiting_register = false;
            self.vim.pending_register = Some(ch);
            cx.notify();
            return;
        }
        if let Some(around) = self.vim.awaiting_object.take() {
            self.vim_apply_object_char(around, ch, window, cx);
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
        if (self.vim.operator.is_some()
            || matches!(self.vim.mode, VimMode::Visual | VimMode::VisualLine))
            && self.vim.pending.is_empty()
        {
            if keymap.insert.first() == Some(&ch) {
                self.vim.awaiting_object = Some(false);
                return;
            }
            if keymap.append.first() == Some(&ch) {
                self.vim.awaiting_object = Some(true);
                return;
            }
        }
        self.vim.pending.push(ch);
        let candidate = self.vim.pending.clone();
        let visual = matches!(self.vim.mode, VimMode::Visual | VimMode::VisualLine);
        match resolve_command(&keymap, &candidate, visual) {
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
        keymap: &VimKeymap,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if name == "register_prefix" {
            self.vim.awaiting_register = true;
            return;
        }
        if name == "repeat_change" {
            self.vim_repeat_last(window, cx);
            return;
        }
        if matches!(name, "search_forward" | "search_backward") {
            self.vim.search_prompt = Some(SearchPrompt {
                forward: name == "search_forward",
                input: String::new(),
            });
            self.vim.count = None;
            self.vim.pending.clear();
            cx.emit(TextEditorEvent::ModeChanged);
            cx.notify();
            return;
        }
        if matches!(name, "search_next" | "search_prev") {
            let Some((query, forward)) = self.vim.last_search.clone() else {
                window.play_system_bell();
                return;
            };
            let count = self.vim.count.take().unwrap_or(1).max(1);
            let direction = if name == "search_prev" {
                !forward
            } else {
                forward
            };
            for _ in 0..count {
                self.vim_search(direction, &query, window, cx);
            }
            return;
        }
        if matches!(name, "search_word_forward" | "search_word_backward") {
            let forward = name == "search_word_forward";
            self.vim.count = None;
            if let Some(ObjectRange::Chars(start, end)) =
                self.text_object_range(self.cursor_offset(), false, 'w')
            {
                let word = self.content[start..end].to_string();
                if !word.trim().is_empty() {
                    self.vim.last_search = Some((word.clone(), forward));
                    let origin = if forward { end } else { start };
                    self.vim_search_from(forward, &word, origin, true, window, cx);
                }
            } else {
                window.play_system_bell();
            }
            return;
        }
        if matches!(self.vim.mode, VimMode::Visual | VimMode::VisualLine) {
            self.vim_execute_visual(name, window, cx);
            return;
        }
        if let Some(operator) = self.vim.operator {
            self.vim_execute_operator(operator, name, window, cx);
            return;
        }
        if is_operator(name) {
            self.vim.operator = Some(name);
            self.vim.op_count = self.vim.count.take();
            self.vim.pending.clear();
            cx.notify();
            return;
        }
        let explicit_count = self.vim.count.take().map(|c| c.max(1));
        let count = explicit_count.unwrap_or(1);
        self.vim.pending.clear();
        match name {
            _ if is_motion(name) => {
                if motion_needs_char(name) {
                    self.vim.count = explicit_count;
                    self.vim.awaiting_char = Some(name);
                    return;
                }
                let from = self.cursor_offset();
                if let Some(motion) =
                    self.vim_motion(from, name, count, None, false, explicit_count)
                {
                    self.vim_apply_motion(motion, window, cx);
                }
            }
            "insert" | "append" | "insert_line_start" | "append_line_end" | "open_below"
            | "open_above" => {
                self.vim.insert_origin = Some(InsertOrigin::Start(name));
                self.vim.insert_typed.clear();
                self.vim_execute_insert_start(name, window, cx);
            }
            "replace_mode" => {
                self.vim.insert_origin = None;
                self.vim.insert_typed.clear();
                self.break_undo_group();
                self.vim.mode = VimMode::Replace;
                cx.emit(TextEditorEvent::ModeChanged);
                cx.notify();
            }
            "delete_char" => {
                self.vim_delete_chars(count, true, window, cx);
                self.vim.last_change = Some(Repeat::Simple {
                    name: "delete_char",
                    count,
                    target: None,
                });
            }
            "delete_char_back" => {
                self.vim_delete_chars(count, false, window, cx);
                self.vim.last_change = Some(Repeat::Simple {
                    name: "delete_char_back",
                    count,
                    target: None,
                });
            }
            "undo" => {
                self.perform_undo(window, cx);
            }
            "replace_char" => {
                self.vim.count = Some(count);
                self.vim.awaiting_char = Some("replace_char");
            }
            "join_lines" => {
                self.vim_join_lines(count, false, window, cx);
                self.vim.last_change = Some(Repeat::Simple {
                    name: "join_lines",
                    count,
                    target: None,
                });
            }
            "join_lines_no_space" => {
                self.vim_join_lines(count, true, window, cx);
                self.vim.last_change = Some(Repeat::Simple {
                    name: "join_lines_no_space",
                    count,
                    target: None,
                });
            }
            "find_next" | "find_prev" | "till_next" | "till_prev" => {
                self.vim.count = Some(count);
                self.vim.awaiting_char = Some(name);
            }
            "paste_after" => {
                self.vim_paste(true, window, cx);
                self.vim.last_change = Some(Repeat::Simple {
                    name: "paste_after",
                    count: 1,
                    target: None,
                });
            }
            "paste_before" => {
                self.vim_paste(false, window, cx);
                self.vim.last_change = Some(Repeat::Simple {
                    name: "paste_before",
                    count: 1,
                    target: None,
                });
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
            "delete_to_end" => {
                if let Some(motion) =
                    self.vim_motion(self.cursor_offset(), "line_end", count, None, true, None)
                {
                    self.vim_record_operator_motion("delete", "line_end", count, None);
                    self.vim_apply_operator("delete", motion, window, cx);
                }
            }
            "change_to_end" => {
                if let Some(motion) =
                    self.vim_motion(self.cursor_offset(), "line_end", count, None, true, None)
                {
                    self.vim_record_operator_motion("change", "line_end", count, None);
                    self.vim_apply_operator("change", motion, window, cx);
                }
            }
            "yank_line" => {
                let line = self.line_index_at(self.cursor_offset());
                self.vim_apply_line_range("yank", line, line + count - 1, window, cx);
            }
            "change_line" => {
                self.vim_record_operator_line("change", count);
                self.vim_apply_linewise("change", count, window, cx);
            }
            "substitute_char" => {
                let cursor = self.cursor_offset();
                let line_end = self.line_end_for(cursor);
                let end = if cursor < line_end {
                    self.next_boundary(cursor).min(line_end)
                } else {
                    cursor
                };
                self.vim_record_operator_motion("change", "move_right", 1, None);
                self.vim_apply_text_range("change", cursor, end, window, cx);
            }
            "toggle_case" => {
                self.vim_toggle_case(count, window, cx);
                self.vim.last_change = Some(Repeat::Simple {
                    name: "toggle_case",
                    count,
                    target: None,
                });
            }
            "reselect_visual" => {
                if let Some((range, mode)) = self.vim.last_visual.clone() {
                    let len = self.content.len();
                    let start = range.start.min(len);
                    let end = range.end.min(len).max(start);
                    self.selected_range = start..end;
                    self.selection_reversed = false;
                    self.vim.visual_anchor = start;
                    self.vim.visual_cursor = end;
                    self.vim_reset_pending();
                    self.set_mode(mode, cx);
                    window.notify_text_selection_changed(&self.focus_handle);
                    cx.notify();
                }
            }
            _ => {}
        }
        let _ = keymap;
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
        if let Some(prompt) = self.vim.search_prompt.as_mut() {
            prompt.input.pop();
            cx.emit(TextEditorEvent::ModeChanged);
            cx.notify();
            return;
        }
        match self.vim_mode() {
            VimMode::Insert | VimMode::Replace => {
                if self.selected_range.is_empty() {
                    let prev = self.previous_boundary(self.cursor_offset());
                    if self.cursor_offset() == prev {
                        window.play_system_bell();
                        return;
                    }
                    self.select_to(prev, window, cx);
                }
                if self.vim.mode == VimMode::Insert && self.vim.insert_origin.is_some() {
                    self.vim.insert_typed.pop();
                }
                self.replace_text_in_range(None, "", window, cx);
            }
            mode => {
                let motion =
                    self.vim_motion(self.cursor_offset(), "move_left", 1, None, false, None);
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
        if let Some(prompt) = self.vim.search_prompt.as_mut() {
            prompt.input.clear();
            cx.emit(TextEditorEvent::ModeChanged);
            cx.notify();
            return;
        }
        match self.vim_mode() {
            VimMode::Insert | VimMode::Replace => {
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
        if matches!(self.vim_mode(), VimMode::Insert | VimMode::Replace) {
            return;
        }
        let from = if self.vim_mode() == VimMode::VisualLine {
            self.vim.visual_cursor
        } else {
            self.cursor_offset()
        };
        if let Some(motion) = self.vim_motion(from, name, 1, None, false, None) {
            self.vim_apply_motion(motion, window, cx);
        }
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        match self.vim_mode() {
            VimMode::Insert | VimMode::Replace => {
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
            VimMode::Insert | VimMode::Replace => {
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
            VimMode::Insert | VimMode::Replace => self.move_vertical(-1, false, window, cx),
            _ => self.arrow_motion("move_up", window, cx),
        }
    }

    fn down(&mut self, _: &Down, window: &mut Window, cx: &mut Context<Self>) {
        match self.vim_mode() {
            VimMode::Insert | VimMode::Replace => self.move_vertical(1, false, window, cx),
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
        if !matches!(self.vim_mode(), VimMode::Insert | VimMode::Replace) {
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
        if !matches!(self.vim_mode(), VimMode::Insert | VimMode::Replace) {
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
        if self.vim.search_prompt.is_some() {
            self.vim_finish_search_prompt(window, cx);
            return;
        }
        let vim_mode = self.vim_mode();
        if self.mode == TextMode::SingleLine {
            match vim_mode {
                VimMode::Insert | VimMode::Normal | VimMode::Replace => {
                    cx.emit(TextEditorEvent::Submitted)
                }
                _ => {}
            }
            return;
        }
        match vim_mode {
            VimMode::Insert | VimMode::Replace => {
                self.replace_text_in_range(None, "\n", window, cx)
            }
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
        if self.vim.search_prompt.is_some() {
            self.vim.search_prompt = None;
            self.vim_reset_pending();
            cx.emit(TextEditorEvent::ModeChanged);
            cx.notify();
            return;
        }
        if self.vim_keymap.is_none() {
            cx.emit(TextEditorEvent::Cancelled);
            return;
        }
        match self.vim.mode {
            VimMode::Insert | VimMode::Replace => {
                self.vim_finish_insert(window, cx);
            }
            VimMode::Visual | VimMode::VisualLine => {
                self.vim_exit_visual(window, cx);
            }
            VimMode::Normal => {
                self.vim_reset_pending();
                self.vim.pending_register = None;
                cx.notify();
            }
        }
    }

    fn delete_word_back(
        &mut self,
        _: &DeleteWordBack,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cursor = self.cursor_offset();
        if cursor == 0 {
            window.play_system_bell();
            return;
        }
        let start = self.word_back(cursor, 1);
        if start < cursor {
            self.apply_edit(start..cursor, "", window, cx);
            if self.vim.mode == VimMode::Insert && self.vim.insert_origin.is_some() {
                let keep = self.vim.insert_typed.trim_end().len();
                self.vim.insert_typed.truncate(keep);
            }
        }
    }

    fn delete_to_line_start(
        &mut self,
        _: &DeleteToLineStart,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(self.vim_mode(), VimMode::Insert | VimMode::Replace) {
            return;
        }
        let cursor = self.cursor_offset();
        let line_start = self.line_start_for(cursor);
        if line_start < cursor {
            self.apply_edit(line_start..cursor, "", window, cx);
            if self.vim.mode == VimMode::Insert && self.vim.insert_origin.is_some() {
                self.vim.insert_typed.clear();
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
        if self.vim_keymap.is_some() && !matches!(self.vim.mode, VimMode::Insert | VimMode::Replace)
        {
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
        if self.vim_keymap.is_some() && !matches!(self.vim.mode, VimMode::Insert | VimMode::Replace)
        {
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

    fn vim_replace_at_cursor(&mut self, ch: char, window: &mut Window, cx: &mut Context<Self>) {
        let cursor = self.cursor_offset();
        let line_end = self.line_end_for(cursor);
        let replacement = ch.to_string();
        if cursor < line_end && self.char_at(cursor) != Some('\n') {
            let end = self.next_boundary(cursor).min(line_end);
            self.replace_in_range(cursor..end, &replacement, cx);
        } else {
            self.replace_in_range(cursor..cursor, &replacement, cx);
        }
        window.notify_text_input_changed(&self.focus_handle);
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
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
            && self.vim.mode == VimMode::Replace
            && self.marked_range.is_none()
        {
            for ch in new_text.chars() {
                self.vim_replace_at_cursor(ch, window, cx);
            }
            return;
        }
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
        if self.vim_keymap.is_some()
            && self.vim.mode == VimMode::Insert
            && self.vim.insert_origin.is_some()
            && !new_text.is_empty()
        {
            self.vim.insert_typed.push_str(new_text);
        }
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
        if self.vim_keymap.is_some() && !matches!(self.vim.mode, VimMode::Insert | VimMode::Replace)
        {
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
        let runs = if is_placeholder {
            vec![TextRun {
                len: text.len(),
                font: style.font(),
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            }]
        } else {
            crate::markdown::highlight_markdown(&text, &style, palette)
        };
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
        let placeholder = editor.content.is_empty();
        let text: SharedString = if placeholder {
            editor.placeholder.clone()
        } else {
            editor.content.clone()
        };
        let multiline = editor.mode == TextMode::MultiLine;
        let line_height = window.line_height();
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let layout_id =
            window.request_measured_layout(style, move |known, available, window, cx| {
                let width = known.width.unwrap_or(match available.width {
                    AvailableSpace::Definite(width) => width,
                    _ => px(600.),
                });
                let text_style = window.text_style();
                let font_size = text_style.font_size.to_pixels(window.rem_size());
                let runs = if placeholder {
                    vec![TextRun {
                        len: text.len(),
                        font: text_style.font(),
                        color: text_style.color,
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    }]
                } else {
                    let palette = theme::current(cx);
                    crate::markdown::highlight_markdown(&text, &text_style, &palette)
                };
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
            .flex()
            .flex_col()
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
            .on_action(cx.listener(Self::delete_word_back))
            .on_action(cx.listener(Self::delete_to_line_start))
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
            (true, VimMode::Insert | VimMode::Replace) => "VimInsert",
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
                    .track_focus(&self.focus_handle)
                    .flex()
                    .flex_col()
                    .w_full()
                    .child(TextElement {
                        editor: cx.entity(),
                    }),
            )
    }
}

#[cfg(test)]
mod vim_tests {
    use super::*;
    use gpui::VisualTestContext;

    fn make_editor<'a>(
        cx: &'a mut gpui::TestAppContext,
        body: &str,
    ) -> (Entity<TextEditor>, &'a mut VisualTestContext) {
        let (editor, cx) = cx.add_window_view(|_, cx| {
            TextEditor::new(
                TextMode::MultiLine,
                "",
                "vim-test-editor",
                Some(VimKeymap::default()),
                cx,
            )
        });
        editor.update_in(cx, |editor, window, cx| {
            editor.set_content(body.to_string(), window, cx)
        });
        (editor, cx)
    }

    fn keys(editor: &Entity<TextEditor>, cx: &mut VisualTestContext, keys: &str) {
        editor.update_in(cx, |editor, window, cx| {
            for ch in keys.chars() {
                match ch {
                    '\u{1b}' | '\u{3}' => editor.escape(&Escape, window, cx),
                    '\n' => editor.enter(&Enter, window, cx),
                    '\u{8}' => editor.backspace(&Backspace, window, cx),
                    '\u{7f}' => editor.delete(&Delete, window, cx),
                    '\u{17}' => editor.delete_word_back(&DeleteWordBack, window, cx),
                    '\u{15}' => editor.delete_to_line_start(&DeleteToLineStart, window, cx),
                    other => editor.replace_text_in_range(None, &other.to_string(), window, cx),
                }
            }
        });
    }

    fn text(editor: &Entity<TextEditor>, cx: &mut VisualTestContext) -> String {
        editor.read_with(cx, |editor, _| editor.content().to_string())
    }

    #[test]
    fn change_word_and_dot_repeat() {
        let mut app = gpui::TestAppContext::single();
        let (editor, cx) = make_editor(&mut app, "alpha beta gamma\nsecond");
        keys(&editor, cx, "ciwX\u{1b}w.");
        assert_eq!(text(&editor, cx), "X X gamma\nsecond");
    }

    #[test]
    fn open_lines_below_and_above() {
        let mut app = gpui::TestAppContext::single();
        let (editor, cx) = make_editor(&mut app, "one\ntwo");
        keys(&editor, cx, "onew\u{1b}");
        assert_eq!(text(&editor, cx), "one\nnew\ntwo");
        keys(&editor, cx, "ggOtop\u{1b}");
        assert_eq!(text(&editor, cx), "top\none\nnew\ntwo");

        let (editor, cx) = make_editor(&mut app, "abcd");
        keys(&editor, cx, "vlo\u{1b}");
        assert_eq!(text(&editor, cx), "abcd");
    }

    #[test]
    fn text_objects_quotes_brackets_words() {
        let mut app = gpui::TestAppContext::single();
        let (editor, cx) = make_editor(&mut app, "say \"hello\" world");
        keys(&editor, cx, "f\"ci\"Y\u{1b}");
        assert_eq!(text(&editor, cx), "say \"Y\" world");
        keys(&editor, cx, "u");
        assert_eq!(text(&editor, cx), "say \"hello\" world");

        let (editor, cx) = make_editor(&mut app, "fn(a, b) end");
        keys(&editor, cx, "f(di(");
        assert_eq!(text(&editor, cx), "fn() end");
        keys(&editor, cx, "u");
        assert_eq!(text(&editor, cx), "fn(a, b) end");
        keys(&editor, cx, "da(");
        assert_eq!(text(&editor, cx), "fn end");

        let (editor, cx) = make_editor(&mut app, "one two three");
        keys(&editor, cx, "daw");
        assert_eq!(text(&editor, cx), "two three");
        keys(&editor, cx, "u");
        keys(&editor, cx, "wdiw");
        assert_eq!(text(&editor, cx), "one  three");
    }

    #[test]
    fn operators_and_dot_repeat() {
        let mut app = gpui::TestAppContext::single();
        let (editor, cx) = make_editor(&mut app, "one two three\nfour five");
        keys(&editor, cx, "Cfirst\u{1b}");
        assert_eq!(text(&editor, cx), "first\nfour five");
        keys(&editor, cx, "j0.");
        assert_eq!(text(&editor, cx), "first\nfirst");

        let (editor, cx) = make_editor(&mut app, "one\n\ntwo");
        keys(&editor, cx, "ggSnew\u{1b}");
        assert_eq!(text(&editor, cx), "new\n\ntwo");
        keys(&editor, cx, "j.");
        assert_eq!(text(&editor, cx), "new\nnew\ntwo");

        let (editor, cx) = make_editor(&mut app, "abc");
        keys(&editor, cx, "x.");
        assert_eq!(text(&editor, cx), "c");
        keys(&editor, cx, "rZ");
        assert_eq!(text(&editor, cx), "Z");
        keys(&editor, cx, "gg~");
        assert_eq!(text(&editor, cx), "z");
    }

    #[test]
    fn visual_mode_operations() {
        let mut app = gpui::TestAppContext::single();
        let (editor, cx) = make_editor(&mut app, "hello world\nsecond");
        keys(&editor, cx, "viw~");
        assert_eq!(text(&editor, cx), "HELLO world\nsecond");
        keys(&editor, cx, "u");
        keys(&editor, cx, "Vj>");
        assert_eq!(text(&editor, cx), "    hello world\n    second");
        keys(&editor, cx, "u");
        keys(&editor, cx, "ggVjy");
        assert_eq!(text(&editor, cx), "hello world\nsecond");
        keys(&editor, cx, "Gp");
        assert_eq!(text(&editor, cx).lines().count(), 4);
    }

    #[test]
    fn search_and_repeat() {
        let mut app = gpui::TestAppContext::single();
        let (editor, cx) = make_editor(&mut app, "alpha beta gamma");
        keys(&editor, cx, "/beta\nx");
        assert_eq!(text(&editor, cx), "alpha eta gamma");
        keys(&editor, cx, "u?alpha\nx");
        assert_eq!(text(&editor, cx), "lpha beta gamma");

        let (editor, cx) = make_editor(&mut app, "foo bar foo");
        keys(&editor, cx, "*x");
        assert_eq!(text(&editor, cx), "foo bar oo");
        keys(&editor, cx, "u#x");
        assert_eq!(text(&editor, cx), "oo bar foo");
    }

    #[test]
    fn registers_replace_mode_and_indent() {
        let mut app = gpui::TestAppContext::single();
        let (editor, cx) = make_editor(&mut app, "line one\nline two");
        keys(&editor, cx, "\"ayyG\"ap");
        assert_eq!(text(&editor, cx), "line one\nline two\nline one");

        let (editor, cx) = make_editor(&mut app, "abcdef");
        keys(&editor, cx, "RXYZ\u{1b}");
        assert_eq!(text(&editor, cx), "XYZdef");

        let (editor, cx) = make_editor(&mut app, "a\nb");
        keys(&editor, cx, ">>j>>");
        assert_eq!(text(&editor, cx), "    a\n    b");
        keys(&editor, cx, "<<");
        assert_eq!(text(&editor, cx), "    a\nb");
    }

    #[test]
    fn insert_controls_and_motions() {
        let mut app = gpui::TestAppContext::single();
        let (editor, cx) = make_editor(&mut app, "hello world");
        keys(&editor, cx, "A\u{17}\u{1b}");
        assert_eq!(text(&editor, cx), "hello ");
        keys(&editor, cx, "A\u{15}\u{1b}");
        assert_eq!(text(&editor, cx), "");

        let (editor, cx) = make_editor(&mut app, "f(a, b)");
        keys(&editor, cx, "%x");
        assert_eq!(text(&editor, cx), "f(a, b");
        keys(&editor, cx, "u0f(x");
        assert_eq!(text(&editor, cx), "fa, b)");

        let (editor, cx) = make_editor(&mut app, "t1 t2 t3");
        keys(&editor, cx, "ft;x");
        assert_eq!(text(&editor, cx), "t1 t2 3");
        keys(&editor, cx, ",x");
        assert_eq!(text(&editor, cx), "t1 2 3");

        let (editor, cx) = make_editor(&mut app, "one two\nthree four");
        keys(&editor, cx, "$x");
        assert_eq!(text(&editor, cx), "one tw\nthree four");
        keys(&editor, cx, "u2Gx");
        assert_eq!(text(&editor, cx), "one two\nhree four");
    }
}
