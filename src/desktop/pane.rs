//! Editor pane (Source / Preview) and the root window layout.

use std::path::Path;
use std::rc::Rc;

use gpui_kit::component::input::Editor;
use gpui_kit::component::resizable::{h_resizable, resizable_panel};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{Icon, IconName};
use gpui_kit::{
    AnyElement, App, Context, FocusHandle, Focusable, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window,
    div, prelude::FluentBuilder as _, px,
};
use md::workspace::ExternalState;

use super::app::*;
use super::preview::{LinkHandler, render_document};
use super::view::{banner_button, empty_message, mode_pill};

impl Marginalia {
    fn render_editor_pane(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let mode = self.mode;

        let switch = div()
            .flex()
            .p(px(3.))
            .rounded(px(9.))
            .bg(p.pill_track_bg)
            .child(mode_pill(
                "mode-preview",
                "Preview",
                mode == Mode::Preview,
                p,
                Box::new(
                    cx.listener(|this, _, window, cx| this.set_mode(Mode::Preview, window, cx)),
                ),
            ))
            .child(mode_pill(
                "mode-source",
                "Source",
                mode == Mode::Source,
                p,
                Box::new(
                    cx.listener(|this, _, window, cx| this.set_mode(Mode::Source, window, cx)),
                ),
            ));

        let toolbar = div()
            .h(px(56.))
            .flex_none()
            .px(px(18.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(div().flex_1())
            .when(self.is_dirty(), |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(12.5))
                        .text_color(p.text_muted)
                        .child(div().size(px(7.)).rounded_full().bg(p.accent))
                        .child(if cfg!(target_os = "macos") {
                            "Edited — ⌘S to save"
                        } else {
                            "Edited — Ctrl+S to save"
                        }),
                )
            })
            .when(self.buffer.is_some(), |d| d.child(switch));

        let Some(buffer) = self.buffer.as_ref() else {
            let msg = if self.workspace.is_some() {
                empty_message(p, "No note selected", "Choose a note, or press New note.")
            } else {
                self.render_welcome(cx)
            };
            return div()
                .size_full()
                .flex()
                .flex_col()
                .bg(p.editor_bg)
                .child(toolbar)
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(msg),
                )
                .into_any_element();
        };

        let banner = self.render_banner(cx);
        let base_dir = buffer
            .path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let breadcrumb = self
            .workspace
            .as_ref()
            .and_then(|ws| buffer.path.strip_prefix(&ws.root).ok())
            .and_then(Path::parent)
            .map(|parent| {
                parent
                    .iter()
                    .map(|s| s.to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("  /  ")
            })
            .filter(|s| !s.is_empty());
        let modified = self.workspace.as_ref().and_then(|ws| {
            ws.notes
                .iter()
                .find(|n| n.path == buffer.path)
                .map(|n| n.modified_label.clone())
        });

        let content = match mode {
            Mode::Source => div()
                .size_full()
                .flex()
                .justify_center()
                .child(
                    div().w_full().max_w(px(760.)).h_full().px(px(28.)).child(
                        Editor::new(&self.editor)
                            .appearance(false)
                            .bordered(false)
                            .font_family(".SystemUIFont")
                            .text_size(px(15.))
                            .h_full()
                            .aria_label("Markdown source"),
                    ),
                )
                .into_any_element(),
            Mode::Preview => {
                let weak = cx.entity().downgrade();
                let on_link: LinkHandler = Rc::new(move |nav, window, cx| {
                    let _ = weak.update(cx, |this, cx| this.handle_link(nav, window, cx));
                });
                let doc = self.preview_doc().unwrap_or_default();
                let scroll = div()
                    .id("preview-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.preview_scroll)
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .w_full()
                            .max_w(px(720.))
                            .px(px(40.))
                            .pb(px(80.))
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .when_some(breadcrumb, |d, b| {
                                d.child(div().text_size(px(15.)).text_color(p.accent).child(b))
                            })
                            .when_some(modified, |d, m| {
                                d.child(div().text_size(px(13.5)).text_color(p.text_muted).child(m))
                            })
                            .child(
                                div()
                                    .pt(px(6.))
                                    .child(render_document(&doc, &base_dir, p, on_link)),
                            ),
                    );
                div()
                    .size_full()
                    .relative()
                    .child(scroll)
                    .vertical_scrollbar(&self.preview_scroll)
                    .into_any_element()
            }
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.editor_bg)
            .child(toolbar)
            .children(banner)
            .child(div().flex_1().min_h_0().child(content))
            .into_any_element()
    }

    fn render_welcome(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let (title, detail) = match &self.workspace_error {
            Some(err) => (
                "Folder unavailable",
                format!("{err}. Open another folder to continue."),
            ),
            None => (
                "Welcome to Marginalia",
                "Open an existing folder of Markdown notes. Nothing is imported or moved."
                    .to_owned(),
            ),
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.))
            .max_w(px(440.))
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_primary)
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .text_color(p.text_secondary)
                    .child(detail),
            )
            .child(
                div()
                    .id("open-folder")
                    .mt(px(6.))
                    .px(px(16.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .bg(p.accent)
                    .text_color(gpui_kit::rgb(0xffffff))
                    .text_size(px(14.))
                    .cursor_pointer()
                    .child("Open Folder…")
                    .on_click(
                        cx.listener(|this, _, window, cx| this.prompt_open_folder(window, cx)),
                    ),
            )
            .into_any_element()
    }

    fn render_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.palette;
        let buffer = self.buffer.as_ref()?;
        let deleted = matches!(buffer.external_state, ExternalState::DeletedOnDisk);
        let (message, conflict) = match (&buffer.external_state, &self.status) {
            (ExternalState::ModifiedOnDisk { .. }, _) => (
                "This note changed on disk while you were editing. Both versions are kept until you choose.".to_owned(),
                true,
            ),
            (ExternalState::DeletedOnDisk, _) => (
                "This note was deleted on disk. Your text is still here — save to restore it.".to_owned(),
                true,
            ),
            (ExternalState::Clean, Some(status)) => (status.clone(), false),
            (ExternalState::Clean, None) => return None,
        };
        let mut bar = div()
            .mx(px(18.))
            .mb(px(8.))
            .px(px(14.))
            .py(px(10.))
            .rounded(px(8.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.))
            .text_size(px(13.))
            .when(conflict, |d| {
                d.bg(p.warning_bg)
                    .border_1()
                    .border_color(p.warning_border)
                    .text_color(p.warning_text)
            })
            .when(!conflict, |d| d.bg(p.danger_bg).text_color(p.danger_text))
            .child(Icon::new(IconName::TriangleAlert).size(px(15.)))
            .child(div().flex_1().min_w(px(240.)).child(message));
        if conflict {
            if !deleted {
                bar = bar.child(banner_button(
                    "reload",
                    "Use disk version",
                    p,
                    Box::new(cx.listener(|this, _, window, cx| this.reload_from_disk(window, cx))),
                ));
            }
            bar = bar
                .child(banner_button(
                    "save-copy",
                    "Save a copy",
                    p,
                    Box::new(cx.listener(|this, _, _, cx| this.save_copy(cx))),
                ))
                .child(banner_button(
                    "overwrite",
                    if deleted { "Save" } else { "Keep mine" },
                    p,
                    Box::new(cx.listener(|this, _, _, cx| this.overwrite(cx))),
                ));
        }
        Some(bar.into_any_element())
    }
}

impl Focusable for Marginalia {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Marginalia {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let sidebar = self.render_sidebar(window, cx);
        let list = self.render_note_list(window, cx);
        let editor = self.render_editor_pane(cx);
        let weak = cx.entity().downgrade();

        div()
            .id("marginalia")
            .track_focus(&self.focus)
            .key_context("Marginalia")
            .on_action(cx.listener(|this, _: &Save, _, cx| {
                this.save(cx);
            }))
            .on_action(cx.listener(|this, _: &NewNote, window, cx| this.new_note(window, cx)))
            .on_action(
                cx.listener(|this, _: &FocusSearch, window, cx| this.focus_search(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &OpenFolder, window, cx| this.prompt_open_folder(window, cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleMode, window, cx| {
                let next = if this.mode == Mode::Source {
                    Mode::Preview
                } else {
                    Mode::Source
                };
                this.set_mode(next, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Quit, window, cx| {
                if this.request_quit(window, cx) {
                    cx.quit();
                }
            }))
            .size_full()
            .font_family(".SystemUIFont")
            .bg(p.editor_bg)
            .text_color(p.text_primary)
            .child(
                h_resizable("workspace-panes")
                    .on_resize(move |state, _, cx| {
                        let sizes: Vec<f32> =
                            state.read(cx).sizes().iter().map(|s| s.as_f32()).collect();
                        if let [sidebar, list, ..] = sizes[..] {
                            let _ = weak.update(cx, |this, _| this.set_pane_widths(sidebar, list));
                        }
                    })
                    .child(
                        resizable_panel()
                            .size(px(self.session.sidebar_width))
                            .size_range(px(180.)..px(420.))
                            .child(sidebar),
                    )
                    .child(
                        resizable_panel()
                            .size(px(self.session.note_list_width))
                            .size_range(px(220.)..px(520.))
                            .child(list),
                    )
                    .child(resizable_panel().child(editor)),
            )
    }
}
