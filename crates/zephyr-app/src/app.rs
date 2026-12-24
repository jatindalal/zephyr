use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::{
    AnyElement, AnyWindowHandle, AppContext as _, ClickEvent, Context, Entity, FocusHandle,
    FontWeight, IntoElement, ParentElement, Render, Styled, Subscription, Window, actions, div,
    prelude::*, px, rgb,
};
use zephyr_core::{NoteSummary, Store};

use crate::text_editor::{TextEditor, TextEditorEvent, TextMode};
use crate::theme;

actions!(zephyr, [NewNote, FocusSearch, QuitApp]);

pub struct ZephyrApp {
    store: Store,
    notes: Vec<NoteSummary>,
    selected_id: Option<String>,
    title_editor: Entity<TextEditor>,
    body_editor: Entity<TextEditor>,
    search_editor: Entity<TextEditor>,
    focus_handle: FocusHandle,
    window_handle: AnyWindowHandle,
    last_revision: i64,
    _subscriptions: Vec<Subscription>,
}

impl ZephyrApp {
    pub fn new(store: Store, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let title_editor =
            cx.new(|cx| TextEditor::new(TextMode::SingleLine, "Untitled", "title-editor", cx));
        let body_editor =
            cx.new(|cx| TextEditor::new(TextMode::MultiLine, "Start writing…", "body-editor", cx));
        let search_editor =
            cx.new(|cx| TextEditor::new(TextMode::SingleLine, "Search notes", "search-editor", cx));

        let mut subscriptions = Vec::new();
        subscriptions.push(
            cx.subscribe(
                &title_editor,
                |this, _, event: &TextEditorEvent, cx| match event {
                    TextEditorEvent::Changed => this.save_current_note(cx),
                    TextEditorEvent::Submitted => {
                        let target = this.body_editor.read(cx).handle();
                        let handle = this.window_handle;
                        cx.update_window(handle, |_, window, cx| window.focus(&target, cx))
                            .ok();
                    }
                },
            ),
        );
        subscriptions.push(
            cx.subscribe(&body_editor, |this, _, event: &TextEditorEvent, cx| {
                if matches!(event, TextEditorEvent::Changed) {
                    this.save_current_note(cx);
                }
            }),
        );
        subscriptions.push(
            cx.subscribe(
                &search_editor,
                |this, _, event: &TextEditorEvent, cx| match event {
                    TextEditorEvent::Changed => this.reload_notes(cx),
                    TextEditorEvent::Submitted => {
                        if this.selected_id.is_some() {
                            let target = this.body_editor.read(cx).handle();
                            let handle = this.window_handle;
                            cx.update_window(handle, |_, window, cx| window.focus(&target, cx))
                                .ok();
                        }
                    }
                },
            ),
        );

        let notes = store.list_notes().unwrap_or_default();
        let selected_id = notes.first().map(|note| note.id.clone());
        let last_revision = store.external_revision().unwrap_or(0);

        let mut app = Self {
            store,
            notes,
            selected_id,
            title_editor,
            body_editor,
            search_editor,
            focus_handle: cx.focus_handle(),
            window_handle: window.window_handle(),
            last_revision,
            _subscriptions: subscriptions,
        };

        if app.selected_id.is_some() {
            app.load_current_note(window, cx);
            let focus = app.body_editor.read(cx).handle();
            window.focus(&focus, cx);
        } else {
            let focus = app.focus_handle.clone();
            window.focus(&focus, cx);
        }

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

        app
    }

    fn load_current_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let note = self
            .selected_id
            .as_ref()
            .and_then(|id| self.store.get_note(id).ok().flatten());
        match note {
            Some(note) => {
                self.title_editor
                    .update(cx, |editor, cx| editor.set_content(note.title, window, cx));
                self.body_editor
                    .update(cx, |editor, cx| editor.set_content(note.body, window, cx));
            }
            None => {
                self.selected_id = None;
                self.title_editor
                    .update(cx, |editor, cx| editor.set_content("", window, cx));
                self.body_editor
                    .update(cx, |editor, cx| editor.set_content("", window, cx));
            }
        }
        cx.notify();
    }

    fn reload_notes(&mut self, cx: &mut Context<Self>) {
        let query = self.search_editor.read(cx).content().clone();
        let notes = if query.trim().is_empty() {
            self.store.list_notes()
        } else {
            self.store.search_notes(query.trim())
        };
        self.notes = notes.unwrap_or_default();
        cx.notify();
    }

    fn save_current_note(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected_id.clone() else {
            return;
        };
        let title = self.title_editor.read(cx).content().to_string();
        let body = self.body_editor.read(cx).content().to_string();
        if self.store.update_note(&id, &title, &body).is_ok() {
            self.reload_notes(cx);
        }
    }

    fn select_note(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_id.as_deref() != Some(id) {
            self.selected_id = Some(id.to_owned());
            self.load_current_note(window, cx);
        }
        let focus = self.body_editor.read(cx).handle();
        window.focus(&focus, cx);
        cx.notify();
    }

    fn create_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.search_editor.read(cx).content().is_empty() {
            self.search_editor
                .update(cx, |editor, cx| editor.set_content("", window, cx));
        }
        match self.store.create_note("", "") {
            Ok(note) => {
                self.selected_id = Some(note.id);
                self.title_editor
                    .update(cx, |editor, cx| editor.set_content("", window, cx));
                self.body_editor
                    .update(cx, |editor, cx| editor.set_content("", window, cx));
                self.reload_notes(cx);
                let focus = self.title_editor.read(cx).handle();
                window.focus(&focus, cx);
            }
            Err(error) => eprintln!("zephyr: could not create note: {error}"),
        }
        cx.notify();
    }

    fn delete_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected_id.clone() else {
            return;
        };
        if let Err(error) = self.store.delete_note(&id) {
            eprintln!("zephyr: could not delete note: {error}");
            return;
        }
        self.reload_notes(cx);
        self.selected_id = self.notes.first().map(|note| note.id.clone());
        self.load_current_note(window, cx);
        if self.selected_id.is_some() {
            let focus = self.body_editor.read(cx).handle();
            window.focus(&focus, cx);
        } else {
            let focus = self.focus_handle.clone();
            window.focus(&focus, cx);
        }
    }

    fn sync_external(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(revision) = self.store.external_revision() else {
            return;
        };
        if revision == self.last_revision {
            return;
        }
        self.last_revision = revision;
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
    }

    fn on_quit(&mut self, _: &QuitApp, _window: &mut Window, cx: &mut Context<Self>) {
        cx.quit();
    }

    fn render_sidebar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let notes = self.notes.clone();
        let selected_id = self.selected_id.clone();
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
                ("No additional text".to_owned(), theme::faint())
            } else {
                (note.preview.clone(), theme::muted())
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
                    .when(selected, |element| element.bg(theme::selected()))
                    .when(!selected, |element| {
                        element.hover(|style| style.bg(theme::hover()))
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
                                    .text_color(if untitled {
                                        theme::faint()
                                    } else {
                                        theme::text()
                                    })
                                    .child(title),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(theme::faint())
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

        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(292.))
            .h_full()
            .bg(theme::sidebar())
            .border_r_1()
            .border_color(theme::border())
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
                            .text_color(theme::muted())
                            .hover(|style| style.bg(theme::hover()).text_color(theme::text()))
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
                        .bg(theme::field())
                        .border_1()
                        .border_color(theme::border())
                        .text_sm()
                        .line_height(px(24.))
                        .child(self.search_editor.clone()),
                ),
            )
            .child(
                div()
                    .id("notes-list")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap_1()
                    .px_2()
                    .pb_2()
                    .overflow_y_scroll()
                    .when(!has_notes, |element| {
                        element.child(
                            div()
                                .flex()
                                .justify_center()
                                .px_3()
                                .py_6()
                                .text_sm()
                                .text_color(theme::faint())
                                .child("No notes found"),
                        )
                    })
                    .children(rows),
            )
    }

    fn render_editor_pane(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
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
                        .text_color(theme::muted())
                        .child("Select a note or create a new one"),
                )
                .child(
                    div()
                        .id("empty-new-note")
                        .px_4()
                        .py_2()
                        .rounded_md()
                        .bg(theme::accent())
                        .text_color(rgb(0xffffff))
                        .text_sm()
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.create_note(window, cx)
                        }))
                        .child("Create a note"),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .size_full()
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap_2()
                        .pl_5()
                        .pr_4()
                        .pt_5()
                        .pb_1()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(26.))
                                .line_height(px(34.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text())
                                .child(self.title_editor.clone()),
                        )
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
                                .text_color(theme::muted())
                                .hover(|style| style.bg(theme::hover()).text_color(theme::danger()))
                                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.delete_selected(window, cx)
                                }))
                                .child("Delete"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .px_5()
                        .pt_2()
                        .pb_4()
                        .text_size(px(15.))
                        .line_height(px(26.))
                        .text_color(theme::text())
                        .child(self.body_editor.clone()),
                )
                .into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(theme::window())
            .child(content)
    }
}

impl Render for ZephyrApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("zephyr-root")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_new_note))
            .on_action(cx.listener(Self::on_focus_search))
            .on_action(cx.listener(Self::on_quit))
            .flex()
            .size_full()
            .bg(theme::window())
            .text_color(theme::text())
            .child(self.render_sidebar(cx))
            .child(self.render_editor_pane(cx))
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
    use super::relative_time;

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
