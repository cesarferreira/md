//! Rendering for the Marginalia window: sidebar, note list, and editor pane.

use gpui_kit::component::input::Input;
use gpui_kit::component::{Icon, IconName, Sizable as _};
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};
use md::workspace::{AppearanceMode, CollectionScope, EmptyListState};

use super::app::*;
use super::theme::Palette;

pub(crate) type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

fn top_inset() -> gpui_kit::Pixels {
    // Room for the transparent macOS titlebar and traffic lights.
    if cfg!(target_os = "macos") {
        px(44.)
    } else {
        px(14.)
    }
}

fn one_line(el: Div, text: impl Into<SharedString>) -> Div {
    el.overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .child(text.into())
}

pub(crate) fn empty_message(p: Palette, title: &str, detail: &str) -> AnyElement {
    div()
        .p(px(24.))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.))
        .child(
            div()
                .text_size(px(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_secondary)
                .child(title.to_owned()),
        )
        .child(
            div()
                .text_size(px(13.))
                .text_color(p.text_muted)
                .child(detail.to_owned()),
        )
        .into_any_element()
}

fn sidebar_button(
    id: &'static str,
    icon: IconName,
    label: &str,
    p: Palette,
    on_click: Click,
) -> AnyElement {
    div()
        .id(id)
        .h(px(32.))
        .px(px(8.))
        .rounded(px(7.))
        .flex()
        .items_center()
        .gap(px(10.))
        .cursor_pointer()
        .hover(|d| d.bg(p.sidebar_hover_bg))
        .on_click(on_click)
        .child(Icon::new(icon).size(px(17.)).text_color(p.text_secondary))
        .child(
            div()
                .text_size(px(14.5))
                .text_color(p.text_primary)
                .child(label.to_owned()),
        )
        .into_any_element()
}

pub(crate) fn mode_pill(
    id: &'static str,
    label: &str,
    active: bool,
    p: Palette,
    on_click: Click,
) -> AnyElement {
    div()
        .id(id)
        .px(px(16.))
        .py(px(5.))
        .rounded(px(7.))
        .text_size(px(13.5))
        .cursor_pointer()
        .when(active, |d| {
            d.bg(p.pill_active_bg)
                .text_color(p.text_primary)
                .font_weight(FontWeight::MEDIUM)
                .shadow_sm()
        })
        .when(!active, |d| d.text_color(p.text_secondary))
        .on_click(on_click)
        .child(label.to_owned())
        .into_any_element()
}

pub(crate) fn banner_button(
    id: &'static str,
    label: &str,
    p: Palette,
    on_click: Click,
) -> AnyElement {
    div()
        .id(id)
        .px(px(10.))
        .py(px(4.))
        .rounded(px(6.))
        .border_1()
        .border_color(p.warning_border)
        .bg(p.editor_bg)
        .text_color(p.text_primary)
        .cursor_pointer()
        .on_click(on_click)
        .child(label.to_owned())
        .into_any_element()
}

impl Marginalia {
    pub(crate) fn render_sidebar(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let focused = self.sidebar_focus.is_focused(window);
        let ws_name = self
            .workspace
            .as_ref()
            .map(|ws| ws.name.clone())
            .unwrap_or_else(|| "Marginalia".into());

        let mut list = div().flex().flex_col().gap(px(2.));
        for (ix, row) in self.sidebar_rows().into_iter().enumerate() {
            if ix == 1 {
                list = list.child(
                    div()
                        .pt(px(18.))
                        .pb(px(6.))
                        .px(px(10.))
                        .text_size(px(11.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text_muted)
                        .child("COLLECTIONS"),
                );
            }
            list = list.child(self.render_sidebar_row(ix, row, cx));
        }

        let (appearance_icon, appearance_label) = match self.session.appearance {
            AppearanceMode::System => (IconName::Sun, "Appearance: System"),
            AppearanceMode::Light => (IconName::Sun, "Appearance: Light"),
            AppearanceMode::Dark => (IconName::Moon, "Appearance: Dark"),
        };

        div()
            .id("sidebar")
            .track_focus(&self.sidebar_focus)
            .key_context("Sidebar")
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.step_sidebar(1, cx)))
            .on_action(cx.listener(|this, _: &SelectPrev, _, cx| this.step_sidebar(-1, cx)))
            .on_action(cx.listener(|this, _: &Expand, _, cx| this.set_expanded(true, cx)))
            .on_action(cx.listener(|this, _: &Collapse, _, cx| this.set_expanded(false, cx)))
            .size_full()
            .flex()
            .flex_col()
            .bg(p.sidebar_bg)
            .pt(top_inset())
            // Visible keyboard focus: an indigo inner edge while the tree has focus.
            .border_2()
            .border_color(if focused { p.accent } else { p.sidebar_bg })
            .child(
                div()
                    .id("workspace-switcher")
                    .mx(px(8.))
                    .mb(px(12.))
                    .px(px(8.))
                    .py(px(6.))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .cursor_pointer()
                    .hover(|d| d.bg(p.sidebar_hover_bg))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.prompt_open_folder(window, cx)),
                    )
                    .child(
                        Icon::new(IconName::BookOpen)
                            .size(px(18.))
                            .text_color(p.text_secondary),
                    )
                    .child(one_line(
                        div()
                            .flex_1()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary),
                        ws_name,
                    ))
                    .child(
                        Icon::new(IconName::ChevronDown)
                            .size(px(14.))
                            .text_color(p.text_muted),
                    ),
            )
            .child(
                div()
                    .id("sidebar-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .px(px(8.))
                    .child(list),
            )
            .child(
                div()
                    .border_t_1()
                    .border_color(p.border)
                    .mx(px(8.))
                    .py(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(sidebar_button(
                        "new-note",
                        IconName::Plus,
                        "New note",
                        p,
                        Box::new(cx.listener(|this, _, window, cx| this.new_note(window, cx))),
                    ))
                    .child(sidebar_button(
                        "appearance",
                        appearance_icon,
                        appearance_label,
                        p,
                        Box::new(
                            cx.listener(|this, _, window, cx| this.cycle_appearance(window, cx)),
                        ),
                    )),
            )
            .into_any_element()
    }

    fn render_sidebar_row(&self, ix: usize, row: SidebarRow, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let selected = row.scope == self.scope;
        let rel = match &row.scope {
            CollectionScope::Folder(rel) => Some(rel.clone()),
            CollectionScope::AllNotes => None,
        };
        let expanded = rel.as_ref().is_some_and(|r| self.expanded.contains(r));
        let is_all = rel.is_none();

        let disclosure = match rel.clone().filter(|_| row.has_children) {
            Some(rel) => div()
                .id(("disclosure", ix))
                .w(px(16.))
                .flex_none()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_expanded(&rel, cx)))
                .child(
                    Icon::new(if expanded {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    })
                    .size(px(14.))
                    .text_color(p.text_muted),
                )
                .into_any_element(),
            None => div().w(px(16.)).flex_none().into_any_element(),
        };

        let (icon, icon_color) = if is_all {
            (IconName::Inbox, p.accent)
        } else {
            let icon = if expanded {
                IconName::FolderOpen
            } else {
                IconName::Folder
            };
            (icon, p.collection_icon_color(&row.name, row.color_index))
        };

        let scope = row.scope.clone();
        div()
            .id(("sidebar-row", ix))
            .h(px(32.))
            .pl(px(6. + row.depth as f32 * 16.))
            .pr(px(10.))
            .rounded(px(7.))
            .flex()
            .items_center()
            .gap(px(6.))
            .cursor_pointer()
            .when(selected, |d| d.bg(p.sidebar_selected_bg))
            .when(!selected, |d| d.hover(|d| d.bg(p.sidebar_hover_bg)))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.scope = scope.clone();
                this.sidebar_focus.focus(window, cx);
                cx.notify();
            }))
            .when(!is_all, |d| d.child(disclosure))
            .child(Icon::new(icon).size(px(17.)).text_color(icon_color))
            .child(one_line(
                div()
                    .flex_1()
                    .text_size(px(14.5))
                    .text_color(if selected { p.accent } else { p.text_primary })
                    .when(selected, |d| d.font_weight(FontWeight::MEDIUM)),
                row.name,
            ))
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(p.text_muted)
                    .child(row.count.to_string()),
            )
            .into_any_element()
    }

    pub(crate) fn render_note_list(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let focused = self.list_focus.is_focused(window);
        let query = self.query(cx);
        let title = self
            .workspace
            .as_ref()
            .map(|ws| self.scope.label(&ws.name))
            .unwrap_or_else(|| "Notes".into());
        let newest_first = self.workspace.as_ref().is_none_or(|ws| ws.newest_first);

        let header = div()
            .pt(top_inset())
            .px(px(16.))
            .pb(px(10.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(one_line(
                        div()
                            .flex_1()
                            .text_size(px(19.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_primary),
                        title,
                    ))
                    .child(
                        div()
                            .id("sort-toggle")
                            .px(px(8.))
                            .py(px(4.))
                            .rounded(px(6.))
                            .cursor_pointer()
                            .hover(|d| d.bg(p.note_hover_bg))
                            .text_size(px(12.))
                            .text_color(p.text_secondary)
                            .child(if newest_first {
                                "Newest ↓"
                            } else {
                                "Oldest ↑"
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(ws) = this.workspace.as_mut() {
                                    ws.toggle_sort_order();
                                }
                                cx.notify();
                            })),
                    ),
            )
            .child(
                Input::new(&self.search).small().cleanable(true).prefix(
                    Icon::new(IconName::Search)
                        .size(px(14.))
                        .text_color(p.text_muted),
                ),
            );

        let body = match &self.workspace {
            None => empty_message(
                p,
                if self.loading {
                    "Opening folder…"
                } else {
                    "No folder open"
                },
                "Open a folder of Markdown notes to begin.",
            ),
            Some(ws) => match ws.empty_state(&self.scope, &query) {
                Some(EmptyListState::NoSearchMatches(q)) => empty_message(
                    p,
                    "No matches",
                    &format!("Nothing in {} matches “{q}”.", self.scope.label(&ws.name)),
                ),
                Some(EmptyListState::EmptyCollection(name)) => empty_message(
                    p,
                    "This folder is empty",
                    &format!("Press New note to add the first note to {name}."),
                ),
                Some(EmptyListState::EmptyWorkspace) => empty_message(
                    p,
                    "No notes yet",
                    "This folder has no Markdown files. Press New note to start.",
                ),
                None => self.render_note_rows(&query, cx),
            },
        };

        div()
            .id("note-list")
            .track_focus(&self.list_focus)
            .key_context("NoteList")
            .on_action(
                cx.listener(|this, _: &SelectNext, window, cx| this.step_list(1, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &SelectPrev, window, cx| this.step_list(-1, window, cx)),
            )
            .on_action(cx.listener(|this, _: &FocusEditor, window, cx| {
                this.set_mode(Mode::Source, window, cx)
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(p.note_list_bg)
            .border_l_1()
            .border_r_1()
            .border_color(p.border)
            .when(focused, |d| d.border_2().border_color(p.accent))
            .child(header)
            .child(
                div()
                    .id("note-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .pb(px(12.))
                    .child(body),
            )
            .into_any_element()
    }

    fn render_note_rows(&self, query: &str, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let Some(ws) = &self.workspace else {
            return div().into_any_element();
        };
        let selected = self.buffer.as_ref().map(|b| b.path.clone());
        // shortcut: renders every row; switch to a virtual list if 10k+ note folders matter.
        let mut col = div().flex().flex_col().px(px(8.)).gap(px(2.));
        for (ix, note) in ws.visible_notes(&self.scope, query).into_iter().enumerate() {
            let is_sel = selected.as_ref() == Some(&note.path);
            let path = note.path.clone();
            // The relative path disambiguates duplicate titles, even within one folder.
            let context = note
                .has_duplicate_title
                .then(|| note.rel_path.display().to_string());
            let excerpt = if note.excerpt.is_empty() {
                "No additional text".to_owned()
            } else {
                note.excerpt.clone()
            };
            col = col.child(
                div()
                    .id(("note", ix))
                    .px(px(12.))
                    .py(px(10.))
                    .rounded(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .cursor_pointer()
                    .when(is_sel, |d| d.bg(p.note_selected_bg))
                    .when(!is_sel, |d| d.hover(|d| d.bg(p.note_hover_bg)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.list_focus.focus(window, cx);
                        this.select_note(path.clone(), window, cx);
                    }))
                    .child(one_line(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary),
                        note.title.clone(),
                    ))
                    .when_some(context, |d, ctx| {
                        d.child(one_line(
                            div().text_size(px(11.5)).text_color(p.accent_muted),
                            ctx,
                        ))
                    })
                    .child(one_line(
                        div().text_size(px(13.5)).text_color(p.text_secondary),
                        excerpt,
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(12.5))
                            .text_color(p.text_muted)
                            .when(is_sel, |d| {
                                d.child(div().size(px(6.)).rounded_full().bg(p.accent))
                            })
                            .child(note.modified_label.clone()),
                    ),
            );
        }
        col.into_any_element()
    }
}
