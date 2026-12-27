use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::{Local, NaiveDate};
use gpui::{
    AnyElement, AnyWindowHandle, AppContext as _, ClickEvent, Context, CursorStyle, Entity,
    FocusHandle, FontWeight, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Render, ScrollHandle, Styled, Subscription, Window, actions, div,
    prelude::*, px, rgb, rgba,
};
use zephyr_core::{NoteFilter, NoteSummary, Notebook, Store, Tag};

use crate::config::{Config, ViewMode};
use crate::markdown::render_markdown;
use crate::sync;
use crate::text_editor::{
    Escape as EditorEscape, TextEditor, TextEditorEvent, TextMode, VimKeymap, VimMode,
};
use crate::theme::{Palette, ThemeState};

actions!(
    zephyr,
    [
        NewNote,
        FocusSearch,
        QuitApp,
        FocusList,
        FocusEditor,
        CycleView,
        CycleTheme,
        ListDown,
        ListUp,
        ListTop,
        ListBottom,
        ListOpen,
        ListSearch,
        ListNew,
        ListDelete,
        ListBack,
        OpenSettings,
        RandomNote,
    ]
);

pub struct ZephyrApp {
    store: Store,
    config: Config,
    config_path: PathBuf,
    db_path: PathBuf,
    vim_keymap: VimKeymap,
    notes: Vec<NoteSummary>,
    notebooks: Vec<Notebook>,
    tags: Vec<Tag>,
    selected_id: Option<String>,
    selected_notebook: Option<String>,
    selected_tag: Option<String>,
    current_tags: Vec<String>,
    current_notebook_id: Option<String>,
    title_editor: Entity<TextEditor>,
    body_editor: Entity<TextEditor>,
    search_editor: Entity<TextEditor>,
    tag_editor: Entity<TextEditor>,
    notebook_editor: Entity<TextEditor>,
    server_editor: Entity<TextEditor>,
    adding_notebook: bool,
    view_mode: ViewMode,
    palettes: Vec<(String, Palette)>,
    theme_index: usize,
    palette: Palette,
    notes_scroll: ScrollHandle,
    settings_open: bool,
    sync_ok: bool,
    sync_pending: bool,
    sync_error: Option<String>,
    sidebar_width: f32,
    sidebar_drag: Option<(gpui::Pixels, gpui::Pixels)>,
    compact_show_list: bool,
    focus_handle: FocusHandle,
    list_focus: FocusHandle,
    window_handle: AnyWindowHandle,
    last_revision: i64,
    _subscriptions: Vec<Subscription>,
}

impl ZephyrApp {
    pub fn new(
        store: Store,
        config: Config,
        config_path: PathBuf,
        db_path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let vim_keymap = VimKeymap::from_config(&config.vim.keys);
        let vim_for_editors = config.vim.enabled.then(|| vim_keymap.clone());
        let title_editor = cx.new(|cx| {
            TextEditor::new(
                TextMode::SingleLine,
                "Untitled",
                "title-editor",
                vim_for_editors.clone(),
                cx,
            )
        });
        let body_editor = cx.new(|cx| {
            TextEditor::new(
                TextMode::MultiLine,
                "Start writing in markdown…",
                "body-editor",
                vim_for_editors,
                cx,
            )
        });
        let search_editor = cx.new(|cx| {
            TextEditor::new(
                TextMode::SingleLine,
                "Search notes (tag: date:)",
                "search-editor",
                None,
                cx,
            )
        });
        let tag_editor =
            cx.new(|cx| TextEditor::new(TextMode::SingleLine, "add tag", "tag-editor", None, cx));
        let notebook_editor = cx.new(|cx| {
            TextEditor::new(
                TextMode::SingleLine,
                "New notebook",
                "notebook-editor",
                None,
                cx,
            )
        });
        let server_editor = cx.new(|cx| {
            TextEditor::new(
                TextMode::SingleLine,
                "e.g. 192.168.1.20 or raspi",
                "sync-server-editor",
                None,
                cx,
            )
        });
        let initial_server_url = config.sync.server_url.clone();
        server_editor.update(cx, |editor, cx| {
            editor.set_content(initial_server_url, window, cx)
        });

        let mut subscriptions = Vec::new();
        subscriptions.push(
            cx.subscribe(
                &title_editor,
                |this, _, event: &TextEditorEvent, cx| match event {
                    TextEditorEvent::Changed => this.save_current_note(cx),
                    TextEditorEvent::Submitted => {
                        let body = this.body_editor.clone();
                        let title_mode = this.title_editor.read(cx).vim_mode();
                        let title_has_vim = this.title_editor.read(cx).has_vim();
                        let body_focus = body.read(cx).handle();
                        let handle = this.window_handle;
                        cx.update_window(handle, move |_, window, cx| {
                            if title_has_vim {
                                let mode = if title_mode == VimMode::Insert {
                                    VimMode::Insert
                                } else {
                                    VimMode::Normal
                                };
                                body.update(cx, |editor, cx| editor.set_vim_mode(mode, cx));
                            }
                            window.focus(&body_focus, cx);
                        })
                        .ok();
                        cx.notify();
                    }
                    TextEditorEvent::ModeChanged => cx.notify(),
                    TextEditorEvent::Cancelled => {}
                },
            ),
        );
        subscriptions.push(
            cx.subscribe(
                &body_editor,
                |this, _, event: &TextEditorEvent, cx| match event {
                    TextEditorEvent::Changed => this.save_current_note(cx),
                    TextEditorEvent::ModeChanged => cx.notify(),
                    TextEditorEvent::Submitted | TextEditorEvent::Cancelled => {}
                },
            ),
        );
        subscriptions.push(
            cx.subscribe(
                &search_editor,
                |this, _, event: &TextEditorEvent, cx| match event {
                    TextEditorEvent::Changed => this.reload_notes(cx),
                    TextEditorEvent::Submitted => {
                        if this.selected_id.is_some() {
                            let body_focus = this.body_editor.read(cx).handle();
                            let handle = this.window_handle;
                            cx.update_window(handle, move |_, window, cx| {
                                window.focus(&body_focus, cx);
                            })
                            .ok();
                        }
                    }
                    TextEditorEvent::Cancelled => {
                        let search = this.search_editor.clone();
                        let body_focus = this.body_editor.read(cx).handle();
                        let handle = this.window_handle;
                        let has_note = this.selected_id.is_some();
                        cx.update_window(handle, move |_, window, cx| {
                            search.update(cx, |editor, cx| editor.set_content("", window, cx));
                            if has_note {
                                window.focus(&body_focus, cx);
                            }
                        })
                        .ok();
                        this.reload_notes(cx);
                    }
                    TextEditorEvent::ModeChanged => cx.notify(),
                },
            ),
        );
        subscriptions.push(
            cx.subscribe(
                &tag_editor,
                |this, _, event: &TextEditorEvent, cx| match event {
                    TextEditorEvent::Submitted => this.submit_tags(cx),
                    TextEditorEvent::Cancelled => {
                        let editor = this.tag_editor.clone();
                        let body_focus = this.body_editor.read(cx).handle();
                        let handle = this.window_handle;
                        cx.update_window(handle, move |_, window, cx| {
                            editor.update(cx, |editor, cx| editor.set_content("", window, cx));
                            window.focus(&body_focus, cx);
                        })
                        .ok();
                    }
                    TextEditorEvent::Changed | TextEditorEvent::ModeChanged => {}
                },
            ),
        );
        subscriptions.push(cx.subscribe(
            &notebook_editor,
            |this, _, event: &TextEditorEvent, cx| match event {
                TextEditorEvent::Submitted => this.submit_notebook(cx),
                TextEditorEvent::Cancelled => this.cancel_add_notebook(cx),
                TextEditorEvent::Changed | TextEditorEvent::ModeChanged => {}
            },
        ));

        subscriptions.push(
            cx.subscribe(
                &server_editor,
                |this, _, event: &TextEditorEvent, cx| match event {
                    TextEditorEvent::Submitted => this.apply_server_url(cx),
                    TextEditorEvent::Cancelled => {
                        let handle = this.window_handle;
                        let focus = this.focus_handle.clone();
                        cx.update_window(handle, move |_, window, cx| {
                            window.focus(&focus, cx);
                        })
                        .ok();
                    }
                    TextEditorEvent::Changed | TextEditorEvent::ModeChanged => {}
                },
            ),
        );

        let palettes = config.palettes();
        let theme_index = config.selected_theme_index(&palettes);
        let palette = palettes[theme_index].1.clone();
        cx.set_global(ThemeState {
            palette: palette.clone(),
        });

        let notes = store.list_notes().unwrap_or_default();
        let notebooks = store.list_notebooks().unwrap_or_default();
        let tags = store.list_tags().unwrap_or_default();
        let selected_id = notes.first().map(|note| note.id.clone());
        let last_revision = store.external_revision().unwrap_or(0);
        let sync_pending = store.has_dirty_notes().unwrap_or(true);
        let view_mode = config.view;
        let sidebar_width = if config.sidebar_width.is_finite() {
            config.sidebar_width.clamp(200.0, 560.0)
        } else {
            300.0
        };

        let mut app = Self {
            store,
            config,
            config_path,
            db_path,
            vim_keymap,
            notes,
            notebooks,
            tags,
            selected_id,
            selected_notebook: None,
            selected_tag: None,
            current_tags: Vec::new(),
            current_notebook_id: None,
            title_editor,
            body_editor,
            search_editor,
            tag_editor,
            notebook_editor,
            server_editor,
            adding_notebook: false,
            view_mode,
            palettes,
            theme_index,
            palette,
            notes_scroll: ScrollHandle::new(),
            settings_open: false,
            sync_ok: false,
            sync_pending,
            sync_error: None,
            sidebar_width,
            sidebar_drag: None,
            compact_show_list: false,
            focus_handle: cx.focus_handle(),
            list_focus: cx.focus_handle(),
            window_handle: window.window_handle(),
            last_revision,
            _subscriptions: subscriptions,
        };

        if app.selected_id.is_some() {
            app.load_current_note(window, cx);
        }

        let initial_focus = if app.selected_id.is_some() {
            app.body_editor.read(cx).handle()
        } else {
            app.focus_handle.clone()
        };
        window.focus(&initial_focus, cx);
        window.on_next_frame(move |window, cx| {
            window.focus(&initial_focus, cx);
        });

        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(1200))
                    .await;
                if this
                    .update_in(cx, |app, window, cx| app.sync_external(window, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        let sync_db_path = app.db_path.clone();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let settings = this
                    .update_in(cx, |app, _window, _cx| {
                        (
                            app.config.sync.enabled,
                            app.config.sync.server_url.clone(),
                            app.config.sync.interval_secs.max(1),
                        )
                    })
                    .ok();
                let Some((enabled, server_url, interval_secs)) = settings else {
                    break;
                };
                if enabled && !server_url.trim().is_empty() {
                    let db = sync_db_path.clone();
                    let result = cx
                        .background_executor()
                        .spawn(async move { sync::sync_once(&db, &server_url) })
                        .await;
                    if this
                        .update_in(cx, |app, window, cx| {
                            app.handle_sync_result(result, window, cx)
                        })
                        .is_err()
                    {
                        break;
                    }
                    cx.background_executor()
                        .timer(Duration::from_secs(interval_secs))
                        .await;
                } else {
                    if this
                        .update_in(cx, |app, _window, cx| {
                            app.sync_error = None;
                            app.sync_ok = false;
                            cx.notify();
                        })
                        .is_err()
                    {
                        break;
                    }
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                }
            }
        })
        .detach();

        app
    }

    fn load_current_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let note = self
            .selected_id
            .as_ref()
            .and_then(|id| self.store.get_note(id).ok().flatten());
        match note {
            Some(note) => {
                self.current_tags = note.tags;
                self.current_notebook_id = note.notebook_id;
                self.title_editor
                    .update(cx, |editor, cx| editor.set_content(note.title, window, cx));
                self.body_editor
                    .update(cx, |editor, cx| editor.set_content(note.body, window, cx));
            }
            None => {
                self.selected_id = None;
                self.current_tags.clear();
                self.current_notebook_id = None;
                self.title_editor
                    .update(cx, |editor, cx| editor.set_content("", window, cx));
                self.body_editor
                    .update(cx, |editor, cx| editor.set_content("", window, cx));
            }
        }
        self.tag_editor
            .update(cx, |editor, cx| editor.set_content("", window, cx));
        cx.notify();
    }

    fn reload_notes(&mut self, cx: &mut Context<Self>) {
        let query = self.search_editor.read(cx).content().to_string();
        let filter = build_filter(
            &query,
            self.selected_notebook.clone(),
            self.selected_tag.clone(),
            &self.notebooks,
        );
        self.notes = match filter {
            Some(filter) => self.store.query_notes(&filter).unwrap_or_default(),
            None => Vec::new(),
        };
        self.notebooks = self.store.list_notebooks().unwrap_or_default();
        self.tags = self.store.list_tags().unwrap_or_default();
        cx.notify();
    }

    fn reveal_editor_in_compact(&mut self, window: &Window) {
        if window.viewport_size().width < px(820.) {
            self.compact_show_list = false;
        }
    }

    fn refresh_current_meta(&mut self, cx: &mut Context<Self>) {
        match self
            .selected_id
            .as_ref()
            .and_then(|id| self.store.get_note(id).ok().flatten())
        {
            Some(note) => {
                self.current_tags = note.tags;
                self.current_notebook_id = note.notebook_id;
            }
            None => {
                self.current_tags.clear();
                self.current_notebook_id = None;
            }
        }
        cx.notify();
    }

    fn save_current_note(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected_id.clone() else {
            return;
        };
        let title = self.title_editor.read(cx).content().to_string();
        let body = self.body_editor.read(cx).content().to_string();
        if self.store.update_note(&id, &title, &body).is_ok() {
            self.sync_pending = true;
            self.reload_notes(cx);
        }
    }

    fn select_note(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_id.as_deref() != Some(id) {
            self.selected_id = Some(id.to_owned());
            self.load_current_note(window, cx);
        }
        self.reveal_editor_in_compact(window);
        let focus = self.body_editor.read(cx).handle();
        window.focus(&focus, cx);
        cx.notify();
    }

    fn select_index(
        &mut self,
        index: usize,
        focus_body: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(note) = self.notes.get(index) else {
            return;
        };
        let id = note.id.clone();
        if self.selected_id.as_deref() != Some(id.as_str()) {
            self.selected_id = Some(id);
            self.load_current_note(window, cx);
        }
        if focus_body {
            self.reveal_editor_in_compact(window);
            let focus = self.body_editor.read(cx).handle();
            window.focus(&focus, cx);
        } else {
            if window.viewport_size().width < px(820.) {
                self.compact_show_list = true;
            }
            window.focus(&self.list_focus, cx);
        }
        self.notes_scroll.scroll_to_item(index);
        cx.notify();
    }

    fn move_list_selection(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.notes.is_empty() {
            return;
        }
        let current = self
            .selected_id
            .as_ref()
            .and_then(|id| self.notes.iter().position(|note| &note.id == id))
            .unwrap_or(0) as isize;
        let next = (current + delta).clamp(0, self.notes.len() as isize - 1) as usize;
        self.select_index(next, false, window, cx);
    }

    fn create_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.search_editor.read(cx).content().is_empty() {
            self.search_editor
                .update(cx, |editor, cx| editor.set_content("", window, cx));
        }
        self.selected_tag = None;
        match self.store.create_note("", "") {
            Ok(note) => {
                if let Some(notebook_id) = self.selected_notebook.clone() {
                    let _ = self.store.set_note_notebook(&note.id, Some(&notebook_id));
                }
                self.selected_id = Some(note.id);
                self.sync_pending = true;
                self.reload_notes(cx);
                self.load_current_note(window, cx);
                if self.title_editor.read(cx).has_vim() {
                    self.title_editor
                        .update(cx, |editor, cx| editor.set_vim_mode(VimMode::Insert, cx));
                }
                self.reveal_editor_in_compact(window);
                let focus = self.title_editor.read(cx).handle();
                window.focus(&focus, cx);
            }
            Err(error) => eprintln!("zephyr: could not create note: {error}"),
        }
        cx.notify();
    }

    fn delete_selected(&mut self, window: &mut Window, focus_list: bool, cx: &mut Context<Self>) {
        let Some(id) = self.selected_id.clone() else {
            return;
        };
        if let Err(error) = self.store.delete_note(&id) {
            eprintln!("zephyr: could not delete note: {error}");
            return;
        }
        self.sync_pending = true;
        self.reload_notes(cx);
        self.selected_id = self.notes.first().map(|note| note.id.clone());
        self.load_current_note(window, cx);
        let compact = window.viewport_size().width < px(820.);
        if focus_list && !self.notes.is_empty() {
            if compact {
                self.compact_show_list = true;
            }
            window.focus(&self.list_focus, cx);
        } else if self.selected_id.is_some() {
            if compact {
                self.compact_show_list = false;
            }
            let focus = self.body_editor.read(cx).handle();
            window.focus(&focus, cx);
        } else {
            if compact {
                self.compact_show_list = true;
            }
            let focus = self.focus_handle.clone();
            window.focus(&focus, cx);
        }
    }

    fn submit_tags(&mut self, cx: &mut Context<Self>) {
        let raw = self.tag_editor.read(cx).content().to_string();
        if let Some(id) = self.selected_id.clone() {
            let mut tags = self.current_tags.clone();
            for part in raw.split(|ch: char| ch.is_whitespace() || ch == ',') {
                let name = part.trim().trim_start_matches('#');
                if !name.is_empty() && !tags.iter().any(|tag| tag.eq_ignore_ascii_case(name)) {
                    tags.push(name.to_owned());
                }
            }
            if self.store.set_note_tags(&id, &tags).is_ok() {
                self.sync_pending = true;
                self.refresh_current_meta(cx);
                self.reload_notes(cx);
            }
        }
        let editor = self.tag_editor.clone();
        let body_focus = self.body_editor.read(cx).handle();
        let handle = self.window_handle;
        cx.update_window(handle, move |_, window, cx| {
            editor.update(cx, |editor, cx| editor.set_content("", window, cx));
            window.focus(&body_focus, cx);
        })
        .ok();
        cx.notify();
    }

    fn remove_tag(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(id) = self.selected_id.clone() else {
            return;
        };
        let tags: Vec<String> = self
            .current_tags
            .iter()
            .filter(|tag| !tag.eq_ignore_ascii_case(name))
            .cloned()
            .collect();
        if self.store.set_note_tags(&id, &tags).is_ok() {
            self.sync_pending = true;
            self.refresh_current_meta(cx);
            self.reload_notes(cx);
        }
    }

    fn set_current_notebook(&mut self, notebook_id: Option<String>, cx: &mut Context<Self>) {
        let Some(id) = self.selected_id.clone() else {
            return;
        };
        if self
            .store
            .set_note_notebook(&id, notebook_id.as_deref())
            .is_ok()
        {
            self.sync_pending = true;
            self.current_notebook_id = notebook_id;
            self.reload_notes(cx);
        }
    }

    fn set_notebook_filter(
        &mut self,
        notebook_id: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_notebook = notebook_id;
        self.reload_notes(cx);
        window.focus(&self.list_focus, cx);
        cx.notify();
    }

    fn toggle_tag_filter(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_tag.as_deref() == Some(name) {
            self.selected_tag = None;
        } else {
            self.selected_tag = Some(name.to_owned());
        }
        self.reload_notes(cx);
        window.focus(&self.list_focus, cx);
        cx.notify();
    }

    fn start_add_notebook(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.adding_notebook = true;
        let focus = self.notebook_editor.read(cx).handle();
        window.focus(&focus, cx);
        cx.notify();
    }

    fn submit_notebook(&mut self, cx: &mut Context<Self>) {
        let name = self.notebook_editor.read(cx).content().trim().to_string();
        if self.adding_notebook && !name.is_empty() {
            match self.store.create_notebook(&name) {
                Ok(notebook) => self.selected_notebook = Some(notebook.id),
                Err(error) => eprintln!("zephyr: could not create notebook: {error}"),
            }
        }
        self.adding_notebook = false;
        self.reload_notes(cx);
        let editor = self.notebook_editor.clone();
        let focus = self.list_focus.clone();
        let handle = self.window_handle;
        cx.update_window(handle, move |_, window, cx| {
            editor.update(cx, |editor, cx| editor.set_content("", window, cx));
            window.focus(&focus, cx);
        })
        .ok();
        cx.notify();
    }

    fn cancel_add_notebook(&mut self, cx: &mut Context<Self>) {
        self.adding_notebook = false;
        let editor = self.notebook_editor.clone();
        let focus = self.list_focus.clone();
        let handle = self.window_handle;
        cx.update_window(handle, move |_, window, cx| {
            editor.update(cx, |editor, cx| editor.set_content("", window, cx));
            window.focus(&focus, cx);
        })
        .ok();
        cx.notify();
    }

    fn delete_notebook(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        match self.store.delete_notebook(id) {
            Ok(true) => {
                self.sync_pending = true;
                if self.selected_notebook.as_deref() == Some(id) {
                    self.selected_notebook = None;
                }
                self.reload_notes(cx);
                self.refresh_current_meta(cx);
                window.focus(&self.list_focus, cx);
            }
            Ok(false) => {}
            Err(error) => eprintln!("zephyr: could not delete notebook: {error}"),
        }
    }

    fn set_view_mode(&mut self, mode: ViewMode, cx: &mut Context<Self>) {
        self.view_mode = mode;
        cx.notify();
    }

    fn set_default_view(&mut self, mode: ViewMode, cx: &mut Context<Self>) {
        self.view_mode = mode;
        self.config.view = mode;
        self.config.save(&self.config_path);
        cx.notify();
    }

    fn apply_theme(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.palettes.len() {
            return;
        }
        self.theme_index = index;
        self.palette = self.palettes[index].1.clone();
        self.config.theme = self.palettes[index].0.clone();
        self.config.save(&self.config_path);
        cx.set_global(ThemeState {
            palette: self.palette.clone(),
        });
        cx.refresh_windows();
        cx.notify();
    }

    fn cycle_theme(&mut self, cx: &mut Context<Self>) {
        if self.palettes.is_empty() {
            return;
        }
        let next = (self.theme_index + 1) % self.palettes.len();
        self.apply_theme(next, cx);
    }

    fn set_vim_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.vim.enabled = enabled;
        self.config.save(&self.config_path);
        let keymap = self.vim_keymap.clone();
        self.title_editor.update(cx, |editor, cx| {
            editor.set_vim_enabled(enabled, keymap.clone(), cx)
        });
        self.body_editor
            .update(cx, |editor, cx| editor.set_vim_enabled(enabled, keymap, cx));
        cx.notify();
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_open = true;
        let url = self.config.sync.server_url.clone();
        self.server_editor
            .update(cx, |editor, cx| editor.set_content(url, window, cx));
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_open = false;
        let focus = if self.selected_id.is_some() && !self.compact_show_list {
            self.body_editor.read(cx).handle()
        } else {
            self.focus_handle.clone()
        };
        window.focus(&focus, cx);
        cx.notify();
    }

    fn select_random_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.notes.is_empty() {
            return;
        }
        let current = self
            .selected_id
            .as_ref()
            .and_then(|id| self.notes.iter().position(|note| &note.id == id));
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.subsec_nanos() as usize)
            .unwrap_or(0);
        let len = self.notes.len();
        let mut index = nanos % len;
        if Some(index) == current && len > 1 {
            index = (index + 1) % len;
        }
        self.select_index(index, true, window, cx);
    }

    fn back_to_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.compact_show_list = true;
        window.focus(&self.list_focus, cx);
        cx.notify();
    }

    fn on_root_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((start_x, start_width)) = self.sidebar_drag {
            if event.pressed_button == Some(MouseButton::Left) {
                let width = (start_width + (event.position.x - start_x)).clamp(px(200.), px(560.));
                self.sidebar_width = width.as_f32();
                cx.notify();
            } else if self.sidebar_drag.take().is_some() {
                self.config.sidebar_width = self.sidebar_width;
                self.config.save(&self.config_path);
                cx.notify();
            }
        }
    }

    fn on_root_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if self.sidebar_drag.take().is_some() {
            self.config.sidebar_width = self.sidebar_width;
            self.config.save(&self.config_path);
            cx.notify();
        }
    }

    fn handle_sync_result(
        &mut self,
        result: anyhow::Result<sync::SyncReport>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(report) => {
                self.sync_ok = true;
                self.sync_error = None;
                self.sync_pending = self.store.has_dirty_notes().unwrap_or(false);
                if report.applied > 0 {
                    self.refresh_from_store(window, cx);
                }
                cx.notify();
            }
            Err(error) => {
                self.sync_ok = false;
                self.sync_error = Some(error.to_string());
                cx.notify();
            }
        }
    }

    fn set_sync_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.sync.enabled = enabled;
        self.config.save(&self.config_path);
        self.sync_ok = false;
        self.sync_error = None;
        cx.notify();
    }

    fn apply_server_url(&mut self, cx: &mut Context<Self>) {
        let raw = self.server_editor.read(cx).content().to_string();
        let normalized = sync::normalize_server_url(&raw);
        self.config.sync.server_url = normalized.clone();
        self.config.sync.enabled = !normalized.is_empty();
        self.config.save(&self.config_path);
        self.sync_ok = false;
        self.sync_error = None;
        cx.notify();
    }

    fn sync_external(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(revision) = self.store.external_revision() else {
            return;
        };
        if revision == self.last_revision {
            return;
        }
        self.last_revision = revision;
        self.refresh_from_store(window, cx);
    }

    fn refresh_from_store(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reload_notes(cx);

        let Some(id) = self.selected_id.clone() else {
            if let Some(first) = self.notes.first().map(|note| note.id.clone()) {
                self.selected_id = Some(first);
                self.load_current_note(window, cx);
            }
            return;
        };
        match self.store.get_note(&id) {
            Ok(Some(note)) => {
                self.current_tags = note.tags.clone();
                self.current_notebook_id = note.notebook_id.clone();
                let title_focused = self.title_editor.read(cx).handle().is_focused(window);
                let body_focused = self.body_editor.read(cx).handle().is_focused(window);
                if !title_focused && !body_focused {
                    let title_changed = self.title_editor.read(cx).content().as_ref() != note.title;
                    let body_changed = self.body_editor.read(cx).content().as_ref() != note.body;
                    if title_changed {
                        self.title_editor
                            .update(cx, |editor, cx| editor.set_content(note.title, window, cx));
                    }
                    if body_changed {
                        self.body_editor
                            .update(cx, |editor, cx| editor.set_content(note.body, window, cx));
                    }
                }
                cx.notify();
            }
            Ok(None) => {
                self.selected_id = self.notes.first().map(|note| note.id.clone());
                self.load_current_note(window, cx);
            }
            Err(_) => {}
        }
    }

    fn on_new_note(&mut self, _: &NewNote, window: &mut Window, cx: &mut Context<Self>) {
        self.create_note(window, cx);
    }

    fn on_focus_search(&mut self, _: &FocusSearch, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.search_editor.read(cx).handle();
        window.focus(&focus, cx);
        cx.notify();
    }

    fn on_focus_list(&mut self, _: &FocusList, window: &mut Window, cx: &mut Context<Self>) {
        if window.viewport_size().width < px(820.) {
            self.compact_show_list = true;
        }
        window.focus(&self.list_focus, cx);
        cx.notify();
    }

    fn on_focus_editor(&mut self, _: &FocusEditor, window: &mut Window, cx: &mut Context<Self>) {
        let focus = if self.selected_id.is_some() {
            if window.viewport_size().width < px(820.) {
                self.compact_show_list = false;
            }
            if self.view_mode == ViewMode::Preview {
                self.view_mode = ViewMode::Split;
            }
            self.body_editor.read(cx).handle()
        } else {
            self.focus_handle.clone()
        };
        window.focus(&focus, cx);
        cx.notify();
    }

    fn on_open_settings(&mut self, _: &OpenSettings, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings(window, cx);
    }

    fn on_random_note(&mut self, _: &RandomNote, window: &mut Window, cx: &mut Context<Self>) {
        self.select_random_note(window, cx);
    }

    fn on_editor_escape(&mut self, _: &EditorEscape, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_open {
            self.close_settings(window, cx);
        }
    }

    fn on_cycle_view(&mut self, _: &CycleView, _window: &mut Window, cx: &mut Context<Self>) {
        self.set_view_mode(self.view_mode.next(), cx);
    }

    fn on_cycle_theme(&mut self, _: &CycleTheme, _window: &mut Window, cx: &mut Context<Self>) {
        self.cycle_theme(cx);
    }

    fn on_quit(&mut self, _: &QuitApp, _window: &mut Window, cx: &mut Context<Self>) {
        cx.quit();
    }

    fn on_list_down(&mut self, _: &ListDown, window: &mut Window, cx: &mut Context<Self>) {
        self.move_list_selection(1, window, cx);
    }

    fn on_list_up(&mut self, _: &ListUp, window: &mut Window, cx: &mut Context<Self>) {
        self.move_list_selection(-1, window, cx);
    }

    fn on_list_top(&mut self, _: &ListTop, window: &mut Window, cx: &mut Context<Self>) {
        self.select_index(0, false, window, cx);
    }

    fn on_list_bottom(&mut self, _: &ListBottom, window: &mut Window, cx: &mut Context<Self>) {
        if !self.notes.is_empty() {
            let last = self.notes.len() - 1;
            self.select_index(last, false, window, cx);
        }
    }

    fn on_list_open(&mut self, _: &ListOpen, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_id.is_some() {
            self.reveal_editor_in_compact(window);
            let focus = self.body_editor.read(cx).handle();
            window.focus(&focus, cx);
            cx.notify();
        }
    }

    fn on_list_search(&mut self, _: &ListSearch, window: &mut Window, cx: &mut Context<Self>) {
        self.on_focus_search(&FocusSearch, window, cx);
    }

    fn on_list_new(&mut self, _: &ListNew, window: &mut Window, cx: &mut Context<Self>) {
        self.create_note(window, cx);
    }

    fn on_list_delete(&mut self, _: &ListDelete, window: &mut Window, cx: &mut Context<Self>) {
        self.delete_selected(window, true, cx);
    }

    fn on_list_back(&mut self, _: &ListBack, window: &mut Window, cx: &mut Context<Self>) {
        self.on_focus_editor(&FocusEditor, window, cx);
    }

    fn sync_dot(&self, id: &'static str, p: &Palette) -> Option<AnyElement> {
        if !self.config.sync.enabled {
            return None;
        }
        let synced = self.sync_ok && !self.sync_pending;
        let color: gpui::Hsla = if synced {
            rgb(0x3fb950).into()
        } else {
            p.faint
        };
        Some(
            div()
                .id(id)
                .flex_none()
                .w(px(8.))
                .h(px(8.))
                .rounded_full()
                .bg(color)
                .into_any_element(),
        )
    }

    fn sync_status_text(&self) -> String {
        if !self.config.sync.enabled {
            "off".to_owned()
        } else if self.config.sync.server_url.trim().is_empty() {
            "no server address".to_owned()
        } else if self.sync_ok && !self.sync_pending {
            "synced".to_owned()
        } else if let Some(error) = &self.sync_error {
            format!("not synced: {error}")
        } else if self.sync_pending {
            "not synced (pending changes)".to_owned()
        } else {
            "waiting to sync".to_owned()
        }
    }

    fn render_sidebar(
        &mut self,
        compact: bool,
        width: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette.clone();
        let notes = self.notes.clone();
        let selected_id = self.selected_id.clone();
        let notebooks = self.notebooks.clone();
        let selected_notebook = self.selected_notebook.clone();
        let tags = self.tags.clone();
        let selected_tag = self.selected_tag.clone();

        let mut rows: Vec<AnyElement> = Vec::with_capacity(notes.len());
        for note in notes {
            let selected = selected_id.as_deref() == Some(note.id.as_str());
            let click_id = note.id.clone();
            let untitled = note.title.trim().is_empty();
            let title = if untitled {
                "Untitled".to_owned()
            } else {
                note.title.clone()
            };
            let (preview, preview_color) = if note.preview.is_empty() {
                ("No additional text".to_owned(), p.faint)
            } else {
                (note.preview.clone(), p.muted)
            };

            rows.push(
                div()
                    .id(format!("note-row-{}", note.id))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .cursor_pointer()
                    .when(selected, |element| element.bg(p.selected))
                    .when(!selected, |element| {
                        element.hover(|style| style.bg(p.hover))
                    })
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.select_note(&click_id, window, cx)
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if untitled { p.faint } else { p.text })
                                    .child(title),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(p.faint)
                                    .child(relative_time(note.updated_at)),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .truncate()
                            .text_color(preview_color)
                            .child(preview),
                    )
                    .into_any_element(),
            );
        }
        let has_notes = !rows.is_empty();

        let mut notebook_rows: Vec<AnyElement> = Vec::new();
        for notebook in &notebooks {
            let selected = selected_notebook.as_deref() == Some(notebook.id.as_str());
            let filter_id = notebook.id.clone();
            let delete_id = notebook.id.clone();
            notebook_rows.push(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .rounded_md()
                    .when(selected, |element| element.bg(p.selected))
                    .when(!selected, |element| {
                        element.hover(|style| style.bg(p.hover))
                    })
                    .child(
                        div()
                            .id(format!("notebook-{}", notebook.id))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .flex_1()
                            .min_w_0()
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.set_notebook_filter(Some(filter_id.clone()), window, cx)
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_sm()
                                    .text_color(p.text)
                                    .child(notebook.name.clone()),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(p.faint)
                                    .child(notebook.note_count.to_string()),
                            ),
                    )
                    .child(
                        div()
                            .id(format!("delete-notebook-{}", notebook.id))
                            .flex_none()
                            .px_1()
                            .rounded_md()
                            .cursor_pointer()
                            .text_color(p.faint)
                            .hover(|style| style.bg(p.hover).text_color(p.danger))
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.delete_notebook(&delete_id, window, cx)
                            }))
                            .child("×"),
                    )
                    .into_any_element(),
            );
        }

        let mut tag_pills: Vec<AnyElement> = Vec::new();
        for tag in &tags {
            let selected = selected_tag.as_deref() == Some(tag.name.as_str());
            let name = tag.name.clone();
            tag_pills.push(
                div()
                    .id(format!("tag-filter-{}", tag.name))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(if selected { p.accent } else { p.border })
                    .bg(if selected { p.selected } else { p.field })
                    .text_xs()
                    .text_color(if selected { p.text } else { p.muted })
                    .cursor_pointer()
                    .hover(|style| style.bg(p.hover).text_color(p.text))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.toggle_tag_filter(&name, window, cx)
                    }))
                    .child(format!("#{}", tag.name))
                    .into_any_element(),
            );
        }
        let has_tags = !tag_pills.is_empty();

        let theme_name = self
            .palettes
            .get(self.theme_index)
            .map(|(name, _)| name.clone())
            .unwrap_or_else(|| "light".to_owned());
        let vim_enabled = self.body_editor.read(cx).has_vim();

        let all_notes_selected = selected_notebook.is_none();

        div()
            .flex()
            .flex_col()
            .flex_none()
            .when(compact, |element| element.w_full())
            .when(!compact, |element| {
                element.w(px(width)).border_r_1().border_color(p.border)
            })
            .h_full()
            .bg(p.sidebar)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_4()
                    .pt_4()
                    .pb_3()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::BOLD)
                            .child("Zephyr"),
                    )
                    .child(
                        div()
                            .id("new-note")
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .cursor_pointer()
                            .text_sm()
                            .text_color(p.muted)
                            .hover(|style| style.bg(p.hover).text_color(p.text))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.create_note(window, cx)
                            }))
                            .child("+ New"),
                    ),
            )
            .child(
                div().px_3().pb_3().child(
                    div()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(p.field)
                        .border_1()
                        .border_color(p.border)
                        .text_sm()
                        .line_height(px(24.))
                        .child(self.search_editor.clone()),
                ),
            )
            .child(
                div()
                    .id("notebooks-scroll")
                    .max_h(px(168.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .px_2()
                    .pb_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_2()
                            .pt_1()
                            .pb_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.muted)
                                    .child("NOTEBOOKS"),
                            )
                            .child(
                                div()
                                    .id("add-notebook")
                                    .px_1()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .text_sm()
                                    .text_color(p.muted)
                                    .hover(|style| style.bg(p.hover).text_color(p.text))
                                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                        this.start_add_notebook(window, cx)
                                    }))
                                    .child("+"),
                            ),
                    )
                    .when(self.adding_notebook, |element| {
                        element.child(
                            div()
                                .mx_1()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(p.field)
                                .border_1()
                                .border_color(p.border)
                                .text_xs()
                                .line_height(px(22.))
                                .child(self.notebook_editor.clone()),
                        )
                    })
                    .child(
                        div()
                            .id("notebook-all")
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .cursor_pointer()
                            .text_sm()
                            .when(all_notes_selected, |element| {
                                element.bg(p.selected).text_color(p.text)
                            })
                            .when(!all_notes_selected, |element| {
                                element
                                    .text_color(p.muted)
                                    .hover(|style| style.bg(p.hover).text_color(p.text))
                            })
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.set_notebook_filter(None, window, cx)
                            }))
                            .child("All Notes"),
                    )
                    .children(notebook_rows),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .px_2()
                    .pb_2()
                    .child(
                        div()
                            .px_2()
                            .pb_1()
                            .pt_1()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.muted)
                            .child("TAGS"),
                    )
                    .child(
                        div()
                            .id("tags-scroll")
                            .max_h(px(92.))
                            .overflow_y_scroll()
                            .flex()
                            .flex_wrap()
                            .gap_1()
                            .px_1()
                            .when(!has_tags, |element| {
                                element.child(
                                    div()
                                        .px_1()
                                        .py_1()
                                        .text_xs()
                                        .text_color(p.faint)
                                        .child("No tags yet"),
                                )
                            })
                            .children(tag_pills),
                    ),
            )
            .child(
                div()
                    .id("notes-list")
                    .key_context("NoteList")
                    .track_focus(&self.list_focus)
                    .track_scroll(&self.notes_scroll)
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap_1()
                    .px_2()
                    .pb_2()
                    .border_t_1()
                    .border_color(p.border)
                    .pt_2()
                    .overflow_y_scroll()
                    .when(!has_notes, |element| {
                        element.child(
                            div()
                                .flex()
                                .justify_center()
                                .px_3()
                                .py_6()
                                .text_sm()
                                .text_color(p.faint)
                                .child("No notes found"),
                        )
                    })
                    .children(rows),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_2()
                    .border_t_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .id("theme-toggle")
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .cursor_pointer()
                            .text_xs()
                            .text_color(p.muted)
                            .hover(|style| style.bg(p.hover).text_color(p.text))
                            .on_click(
                                cx.listener(|this, _: &ClickEvent, _window, cx| {
                                    this.cycle_theme(cx)
                                }),
                            )
                            .child(format!("Theme: {theme_name}")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .when_some(self.sync_dot("sidebar-sync-dot", &p), |element, dot| {
                                element.child(dot)
                            })
                            .child(div().text_xs().text_color(p.faint).child(if vim_enabled {
                                "vim on"
                            } else {
                                "vim off"
                            }))
                            .child(
                                div()
                                    .id("open-settings")
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .text_xs()
                                    .text_color(p.muted)
                                    .hover(|style| style.bg(p.hover).text_color(p.text))
                                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                        this.open_settings(window, cx)
                                    }))
                                    .child("Settings"),
                            ),
                    ),
            )
    }

    fn render_editor_pane(
        &mut self,
        compact: bool,
        stack_split: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette.clone();

        let content: AnyElement = if self.selected_id.is_none() {
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .size_full()
                .child(
                    div()
                        .text_color(p.muted)
                        .child("Select a note or create a new one"),
                )
                .child(
                    div()
                        .id("empty-new-note")
                        .px_4()
                        .py_2()
                        .rounded_md()
                        .bg(p.accent)
                        .text_color(p.on_accent)
                        .text_sm()
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.create_note(window, cx)
                        }))
                        .child("Create a note"),
                )
                .into_any_element()
        } else {
            let body_text = self.body_editor.read(cx).content().clone();
            let status_text = {
                let body = self.body_editor.read(cx);
                let title = self.title_editor.read(cx);
                if body.has_vim() && body.handle().is_focused(window) {
                    Some(body.vim_status())
                } else if title.has_vim() && title.handle().is_focused(window) {
                    Some(title.vim_status())
                } else {
                    None
                }
            };

            let mut view_buttons = div().flex().flex_none().items_center().gap_1().mt_1();
            for mode in [ViewMode::Editor, ViewMode::Split, ViewMode::Preview] {
                let active = self.view_mode == mode;
                view_buttons = view_buttons.child(
                    div()
                        .id(format!("view-mode-{}", mode.label()))
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .cursor_pointer()
                        .text_xs()
                        .when(active, |element| element.bg(p.selected).text_color(p.text))
                        .when(!active, |element| {
                            element
                                .text_color(p.muted)
                                .hover(|style| style.bg(p.hover).text_color(p.text))
                        })
                        .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                            this.set_view_mode(mode, cx)
                        }))
                        .child(mode.label()),
                );
            }

            let note_id = self.selected_id.clone().unwrap_or_default();
            let current_notebook_id = self.current_notebook_id.clone();
            let notebooks = self.notebooks.clone();
            let mut notebook_pills: Vec<AnyElement> = Vec::new();
            {
                let selected = current_notebook_id.is_none();
                notebook_pills.push(
                    div()
                        .id(format!("note-notebook-none-{}", note_id))
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .border_1()
                        .border_color(if selected { p.accent } else { p.border })
                        .bg(if selected { p.selected } else { p.field })
                        .text_color(if selected { p.text } else { p.muted })
                        .cursor_pointer()
                        .hover(|style| style.bg(p.hover).text_color(p.text))
                        .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                            this.set_current_notebook(None, cx)
                        }))
                        .child("Unfiled")
                        .into_any_element(),
                );
            }
            for notebook in &notebooks {
                let selected = current_notebook_id.as_deref() == Some(notebook.id.as_str());
                let target = notebook.id.clone();
                notebook_pills.push(
                    div()
                        .id(format!("note-notebook-{}-{}", note_id, notebook.id))
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .border_1()
                        .border_color(if selected { p.accent } else { p.border })
                        .bg(if selected { p.selected } else { p.field })
                        .text_color(if selected { p.text } else { p.muted })
                        .cursor_pointer()
                        .hover(|style| style.bg(p.hover).text_color(p.text))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                            this.set_current_notebook(Some(target.clone()), cx)
                        }))
                        .child(notebook.name.clone())
                        .into_any_element(),
                );
            }

            let current_tags = self.current_tags.clone();
            let mut tag_chips: Vec<AnyElement> = Vec::new();
            for tag in &current_tags {
                let remove_tag = tag.clone();
                tag_chips.push(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(p.code_bg)
                        .text_color(p.text)
                        .child(format!("#{tag}"))
                        .child(
                            div()
                                .id(format!("remove-tag-{}-{}", note_id, tag))
                                .cursor_pointer()
                                .text_color(p.faint)
                                .hover(|style| style.text_color(p.danger))
                                .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                                    this.remove_tag(&remove_tag, cx)
                                }))
                                .child("×"),
                        )
                        .into_any_element(),
                );
            }

            let show_editor = self.view_mode != ViewMode::Preview;
            let show_preview = self.view_mode != ViewMode::Editor;
            let mut content_row = div()
                .flex()
                .when(stack_split, |element| element.flex_col())
                .flex_1()
                .min_h_0()
                .w_full();
            if show_editor {
                content_row = content_row.child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .when(show_preview && !stack_split, |element| {
                            element.border_r_1().border_color(p.border)
                        })
                        .when(show_preview && stack_split, |element| {
                            element.border_b_1().border_color(p.border)
                        })
                        .when(compact, |element| element.px_4())
                        .when(!compact, |element| element.px_5())
                        .pt_2()
                        .pb_4()
                        .text_size(px(15.))
                        .line_height(px(26.))
                        .text_color(p.text)
                        .child(self.body_editor.clone()),
                );
            }
            if show_preview {
                content_row = content_row.child(
                    div()
                        .id("markdown-preview")
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .overflow_y_scroll()
                        .when(compact, |element| element.px_5())
                        .when(!compact, |element| element.px_8())
                        .pt_3()
                        .pb_8()
                        .child(render_markdown(&body_text, &p)),
                );
            }

            let mut header = div()
                .flex()
                .flex_wrap()
                .items_start()
                .gap_2()
                .when(compact, |element| element.pl_3())
                .when(!compact, |element| element.pl_5())
                .pr_4()
                .when(compact, |element| element.pt_3())
                .when(!compact, |element| element.pt_5())
                .pb_1();
            if compact {
                header = header.child(
                    div()
                        .id("back-to-list")
                        .flex_none()
                        .mt_1()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .cursor_pointer()
                        .text_sm()
                        .text_color(p.muted)
                        .hover(|style| style.bg(p.hover).text_color(p.text))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.back_to_list(window, cx)
                        }))
                        .child("← Notes"),
                );
            }

            div()
                .flex()
                .flex_col()
                .size_full()
                .child(
                    header
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(160.))
                                .when(compact, |element| element.text_size(px(21.)))
                                .when(!compact, |element| element.text_size(px(26.)))
                                .when(compact, |element| element.line_height(px(30.)))
                                .when(!compact, |element| element.line_height(px(34.)))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text)
                                .child(self.title_editor.clone()),
                        )
                        .child(view_buttons)
                        .child(
                            div()
                                .id("delete-note")
                                .flex_none()
                                .mt_1()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .cursor_pointer()
                                .text_sm()
                                .text_color(p.muted)
                                .hover(|style| style.bg(p.hover).text_color(p.danger))
                                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.delete_selected(window, false, cx)
                                }))
                                .child("Delete"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .when(compact, |element| element.px_4())
                        .when(!compact, |element| element.px_5())
                        .pb_2()
                        .text_xs()
                        .text_color(p.muted)
                        .child(div().text_color(p.faint).child("Notebook"))
                        .children(notebook_pills)
                        .child(div().text_color(p.faint).child("Tags"))
                        .children(tag_chips)
                        .child(
                            div()
                                .w(px(112.))
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(p.field)
                                .border_1()
                                .border_color(p.border)
                                .text_size(px(12.))
                                .line_height(px(22.))
                                .text_color(p.text)
                                .child(self.tag_editor.clone()),
                        ),
                )
                .child(content_row)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_4()
                        .py_1()
                        .border_t_1()
                        .border_color(p.border)
                        .text_xs()
                        .text_color(p.muted)
                        .child(status_text.unwrap_or_default())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .when_some(self.sync_dot("status-sync-dot", &p), |element, dot| {
                                    element.child(dot)
                                })
                                .child(format!("{} notes", self.notes.len())),
                        ),
                )
                .into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(p.window)
            .child(content)
    }
}

impl Render for ZephyrApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette.clone();
        let viewport = window.viewport_size();
        let compact = viewport.width < px(820.);
        let stack_split = compact || viewport.width < px(1040.);

        let show_sidebar = !compact || self.selected_id.is_none() || self.compact_show_list;
        let show_editor = !compact || (self.selected_id.is_some() && !self.compact_show_list);

        let mut root = div()
            .id("zephyr-root")
            .track_focus(&self.focus_handle)
            .relative()
            .on_action(cx.listener(Self::on_new_note))
            .on_action(cx.listener(Self::on_focus_search))
            .on_action(cx.listener(Self::on_quit))
            .on_action(cx.listener(Self::on_focus_list))
            .on_action(cx.listener(Self::on_focus_editor))
            .on_action(cx.listener(Self::on_cycle_view))
            .on_action(cx.listener(Self::on_cycle_theme))
            .on_action(cx.listener(Self::on_list_down))
            .on_action(cx.listener(Self::on_list_up))
            .on_action(cx.listener(Self::on_list_top))
            .on_action(cx.listener(Self::on_list_bottom))
            .on_action(cx.listener(Self::on_list_open))
            .on_action(cx.listener(Self::on_list_search))
            .on_action(cx.listener(Self::on_list_new))
            .on_action(cx.listener(Self::on_list_delete))
            .on_action(cx.listener(Self::on_list_back))
            .on_action(cx.listener(Self::on_open_settings))
            .on_action(cx.listener(Self::on_random_note))
            .on_action(cx.listener(Self::on_editor_escape))
            .on_mouse_move(cx.listener(Self::on_root_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_root_mouse_up))
            .flex()
            .size_full()
            .bg(p.window)
            .text_color(p.text);

        if show_sidebar {
            let width = self.sidebar_width;
            root = root.child(self.render_sidebar(compact, width, cx));
            if !compact {
                root = root.child(
                    div()
                        .id("sidebar-resize")
                        .flex_none()
                        .w(px(5.))
                        .h_full()
                        .cursor(CursorStyle::ResizeColumn)
                        .when(self.sidebar_drag.is_some(), |element| element.bg(p.accent))
                        .hover(|style| style.bg(p.accent))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                                this.sidebar_drag =
                                    Some((event.position.x, px(this.sidebar_width)));
                                cx.notify();
                            }),
                        ),
                );
            }
        }
        if show_editor {
            root = root.child(self.render_editor_pane(compact, stack_split, window, cx));
        }
        if self.settings_open {
            root = root.child(self.render_settings(cx));
        }
        root
    }
}

impl ZephyrApp {
    fn render_settings(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette.clone();
        let theme_names: Vec<String> = self.palettes.iter().map(|(name, _)| name.clone()).collect();
        let current_theme = self
            .palettes
            .get(self.theme_index)
            .map(|(name, _)| name.clone())
            .unwrap_or_default();
        let mut theme_pills: Vec<AnyElement> = Vec::new();
        for (index, name) in theme_names.into_iter().enumerate() {
            let active = name.eq_ignore_ascii_case(&current_theme);
            let label = name.clone();
            theme_pills.push(
                div()
                    .id(format!("settings-theme-{}", name))
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(if active { p.accent } else { p.border })
                    .bg(if active { p.selected } else { p.field })
                    .text_color(if active { p.text } else { p.muted })
                    .text_sm()
                    .cursor_pointer()
                    .hover(|style| style.bg(p.hover).text_color(p.text))
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _w, cx| {
                            this.apply_theme(index, cx)
                        }),
                    )
                    .child(label)
                    .into_any_element(),
            );
        }

        let mut view_pills: Vec<AnyElement> = Vec::new();
        for mode in [ViewMode::Editor, ViewMode::Split, ViewMode::Preview] {
            let active = self.config.view == mode;
            view_pills.push(
                div()
                    .id(format!("settings-view-{}", mode.label()))
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(if active { p.accent } else { p.border })
                    .bg(if active { p.selected } else { p.field })
                    .text_color(if active { p.text } else { p.muted })
                    .text_sm()
                    .cursor_pointer()
                    .hover(|style| style.bg(p.hover).text_color(p.text))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                        this.set_default_view(mode, cx)
                    }))
                    .child(mode.label())
                    .into_any_element(),
            );
        }

        let vim_enabled = self.body_editor.read(cx).has_vim();
        let mut vim_pills: Vec<AnyElement> = Vec::new();
        for (label, enabled) in [("On", true), ("Off", false)] {
            let active = vim_enabled == enabled;
            vim_pills.push(
                div()
                    .id(format!("settings-vim-{}", label))
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(if active { p.accent } else { p.border })
                    .bg(if active { p.selected } else { p.field })
                    .text_color(if active { p.text } else { p.muted })
                    .text_sm()
                    .cursor_pointer()
                    .hover(|style| style.bg(p.hover).text_color(p.text))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                        this.set_vim_enabled(enabled, cx)
                    }))
                    .child(label)
                    .into_any_element(),
            );
        }

        let mut sync_pills: Vec<AnyElement> = Vec::new();
        for (label, enabled) in [("On", true), ("Off", false)] {
            let active = self.config.sync.enabled == enabled;
            sync_pills.push(
                div()
                    .id(format!("settings-sync-{}", label))
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(if active { p.accent } else { p.border })
                    .bg(if active { p.selected } else { p.field })
                    .text_color(if active { p.text } else { p.muted })
                    .text_sm()
                    .cursor_pointer()
                    .hover(|style| style.bg(p.hover).text_color(p.text))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                        this.set_sync_enabled(enabled, cx)
                    }))
                    .child(label)
                    .into_any_element(),
            );
        }
        let server_display = if self.config.sync.server_url.trim().is_empty() {
            "not set".to_owned()
        } else {
            self.config.sync.server_url.clone()
        };
        let sync_hint = format!("Server: {} — {}", server_display, self.sync_status_text());
        let keys = self.config.keys.clone();
        let filter_hint = "Search filters: tag:work  notebook:work  date:today | week | month | year | YYYY-MM-DD  after:…  before:…";
        let nav_hint = format!(
            "Vim navigation: {} notes list · {} editor · {} / {} previous / next note · {} random note",
            keys.focus_list,
            keys.focus_editor,
            keys.previous_note,
            keys.next_note,
            keys.random_note
        );
        let config_path = self.config_path.display().to_string();

        div()
            .id("settings-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_center()
            .items_center()
            .p_4()
            .bg(rgba(0x00000066))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, window, cx| this.close_settings(window, cx)),
            )
            .child(
                div()
                    .id("settings-panel")
                    .w_full()
                    .max_w(px(460.))
                    .max_h_full()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .p_5()
                    .rounded_lg()
                    .bg(p.window)
                    .border_1()
                    .border_color(p.border)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::BOLD)
                                    .child("Settings"),
                            )
                            .child(
                                div()
                                    .id("close-settings")
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .bg(p.accent)
                                    .text_color(p.on_accent)
                                    .text_sm()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                        this.close_settings(window, cx)
                                    }))
                                    .child("Done"),
                            ),
                    )
                    .child(settings_section("Theme", &p, theme_pills))
                    .child(settings_section("Startup view", &p, view_pills))
                    .child(settings_section("Vim mode", &p, vim_pills))
                    .child(settings_section("Sync", &p, sync_pills))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.muted)
                                    .child("Server address (IP, hostname or URL)"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .px_2()
                                            .py_1()
                                            .rounded_md()
                                            .bg(p.field)
                                            .border_1()
                                            .border_color(p.border)
                                            .text_sm()
                                            .line_height(px(24.))
                                            .child(self.server_editor.clone()),
                                    )
                                    .child(
                                        div()
                                            .id("apply-sync-server")
                                            .flex_none()
                                            .px_3()
                                            .py_1()
                                            .rounded_md()
                                            .bg(p.accent)
                                            .text_color(p.on_accent)
                                            .text_sm()
                                            .cursor_pointer()
                                            .on_click(cx.listener(
                                                |this, _: &ClickEvent, _w, cx| {
                                                    this.apply_server_url(cx)
                                                },
                                            ))
                                            .child("Apply"),
                                    ),
                            ),
                    )
                    .child(div().text_xs().text_color(p.muted).child(sync_hint))
                    .child(div().text_xs().text_color(p.muted).child(filter_hint))
                    .child(div().text_xs().text_color(p.muted).child(nav_hint))
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.faint)
                            .child(format!("Config: {config_path}")),
                    ),
            )
            .into_any_element()
    }
}

fn settings_section(label: &str, p: &Palette, children: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(div().text_xs().text_color(p.muted).child(label.to_owned()))
        .child(div().flex().flex_wrap().gap_2().children(children))
        .into_any_element()
}

fn build_filter(
    raw: &str,
    sidebar_notebook: Option<String>,
    sidebar_tag: Option<String>,
    notebooks: &[Notebook],
) -> Option<NoteFilter> {
    let mut filter = NoteFilter {
        notebook_id: sidebar_notebook,
        tag: sidebar_tag,
        ..Default::default()
    };
    let mut terms: Vec<String> = Vec::new();
    for token in raw.split_whitespace() {
        if let Some(value) = token.strip_prefix("tag:") {
            if !value.is_empty() {
                filter.tag = Some(value.to_owned());
            }
        } else if let Some(value) = token.strip_prefix("notebook:") {
            if value.is_empty() {
                filter.notebook_id = None;
            } else {
                let notebook = notebooks
                    .iter()
                    .find(|notebook| notebook.name.eq_ignore_ascii_case(value))?;
                filter.notebook_id = Some(notebook.id.clone());
            }
        } else if let Some(spec) = token.strip_prefix("date:") {
            match date_range(spec) {
                Some((after, before)) => {
                    filter.updated_after = after;
                    filter.updated_before = before;
                }
                None => terms.push(token.to_owned()),
            }
        } else if let Some(spec) = token.strip_prefix("after:") {
            match date_point(spec) {
                Some(point) => filter.updated_after = Some(point),
                None => terms.push(token.to_owned()),
            }
        } else if let Some(spec) = token.strip_prefix("before:") {
            match date_point(spec) {
                Some(point) => filter.updated_before = Some(point),
                None => terms.push(token.to_owned()),
            }
        } else {
            terms.push(token.to_owned());
        }
    }
    let query = terms.join(" ");
    filter.query = (!query.trim().is_empty()).then_some(query);
    Some(filter)
}

fn local_midnight(date: NaiveDate) -> i64 {
    date.and_hms_opt(0, 0, 0)
        .and_then(|naive| naive.and_local_timezone(Local).single())
        .map(|datetime| datetime.timestamp())
        .unwrap_or_else(|| {
            date.and_hms_opt(0, 0, 0)
                .expect("midnight is valid")
                .and_utc()
                .timestamp()
        })
}

fn date_range(spec: &str) -> Option<(Option<i64>, Option<i64>)> {
    let today = Local::now().date_naive();
    match spec.to_ascii_lowercase().as_str() {
        "today" => Some((
            Some(local_midnight(today)),
            Some(local_midnight(today.succ_opt()?)),
        )),
        "yesterday" => {
            let day = today.pred_opt()?;
            Some((Some(local_midnight(day)), Some(local_midnight(today))))
        }
        "week" => Some((Some(Local::now().timestamp() - 7 * 86_400), None)),
        "month" => Some((Some(Local::now().timestamp() - 30 * 86_400), None)),
        "year" => Some((Some(Local::now().timestamp() - 365 * 86_400), None)),
        _ => parse_date_spec(spec),
    }
}

fn parse_date_spec(spec: &str) -> Option<(Option<i64>, Option<i64>)> {
    let parts: Vec<&str> = spec.split('-').collect();
    match parts.as_slice() {
        [year] => {
            let year: i32 = year.parse().ok()?;
            let start = NaiveDate::from_ymd_opt(year, 1, 1)?;
            let next = NaiveDate::from_ymd_opt(year + 1, 1, 1)?;
            Some((Some(local_midnight(start)), Some(local_midnight(next))))
        }
        [year, month] => {
            let year: i32 = year.parse().ok()?;
            let month: u32 = month.parse().ok()?;
            let start = NaiveDate::from_ymd_opt(year, month, 1)?;
            let (next_year, next_month) = if month == 12 {
                (year + 1, 1)
            } else {
                (year, month + 1)
            };
            let next = NaiveDate::from_ymd_opt(next_year, next_month, 1)?;
            Some((Some(local_midnight(start)), Some(local_midnight(next))))
        }
        [year, month, day] => {
            let year: i32 = year.parse().ok()?;
            let month: u32 = month.parse().ok()?;
            let day: u32 = day.parse().ok()?;
            let date = NaiveDate::from_ymd_opt(year, month, day)?;
            let next = date.succ_opt()?;
            Some((Some(local_midnight(date)), Some(local_midnight(next))))
        }
        _ => None,
    }
}

fn date_point(spec: &str) -> Option<i64> {
    match spec.to_ascii_lowercase().as_str() {
        "today" => Some(local_midnight(Local::now().date_naive())),
        "yesterday" => Some(local_midnight(Local::now().date_naive().pred_opt()?)),
        "week" => Some(Local::now().timestamp() - 7 * 86_400),
        "month" => Some(Local::now().timestamp() - 30 * 86_400),
        "year" => Some(Local::now().timestamp() - 365 * 86_400),
        _ => parse_date_spec(spec).and_then(|(start, _)| start),
    }
}

pub fn relative_time(timestamp: i64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default();
    let elapsed = (now - timestamp).max(0);
    match elapsed {
        0..=59 => "now".to_owned(),
        60..=3599 => format!("{}m", elapsed / 60),
        3600..=86_399 => format!("{}h", elapsed / 3600),
        86_400..=2_591_999 => format!("{}d", elapsed / 86_400),
        2_592_000..=31_535_999 => format!("{}mo", elapsed / 2_592_000),
        _ => format!("{}y", elapsed / 31_536_000),
    }
}

#[cfg(test)]
mod tests {
    use super::{build_filter, relative_time};

    #[test]
    fn search_filters_parse_qualifiers() {
        let notebook = zephyr_core::Notebook {
            id: "nb-1".to_owned(),
            name: "Work".to_owned(),
            created_at: 0,
            note_count: 0,
        };
        let notebooks = vec![notebook];

        let filter = build_filter(
            "kite tag:idea notebook:work",
            Some("sidebar-nb".to_owned()),
            Some("sidebar-tag".to_owned()),
            &notebooks,
        )
        .unwrap();
        assert_eq!(filter.query.as_deref(), Some("kite"));
        assert_eq!(filter.tag.as_deref(), Some("idea"));
        assert_eq!(filter.notebook_id.as_deref(), Some("nb-1"));

        let filter = build_filter("", None, None, &notebooks).unwrap();
        assert_eq!(filter.query, None);
        assert_eq!(filter.tag, None);
        assert_eq!(filter.notebook_id, None);

        assert!(build_filter("notebook:missing", None, None, &notebooks).is_none());

        let day = build_filter("date:2026-01-15", None, None, &notebooks).unwrap();
        let after = day.updated_after.unwrap();
        let before = day.updated_before.unwrap();
        assert!(before > after);
        assert_eq!(day.query, None);

        let range =
            build_filter("after:2026-01-01 before:2026-02-01", None, None, &notebooks).unwrap();
        assert!(range.updated_after.is_some());
        assert!(range.updated_before.is_some());

        let literal = build_filter("date:garbage", None, None, &notebooks).unwrap();
        assert_eq!(literal.query.as_deref(), Some("date:garbage"));
    }

    #[test]
    fn relative_time_is_compact() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        assert_eq!(relative_time(now), "now");
        assert_eq!(relative_time(now - 120), "2m");
        assert_eq!(relative_time(now - 7200), "2h");
        assert_eq!(relative_time(now - 172_800), "2d");
    }
}
