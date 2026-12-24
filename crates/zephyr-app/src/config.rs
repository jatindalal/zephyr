use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;
use zephyr_core::default_config_path;

use crate::theme::Palette;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewMode {
    #[default]
    Editor,
    Split,
    Preview,
}

impl ViewMode {
    pub fn next(self) -> Self {
        match self {
            ViewMode::Editor => ViewMode::Split,
            ViewMode::Split => ViewMode::Preview,
            ViewMode::Preview => ViewMode::Editor,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ViewMode::Editor => "Edit",
            ViewMode::Split => "Split",
            ViewMode::Preview => "Preview",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Config {
    pub theme: String,
    pub view: ViewMode,
    pub vim: VimConfig,
    pub keys: KeysConfig,
    pub themes: BTreeMap<String, ThemeOverrides>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: "light".to_owned(),
            view: ViewMode::Editor,
            vim: VimConfig::default(),
            keys: KeysConfig::default(),
            themes: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct VimConfig {
    pub enabled: bool,
    pub keys: BTreeMap<String, String>,
}

impl Default for VimConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            keys: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct KeysConfig {
    pub new_note: String,
    pub focus_search: String,
    pub focus_list: String,
    pub focus_editor: String,
    pub cycle_view: String,
    pub cycle_theme: String,
    pub undo: String,
    pub redo: String,
    pub list_down: String,
    pub list_up: String,
    pub list_top: String,
    pub list_bottom: String,
    pub list_open: String,
    pub list_search: String,
    pub list_new: String,
    pub list_delete: String,
    pub list_back: String,
}

impl Default for KeysConfig {
    fn default() -> Self {
        Self {
            new_note: "secondary-n".to_owned(),
            focus_search: "secondary-f".to_owned(),
            focus_list: "ctrl-h".to_owned(),
            focus_editor: "ctrl-l".to_owned(),
            cycle_view: "secondary-e".to_owned(),
            cycle_theme: "secondary-shift-t".to_owned(),
            undo: "secondary-z".to_owned(),
            redo: "secondary-shift-z".to_owned(),
            list_down: "j".to_owned(),
            list_up: "k".to_owned(),
            list_top: "g g".to_owned(),
            list_bottom: "G".to_owned(),
            list_open: "enter".to_owned(),
            list_search: "/".to_owned(),
            list_new: "o".to_owned(),
            list_delete: "d d".to_owned(),
            list_back: "h".to_owned(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ThemeOverrides {
    pub window: Option<String>,
    pub sidebar: Option<String>,
    pub border: Option<String>,
    pub text: Option<String>,
    pub muted: Option<String>,
    pub faint: Option<String>,
    pub selected: Option<String>,
    pub hover: Option<String>,
    pub field: Option<String>,
    pub accent: Option<String>,
    pub danger: Option<String>,
    pub selection: Option<String>,
    pub cursor: Option<String>,
    pub placeholder: Option<String>,
    pub code_bg: Option<String>,
    pub code_text: Option<String>,
    pub link: Option<String>,
    pub on_accent: Option<String>,
}

impl Config {
    pub fn load_default() -> Self {
        Self::load(&default_config_path())
    }

    pub fn load(path: &Path) -> Self {
        let source = match std::fs::read_to_string(path) {
            Ok(source) => source,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Self::default();
            }
            Err(error) => {
                eprintln!("zephyr: could not read config {}: {error}", path.display());
                return Self::default();
            }
        };
        match toml::from_str(&source) {
            Ok(config) => config,
            Err(error) => {
                eprintln!(
                    "zephyr: invalid config {}: {error}; using defaults",
                    path.display()
                );
                Self::default()
            }
        }
    }

    /// Built-in light and dark themes plus any custom themes from the config.
    pub fn palettes(&self) -> Vec<(String, Palette)> {
        let mut palettes: Vec<(String, Palette)> = vec![
            ("light".to_owned(), Palette::light()),
            ("dark".to_owned(), Palette::dark()),
        ];
        for (name, overrides) in &self.themes {
            let base = if name.eq_ignore_ascii_case("dark") {
                Palette::dark()
            } else {
                Palette::light()
            };
            let palette = Palette::with_overrides(&base, overrides);
            if let Some(existing) = palettes
                .iter_mut()
                .find(|(existing, _)| existing.eq_ignore_ascii_case(name))
            {
                existing.1 = palette;
            } else {
                palettes.push((name.clone(), palette));
            }
        }
        palettes
    }

    pub fn selected_theme_index(&self, palettes: &[(String, Palette)]) -> usize {
        palettes
            .iter()
            .position(|(name, _)| name.eq_ignore_ascii_case(self.theme.trim()))
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_config_with_custom_theme_and_vim_keys() {
        let config: Config = toml::from_str(
            r##"
theme = "midnight"
view = "split"

[vim]
enabled = true

[vim.keys]
insert = "a"
move_left = "h"

[keys]
new_note = "secondary-n"
list_down = "j"

[themes.midnight]
window = "#101216"
accent = "#88aaff"
"##,
        )
        .unwrap();
        assert_eq!(config.view, ViewMode::Split);
        assert_eq!(config.vim.keys.get("insert").unwrap(), "a");
        assert_eq!(config.keys.list_down, "j");

        let palettes = config.palettes();
        assert_eq!(config.selected_theme_index(&palettes), 2);
        let (name, palette) = &palettes[2];
        assert_eq!(name, "midnight");
        assert_eq!(
            palette,
            &Palette::with_overrides(&Palette::light(), &config.themes["midnight"])
        );
    }

    #[test]
    fn invalid_config_falls_back_to_defaults() {
        let dir = std::env::temp_dir().join(format!("zephyr-config-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, "not valid toml [").unwrap();
        let config = Config::load(&path);
        assert_eq!(config.theme, "light");
        assert!(config.vim.enabled);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn color_parser_accepts_short_and_with_alpha() {
        assert!(crate::theme::parse_color("#ff8800").is_some());
        assert!(crate::theme::parse_color("ff8800").is_some());
        assert!(crate::theme::parse_color("#ff880080").is_some());
        assert!(crate::theme::parse_color("#xyz").is_none());
    }
}
