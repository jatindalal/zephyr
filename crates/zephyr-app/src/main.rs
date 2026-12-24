mod app;
mod config;
mod markdown;
mod text_editor;
mod theme;

use std::rc::Rc;

use gpui::{
    Action, App, AppContext as _, Bounds, KeyBinding, KeyBindingContextPredicate, QuitMode,
    TaskExt, WindowBounds, WindowOptions, px, size,
};
use gpui_platform::application;
use zephyr_core::{Store, default_db_path};

use app::{
    CycleTheme, CycleView, FocusEditor, FocusList, FocusSearch, ListBack, ListBottom, ListDelete,
    ListDown, ListNew, ListOpen, ListSearch, ListTop, ListUp, NewNote, QuitApp, ZephyrApp,
};
use config::Config;
use text_editor::{
    Backspace, Copy, Cut, Delete, Down, End, Enter, Escape, Home, Left, Paste, Redo, Right,
    SelectAll, SelectDown, SelectLeft, SelectRight, SelectUp, Undo, Up,
};
use theme::ThemeState;

fn bind(
    cx: &App,
    keys: &str,
    action: impl Action + 'static,
    context: Option<&str>,
) -> Option<KeyBinding> {
    let predicate = context.map(|context| {
        Rc::new(KeyBindingContextPredicate::parse(context).expect("valid keybinding context"))
    });
    match KeyBinding::load(keys, Box::new(action), predicate, false, None, cx) {
        Ok(binding) => Some(binding),
        Err(error) => {
            eprintln!("zephyr: ignoring invalid key binding {keys:?}: {error}");
            None
        }
    }
}

fn main() {
    let db_path = default_db_path();
    let store = match Store::open(&db_path) {
        Ok(store) => store,
        Err(error) => {
            eprintln!(
                "zephyr: could not open notes database at {}: {error}",
                db_path.display()
            );
            std::process::exit(1);
        }
    };
    let config = Config::load_default();
    let palettes = config.palettes();
    let palette = palettes[config.selected_theme_index(&palettes)].1.clone();

    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            cx.set_global(ThemeState {
                palette: palette.clone(),
            });

            let keys = config.keys.clone();
            let mut bindings = vec![
                KeyBinding::new("backspace", Backspace, None),
                KeyBinding::new("delete", Delete, None),
                KeyBinding::new("left", Left, None),
                KeyBinding::new("right", Right, None),
                KeyBinding::new("shift-left", SelectLeft, None),
                KeyBinding::new("shift-right", SelectRight, None),
                KeyBinding::new("up", Up, None),
                KeyBinding::new("down", Down, None),
                KeyBinding::new("shift-up", SelectUp, None),
                KeyBinding::new("shift-down", SelectDown, None),
                KeyBinding::new("home", Home, None),
                KeyBinding::new("end", End, None),
                KeyBinding::new("enter", Enter, None),
                KeyBinding::new("escape", Escape, None),
            ];
            bindings.extend(
                [
                    bind(cx, "secondary-a", SelectAll, None),
                    bind(cx, "secondary-v", Paste, None),
                    bind(cx, "secondary-c", Copy, None),
                    bind(cx, "secondary-x", Cut, None),
                    bind(cx, "secondary-q", QuitApp, None),
                    bind(cx, "ctrl-c", Escape, Some("VimInsert")),
                    bind(cx, &keys.new_note, NewNote, None),
                    bind(cx, &keys.focus_search, FocusSearch, None),
                    bind(cx, &keys.focus_list, FocusList, None),
                    bind(cx, &keys.focus_editor, FocusEditor, None),
                    bind(cx, &keys.cycle_view, CycleView, None),
                    bind(cx, &keys.cycle_theme, CycleTheme, None),
                    bind(cx, &keys.undo, Undo, None),
                    bind(cx, &keys.redo, Redo, None),
                    bind(cx, &keys.list_down, ListDown, Some("NoteList")),
                    bind(cx, &keys.list_up, ListUp, Some("NoteList")),
                    bind(cx, &keys.list_top, ListTop, Some("NoteList")),
                    bind(cx, &keys.list_bottom, ListBottom, Some("NoteList")),
                    bind(cx, &keys.list_open, ListOpen, Some("NoteList")),
                    bind(cx, &keys.list_search, ListSearch, Some("NoteList")),
                    bind(cx, &keys.list_new, ListNew, Some("NoteList")),
                    bind(cx, &keys.list_delete, ListDelete, Some("NoteList")),
                    bind(cx, &keys.list_back, ListBack, Some("NoteList")),
                ]
                .into_iter()
                .flatten(),
            );
            cx.bind_keys(bindings);

            let bounds = Bounds::centered(None, size(px(1180.), px(760.)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(gpui::TitlebarOptions {
                        title: Some("Zephyr".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                move |window, cx| cx.new(|cx| ZephyrApp::new(store, config, window, cx)),
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
