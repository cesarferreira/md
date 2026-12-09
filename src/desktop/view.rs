//! The three-pane desktop workspace.

use std::path::Path;

use md::workspace::{AppearanceMode, CollectionScope, EmptyListState, ExternalState};
use rune::{Align, Color, Cx, El, ScrollSpec, TextStyle, Tx, col, el, row, text, text_input};
use rune_kit::{Kit, ScrollBar, ScrollBarStyle, SplitPane};

use super::app::{Intent, Mode, PromptChoice, SidebarRow, State};
use super::preview::Preview;
use super::theme::Palette;

const DIVIDER_WIDTH: f32 = 1.0;
const SIDEBAR_MIN: f32 = 180.0;
const LIST_MIN: f32 = 220.0;
const EDITOR_MIN: f32 = 280.0;
const PREVIEW_MAX: f32 = 720.0;
const PREVIEW_PADDING: f32 = 28.0;

pub(super) fn collection_key(scope: &CollectionScope) -> String {
    match scope {
        CollectionScope::AllNotes => "all-notes".into(),
        CollectionScope::Folder(path) => format!("collection-{path:?}"),
    }
}

pub(super) fn note_key(path: &Path) -> String {
    format!("note-{path:?}")
}

pub(super) fn render(s: &State, cx: &mut Cx<State>) -> El {
    let p = Palette::for_mode(s.session.appearance, cx.system_dark());
    let kit = Kit::neutral(p.is_dark);
    cx.focus_ring(2.0, -2.0, p.accent);
    let width = cx
        .layout_with("workspace", |[_, _, width, _]| width)
        .unwrap_or(1240.0)
        .max(760.0);
    let available = width - DIVIDER_WIDTH;
    let right_min = LIST_MIN + DIVIDER_WIDTH + EDITOR_MIN;
    let sidebar_width = s
        .session
        .sidebar_width
        .clamp(SIDEBAR_MIN, 420.0_f32.min(available - right_min));
    let remaining = available - sidebar_width - DIVIDER_WIDTH;
    let list_width = s
        .session
        .note_list_width
        .clamp(LIST_MIN, 520.0_f32.min(remaining - EDITOR_MIN));
    let preview_width =
        (remaining - list_width).clamp(EDITOR_MIN, PREVIEW_MAX) - 2.0 * PREVIEW_PADDING;
    let right = SplitPane::horizontal(
        list_width / remaining,
        notes(s, p),
        editor(s, p, preview_width),
    )
    .key("note-split")
    .min_sizes(LIST_MIN, EDITOR_MIN)
    .divider_color(p.border)
    .label("Resize note list and editor")
    .tab_stop(true)
    .on_change(move |s: &mut State, ratio| {
        s.session.note_list_width = (ratio * remaining).clamp(LIST_MIN, 520.0);
    })
    .build(&kit);
    let panes = SplitPane::horizontal(sidebar_width / available, sidebar(s, p), right)
        .key("sidebar-split")
        .min_sizes(SIDEBAR_MIN, right_min)
        .divider_color(p.border)
        .label("Resize collections")
        .tab_stop(true)
        .on_change(move |s: &mut State, ratio| {
            s.session.sidebar_width = (ratio * available).clamp(SIDEBAR_MIN, 420.0);
        })
        .build(&kit);
    let root = el()
        .key("workspace")
        .w_full()
        .h_full()
        .fill(p.editor_bg)
        .child(panes);
    if s.pending.is_some() {
        root.child(unsaved_prompt(p))
    } else {
        root
    }
}

fn label(value: impl Into<String>, size: f32, weight: f32, color: Color) -> El {
    text(value).font(TextStyle::new(size, weight)).color(color)
}

fn button(
    key: &str,
    title: &str,
    p: Palette,
    action: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    row()
        .key(key)
        .radius(7.0)
        .px(10.0)
        .py(6.0)
        .center_y()
        .hover_fill(p.sidebar_hover_bg)
        .role("button")
        .label(title)
        .focusable(true)
        .child(label(title, 13.0, 500.0, p.text_primary))
        .on_press_tx(action)
}

fn message(title: &str, detail: &str, p: Palette) -> El {
    col()
        .w_full()
        .max_w(440.0)
        .padding(20.0)
        .gap(6.0)
        .child(label(title, 15.0, 600.0, p.text_primary).wrap())
        .child(label(detail, 13.0, 400.0, p.text_secondary).wrap())
}

fn sidebar(s: &State, p: Palette) -> El {
    let name = s.workspace.as_ref().map_or("md", |ws| ws.name.as_str());
    let mut collections = col().gap(2.0);
    for (i, entry) in s.sidebar_rows().into_iter().enumerate() {
        if i == 1 {
            collections = collections.child(
                label("COLLECTIONS", 11.5, 650.0, p.text_muted)
                    .px(10.0)
                    .pt(18.0)
                    .pb(6.0),
            );
        }
        collections = collections.child(collection_row(s, entry, p));
    }
    let appearance = match s.session.appearance {
        AppearanceMode::System => "Appearance: System",
        AppearanceMode::Light => "Appearance: Light",
        AppearanceMode::Dark => "Appearance: Dark",
    };
    col()
        .fill(p.sidebar_bg)
        .padding(12.0)
        .gap(6.0)
        .child(
            label(name, 19.0, 700.0, p.text_primary)
                .truncate()
                .px(8.0)
                .py(8.0),
        )
        .child(button(
            "folder-picker",
            "Open Folder…",
            p,
            State::pick_folder,
        ))
        .child(
            button("new-note", "New Note", p, State::new_note)
                .disabled(s.workspace.is_none() || s.loading),
        )
        .child(
            col()
                .key("collections")
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(collections),
        )
        .child(button("appearance", appearance, p, State::cycle_appearance))
}

fn collection_row(s: &State, entry: SidebarRow, p: Palette) -> El {
    let key = collection_key(&entry.scope);
    let selected = s.scope == entry.scope;
    let is_all = entry.scope == CollectionScope::AllNotes;
    let scope = entry.scope.clone();
    let mut item = row()
        .key(key)
        .min_w(0.0)
        .h(32.0)
        .center_y()
        .gap(6.0)
        .radius(7.0)
        .pl(6.0 + entry.depth as f32 * 16.0)
        .pr(8.0)
        .fill(if selected {
            p.sidebar_selected_bg
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(if selected {
            p.sidebar_selected_bg
        } else {
            p.sidebar_hover_bg
        })
        .role("button")
        .label(format!("{}, {} notes", entry.name, entry.count))
        .focusable(true)
        .on_press_tx(move |s: &mut State, tx| {
            s.select_collection(scope.clone(), false, tx);
        });
    if let CollectionScope::Folder(path) = entry.scope {
        let disclosure = if entry.has_children {
            let expanded = s.expanded.contains(&path);
            let title = if expanded { "Collapse" } else { "Expand" };
            button(
                &format!("disclosure-{path:?}"),
                if expanded { "▾" } else { "▸" },
                p,
                move |s, _| s.toggle_folder(&path),
            )
            .label(format!("{title} {}", entry.name))
            .w(22.0)
            .px(0.0)
            .justify_center()
        } else {
            el().w(22.0)
        };
        item = item.child(disclosure);
    }
    item.child(label(
        if is_all { "▤" } else { "▪" },
        15.0,
        600.0,
        p.collection_icon_color(&entry.name, entry.color_index),
    ))
    .child(
        label(
            entry.name,
            14.0,
            if selected { 600.0 } else { 400.0 },
            p.text_primary,
        )
        .min_w(0.0)
        .grow(1.0)
        .truncate(),
    )
    .child(label(
        entry.count.to_string(),
        12.0,
        400.0,
        p.text_secondary,
    ))
}

fn notes(s: &State, p: Palette) -> El {
    let ws = s.workspace.as_ref();
    let title = ws.map_or_else(|| "Notes".to_owned(), |ws| s.scope.label(&ws.name));
    let sort = if ws.is_none_or(|ws| ws.newest_first) {
        "Newest ↓"
    } else {
        "Oldest ↑"
    };
    let search = text_input(&s.search, TextStyle::new(13.0, 400.0))
        .key("search")
        .label("Search notes")
        .single_line()
        .on_edit(|s: &mut State| &mut s.search)
        .color(p.text_primary)
        .placeholder("Search notes", p.text_muted)
        .align_y(Align::Center)
        .fill(p.editor_bg)
        .radius(7.0)
        .border(1.0, p.border)
        .h(32.0)
        .px(9.0)
        .disabled(ws.is_none());
    let mut search_row = row().center_y().gap(4.0).child(search.grow(1.0).min_w(0.0));
    if !s.search.text.is_empty() {
        search_row = search_row.child(button("clear-search", "Clear", p, |s, tx| {
            s.search = Default::default();
            s.focus_search(tx);
        }));
    }
    let header = col()
        .px(12.0)
        .py(12.0)
        .gap(9.0)
        .child(
            row()
                .center_y()
                .gap(3.0)
                .child(
                    label(title, 19.0, 700.0, p.text_primary)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                )
                .child(
                    button("sort", sort, p, |s, _| {
                        if let Some(ws) = &mut s.workspace {
                            ws.toggle_sort_order();
                        }
                    })
                    .disabled(ws.is_none()),
                ),
        )
        .child(search_row);

    let body = if s.loading {
        message("Opening folder…", "Indexing Markdown notes.", p)
    } else if let Some(ws) = ws {
        match ws.empty_state(&s.scope, &s.search.text) {
            Some(EmptyListState::EmptyWorkspace) => {
                message("No notes yet", "Press New Note to start.", p)
            }
            Some(EmptyListState::EmptyCollection(name)) => message(
                "This folder is empty",
                &format!("Press New Note to add a note to {name}."),
                p,
            ),
            Some(EmptyListState::NoSearchMatches(query)) => {
                message("No matches", &format!("No notes match “{query}”."), p)
            }
            None => col().gap(2.0).px(7.0).pb(12.0).children(
                ws.visible_notes(&s.scope, &s.search.text)
                    .into_iter()
                    .map(|note| {
                        let path = note.path.clone();
                        let key = note_key(&path);
                        let selected = s.buffer.as_ref().is_some_and(|buffer| buffer.path == path);
                        let mut item = col()
                            .key(key.clone())
                            .px(11.0)
                            .py(9.0)
                            .gap(3.0)
                            .radius(8.0)
                            .fill(if selected {
                                p.note_selected_bg
                            } else {
                                Color::TRANSPARENT
                            })
                            .hover_fill(if selected {
                                p.note_selected_bg
                            } else {
                                p.note_hover_bg
                            })
                            .role("button")
                            .label(&note.title)
                            .focusable(true)
                            .child(label(&note.title, 15.0, 600.0, p.text_primary).truncate())
                            .on_press_tx(move |s: &mut State, tx| {
                                s.request(Intent::OpenNote(path.clone()), tx);
                                if s.pending.is_none() {
                                    tx.focus(key.clone(), false);
                                }
                            });
                        if note.has_duplicate_title {
                            item = item.child(
                                label(note.rel_path.to_string_lossy(), 11.5, 400.0, p.accent_muted)
                                    .truncate(),
                            );
                        }
                        if !note.excerpt.is_empty() {
                            item = item.child(
                                label(&note.excerpt, 13.0, 400.0, p.text_secondary).truncate(),
                            );
                        }
                        item.child(
                            label(&note.modified_label, 12.0, 400.0, p.text_muted).truncate(),
                        )
                    }),
            ),
        }
    } else {
        message(
            "No folder open",
            "Open a folder of Markdown notes to begin.",
            p,
        )
    };
    col().key("notes").fill(p.note_list_bg).child(header).child(
        col()
            .key("note-list-scroll")
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .child(body),
    )
}

fn editor(s: &State, p: Palette, preview_width: f32) -> El {
    let Some(buffer) = &s.buffer else {
        let content = if s.workspace.is_some() {
            message("No note selected", "Choose a note, or press New Note.", p)
        } else {
            col()
                .w_full()
                .max_w(440.0)
                .child(message(
                    "Welcome to md",
                    "Open an existing folder of Markdown notes.",
                    p,
                ))
                .child(
                    button("welcome-open", "Open Folder…", p, State::pick_folder)
                        .self_center()
                        .fill(p.note_selected_bg),
                )
        };
        return col()
            .fill(p.editor_bg)
            .children(banner(s, p))
            .child(col().grow(1.0).center().child(content));
    };
    let mut toolbar = row()
        .w_full()
        .px(16.0)
        .min_h(52.0)
        .gap(8.0)
        .center_y()
        .justify_end();
    if s.is_dirty() {
        toolbar = toolbar.child(label("Edited", 12.0, 500.0, p.text_secondary));
    }
    let mode_switch = row()
        .radius(9.0)
        .padding(3.0)
        .fill(p.pill_track_bg)
        .children(
            [
                (Mode::Preview, "preview-mode", "Preview"),
                (Mode::Source, "source-mode", "Source"),
            ]
            .into_iter()
            .map(|(mode, key, name)| {
                button(key, name, p, move |s, tx| s.set_mode(mode, tx)).fill(if s.mode == mode {
                    p.pill_active_bg
                } else {
                    Color::TRANSPARENT
                })
            }),
        );
    toolbar = toolbar.child(mode_switch);
    let content = match s.mode {
        Mode::Source => col().grow(1.0).min_h(0.0).center_y().child(
            text_input(&s.editor, TextStyle::new(15.0, 400.0).lh(23.0))
                .key("editor")
                .label("Markdown source")
                .w_full()
                .max_w(760.0)
                .h_full()
                .px(24.0)
                .pt(8.0)
                .pb(22.0)
                .color(p.text_primary)
                .selection_color(p.note_selected_bg)
                .on_edit(|s: &mut State| &mut s.editor)
                .on_input_change(State::edit_changed),
        ),
        Mode::Preview => {
            let mut article = col()
                .w_full()
                .max_w(PREVIEW_MAX)
                .px(PREVIEW_PADDING)
                .pt(6.0)
                .pb(64.0)
                .gap(7.0)
                .self_center();
            if let Some(ws) = &s.workspace {
                if let Ok(relative) = buffer.path.strip_prefix(&ws.root)
                    && let Some(folder) = relative
                        .parent()
                        .filter(|path| !path.as_os_str().is_empty())
                {
                    article = article.child(
                        label(folder.display().to_string(), 14.0, 500.0, p.accent).truncate(),
                    );
                }
                if let Some(note) = ws.notes.iter().find(|note| note.path == buffer.path) {
                    article = article.child(label(&note.modified_label, 13.0, 400.0, p.text_muted));
                }
            }
            col()
                .key("note-content")
                .focusable(true)
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(article.child(Preview::new(s, p, preview_width).render()))
                .scroll_bar_styled(
                    ScrollBarStyle::native(p.text_muted, p.text_secondary)
                        .inside()
                        .always_visible(),
                )
        }
    };
    col()
        .fill(p.editor_bg)
        .child(toolbar)
        .children(banner(s, p))
        .child(content)
}

fn banner(s: &State, p: Palette) -> Option<El> {
    let state = s.buffer.as_ref().map(|b| &b.external_state);
    let conflict = matches!(
        state,
        Some(ExternalState::ModifiedOnDisk { .. } | ExternalState::DeletedOnDisk)
    );
    let message = s.status.as_deref().or(match state {
        Some(ExternalState::ModifiedOnDisk { .. }) => {
            Some("This note changed on disk while you were editing.")
        }
        Some(ExternalState::DeletedOnDisk) => {
            Some("This note was deleted on disk. Save to restore it.")
        }
        _ => None,
    })?;
    let mut banner = col()
        .gap(6.0)
        .padding(10.0)
        .radius(7.0)
        .fill(if conflict { p.warning_bg } else { p.danger_bg })
        .border(
            1.0,
            if conflict {
                p.warning_border
            } else {
                p.danger_bg
            },
        )
        .child(
            label(
                message,
                13.0,
                400.0,
                if conflict {
                    p.warning_text
                } else {
                    p.danger_text
                },
            )
            .wrap(),
        );
    if conflict {
        let deleted = matches!(state, Some(ExternalState::DeletedOnDisk));
        let mut actions = row().flex_wrap().gap(4.0);
        if !deleted {
            actions = actions.child(button("reload", "Use Disk Version", p, State::reload));
        }
        actions = actions
            .child(button("save-copy", "Save a Copy", p, State::save_copy))
            .child(button(
                "overwrite",
                if deleted { "Save" } else { "Keep Mine" },
                p,
                State::overwrite,
            ));
        banner = banner.child(actions);
    }
    Some(col().px(14.0).pb(8.0).child(banner))
}

fn unsaved_prompt(p: Palette) -> El {
    let actions = row().gap(6.0).justify_end().children(
        [
            ("cancel", "Cancel", PromptChoice::Cancel),
            ("discard", "Discard", PromptChoice::Discard),
            ("save", "Save", PromptChoice::Save),
        ]
        .into_iter()
        .map(|(key, title, choice)| button(key, title, p, move |s, tx| s.answer(choice, tx))),
    );
    col()
        .key("unsaved-overlay")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(Color::BLACK.alpha(0.32))
        .center()
        .hit()
        .child(
            col()
                .key("unsaved-dialog")
                .role("dialog")
                .label("Save changes?")
                .modal_tx(false, |s: &mut State, tx| {
                    s.answer(PromptChoice::Cancel, tx)
                })
                .w(360.0)
                .fill(p.editor_bg)
                .border(1.0, p.border)
                .radius(12.0)
                .padding(14.0)
                .child(message(
                    "Save changes?",
                    "Save this note before continuing?",
                    p,
                ))
                .child(actions),
        )
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use md::workspace::Workspace;
    use rune::{Env, GesturePhase, Runtime, WheelEvent};

    use super::*;

    fn click(rt: &mut Runtime<State>, key: &str) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
        rt.settle_all();
        rt.frame(0.0);
    }

    #[test]
    fn selecting_a_collection_opens_its_own_readme() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let folder = PathBuf::from("ideas");
        let nested = folder.join("worktree");
        fs::create_dir_all(root.join(&nested)).unwrap();
        let readme = root.join(&nested).join("readme.md");
        let other = root.join("README.md");
        fs::write(&readme, "# Worktree overview\n").unwrap();
        fs::write(&other, "# Workspace overview\n").unwrap();

        let mut state = State::new(None);
        state.workspace = Some(Workspace::open(root).unwrap());
        state.expanded.insert(folder.clone());
        let mut rt = Runtime::new(state, render, (1240.0, 800.0), Env::new(false, 1.0));
        rt.frame(0.0);

        click(&mut rt, "all-notes");
        click(&mut rt, &collection_key(&CollectionScope::Folder(folder)));
        assert!(rt.find("note-content").is_none());

        let collection = collection_key(&CollectionScope::Folder(nested));
        click(&mut rt, &collection);
        assert!(rt.find("heading-worktree-overview").is_some());
        assert!(rt.find(&note_key(&other)).is_none());

        click(&mut rt, "all-notes");
        click(&mut rt, &note_key(&other));
        click(&mut rt, "source-mode");
        click(&mut rt, "editor");
        rt.paste("draft");
        rt.frame(0.02);

        click(&mut rt, &collection);
        assert!(rt.find("unsaved-dialog").is_some());
        click(&mut rt, "cancel");
        assert!(rt.find(&note_key(&other)).is_some());
        assert!(rt.find("editor").is_some());

        click(&mut rt, &collection);
        click(&mut rt, "save");
        assert!(fs::read_to_string(&other).unwrap().contains("draft"));
        click(&mut rt, "preview-mode");
        assert!(rt.find("heading-worktree-overview").is_some());
        assert!(rt.find(&note_key(&other)).is_none());
    }

    #[test]
    fn long_markdown_preview_scrolls_with_trackpad_and_scrollbar() {
        let dir = tempfile::tempdir().unwrap();
        let note = dir.path().join("ideas.md");
        let mut markdown = String::from("# Ideas\n\n| Idea | Pitch |\n| --- | --- |\n");
        for _ in 0..30 {
            markdown.push_str("| [My idea](#ideas) | A long note that goes below the fold |\n");
        }
        markdown.push_str("\n## End of ideas\n");
        fs::write(&note, markdown).unwrap();
        let mut rt = Runtime::new(
            State::new(None),
            render,
            (1240.0, 800.0),
            Env::new(false, 1.0),
        );
        rt.update(|s, tx| s.open_note(&note, tx));
        rt.frame(0.0);
        rt.settle_all();
        rt.frame(0.0);
        let (x, y) = rt.find("note-content").unwrap();
        let (_, before) = rt.find("heading-end-of-ideas").unwrap();
        for (phase, delta) in [
            (GesturePhase::Began, 0.0),
            (GesturePhase::Moved, -200.0),
            (GesturePhase::Ended, 0.0),
        ] {
            rt.wheel_event(
                WheelEvent::new(0.0, delta)
                    .at(x, y)
                    .phase(phase)
                    .precise(true),
            );
            rt.frame(0.02);
        }
        rt.frame(0.02);
        rt.settle_all();
        rt.frame(0.0);
        let (_, after) = rt.find("heading-end-of-ideas").unwrap();
        assert!(
            after < before,
            "trackpad left the heading at {after} (initially {before})"
        );

        let (thumb_x, thumb_y) = rt.find("thumb").unwrap();
        rt.pointer_move(thumb_x, thumb_y);
        rt.pointer_down(thumb_x, thumb_y);
        rt.frame(0.02);
        rt.pointer_move(thumb_x, thumb_y + 80.0);
        rt.frame(0.02);
        rt.pointer_up(thumb_x, thumb_y + 80.0);
        rt.frame(0.02);
        rt.settle_all();
        rt.frame(0.0);
        let (_, dragged) = rt.find("heading-end-of-ideas").unwrap();
        assert!(
            dragged < after,
            "dragging the scrollbar did not move the preview"
        );
    }

    #[test]
    fn nested_list_content_fits_inside_the_preview() {
        let dir = tempfile::tempdir().unwrap();
        let note = dir.path().join("nested.md");
        fs::write(
            &note,
            "1. Parent\n\n   - Child\n\n     ## A heading that should wrap in a narrow window\n",
        )
        .unwrap();
        let mut rt = Runtime::new(
            State::new(None),
            render,
            (760.0, 480.0),
            Env::new(false, 1.0),
        );
        rt.update(|s, tx| s.open_note(&note, tx));
        rt.frame(0.0);
        rt.settle_all();
        rt.frame(0.0);
        let ([pane_x, _, pane_width, _], _) = rt.presented("note-content").unwrap();
        let ([heading_x, _, heading_width, _], _) = rt
            .presented("heading-a-heading-that-should-wrap-in-a-narrow-window")
            .unwrap();
        assert!(
            heading_x + heading_width <= pane_x + pane_width - PREVIEW_PADDING + 1.0,
            "nested content extends into the preview's right padding"
        );
    }

    #[test]
    fn edits_survive_a_canceled_switch_and_save_from_the_prompt() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let first = root.join("first.md");
        let second = root.join("second.md");
        fs::write(&first, "# First\n").unwrap();
        fs::write(&second, "# Second\n").unwrap();

        let mut state = State::new(None);
        state.workspace = Some(Workspace::open(root).unwrap());
        let mut rt = Runtime::new(state, render, (760.0, 480.0), Env::new(false, 1.0));
        rt.frame(0.0);

        click(&mut rt, &note_key(&first));
        assert!(rt.find("heading-first").is_some());
        click(&mut rt, "source-mode");
        click(&mut rt, "editor");
        rt.paste("draft");
        rt.frame(0.02);
        assert_eq!(fs::read_to_string(&first).unwrap(), "# First\n");

        click(&mut rt, &note_key(&second));
        assert!(rt.find("unsaved-dialog").is_some());
        click(&mut rt, "cancel");
        assert!(rt.find("unsaved-dialog").is_none());
        assert!(rt.find("editor").is_some());

        click(&mut rt, &note_key(&second));
        click(&mut rt, "save");
        assert!(rt.find("unsaved-dialog").is_none());
        assert!(fs::read_to_string(&first).unwrap().contains("draft"));
        click(&mut rt, "preview-mode");
        assert!(rt.find("heading-second").is_some());
    }
}
