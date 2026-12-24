use gpui::{App, Global, Hsla, rgb, rgba};

use crate::config::ThemeOverrides;

#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    pub window: Hsla,
    pub sidebar: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub faint: Hsla,
    pub selected: Hsla,
    pub hover: Hsla,
    pub field: Hsla,
    pub accent: Hsla,
    pub danger: Hsla,
    pub selection: Hsla,
    pub cursor: Hsla,
    pub placeholder: Hsla,
    pub code_bg: Hsla,
    pub code_text: Hsla,
    pub link: Hsla,
    pub on_accent: Hsla,
}

fn color(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn alpha(hex: u32) -> Hsla {
    rgba(hex).into()
}

impl Palette {
    pub fn light() -> Self {
        Self {
            window: color(0xfcfcfa),
            sidebar: color(0xf3f3ef),
            border: color(0xe6e6e1),
            text: color(0x22221f),
            muted: color(0x898980),
            faint: color(0xb5b5ad),
            selected: color(0xe6e8ea),
            hover: color(0xebebe6),
            field: color(0xffffff),
            accent: color(0x2f6fed),
            danger: color(0xc4453c),
            selection: alpha(0x3b6fd430),
            cursor: color(0x2f6fed),
            placeholder: color(0xa6a6a0),
            code_bg: color(0xf1f1ec),
            code_text: color(0xb04a2a),
            link: color(0x2f6fed),
            on_accent: color(0xffffff),
        }
    }

    pub fn dark() -> Self {
        Self {
            window: color(0x1b1b1e),
            sidebar: color(0x151517),
            border: color(0x2c2c31),
            text: color(0xe8e8e3),
            muted: color(0x9b9ba2),
            faint: color(0x63636b),
            selected: color(0x2b2d34),
            hover: color(0x232328),
            field: color(0x202024),
            accent: color(0x6b9bff),
            danger: color(0xff6b60),
            selection: alpha(0x6b9bff40),
            cursor: color(0x6b9bff),
            placeholder: color(0x6a6a72),
            code_bg: color(0x25252b),
            code_text: color(0xe6c07b),
            link: color(0x6b9bff),
            on_accent: color(0x111114),
        }
    }

    pub fn with_overrides(base: &Palette, overrides: &ThemeOverrides) -> Palette {
        let mut palette = base.clone();
        let fields: [(&str, Option<&String>, &mut Hsla); 18] = [
            ("window", overrides.window.as_ref(), &mut palette.window),
            ("sidebar", overrides.sidebar.as_ref(), &mut palette.sidebar),
            ("border", overrides.border.as_ref(), &mut palette.border),
            ("text", overrides.text.as_ref(), &mut palette.text),
            ("muted", overrides.muted.as_ref(), &mut palette.muted),
            ("faint", overrides.faint.as_ref(), &mut palette.faint),
            (
                "selected",
                overrides.selected.as_ref(),
                &mut palette.selected,
            ),
            ("hover", overrides.hover.as_ref(), &mut palette.hover),
            ("field", overrides.field.as_ref(), &mut palette.field),
            ("accent", overrides.accent.as_ref(), &mut palette.accent),
            ("danger", overrides.danger.as_ref(), &mut palette.danger),
            (
                "selection",
                overrides.selection.as_ref(),
                &mut palette.selection,
            ),
            ("cursor", overrides.cursor.as_ref(), &mut palette.cursor),
            (
                "placeholder",
                overrides.placeholder.as_ref(),
                &mut palette.placeholder,
            ),
            ("code_bg", overrides.code_bg.as_ref(), &mut palette.code_bg),
            (
                "code_text",
                overrides.code_text.as_ref(),
                &mut palette.code_text,
            ),
            ("link", overrides.link.as_ref(), &mut palette.link),
            (
                "on_accent",
                overrides.on_accent.as_ref(),
                &mut palette.on_accent,
            ),
        ];
        for (name, value, slot) in fields {
            let Some(value) = value else {
                continue;
            };
            match parse_color(value) {
                Some(color) => *slot = color,
                None => eprintln!("zephyr: invalid color {value:?} for theme field {name:?}"),
            }
        }
        palette
    }
}

pub fn parse_color(value: &str) -> Option<Hsla> {
    let hex = value.trim().trim_start_matches('#');
    let number = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some(color(number)),
        8 => Some(alpha(number)),
        _ => None,
    }
}

#[derive(Clone)]
pub struct ThemeState {
    pub palette: Palette,
}

impl Global for ThemeState {}

pub fn current(cx: &App) -> Palette {
    cx.try_global::<ThemeState>()
        .map(|state| state.palette.clone())
        .unwrap_or_else(Palette::light)
}
