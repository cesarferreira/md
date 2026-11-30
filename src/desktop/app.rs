//! Marginalia window state and behaviour. Rendering lives in `view.rs`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::input::{EditorState, InputEvent, InputState};
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, PathPromptOptions, PromptLevel, Window,
};
use md::document::{Document, parse};
use md::nav::Nav;
use md::workspace::{
    AppearanceMode, CollectionNode, CollectionScope, ExternalCheck, NoteBuffer, SessionState,
    Workspace,
};

use super::theme::Palette;

gpui_kit::actions!(
    marginalia,
    [
        Save,
        NewNote,
        FocusSearch,
        OpenFolder,
        ToggleMode,
        Quit,
        SelectNext,
        SelectPrev,
        Expand,
        Collapse,
        FocusEditor,
    ]
);

const POLL_INTERVAL: Duration = Duration::from_millis(1500);
/// Full rescans run every Nth poll so files added or removed by other tools show up.
const RESCAN_EVERY: u32 = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Source,
    Preview,
}

/// A flattened, currently visible sidebar row.
#[derive(Clone)]
pub struct SidebarRow {
    pub scope: CollectionScope,
    pub name: String,
    pub depth: usize,
    pub count: usize,
    pub has_children: bool,
    pub color_index: usize,
}

type Continuation = Box<dyn FnOnce(&mut Marginalia, &mut Window, &mut Context<Marginalia>)>;

pub struct Marginalia {
    pub(crate) focus: FocusHandle,
    pub(crate) sidebar_focus: FocusHandle,
    pub(crate) list_focus: FocusHandle,
    pub(crate) session: SessionState,
    session_path: Option<PathBuf>,
    pub(crate) workspace: Option<Workspace>,
    pub(crate) workspace_error: Option<String>,
    pub(crate) loading: bool,
    pub(crate) scope: CollectionScope,
    pub(crate) expanded: HashSet<PathBuf>,
    pub(crate) search: Entity<InputState>,
    pub(crate) editor: Entity<EditorState>,
    pub(crate) preview_scroll: gpui_kit::ScrollHandle,
    pub(crate) buffer: Option<NoteBuffer>,
    pub(crate) mode: Mode,
    preview_cache: Option<(String, Rc<Document>)>,
    pub(crate) status: Option<String>,
    pub(crate) palette: Palette,
    prompting: bool,
    ticks: u32,
}

impl Marginalia {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let session_path = SessionState::default_path();
        let session = session_path
            .as_deref()
            .map(SessionState::load_from)
            .unwrap_or_default();

        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search notes"));
        cx.subscribe_in(&search, window, |_, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();

        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language("markdown")
                .soft_wrap(true)
                .line_number(false)
                .folding(false)
        });
        cx.subscribe_in(
            &editor,
            window,
            |this, editor, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change)
                    && let Some(buffer) = this.buffer.as_mut()
                {
                    buffer.set_text(editor.read(cx).value().to_string());
                    cx.notify();
                }
            },
        )
        .detach();

        cx.observe_window_appearance(window, |this, window, cx| this.apply_theme(window, cx))
            .detach();

        let weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |this, cx| this.request_quit(window, cx))
                .unwrap_or(true)
        });

        // Poll the open note for external edits and periodically rescan the folder.
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_INTERVAL).await;
                if this
                    .update_in(cx, |this, window, cx| this.poll(window, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        let mut this = Self {
            focus: cx.focus_handle(),
            sidebar_focus: cx.focus_handle(),
            list_focus: cx.focus_handle(),
            palette: Palette::for_mode(session.appearance, window),
            session,
            session_path,
            workspace: None,
            workspace_error: None,
            loading: false,
            scope: CollectionScope::AllNotes,
            expanded: HashSet::new(),
            search,
            editor,
            preview_scroll: gpui_kit::ScrollHandle::new(),
            buffer: None,
            mode: Mode::Preview,
            preview_cache: None,
            status: None,
            prompting: false,
            ticks: 0,
        };
        this.apply_theme(window, cx);
        if let Some(root) = this.session.last_workspace.clone() {
            let restore = this.session.selected_note.clone();
            this.load_workspace(root, restore, window, cx);
        }
        this
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.buffer.as_ref().is_some_and(NoteBuffer::is_dirty)
    }

    fn save_session(&self) {
        if let Some(path) = &self.session_path {
            // Losing UI prefs is not worth interrupting the user for.
            let _ = self.session.save_to(path);
        }
    }

    pub(crate) fn set_pane_widths(&mut self, sidebar: f32, list: f32) {
        self.session.sidebar_width = sidebar;
        self.session.note_list_width = list;
    }

    pub(crate) fn apply_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = Palette::for_mode(self.session.appearance, window);
        let mode = if self.palette.is_dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        Theme::change(mode, Some(window), cx);
        cx.notify();
    }

    pub(crate) fn cycle_appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.session.appearance = match self.session.appearance {
            AppearanceMode::System => AppearanceMode::Light,
            AppearanceMode::Light => AppearanceMode::Dark,
            AppearanceMode::Dark => AppearanceMode::System,
        };
        self.save_session();
        self.apply_theme(window, cx);
    }

    pub(crate) fn query(&self, cx: &App) -> String {
        self.search.read(cx).value().to_string()
    }

    fn visible_paths(&self, cx: &App) -> Vec<PathBuf> {
        let query = self.query(cx);
        self.workspace
            .as_ref()
            .map(|ws| {
                ws.visible_notes(&self.scope, &query)
                    .into_iter()
                    .map(|n| n.path.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(crate) fn sidebar_rows(&self) -> Vec<SidebarRow> {
        fn walk(
            nodes: &[CollectionNode],
            expanded: &HashSet<PathBuf>,
            out: &mut Vec<SidebarRow>,
            top: &mut usize,
            inherited: Option<usize>,
        ) {
            for node in nodes {
                let color_index = inherited.unwrap_or_else(|| {
                    *top += 1;
                    *top - 1
                });
                out.push(SidebarRow {
                    scope: CollectionScope::Folder(node.rel_path.clone()),
                    name: node.name.clone(),
                    depth: node.depth,
                    count: node.note_count,
                    has_children: !node.children.is_empty(),
                    color_index,
                });
                if expanded.contains(&node.rel_path) {
                    walk(&node.children, expanded, out, top, Some(color_index));
                }
            }
        }
        let mut rows = Vec::new();
        if let Some(ws) = &self.workspace {
            rows.push(SidebarRow {
                scope: CollectionScope::AllNotes,
                name: "All notes".into(),
                depth: 0,
                count: ws.total_notes(),
                has_children: false,
                color_index: 0,
            });
            let mut top = 0;
            walk(&ws.collections, &self.expanded, &mut rows, &mut top, None);
        }
        rows
    }

    /// Run `then` once unsaved changes are saved or discarded; do nothing on Cancel.
    fn with_clean_buffer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: Continuation,
    ) {
        if !self.is_dirty() {
            then(self, window, cx);
            return;
        }
        if self.prompting {
            return;
        }
        self.prompting = true;
        let name = self
            .buffer
            .as_ref()
            .and_then(|b| b.path.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "this note".into());
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Save changes to “{name}”?"),
            Some("Your changes will be lost if you don’t save them."),
            &["Save", "Discard", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let choice = answer.await.ok();
            let _ = this.update_in(cx, |this, window, cx| {
                this.prompting = false;
                match choice {
                    Some(0) => {
                        if this.save(cx) {
                            then(this, window, cx);
                        }
                    }
                    Some(1) => {
                        this.buffer = None;
                        then(this, window, cx);
                    }
                    _ => {}
                }
            });
        })
        .detach();
    }

    /// Returns whether the window may close now; otherwise asks first and quits after.
    pub(crate) fn request_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.save_session();
        if !self.is_dirty() {
            return true;
        }
        self.with_clean_buffer(
            window,
            cx,
            Box::new(|this, _, cx| {
                this.save_session();
                cx.quit();
            }),
        );
        false
    }

    fn load_workspace(
        &mut self,
        root: PathBuf,
        restore: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.loading = true;
        self.workspace_error = None;
        let task = cx.background_executor().spawn({
            let root = root.clone();
            async move { Workspace::open(&root) }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.loading = false;
                this.buffer = None;
                this.preview_cache = None;
                this.editor.update(cx, |e, cx| e.set_value("", window, cx));
                match result {
                    Ok(ws) => {
                        this.session.record_workspace(&ws.root);
                        this.workspace = Some(ws);
                        this.scope = CollectionScope::AllNotes;
                        this.expanded.clear();
                        if let Some(path) = restore.filter(|p| p.is_file()) {
                            this.open_note(&path, window, cx);
                        }
                        this.save_session();
                    }
                    Err(err) => {
                        this.workspace = None;
                        this.workspace_error =
                            Some(format!("Couldn’t open {}: {err:#}", root.display()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn prompt_open_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut picked))) = paths.await else {
                return;
            };
            let Some(root) = picked.pop() else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                this.with_clean_buffer(
                    window,
                    cx,
                    Box::new(move |this, window, cx| this.load_workspace(root, None, window, cx)),
                );
            });
        })
        .detach();
    }

    fn rescan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.workspace.as_ref().map(|ws| ws.root.clone()) else {
            return;
        };
        let task = cx
            .background_executor()
            .spawn(async move { Workspace::open(&root) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let (Ok(mut fresh), Some(current)) = (result, this.workspace.as_ref())
                    && fresh.root == current.root
                {
                    if fresh.newest_first != current.newest_first {
                        fresh.toggle_sort_order();
                    }
                    this.workspace = Some(fresh);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn poll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ticks = self.ticks.wrapping_add(1);
        if self.ticks % RESCAN_EVERY == 0 && !self.loading {
            self.rescan(window, cx);
        }
        let Some(buffer) = self.buffer.as_mut() else {
            return;
        };
        match buffer.check_external() {
            ExternalCheck::Unchanged => {}
            ExternalCheck::ReloadedClean => {
                let text = buffer.text().to_owned();
                let path = buffer.path.clone();
                self.editor
                    .update(cx, |e, cx| e.set_value(text, window, cx));
                if let Some(ws) = self.workspace.as_mut() {
                    let _ = ws.refresh_note(&path);
                }
                cx.notify();
            }
            ExternalCheck::ConflictWithDirty
            | ExternalCheck::DeletedWhileClean
            | ExternalCheck::DeletedWhileDirty => cx.notify(),
        }
    }

    pub(crate) fn open_note(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        match NoteBuffer::open(path) {
            Ok(buffer) => {
                let text = buffer.text().to_owned();
                self.preview_scroll
                    .set_offset(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)));
                self.buffer = Some(buffer);
                self.status = None;
                self.editor
                    .update(cx, |e, cx| e.set_value(text, window, cx));
                self.session.selected_note = Some(path.to_path_buf());
                self.save_session();
            }
            Err(err) => self.status = Some(format!("{err:#}")),
        }
        cx.notify();
    }

    pub(crate) fn select_note(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.buffer.as_ref().is_some_and(|b| b.path == path) {
            return;
        }
        self.with_clean_buffer(
            window,
            cx,
            Box::new(move |this, window, cx| this.open_note(&path, window, cx)),
        );
    }

    /// Saves the open note; on failure the buffer stays dirty and the cause is shown.
    pub(crate) fn save(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(buffer) = self.buffer.as_mut() else {
            return true;
        };
        let result = buffer.save();
        let path = buffer.path.clone();
        cx.notify();
        match result {
            Ok(_) => {
                self.status = None;
                if let Some(ws) = self.workspace.as_mut() {
                    let _ = ws.refresh_note(&path);
                }
                true
            }
            Err(err) => {
                self.status = Some(format!("Couldn’t save: {err:#}"));
                false
            }
        }
    }

    pub(crate) fn new_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspace.is_none() {
            return;
        }
        self.with_clean_buffer(
            window,
            cx,
            Box::new(|this, window, cx| {
                let scope = this.scope.clone();
                let Some(ws) = this.workspace.as_mut() else {
                    return;
                };
                match ws.create_note(&scope, "Untitled") {
                    Ok(path) => {
                        this.search.update(cx, |s, cx| s.set_value("", window, cx));
                        this.open_note(&path, window, cx);
                        this.mode = Mode::Source;
                        this.editor.update(cx, |e, cx| {
                            let end = e.text().len();
                            e.set_selected_range(end..end, cx);
                            e.focus(window, cx);
                        });
                    }
                    Err(err) => this.status = Some(format!("Couldn’t create note: {err:#}")),
                }
                cx.notify();
            }),
        );
    }

    pub(crate) fn set_mode(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        self.mode = mode;
        if mode == Mode::Source {
            self.editor.update(cx, |e, cx| e.focus(window, cx));
        }
        cx.notify();
    }

    pub(crate) fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |s, cx| s.focus(window, cx));
    }

    pub(crate) fn handle_link(&mut self, nav: Nav, window: &mut Window, cx: &mut Context<Self>) {
        match nav {
            Nav::External(url) => {
                let _ = open::that_detached(url);
            }
            Nav::File {
                path,
                markdown: true,
                ..
            } if path.is_file() => self.select_note(path, window, cx),
            Nav::File { path, .. } => {
                let _ = open::that_detached(path);
            }
            // shortcut: in-page anchors don't scroll yet; add once preview tracks heading offsets.
            Nav::Scroll(_) => {}
        }
    }

    /// Parsed preview of the current (possibly unsaved) buffer, cached by text.
    pub(crate) fn preview_doc(&mut self) -> Option<Rc<Document>> {
        let text = self.buffer.as_ref()?.text();
        if let Some((cached, doc)) = &self.preview_cache
            && cached == text
        {
            return Some(doc.clone());
        }
        let doc = Rc::new(parse(text));
        self.preview_cache = Some((text.to_owned(), doc.clone()));
        Some(doc)
    }

    pub(crate) fn reload_from_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(b) = self.buffer.as_mut() {
            match b.reload_from_disk() {
                Ok(()) => {
                    let text = b.text().to_owned();
                    self.editor
                        .update(cx, |e, cx| e.set_value(text, window, cx));
                }
                Err(err) => self.status = Some(format!("{err:#}")),
            }
        }
        cx.notify();
    }

    pub(crate) fn save_copy(&mut self, cx: &mut Context<Self>) {
        if let Some(b) = self.buffer.as_mut() {
            match b.save_copy() {
                Ok(path) => {
                    self.session.selected_note = Some(path.clone());
                    if let Some(ws) = self.workspace.as_mut() {
                        let _ = ws.refresh_note(&path);
                    }
                }
                Err(err) => self.status = Some(format!("Couldn’t save a copy: {err:#}")),
            }
        }
        cx.notify();
    }

    pub(crate) fn overwrite(&mut self, cx: &mut Context<Self>) {
        if let Some(b) = self.buffer.as_mut() {
            let path = b.path.clone();
            match b.overwrite_disk() {
                Ok(_) => {
                    if let Some(ws) = self.workspace.as_mut() {
                        let _ = ws.refresh_note(&path);
                    }
                }
                Err(err) => self.status = Some(format!("Couldn’t save: {err:#}")),
            }
        }
        cx.notify();
    }

    pub(crate) fn step_sidebar(&mut self, delta: isize, cx: &mut Context<Self>) {
        let rows = self.sidebar_rows();
        if rows.is_empty() {
            return;
        }
        let current = rows.iter().position(|r| r.scope == self.scope).unwrap_or(0) as isize;
        let next = (current + delta).clamp(0, rows.len() as isize - 1) as usize;
        self.scope = rows[next].scope.clone();
        cx.notify();
    }

    pub(crate) fn step_list(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let paths = self.visible_paths(cx);
        if paths.is_empty() {
            return;
        }
        let current = self
            .buffer
            .as_ref()
            .and_then(|b| paths.iter().position(|p| *p == b.path));
        let next = match current {
            Some(i) => (i as isize + delta).clamp(0, paths.len() as isize - 1) as usize,
            None => 0,
        };
        self.select_note(paths[next].clone(), window, cx);
    }

    pub(crate) fn toggle_expanded(&mut self, rel: &Path, cx: &mut Context<Self>) {
        if !self.expanded.remove(rel) {
            self.expanded.insert(rel.to_path_buf());
        }
        cx.notify();
    }

    pub(crate) fn set_expanded(&mut self, expand: bool, cx: &mut Context<Self>) {
        if let CollectionScope::Folder(rel) = &self.scope {
            if expand {
                self.expanded.insert(rel.clone());
            } else if !self.expanded.remove(rel) {
                // Collapsing a closed folder moves selection to its parent.
                self.scope = match rel.parent().filter(|p| !p.as_os_str().is_empty()) {
                    Some(parent) => CollectionScope::Folder(parent.to_path_buf()),
                    None => CollectionScope::AllNotes,
                };
            }
            cx.notify();
        }
    }
}
