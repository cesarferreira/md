use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use md::document::{Document, parse};
use md::nav::{Nav, resolve_link};
use md::workspace::{
    AppearanceMode, CollectionNode, CollectionScope, ExternalCheck, NoteBuffer, SessionState,
    Workspace,
};
use rune::{
    AppHandle, CloseResponse, ColorScheme, FileDialogOptions, Image, ImageCache, Key, KeyEvent,
    QuitResponse, TextEdit, Tx, Waker,
};

const POLL_INTERVAL: f64 = 1.5;
const RESCAN_EVERY: u32 = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Source,
    Preview,
}

#[derive(Clone)]
pub(super) enum Intent {
    OpenFolder(PathBuf),
    OpenNote(PathBuf),
    SelectCollection {
        scope: CollectionScope,
        readme: Option<PathBuf>,
        keyboard: bool,
    },
    NewNote,
    Close,
    Quit,
}

#[derive(Clone, Copy)]
pub(super) enum PromptChoice {
    Save,
    Discard,
    Cancel,
}

pub(super) struct SidebarRow {
    pub scope: CollectionScope,
    pub name: String,
    pub depth: usize,
    pub count: usize,
    pub has_children: bool,
    pub color_index: usize,
}

pub(super) struct State {
    handle: Option<AppHandle<Self>>,
    pub session: SessionState,
    session_path: Option<PathBuf>,
    pub workspace: Option<Workspace>,
    pub loading: bool,
    pub status: Option<String>,
    pub scope: CollectionScope,
    pub expanded: HashSet<PathBuf>,
    pub search: TextEdit,
    pub editor: TextEdit,
    pub buffer: Option<NoteBuffer>,
    pub mode: Mode,
    pub preview: Document,
    pub images: Option<ImageCache>,
    pub preview_images: RefCell<HashMap<PathBuf, Image>>,
    pub details: HashSet<String>,
    pub pending: Option<Intent>,
    next_poll: f64,
    ticks: u32,
    workspace_revision: u64,
}

impl State {
    pub fn new(session_path: Option<PathBuf>) -> Self {
        Self {
            handle: None,
            session: SessionState::default(),
            session_path,
            workspace: None,
            loading: false,
            status: None,
            scope: CollectionScope::AllNotes,
            expanded: HashSet::new(),
            search: TextEdit::new(""),
            editor: TextEdit::new(""),
            buffer: None,
            mode: Mode::Preview,
            preview: Document::default(),
            images: None,
            preview_images: RefCell::default(),
            details: HashSet::new(),
            pending: None,
            next_poll: 0.0,
            ticks: 0,
            workspace_revision: 0,
        }
    }

    pub fn setup(&mut self, wake: Waker) {
        self.images = Some(ImageCache::new(wake));
    }

    pub fn color_scheme(&self) -> ColorScheme {
        match self.session.appearance {
            AppearanceMode::System => ColorScheme::System,
            AppearanceMode::Light => ColorScheme::Light,
            AppearanceMode::Dark => ColorScheme::Dark,
        }
    }

    pub fn cycle_appearance(&mut self, tx: &mut Tx) {
        self.session.appearance = match self.session.appearance {
            AppearanceMode::System => AppearanceMode::Light,
            AppearanceMode::Light => AppearanceMode::Dark,
            AppearanceMode::Dark => AppearanceMode::System,
        };
        tx.set_color_scheme(self.color_scheme());
        self.save_session();
    }

    pub fn start(
        &mut self,
        handle: AppHandle<Self>,
        workspace: Option<(PathBuf, Option<PathBuf>)>,
    ) {
        self.handle = Some(handle);
        let target = workspace.or_else(|| {
            self.session
                .last_workspace
                .clone()
                .map(|root| (root, self.session.selected_note.clone()))
        });
        if let Some((root, selected)) = target {
            self.load_workspace(root, selected);
        }
    }

    pub fn save_session(&self) {
        if let Some(path) = &self.session_path {
            let _ = self.session.save_to(path);
        }
    }

    fn load_workspace(&mut self, root: PathBuf, selected: Option<PathBuf>) {
        self.loading = true;
        self.status = None;
        self.workspace_revision += 1;
        let revision = self.workspace_revision;
        if let Some(handle) = self.handle.clone() {
            thread::spawn(move || {
                let result = Workspace::open(&root);
                handle.update_if(move |s, tx| {
                    if s.workspace_revision != revision {
                        return false;
                    }
                    s.finish_workspace(result, selected, tx);
                    true
                });
            });
        }
    }

    fn finish_workspace(
        &mut self,
        result: anyhow::Result<Workspace>,
        selected: Option<PathBuf>,
        tx: &mut Tx,
    ) {
        self.loading = false;
        match result {
            Ok(workspace) => {
                self.session.record_workspace(&workspace.root);
                self.session.selected_note = None;
                self.workspace = Some(workspace);
                self.scope = CollectionScope::AllNotes;
                self.expanded.clear();
                self.search = TextEdit::new("");
                self.buffer = None;
                self.replace_editor(tx);
                if let Some(path) = selected.filter(|path| path.is_file()) {
                    self.open_note(&path, tx);
                }
                self.save_session();
            }
            Err(error) => self.status = Some(format!("Couldn’t open folder: {error:#}")),
        }
    }

    pub fn pick_folder(&mut self, tx: &mut Tx) {
        if self.pending.is_some() || self.loading {
            return;
        }
        tx.open_folder(
            FileDialogOptions {
                title: "Open Folder".into(),
                directory: self.workspace.as_ref().map(|w| w.root.clone()),
                ..Default::default()
            },
            |s: &mut Self, result, tx| match result {
                Ok(Some(path)) => s.request(Intent::OpenFolder(path), tx),
                Ok(None) => {}
                Err(error) => s.status = Some(format!("Couldn’t open folder: {error}")),
            },
        );
    }

    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        if now < self.next_poll {
            return false;
        }
        self.next_poll = now + POLL_INTERVAL;
        tx.wake_after(Duration::from_secs_f64(POLL_INTERVAL));
        if self.loading {
            return false;
        }
        self.ticks = (self.ticks + 1) % RESCAN_EVERY;
        if self.ticks == 0 {
            self.rescan();
        }
        let Some(buffer) = self.buffer.as_mut() else {
            return false;
        };
        match buffer.check_external() {
            ExternalCheck::Unchanged => false,
            ExternalCheck::ReloadedClean => {
                let path = buffer.path.clone();
                self.replace_editor(tx);
                self.refresh_note(&path);
                true
            }
            _ => true,
        }
    }

    fn rescan(&self) {
        let (Some(workspace), Some(handle)) = (&self.workspace, self.handle.clone()) else {
            return;
        };
        let root = workspace.root.clone();
        let revision = self.workspace_revision;
        thread::spawn(move || {
            let Ok(mut fresh) = Workspace::open(root) else {
                return;
            };
            handle.update_if(move |s, _| {
                let Some(current) = &s.workspace else {
                    return false;
                };
                if s.workspace_revision != revision {
                    return false;
                }
                if current.newest_first != fresh.newest_first {
                    fresh.toggle_sort_order();
                }
                if fresh.notes == current.notes && fresh.collections == current.collections {
                    return false;
                }
                s.workspace = Some(fresh);
                true
            });
        });
    }

    fn refresh_note(&mut self, path: &Path) {
        self.workspace_revision += 1;
        if let Some(workspace) = &mut self.workspace {
            let _ = workspace.refresh_note(path);
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.buffer.as_ref().is_some_and(NoteBuffer::is_dirty)
    }

    fn replace_editor(&mut self, tx: &mut Tx) {
        let source = self.buffer.as_ref().map_or("", NoteBuffer::text);
        self.editor = TextEdit::new(source);
        self.preview = parse(source);
        self.details.clear();
        self.preview_images.get_mut().clear();
        tx.set_document_edited(self.is_dirty());
    }

    pub fn edit_changed(&mut self, tx: &mut Tx) {
        let Some(buffer) = &mut self.buffer else {
            return;
        };
        if buffer.text() != self.editor.text {
            buffer.set_text(self.editor.text.clone());
            tx.set_document_edited(buffer.is_dirty());
        }
    }

    pub fn toggle_mode(&mut self, tx: &mut Tx) {
        self.set_mode(
            if self.mode == Mode::Preview {
                Mode::Source
            } else {
                Mode::Preview
            },
            tx,
        );
    }

    pub fn set_mode(&mut self, mode: Mode, tx: &mut Tx) {
        if self.mode != mode {
            self.mode = mode;
            if mode == Mode::Preview {
                if let Some(buffer) = &self.buffer {
                    self.preview = parse(buffer.text());
                    self.preview_images.get_mut().clear();
                }
            } else if self.buffer.is_some() {
                tx.focus("editor", false);
            }
        }
    }

    pub fn focus_search(&mut self, tx: &mut Tx) {
        tx.focus("search", true);
    }

    pub fn open_note(&mut self, path: &Path, tx: &mut Tx) {
        match NoteBuffer::open(path) {
            Ok(buffer) => {
                self.buffer = Some(buffer);
                self.replace_editor(tx);
                self.status = None;
                self.session.selected_note = Some(path.to_path_buf());
                tx.scroll_to_instant("note-content", 0.0, 0.0);
                self.save_session();
            }
            Err(error) => self.status = Some(format!("Couldn’t open note: {error:#}")),
        }
    }

    pub fn new_note(&mut self, tx: &mut Tx) {
        if self.workspace.is_some() {
            self.request(Intent::NewNote, tx);
        }
    }

    fn create_note(&mut self, tx: &mut Tx) {
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        match workspace.create_note(&self.scope, "Untitled") {
            Ok(path) => {
                self.workspace_revision += 1;
                self.search = TextEdit::new("");
                self.open_note(&path, tx);
                self.mode = Mode::Source;
                let end = self.editor.text.len();
                self.editor.anchor = end;
                self.editor.focus = end;
                tx.focus("editor", false);
            }
            Err(error) => self.status = Some(format!("Couldn’t create note: {error:#}")),
        }
    }

    pub fn save(&mut self, tx: &mut Tx) -> bool {
        let Some(buffer) = &mut self.buffer else {
            return true;
        };
        match buffer.save() {
            Ok(changed) => {
                let path = buffer.path.clone();
                self.status = None;
                if changed {
                    self.refresh_note(&path);
                }
                tx.set_document_edited(false);
                true
            }
            Err(error) => {
                self.status = Some(format!("Couldn’t save: {error:#}"));
                false
            }
        }
    }

    pub fn reload(&mut self, tx: &mut Tx) {
        let Some(buffer) = &mut self.buffer else {
            return;
        };
        match buffer.reload_from_disk() {
            Ok(()) => {
                let path = buffer.path.clone();
                self.replace_editor(tx);
                self.refresh_note(&path);
                self.status = None;
            }
            Err(error) => self.status = Some(format!("Couldn’t reload note: {error:#}")),
        }
    }

    pub fn overwrite(&mut self, tx: &mut Tx) {
        let Some(buffer) = &mut self.buffer else {
            return;
        };
        let path = buffer.path.clone();
        match buffer.overwrite_disk() {
            Ok(_) => {
                self.refresh_note(&path);
                self.status = None;
                tx.set_document_edited(false);
            }
            Err(error) => self.status = Some(format!("Couldn’t save note: {error:#}")),
        }
    }

    pub fn save_copy(&mut self, tx: &mut Tx) {
        let Some(buffer) = &mut self.buffer else {
            return;
        };
        match buffer.save_copy() {
            Ok(path) => {
                self.session.selected_note = Some(path.clone());
                self.refresh_note(&path);
                self.status = None;
                tx.set_document_edited(false);
                self.save_session();
            }
            Err(error) => self.status = Some(format!("Couldn’t save a copy: {error:#}")),
        }
    }

    pub fn request(&mut self, intent: Intent, tx: &mut Tx) {
        if self.pending.is_some() {
            return;
        }
        if self.loading && !matches!(intent, Intent::Close | Intent::Quit) {
            return;
        }
        if matches!(&intent, Intent::OpenNote(path) if self.buffer.as_ref().is_some_and(|b| b.path == *path))
        {
            return;
        }
        if self.is_dirty() && !matches!(&intent, Intent::SelectCollection { readme: None, .. }) {
            self.pending = Some(intent);
        } else {
            self.apply(intent, tx);
        }
    }

    fn apply(&mut self, intent: Intent, tx: &mut Tx) {
        match intent {
            Intent::OpenFolder(path) => self.load_workspace(path, None),
            Intent::OpenNote(path) => self.open_note(&path, tx),
            Intent::SelectCollection {
                scope,
                readme,
                keyboard,
            } => {
                let key = super::view::collection_key(&scope);
                self.scope = scope;
                if let Some(path) = readme {
                    self.open_note(&path, tx);
                }
                tx.focus(key.clone(), keyboard);
                if keyboard {
                    tx.scroll_into_view(key);
                }
            }
            Intent::NewNote => self.create_note(tx),
            Intent::Close => tx.close_window(),
            Intent::Quit => tx.quit(),
        }
    }

    pub fn answer(&mut self, choice: PromptChoice, tx: &mut Tx) {
        if let Some(intent) = self.pending.take() {
            match choice {
                PromptChoice::Save if self.save(tx) => self.apply(intent, tx),
                PromptChoice::Discard => {
                    // Restore the current buffer before a deferred folder scan or a failed open.
                    if let Some(buffer) = &mut self.buffer {
                        buffer.set_text(String::from_utf8_lossy(buffer.disk_bytes()).into_owned());
                    }
                    self.replace_editor(tx);
                    self.apply(intent, tx);
                }
                PromptChoice::Save | PromptChoice::Cancel => {}
            }
        }
    }

    pub fn close_requested(&mut self, tx: &mut Tx) -> CloseResponse {
        if self.is_dirty() {
            self.request(Intent::Close, tx);
            CloseResponse::Defer
        } else {
            CloseResponse::Close
        }
    }

    pub fn quit_requested(&mut self, tx: &mut Tx) -> QuitResponse {
        if self.is_dirty() {
            self.request(Intent::Quit, tx);
            QuitResponse::Defer
        } else {
            QuitResponse::Quit
        }
    }

    pub fn follow_link(&mut self, destination: &str, tx: &mut Tx) {
        let base = self
            .buffer
            .as_ref()
            .and_then(|b| b.path.parent())
            .unwrap_or(Path::new("."));
        match resolve_link(destination, base) {
            Some(Nav::External(url)) => {
                let _ = open::that_detached(url);
            }
            Some(Nav::File {
                path,
                markdown: true,
                ..
            }) if path.is_file() => {
                self.request(Intent::OpenNote(path), tx);
            }
            Some(Nav::File { path, .. }) => {
                let _ = open::that_detached(path);
            }
            Some(Nav::Scroll(anchor)) => tx.scroll_into_view(format!("heading-{anchor}")),
            None => {}
        }
    }

    pub fn select_collection(&mut self, scope: CollectionScope, keyboard: bool, tx: &mut Tx) {
        let readme = match (&self.workspace, &scope) {
            (Some(workspace), CollectionScope::Folder(folder)) => workspace
                .notes
                .iter()
                .filter(|note| {
                    &note.folder_rel == folder && note.file_name.eq_ignore_ascii_case("README.md")
                })
                .min_by_key(|note| (note.file_name != "README.md", &note.file_name))
                .filter(|note| {
                    self.buffer
                        .as_ref()
                        .is_none_or(|buffer| buffer.path != note.path)
                })
                .map(|note| note.path.clone()),
            _ => None,
        };
        self.request(
            Intent::SelectCollection {
                scope,
                readme,
                keyboard,
            },
            tx,
        );
    }

    pub fn sidebar_rows(&self) -> Vec<SidebarRow> {
        fn collect(
            nodes: &[CollectionNode],
            expanded: &HashSet<PathBuf>,
            color: usize,
            rows: &mut Vec<SidebarRow>,
        ) {
            for node in nodes {
                rows.push(SidebarRow {
                    scope: CollectionScope::Folder(node.rel_path.clone()),
                    name: node.name.clone(),
                    depth: node.depth,
                    count: node.note_count,
                    has_children: !node.children.is_empty(),
                    color_index: color,
                });
                if expanded.contains(&node.rel_path) {
                    collect(&node.children, expanded, color, rows);
                }
            }
        }
        let Some(workspace) = &self.workspace else {
            return Vec::new();
        };
        let mut rows = vec![SidebarRow {
            scope: CollectionScope::AllNotes,
            name: "All notes".into(),
            depth: 0,
            count: workspace.total_notes(),
            has_children: false,
            color_index: 0,
        }];
        for (index, node) in workspace.collections.iter().enumerate() {
            collect(std::slice::from_ref(node), &self.expanded, index, &mut rows);
        }
        rows
    }

    pub fn toggle_folder(&mut self, path: &Path) {
        if !self.expanded.remove(path) {
            self.expanded.insert(path.to_owned());
        }
    }

    pub fn keyboard(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if self.pending.is_some() || event.mods.alt || event.mods.shift {
            return false;
        }
        if event.mods.primary() {
            match event.key {
                Key::Command('s') => {
                    self.save(tx);
                }
                Key::Command('n') => self.new_note(tx),
                Key::Command('f') => self.focus_search(tx),
                Key::Command('o') => self.pick_folder(tx),
                Key::Command('e') => self.toggle_mode(tx),
                Key::Command('q') => self.request(Intent::Quit, tx),
                _ => return false,
            }
            return true;
        }
        if tx.focus_within("collections") {
            let rows = self.sidebar_rows();
            let selected = rows
                .iter()
                .position(|row| row.scope == self.scope)
                .unwrap_or(0);
            match event.key {
                Key::Up | Key::Down if !rows.is_empty() => {
                    let next = if event.key == Key::Down {
                        selected + 1
                    } else {
                        selected.saturating_sub(1)
                    };
                    let scope = &rows[next.min(rows.len() - 1)].scope;
                    if self.scope != *scope {
                        self.select_collection(scope.clone(), true, tx);
                    }
                }
                Key::Left | Key::Right => {
                    if let CollectionScope::Folder(path) = &self.scope {
                        if event.key == Key::Right {
                            self.expanded.insert(path.clone());
                        } else if !self.expanded.remove(path) {
                            let scope = path
                                .parent()
                                .filter(|p| !p.as_os_str().is_empty())
                                .map_or(CollectionScope::AllNotes, |p| {
                                    CollectionScope::Folder(p.to_owned())
                                });
                            self.select_collection(scope, true, tx);
                        }
                    }
                }
                _ => return false,
            }
            return true;
        }
        if tx.focus_within("notes") && !tx.focus_within("search") {
            match event.key {
                Key::Enter if self.buffer.is_some() => {
                    self.set_mode(Mode::Source, tx);
                    tx.focus("editor", true);
                }
                Key::Up | Key::Down => {
                    let Some(workspace) = &self.workspace else {
                        return false;
                    };
                    let notes = workspace.visible_notes(&self.scope, &self.search.text);
                    let selected = self
                        .buffer
                        .as_ref()
                        .and_then(|b| notes.iter().position(|n| n.path == b.path));
                    let next = selected.map_or(0, |index| {
                        if event.key == Key::Down {
                            index + 1
                        } else {
                            index.saturating_sub(1)
                        }
                    });
                    if let Some(note) = notes.get(next.min(notes.len().saturating_sub(1))) {
                        let path = note.path.clone();
                        let key = super::view::note_key(&path);
                        self.request(Intent::OpenNote(path), tx);
                        if self.pending.is_none() {
                            tx.focus(key.clone(), true);
                            tx.scroll_into_view(key);
                        }
                    }
                }
                _ => return false,
            }
            return true;
        }
        false
    }
}
