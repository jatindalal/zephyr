mod app;
mod config;
mod markdown;
mod sync;
mod text_editor;
mod theme;

use std::rc::Rc;

use gpui::{
    Action, App, AppContext as _, Bounds, KeyBinding, KeyBindingContextPredicate, QuitMode,
    TaskExt, WindowBounds, WindowOptions, px, size,
};
use gpui_platform::application;
use zephyr_core::{Store, default_config_path, default_db_path};

use app::{
    CycleTheme, CycleView, FocusEditor, FocusList, FocusSearch, ListBack, ListBottom, ListDelete,
    ListDown, ListNew, ListOpen, ListSearch, ListTop, ListUp, NewNote, OpenSettings, QuitApp,
    RandomNote, ZephyrApp,
};
use config::Config;
use text_editor::{
    Backspace, Copy, Cut, Delete, DeleteToLineStart, DeleteWordBack, Down, End, Enter, Escape,
    Home, Left, Paste, Redo, Right, SelectAll, SelectDown, SelectLeft, SelectRight, SelectUp, Undo,
    Up,
};
use theme::ThemeState;

fn bind(
    cx: &App,
    keys: &str,
    action: Box<dyn Action>,
    context: Option<&str>,
) -> Option<KeyBinding> {
    let predicate = context.map(|context| {
        Rc::new(KeyBindingContextPredicate::parse(context).expect("valid keybinding context"))
    });
    match KeyBinding::load(keys, action, predicate, false, None, cx) {
        Ok(binding) => Some(binding),
        Err(error) => {
            eprintln!("zephyr: ignoring invalid key binding {keys:?}: {error}");
            None
        }
    }
}

fn bind_all(
    cx: &App,
    keys: &str,
    action: impl Fn() -> Box<dyn Action>,
    context: Option<&str>,
) -> Vec<KeyBinding> {
    keys.split(',')
        .filter_map(|single| {
            let single = single.trim();
            if single.is_empty() {
                None
            } else {
                bind(cx, single, action(), context)
            }
        })
        .collect()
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
    let config_path = default_config_path();
    let config = Config::load(&config_path);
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
            let mut add = |keys: &str, action: fn() -> Box<dyn Action>, context: Option<&str>| {
                bindings.extend(bind_all(cx, keys, action, context));
            };
            add("secondary-a", || Box::new(SelectAll), None);
            add("secondary-v", || Box::new(Paste), None);
            add("secondary-c", || Box::new(Copy), None);
            add("secondary-x", || Box::new(Cut), None);
            add("secondary-q", || Box::new(QuitApp), None);
            add("ctrl-c", || Box::new(Escape), Some("VimInsert"));
            add("ctrl-w", || Box::new(DeleteWordBack), Some("VimInsert"));
            add("ctrl-u", || Box::new(DeleteToLineStart), Some("VimInsert"));
            add(&keys.new_note, || Box::new(NewNote), None);
            add(&keys.focus_search, || Box::new(FocusSearch), None);
            add(&keys.focus_list, || Box::new(FocusList), None);
            add(&keys.focus_editor, || Box::new(FocusEditor), None);
            add(&keys.next_note, || Box::new(ListDown), None);
            add(&keys.previous_note, || Box::new(ListUp), None);
            add(&keys.random_note, || Box::new(RandomNote), None);
            add(&keys.open_settings, || Box::new(OpenSettings), None);
            add(&keys.cycle_view, || Box::new(CycleView), None);
            add(&keys.cycle_theme, || Box::new(CycleTheme), None);
            add(&keys.undo, || Box::new(Undo), None);
            add(&keys.redo, || Box::new(Redo), None);
            add(&keys.normal_list, || Box::new(FocusList), Some("VimNormal"));
            add(
                &keys.normal_search,
                || Box::new(FocusSearch),
                Some("VimNormal"),
            );
            add(&keys.list_down, || Box::new(ListDown), Some("NoteList"));
            add(&keys.list_up, || Box::new(ListUp), Some("NoteList"));
            add(&keys.list_top, || Box::new(ListTop), Some("NoteList"));
            add(&keys.list_bottom, || Box::new(ListBottom), Some("NoteList"));
            add(&keys.list_open, || Box::new(ListOpen), Some("NoteList"));
            add(&keys.list_search, || Box::new(ListSearch), Some("NoteList"));
            add(&keys.list_new, || Box::new(ListNew), Some("NoteList"));
            add(&keys.list_delete, || Box::new(ListDelete), Some("NoteList"));
            add(&keys.list_back, || Box::new(ListBack), Some("NoteList"));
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
                move |window, cx| {
                    cx.new(|cx| ZephyrApp::new(store, config, config_path, db_path, window, cx))
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
