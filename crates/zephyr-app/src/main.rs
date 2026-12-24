mod app;
mod text_editor;
mod theme;

use gpui::{
    Action, App, AppContext as _, Bounds, KeyBinding, QuitMode, TaskExt, WindowBounds,
    WindowOptions, px, size,
};
use gpui_platform::application;
use zephyr_core::{Store, default_db_path};

use app::{FocusSearch, NewNote, QuitApp, ZephyrApp};
use text_editor::{
    Backspace, Copy, Cut, Delete, Down, End, Enter, Home, Left, Paste, Right, SelectAll,
    SelectDown, SelectLeft, SelectRight, SelectUp, Up,
};

fn bind(cx: &App, keys: &str, action: impl Action + 'static) -> KeyBinding {
    KeyBinding::load(keys, Box::new(action), None, false, None, cx).expect("valid key binding")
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

    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            cx.bind_keys([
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
                bind(cx, "secondary-a", SelectAll),
                bind(cx, "secondary-v", Paste),
                bind(cx, "secondary-c", Copy),
                bind(cx, "secondary-x", Cut),
                bind(cx, "secondary-n", NewNote),
                bind(cx, "secondary-f", FocusSearch),
                bind(cx, "secondary-q", QuitApp),
            ]);

            let bounds = Bounds::centered(None, size(px(1080.), px(720.)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(gpui::TitlebarOptions {
                        title: Some("Zephyr".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                move |window, cx| cx.new(|cx| ZephyrApp::new(store, window, cx)),
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
