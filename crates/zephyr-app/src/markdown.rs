use gpui::{
    AnyElement, FontStyle, FontWeight, HighlightStyle, IntoElement, ParentElement, SharedString,
    StrikethroughStyle, Styled, StyledText, UnderlineStyle, div, px,
};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::theme::Palette;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct SpanStyle {
    bold: bool,
    italic: bool,
    strikethrough: bool,
    code: bool,
    link: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Span {
    text: String,
    style: SpanStyle,
}

#[derive(Clone, Debug, PartialEq)]
struct ListItem {
    task: Option<bool>,
    blocks: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::enum_variant_names)]
enum Block {
    Heading {
        level: u8,
        spans: Vec<Span>,
    },
    Paragraph(Vec<Span>),
    CodeBlock {
        language: Option<String>,
        code: String,
    },
    List {
        ordered: bool,
        start: u64,
        items: Vec<ListItem>,
    },
    BlockQuote(Vec<Block>),
    Rule,
    Table {
        headers: Vec<Vec<Span>>,
        rows: Vec<Vec<Vec<Span>>>,
        alignments: Vec<Alignment>,
    },
    Html(String),
}

struct TableState {
    alignments: Vec<Alignment>,
    headers: Vec<Vec<Span>>,
    rows: Vec<Vec<Vec<Span>>>,
    in_head: bool,
    current_row: Vec<Vec<Span>>,
    current_cell: Vec<Span>,
}

enum Frame {
    Blocks(Vec<Block>),
    Item {
        task: Option<bool>,
        blocks: Vec<Block>,
    },
    List {
        ordered: bool,
        start: u64,
        items: Vec<ListItem>,
    },
    Quote(Vec<Block>),
    Paragraph(Vec<Span>),
    Heading {
        level: u8,
        spans: Vec<Span>,
    },
    CodeBlock {
        language: Option<String>,
        code: String,
    },
    Table(TableState),
    Html(String),
}

fn parse(markdown: &str) -> Vec<Block> {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    let parser = Parser::new_ext(markdown, options);

    let mut frames = vec![Frame::Blocks(Vec::new())];
    let mut style = SpanStyle::default();
    let mut style_stack: Vec<SpanStyle> = Vec::new();
    let mut image_alt: Option<String> = None;

    fn push_span(frames: &mut [Frame], span: Span) {
        match frames.last_mut() {
            Some(Frame::Paragraph(spans)) | Some(Frame::Heading { spans, .. }) => spans.push(span),
            Some(Frame::Table(table)) => table.current_cell.push(span),
            Some(Frame::Blocks(blocks))
            | Some(Frame::Item { blocks, .. })
            | Some(Frame::Quote(blocks)) => match blocks.last_mut() {
                Some(Block::Paragraph(spans)) => spans.push(span),
                _ => blocks.push(Block::Paragraph(vec![span])),
            },
            _ => {}
        }
    }

    fn push_block(frames: &mut [Frame], block: Block) {
        match frames.last_mut() {
            Some(Frame::Blocks(blocks))
            | Some(Frame::Item { blocks, .. })
            | Some(Frame::Quote(blocks)) => blocks.push(block),
            _ => {}
        }
    }

    for event in parser {
        match event {
            Event::Start(tag) => match tag {
                Tag::Paragraph => frames.push(Frame::Paragraph(Vec::new())),
                Tag::Heading { level, .. } => frames.push(Frame::Heading {
                    level: heading_level(level),
                    spans: Vec::new(),
                }),
                Tag::CodeBlock(kind) => {
                    let language = match kind {
                        CodeBlockKind::Fenced(language) if !language.is_empty() => {
                            Some(language.to_string())
                        }
                        _ => None,
                    };
                    frames.push(Frame::CodeBlock {
                        language,
                        code: String::new(),
                    });
                }
                Tag::List(start) => frames.push(Frame::List {
                    ordered: start.is_some(),
                    start: start.unwrap_or(1),
                    items: Vec::new(),
                }),
                Tag::Item => frames.push(Frame::Item {
                    task: None,
                    blocks: Vec::new(),
                }),
                Tag::BlockQuote(_) => frames.push(Frame::Quote(Vec::new())),
                Tag::Table(alignments) => frames.push(Frame::Table(TableState {
                    alignments,
                    headers: Vec::new(),
                    rows: Vec::new(),
                    in_head: false,
                    current_row: Vec::new(),
                    current_cell: Vec::new(),
                })),
                Tag::TableHead => {
                    if let Some(Frame::Table(table)) = frames.last_mut() {
                        table.in_head = true;
                        table.current_row = Vec::new();
                    }
                }
                Tag::TableRow => {
                    if let Some(Frame::Table(table)) = frames.last_mut() {
                        table.current_row = Vec::new();
                    }
                }
                Tag::TableCell => {
                    if let Some(Frame::Table(table)) = frames.last_mut() {
                        table.current_cell = Vec::new();
                    }
                }
                Tag::HtmlBlock => frames.push(Frame::Html(String::new())),
                Tag::Strong => {
                    style_stack.push(style);
                    style.bold = true;
                }
                Tag::Emphasis => {
                    style_stack.push(style);
                    style.italic = true;
                }
                Tag::Strikethrough => {
                    style_stack.push(style);
                    style.strikethrough = true;
                }
                Tag::Link { .. } => {
                    style_stack.push(style);
                    style.link = true;
                }
                Tag::Image { .. } => {
                    style_stack.push(style);
                    image_alt = Some(String::new());
                }
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Paragraph => {
                    let frame = frames.pop().expect("paragraph frame");
                    if let Frame::Paragraph(spans) = frame {
                        push_block(&mut frames, Block::Paragraph(spans));
                    }
                }
                TagEnd::Heading(_) => {
                    let frame = frames.pop().expect("heading frame");
                    if let Frame::Heading { level, spans } = frame {
                        push_block(&mut frames, Block::Heading { level, spans });
                    }
                }
                TagEnd::CodeBlock => {
                    let frame = frames.pop().expect("code block frame");
                    if let Frame::CodeBlock { language, code } = frame {
                        push_block(&mut frames, Block::CodeBlock { language, code });
                    }
                }
                TagEnd::List(_) => {
                    let frame = frames.pop().expect("list frame");
                    if let Frame::List {
                        ordered,
                        start,
                        items,
                    } = frame
                    {
                        push_block(
                            &mut frames,
                            Block::List {
                                ordered,
                                start,
                                items,
                            },
                        );
                    }
                }
                TagEnd::Item => {
                    let frame = frames.pop().expect("item frame");
                    if let Frame::Item { task, blocks } = frame
                        && let Some(Frame::List { items, .. }) = frames.last_mut()
                    {
                        items.push(ListItem { task, blocks });
                    }
                }
                TagEnd::BlockQuote(_) => {
                    let frame = frames.pop().expect("quote frame");
                    if let Frame::Quote(blocks) = frame {
                        push_block(&mut frames, Block::BlockQuote(blocks));
                    }
                }
                TagEnd::Table => {
                    let frame = frames.pop().expect("table frame");
                    if let Frame::Table(table) = frame {
                        push_block(
                            &mut frames,
                            Block::Table {
                                headers: table.headers,
                                rows: table.rows,
                                alignments: table.alignments,
                            },
                        );
                    }
                }
                TagEnd::TableHead => {
                    if let Some(Frame::Table(table)) = frames.last_mut() {
                        table.headers = std::mem::take(&mut table.current_row);
                        table.in_head = false;
                    }
                }
                TagEnd::TableRow => {
                    if let Some(Frame::Table(table)) = frames.last_mut() {
                        let row = std::mem::take(&mut table.current_row);
                        if table.in_head {
                            table.headers = row;
                        } else {
                            table.rows.push(row);
                        }
                    }
                }
                TagEnd::TableCell => {
                    if let Some(Frame::Table(table)) = frames.last_mut() {
                        let cell = std::mem::take(&mut table.current_cell);
                        table.current_row.push(cell);
                    }
                }
                TagEnd::HtmlBlock => {
                    let frame = frames.pop().expect("html frame");
                    if let Frame::Html(html) = frame {
                        push_block(&mut frames, Block::Html(html));
                    }
                }
                TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough | TagEnd::Link => {
                    if let Some(previous) = style_stack.pop() {
                        style = previous;
                    }
                }
                TagEnd::Image => {
                    if let Some(previous) = style_stack.pop() {
                        style = previous;
                    }
                    if let Some(alt) = image_alt.take() {
                        let mut image_style = style;
                        image_style.link = true;
                        let label = if alt.trim().is_empty() {
                            "[image]".to_owned()
                        } else {
                            format!("[image: {}]", alt.trim())
                        };
                        push_span(
                            &mut frames,
                            Span {
                                text: label,
                                style: image_style,
                            },
                        );
                    }
                }
                _ => {}
            },
            Event::Text(text) => {
                if let Some(alt) = image_alt.as_mut() {
                    alt.push_str(&text);
                } else if let Some(Frame::CodeBlock { code, .. }) = frames.last_mut() {
                    code.push_str(&text);
                } else if let Some(Frame::Html(html)) = frames.last_mut() {
                    html.push_str(&text);
                } else {
                    push_span(
                        &mut frames,
                        Span {
                            text: text.into_string(),
                            style,
                        },
                    );
                }
            }
            Event::Code(text) => {
                let mut code_style = style;
                code_style.code = true;
                push_span(
                    &mut frames,
                    Span {
                        text: text.into_string(),
                        style: code_style,
                    },
                );
            }
            Event::InlineMath(text) | Event::DisplayMath(text) => {
                let mut code_style = style;
                code_style.code = true;
                push_span(
                    &mut frames,
                    Span {
                        text: text.into_string(),
                        style: code_style,
                    },
                );
            }
            Event::SoftBreak => push_span(
                &mut frames,
                Span {
                    text: " ".to_owned(),
                    style,
                },
            ),
            Event::HardBreak => push_span(
                &mut frames,
                Span {
                    text: "\n".to_owned(),
                    style,
                },
            ),
            Event::Rule => push_block(&mut frames, Block::Rule),
            Event::TaskListMarker(checked) => {
                for frame in frames.iter_mut().rev() {
                    if let Frame::Item { task, .. } = frame {
                        *task = Some(checked);
                        break;
                    }
                }
            }
            Event::FootnoteReference(label) => push_span(
                &mut frames,
                Span {
                    text: format!("[^{label}]"),
                    style,
                },
            ),
            Event::Html(html) | Event::InlineHtml(html) => {
                if let Some(Frame::Html(block)) = frames.last_mut() {
                    block.push_str(&html);
                }
            }
        }
    }

    match frames.pop() {
        Some(Frame::Blocks(blocks)) => blocks,
        _ => Vec::new(),
    }
}

fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn mono_font() -> &'static str {
    if cfg!(target_os = "macos") {
        "Menlo"
    } else if cfg!(target_os = "windows") {
        "Consolas"
    } else {
        "DejaVu Sans Mono"
    }
}

pub fn render_markdown(source: &str, palette: &Palette) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .w_full()
        .text_size(px(15.))
        .line_height(px(26.))
        .text_color(palette.text)
        .child(render_blocks(&parse(source), palette))
        .into_any_element()
}

fn render_blocks(blocks: &[Block], palette: &Palette) -> AnyElement {
    let mut container = div().flex().flex_col().w_full().gap_3();
    for block in blocks {
        container = container.child(render_block(block, palette));
    }
    container.into_any_element()
}

fn inline_element(spans: &[Span], palette: &Palette) -> StyledText {
    let mut text = String::new();
    let mut highlights: Vec<(std::ops::Range<usize>, HighlightStyle)> = Vec::new();
    for span in spans {
        let start = text.len();
        text.push_str(&span.text);
        let end = text.len();
        if start == end {
            continue;
        }
        let style = span.style;
        if style.bold || style.italic || style.strikethrough || style.code || style.link {
            let mut highlight = HighlightStyle::default();
            if style.bold {
                highlight.font_weight = Some(FontWeight::BOLD);
            }
            if style.italic {
                highlight.font_style = Some(FontStyle::Italic);
            }
            if style.strikethrough {
                highlight.strikethrough = Some(StrikethroughStyle {
                    thickness: px(1.),
                    color: None,
                });
            }
            if style.code {
                highlight.background_color = Some(palette.code_bg);
                highlight.color = Some(palette.code_text);
            }
            if style.link {
                highlight.color = Some(palette.link);
                highlight.underline = Some(UnderlineStyle {
                    thickness: px(1.),
                    color: Some(palette.link),
                    wavy: false,
                });
            }
            highlights.push((start..end, highlight));
        }
    }
    StyledText::new(SharedString::from(text)).with_highlights(highlights)
}

fn render_block(block: &Block, palette: &Palette) -> AnyElement {
    match block {
        Block::Heading { level, spans } => {
            let (size, weight) = match level {
                1 => (26., FontWeight::BOLD),
                2 => (21., FontWeight::BOLD),
                3 => (18., FontWeight::SEMIBOLD),
                4 => (16., FontWeight::SEMIBOLD),
                _ => (15., FontWeight::SEMIBOLD),
            };
            div()
                .w_full()
                .text_size(px(size))
                .line_height(px(size + 10.))
                .font_weight(weight)
                .child(inline_element(spans, palette))
                .into_any_element()
        }
        Block::Paragraph(spans) => div()
            .w_full()
            .child(inline_element(spans, palette))
            .into_any_element(),
        Block::CodeBlock { language, code } => {
            let code = code.trim_end_matches('\n');
            let mut container = div()
                .flex()
                .flex_col()
                .w_full()
                .gap_1()
                .rounded_md()
                .bg(palette.code_bg)
                .p_3()
                .font_family(mono_font())
                .text_size(px(13.))
                .line_height(px(20.))
                .text_color(palette.code_text);
            if let Some(language) = language.as_ref() {
                container = container.child(
                    div()
                        .text_size(px(11.))
                        .text_color(palette.muted)
                        .child(language.clone()),
                );
            }
            let lines: Vec<&str> = if code.is_empty() {
                vec![" "]
            } else {
                code.split('\n').collect()
            };
            for line in lines {
                let line = if line.is_empty() { " " } else { line };
                container = container.child(StyledText::new(SharedString::from(line.to_owned())));
            }
            container.into_any_element()
        }
        Block::List {
            ordered,
            start,
            items,
        } => {
            let mut list = div().flex().flex_col().w_full().gap_1();
            for (index, item) in items.iter().enumerate() {
                let marker = match item.task {
                    Some(true) => "☑".to_owned(),
                    Some(false) => "☐".to_owned(),
                    None if *ordered => format!("{}.", *start + index as u64),
                    None => "•".to_owned(),
                };
                list = list.child(
                    div()
                        .flex()
                        .items_start()
                        .gap_2()
                        .w_full()
                        .child(
                            div()
                                .flex_none()
                                .w(px(20.))
                                .text_color(palette.muted)
                                .child(marker),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(render_blocks(&item.blocks, palette)),
                        ),
                );
            }
            list.into_any_element()
        }
        Block::BlockQuote(blocks) => div()
            .w_full()
            .border_l_2()
            .border_color(palette.border)
            .pl_4()
            .text_color(palette.muted)
            .child(render_blocks(blocks, palette))
            .into_any_element(),
        Block::Rule => div()
            .w_full()
            .h(px(1.))
            .bg(palette.border)
            .into_any_element(),
        Block::Table {
            headers,
            rows,
            alignments,
        } => {
            let cell = |spans: &Vec<Span>, alignment: Alignment| {
                let alignment = match alignment {
                    Alignment::Center => gpui::TextAlign::Center,
                    Alignment::Right => gpui::TextAlign::Right,
                    _ => gpui::TextAlign::Left,
                };
                div()
                    .flex_1()
                    .min_w_0()
                    .px_3()
                    .py_2()
                    .text_align(alignment)
                    .child(inline_element(spans, palette))
            };
            let mut table = div()
                .flex()
                .flex_col()
                .w_full()
                .rounded_md()
                .border_1()
                .border_color(palette.border)
                .overflow_hidden();
            if !headers.is_empty() {
                table = table.child(
                    div()
                        .flex()
                        .w_full()
                        .bg(palette.code_bg)
                        .font_weight(FontWeight::SEMIBOLD)
                        .children(headers.iter().enumerate().map(|(ix, spans)| {
                            let alignment = alignments.get(ix).copied().unwrap_or(Alignment::None);
                            cell(spans, alignment)
                        })),
                );
            }
            for row in rows {
                table = table.child(
                    div()
                        .flex()
                        .w_full()
                        .border_t_1()
                        .border_color(palette.border)
                        .children(row.iter().enumerate().map(|(ix, spans)| {
                            let alignment = alignments.get(ix).copied().unwrap_or(Alignment::None);
                            cell(spans, alignment)
                        })),
                );
            }
            table.into_any_element()
        }
        Block::Html(html) => div()
            .w_full()
            .text_color(palette.muted)
            .font_family(mono_font())
            .text_size(px(13.))
            .line_height(px(20.))
            .child(StyledText::new(SharedString::from(
                html.trim_end().to_owned(),
            )))
            .into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_of(spans: &[Span]) -> String {
        spans.iter().map(|span| span.text.as_str()).collect()
    }

    #[test]
    fn parses_headings_and_inline_styles() {
        let blocks = parse("# Title\n\nSome **bold** and *italic* and `code`.");
        assert_eq!(blocks.len(), 2);
        match &blocks[0] {
            Block::Heading { level, spans } => {
                assert_eq!(*level, 1);
                assert_eq!(text_of(spans), "Title");
            }
            other => panic!("unexpected block: {other:?}"),
        }
        match &blocks[1] {
            Block::Paragraph(spans) => {
                assert_eq!(text_of(spans), "Some bold and italic and code.");
                assert!(
                    spans
                        .iter()
                        .any(|span| span.style.bold && span.text == "bold")
                );
                assert!(
                    spans
                        .iter()
                        .any(|span| span.style.italic && span.text == "italic")
                );
                assert!(
                    spans
                        .iter()
                        .any(|span| span.style.code && span.text == "code")
                );
            }
            other => panic!("unexpected block: {other:?}"),
        }
    }

    #[test]
    fn parses_lists_quotes_code_and_tables() {
        let blocks = parse(
            "- one\n- two\n\n1. first\n2. second\n\n> quoted **text**\n\n```rust\nfn main() {}\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |",
        );
        assert_eq!(blocks.len(), 5);
        assert!(matches!(blocks[0], Block::List { ordered: false, .. }));
        assert!(matches!(
            blocks[1],
            Block::List {
                ordered: true,
                start: 1,
                ..
            }
        ));
        assert!(matches!(blocks[2], Block::BlockQuote(_)));
        match &blocks[3] {
            Block::CodeBlock { language, code } => {
                assert_eq!(language.as_deref(), Some("rust"));
                assert_eq!(code, "fn main() {}\n");
            }
            other => panic!("unexpected block: {other:?}"),
        }
        match &blocks[4] {
            Block::Table { headers, rows, .. } => {
                assert_eq!(headers.len(), 2);
                assert_eq!(text_of(&headers[0]), "a");
                assert_eq!(rows.len(), 1);
                assert_eq!(text_of(&rows[0][1]), "2");
            }
            other => panic!("unexpected block: {other:?}"),
        }
    }

    #[test]
    fn parses_links_images_tasks_and_rules() {
        let blocks =
            parse("[zephyr](https://example.com) ![logo](x.png)\n\n- [x] done\n- [ ] todo\n\n---");
        match &blocks[0] {
            Block::Paragraph(spans) => {
                assert!(
                    spans
                        .iter()
                        .any(|span| span.style.link && span.text == "zephyr")
                );
                assert!(spans.iter().any(|span| span.text.contains("[image: logo]")));
            }
            other => panic!("unexpected block: {other:?}"),
        }
        match &blocks[1] {
            Block::List { items, .. } => {
                assert_eq!(items[0].task, Some(true));
                assert_eq!(items[1].task, Some(false));
            }
            other => panic!("unexpected block: {other:?}"),
        }
        assert_eq!(blocks[2], Block::Rule);
    }
}
