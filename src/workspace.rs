//! Folder-backed Markdown workspace: indexing, collections tree, scoped search,
//! note creation, atomic saves, external-change protection, and session state.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};

use crate::document::{is_markdown_path, summarize};

/// Which collection is selected in the permanent sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CollectionScope {
    AllNotes,
    Folder(PathBuf),
}

impl CollectionScope {
    pub fn label(&self, workspace_name: &str) -> String {
        match self {
            Self::AllNotes => "All notes".to_owned(),
            Self::Folder(rel) => rel
                .file_name()
                .and_then(|name| name.to_str())
                .filter(|name| !name.is_empty())
                .unwrap_or(workspace_name)
                .to_owned(),
        }
    }

    pub fn target_dir(&self, root: &Path) -> PathBuf {
        match self {
            Self::AllNotes => root.to_path_buf(),
            Self::Folder(rel) => root.join(rel),
        }
    }
}

/// A folder node under **Collections** in the sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionNode {
    pub rel_path: PathBuf,
    pub name: String,
    pub depth: usize,
    pub note_count: usize,
    pub children: Vec<CollectionNode>,
}

/// An indexed Markdown note in the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteEntry {
    pub path: PathBuf,
    pub rel_path: PathBuf,
    pub folder_rel: PathBuf,
    pub file_name: String,
    pub title: String,
    pub excerpt: String,
    pub modified: SystemTime,
    pub modified_label: String,
    pub has_duplicate_title: bool,
    body_lower: String,
    title_lower: String,
    file_lower: String,
}

impl NoteEntry {
    fn matches_scope(&self, scope: &CollectionScope) -> bool {
        match scope {
            CollectionScope::AllNotes => true,
            CollectionScope::Folder(folder) => {
                &self.folder_rel == folder || self.folder_rel.starts_with(folder)
            }
        }
    }

    fn matches_query(&self, query_lower: &str) -> bool {
        if query_lower.is_empty() {
            return true;
        }
        self.file_lower.contains(query_lower)
            || self.title_lower.contains(query_lower)
            || self.body_lower.contains(query_lower)
    }
}

/// Distinct empty states for the note list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmptyListState {
    EmptyWorkspace,
    EmptyCollection(String),
    NoSearchMatches(String),
}

/// Indexed folder workspace.
#[derive(Debug, Clone)]
pub struct Workspace {
    pub root: PathBuf,
    pub name: String,
    pub collections: Vec<CollectionNode>,
    pub notes: Vec<NoteEntry>,
    pub newest_first: bool,
}

impl Workspace {
    /// Open and index an existing folder of Markdown files.
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref();
        if !root.exists() {
            bail!("workspace folder does not exist: {}", root.display());
        }
        let metadata = fs::metadata(root)
            .with_context(|| format!("access workspace folder {}", root.display()))?;
        if !metadata.is_dir() {
            bail!("workspace path is not a folder: {}", root.display());
        }
        let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let name = root
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| !n.is_empty())
            .unwrap_or("Workspace")
            .to_owned();

        let mut workspace = Self {
            root,
            name,
            collections: Vec::new(),
            notes: Vec::new(),
            newest_first: true,
        };
        workspace.reindex()?;
        Ok(workspace)
    }

    /// Re-scan the workspace directory tree for folders and Markdown files.
    pub fn reindex(&mut self) -> Result<()> {
        let mut folders = Vec::new();
        let mut notes = Vec::new();
        scan_dir(&self.root, &self.root, &mut folders, &mut notes)?;

        self.notes = notes;
        self.recompute_duplicate_titles();
        self.sort_notes();
        self.collections = build_collection_tree(&folders, &self.notes);
        Ok(())
    }

    pub fn sort_notes(&mut self) {
        let newest_first = self.newest_first;
        self.notes.sort_by(|a, b| {
            let time_order = if newest_first {
                b.modified.cmp(&a.modified)
            } else {
                a.modified.cmp(&b.modified)
            };
            // Deterministic tie-breaker by relative path.
            time_order.then_with(|| a.rel_path.cmp(&b.rel_path))
        });
    }

    pub fn toggle_sort_order(&mut self) {
        self.newest_first = !self.newest_first;
        self.sort_notes();
    }

    /// Total number of indexed Markdown notes across the workspace.
    pub fn total_notes(&self) -> usize {
        self.notes.len()
    }

    /// Notes matching `scope` and `search_query` (case-insensitive across filename, title, body).
    pub fn visible_notes(&self, scope: &CollectionScope, search_query: &str) -> Vec<&NoteEntry> {
        let query_lower = search_query.trim().to_lowercase();
        self.notes
            .iter()
            .filter(|note| note.matches_scope(scope) && note.matches_query(&query_lower))
            .collect()
    }

    /// Explains why `visible_notes` is empty so empty folders and no-match searches have distinct states.
    pub fn empty_state(
        &self,
        scope: &CollectionScope,
        search_query: &str,
    ) -> Option<EmptyListState> {
        if !self.visible_notes(scope, search_query).is_empty() {
            return None;
        }
        let trimmed = search_query.trim();
        if !trimmed.is_empty() {
            return Some(EmptyListState::NoSearchMatches(trimmed.to_owned()));
        }
        match scope {
            CollectionScope::AllNotes => Some(EmptyListState::EmptyWorkspace),
            CollectionScope::Folder(_) => {
                Some(EmptyListState::EmptyCollection(scope.label(&self.name)))
            }
        }
    }

    /// Refresh or insert a single note entry in place without rescanning the whole tree.
    pub fn refresh_note(&mut self, path: &Path) -> Result<()> {
        let full = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.root.join(path)
        };
        if !full.exists() {
            self.notes.retain(|n| n.path != full);
            self.recompute_duplicate_titles();
            return Ok(());
        }
        if !is_markdown_path(&full) {
            return Ok(());
        }
        let entry = read_note_entry(&self.root, &full)?;
        if let Some(existing) = self.notes.iter_mut().find(|n| n.path == full) {
            *existing = entry;
        } else {
            self.notes.push(entry);
        }
        self.recompute_duplicate_titles();
        self.sort_notes();
        Ok(())
    }

    /// Flags case-insensitive duplicate titles so the UI can show path context.
    fn recompute_duplicate_titles(&mut self) {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for note in &self.notes {
            *counts.entry(note.title_lower.clone()).or_insert(0) += 1;
        }
        for note in &mut self.notes {
            note.has_duplicate_title = counts.get(&note.title_lower).copied().unwrap_or(0) > 1;
        }
    }

    /// Create a new UTF-8 `.md` note in `scope` with a unique filename, reindex it, and return its path.
    pub fn create_note(
        &mut self,
        scope: &CollectionScope,
        preferred_stem: &str,
    ) -> Result<PathBuf> {
        let dir = scope.target_dir(&self.root);
        fs::create_dir_all(&dir)
            .with_context(|| format!("create collection folder {}", dir.display()))?;
        let stem = sanitize_stem(preferred_stem);
        let (path, title) = create_unique_markdown_file(&dir, &stem)?;
        let initial = format!("# {title}\n\n");
        atomic_write(&path, initial.as_bytes())?;
        self.refresh_note(&path)?;
        Ok(path)
    }
}

fn sanitize_stem(stem: &str) -> String {
    let trimmed = stem
        .trim()
        .trim_end_matches(".md")
        .replace(['/', '\\', ':', '\0'], "-");
    let clean = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() {
        "Untitled".to_owned()
    } else {
        clean
    }
}

fn create_unique_markdown_file(dir: &Path, stem: &str) -> Result<(PathBuf, String)> {
    for index in 1usize..=10_000 {
        let title = if index == 1 {
            stem.to_owned()
        } else {
            format!("{stem} {index}")
        };
        let candidate = dir.join(format!("{title}.md"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(_file) => return Ok((candidate, title)),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => {
                return Err(err)
                    .with_context(|| format!("create note file {}", candidate.display()));
            }
        }
    }
    bail!(
        "could not find an available filename for {stem}.md in {}",
        dir.display()
    )
}

fn should_skip_dir(name: &str) -> bool {
    name.starts_with('.') || matches!(name, "target" | "node_modules")
}

fn scan_dir(
    root: &Path,
    current: &Path,
    folders: &mut Vec<PathBuf>,
    notes: &mut Vec<NoteEntry>,
) -> Result<()> {
    let mut entries: Vec<_> = fs::read_dir(current)
        .with_context(|| format!("read directory {}", current.display()))?
        .filter_map(|e| e.ok())
        .collect();
    entries.sort_by_key(|e| e.file_name());

    for entry in entries {
        let path = entry.path();
        let file_name = entry.file_name();
        let Some(name_str) = file_name.to_str() else {
            continue;
        };
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            if should_skip_dir(name_str) {
                continue;
            }
            if let Ok(rel) = path.strip_prefix(root) {
                folders.push(rel.to_path_buf());
            }
            scan_dir(root, &path, folders, notes)?;
        } else if file_type.is_file() && !name_str.starts_with('.') && is_markdown_path(&path) {
            if let Ok(note) = read_note_entry(root, &path) {
                notes.push(note);
            }
        }
    }
    Ok(())
}

fn read_note_entry(root: &Path, path: &Path) -> Result<NoteEntry> {
    let bytes = fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let source = String::from_utf8_lossy(&bytes);
    let metadata = fs::metadata(path).with_context(|| format!("stat {}", path.display()))?;
    let modified = metadata.modified().unwrap_or(UNIX_EPOCH);
    let rel_path = path.strip_prefix(root).unwrap_or(path).to_path_buf();
    let folder_rel = rel_path.parent().map(Path::to_path_buf).unwrap_or_default();
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Untitled.md")
        .to_owned();
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled");
    let summary = summarize(&source, stem);
    let title_lower = summary.title.to_lowercase();
    let file_lower = rel_path.to_string_lossy().to_lowercase();
    let body_lower = source.to_lowercase();

    Ok(NoteEntry {
        path: path.to_path_buf(),
        rel_path,
        folder_rel,
        file_name,
        title: summary.title,
        excerpt: summary.excerpt,
        modified,
        modified_label: format_date(modified),
        has_duplicate_title: false,
        body_lower,
        title_lower,
        file_lower,
    })
}

fn build_collection_tree(folders: &[PathBuf], notes: &[NoteEntry]) -> Vec<CollectionNode> {
    #[derive(Default)]
    struct Builder {
        children: BTreeMap<String, Builder>,
    }

    fn insert_path(node: &mut Builder, components: &[String]) {
        if let Some((first, rest)) = components.split_first() {
            let child = node.children.entry(first.clone()).or_default();
            insert_path(child, rest);
        }
    }

    fn build_nodes(
        builder: &Builder,
        parent_rel: &Path,
        depth: usize,
        notes: &[NoteEntry],
    ) -> Vec<CollectionNode> {
        builder
            .children
            .iter()
            .map(|(name, child_builder)| {
                let rel_path = if parent_rel.as_os_str().is_empty() {
                    PathBuf::from(name)
                } else {
                    parent_rel.join(name)
                };
                let children = build_nodes(child_builder, &rel_path, depth + 1, notes);
                let note_count = notes
                    .iter()
                    .filter(|n| n.folder_rel == rel_path || n.folder_rel.starts_with(&rel_path))
                    .count();
                CollectionNode {
                    rel_path,
                    name: name.clone(),
                    depth,
                    note_count,
                    children,
                }
            })
            .collect()
    }

    let mut root_builder = Builder::default();
    for folder in folders {
        let parts: Vec<String> = folder
            .iter()
            .filter_map(|p| p.to_str().map(str::to_owned))
            .collect();
        if !parts.is_empty() {
            insert_path(&mut root_builder, &parts);
        }
    }
    build_nodes(&root_builder, Path::new(""), 0, notes)
}

/// External filesystem status of an open note buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExternalState {
    Clean,
    ModifiedOnDisk { new_text: String },
    DeletedOnDisk,
}

/// Outcome of polling the file backing a [`NoteBuffer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExternalCheck {
    Unchanged,
    ReloadedClean,
    ConflictWithDirty,
    DeletedWhileClean,
    DeletedWhileDirty,
}

/// Active editor buffer for a single Markdown file.
///
/// Keeps the original bytes from disk so viewing or previewing an untouched
/// note never mutates the file, and dirty content is preserved across failed
/// saves or external edits/deletions.
#[derive(Debug, Clone)]
pub struct NoteBuffer {
    pub path: PathBuf,
    disk_bytes: Vec<u8>,
    disk_text: String,
    text: String,
    pub external_state: ExternalState,
    pub last_error: Option<String>,
}

impl NoteBuffer {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let disk_bytes = fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        let disk_text = String::from_utf8(disk_bytes.clone())
            .with_context(|| format!("{} is not valid UTF-8", path.display()))?;
        Ok(Self {
            path,
            disk_bytes,
            text: disk_text.clone(),
            disk_text,
            external_state: ExternalState::Clean,
            last_error: None,
        })
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn disk_bytes(&self) -> &[u8] {
        &self.disk_bytes
    }

    pub fn is_dirty(&self) -> bool {
        self.text != self.disk_text || matches!(self.external_state, ExternalState::DeletedOnDisk)
    }

    pub fn has_conflict(&self) -> bool {
        !matches!(self.external_state, ExternalState::Clean)
    }

    pub fn set_text(&mut self, next: impl Into<String>) {
        self.text = next.into();
    }

    /// Poll the underlying file on disk for external edits or deletion.
    pub fn check_external(&mut self) -> ExternalCheck {
        match fs::read(&self.path) {
            Ok(bytes) => {
                if bytes == self.disk_bytes {
                    return ExternalCheck::Unchanged;
                }
                let Ok(new_text) = String::from_utf8(bytes.clone()) else {
                    return ExternalCheck::Unchanged;
                };
                if !self.is_dirty() {
                    self.disk_bytes = bytes;
                    self.disk_text = new_text.clone();
                    self.text = new_text;
                    self.external_state = ExternalState::Clean;
                    ExternalCheck::ReloadedClean
                } else {
                    self.external_state = ExternalState::ModifiedOnDisk { new_text };
                    ExternalCheck::ConflictWithDirty
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                let was_dirty = self.text != self.disk_text;
                self.external_state = ExternalState::DeletedOnDisk;
                if was_dirty {
                    ExternalCheck::DeletedWhileDirty
                } else {
                    ExternalCheck::DeletedWhileClean
                }
            }
            Err(_) => ExternalCheck::Unchanged,
        }
    }

    /// Save the buffer to its path using atomic replacement.
    ///
    /// - If the buffer is untouched and the file exists on disk, does nothing so
    ///   original bytes and mtime remain completely untouched.
    /// - If another tool modified the file while this buffer was dirty, refuses
    ///   to clobber the external change until the user chooses `overwrite_disk`,
    ///   `reload_from_disk`, or `save_copy`.
    /// - If saving fails, keeps the dirty buffer intact and records `last_error`.
    pub fn save(&mut self) -> Result<bool> {
        if !self.is_dirty() && self.path.exists() {
            return Ok(false);
        }
        // Detect unpolled external modifications before overwriting.
        if let Ok(current_disk) = fs::read(&self.path)
            && current_disk != self.disk_bytes
            && let Ok(new_text) = String::from_utf8(current_disk)
        {
            self.external_state = ExternalState::ModifiedOnDisk { new_text };
            let msg = "File was modified on disk by another program. Reload or save a copy.";
            self.last_error = Some(msg.to_owned());
            bail!("{msg}");
        }
        self.write_to_disk()
    }

    /// Explicitly overwrite the file on disk with the current buffer.
    pub fn overwrite_disk(&mut self) -> Result<bool> {
        self.write_to_disk()
    }

    fn write_to_disk(&mut self) -> Result<bool> {
        let bytes = self.text.as_bytes();
        match atomic_write(&self.path, bytes) {
            Ok(()) => {
                self.disk_bytes = bytes.to_vec();
                self.disk_text = self.text.clone();
                self.external_state = ExternalState::Clean;
                self.last_error = None;
                Ok(true)
            }
            Err(err) => {
                self.last_error = Some(format!("{err:#}"));
                Err(err)
            }
        }
    }

    /// Discard unsaved edits and reload the latest content from disk.
    pub fn reload_from_disk(&mut self) -> Result<()> {
        let bytes =
            fs::read(&self.path).with_context(|| format!("reload {}", self.path.display()))?;
        let text = String::from_utf8(bytes.clone())
            .with_context(|| format!("{} is not valid UTF-8", self.path.display()))?;
        self.disk_bytes = bytes;
        self.disk_text = text.clone();
        self.text = text;
        self.external_state = ExternalState::Clean;
        self.last_error = None;
        Ok(())
    }

    /// Preserve both versions on conflict by saving the dirty buffer to a unique sibling copy.
    pub fn save_copy(&mut self) -> Result<PathBuf> {
        let dir = self
            .path
            .parent()
            .context("note path has no parent folder")?;
        let stem = self
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Untitled");
        let (copy_path, _) = create_unique_markdown_file(dir, &format!("{stem} (copy)"))?;
        if let Err(err) = atomic_write(&copy_path, self.text.as_bytes()) {
            self.last_error = Some(format!("{err:#}"));
            return Err(err);
        }
        self.path = copy_path.clone();
        self.disk_bytes = self.text.as_bytes().to_vec();
        self.disk_text = self.text.clone();
        self.external_state = ExternalState::Clean;
        self.last_error = None;
        Ok(copy_path)
    }
}

/// Write `bytes` to `target` via a sibling temporary file and atomic `rename`.
pub fn atomic_write(target: &Path, bytes: &[u8]) -> Result<()> {
    let parent = target
        .parent()
        .context("target path has no parent directory")?;
    fs::create_dir_all(parent)
        .with_context(|| format!("create parent directory {}", parent.display()))?;

    let existing_perms = fs::metadata(target).ok().map(|m| m.permissions());
    if let Some(perms) = &existing_perms
        && perms.readonly()
    {
        bail!("file is read-only: {}", target.display());
    }

    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("note.md");
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_nanos();

    let mut temp_path = None;
    let mut temp_file = None;
    for attempt in 0..32u32 {
        let candidate = parent.join(format!(".{file_name}.md-{pid}-{nanos}-{attempt}.tmp"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => {
                temp_path = Some(candidate);
                temp_file = Some(file);
                break;
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => {
                return Err(err)
                    .with_context(|| format!("create temporary file in {}", parent.display()));
            }
        }
    }

    let temp_path = temp_path.context("failed to allocate temporary file for atomic save")?;
    let mut file = temp_file.expect("temp_file set with temp_path");

    let write_res = (|| -> Result<()> {
        file.write_all(bytes)
            .with_context(|| format!("write temporary file {}", temp_path.display()))?;
        file.sync_all()
            .with_context(|| format!("flush temporary file {}", temp_path.display()))?;
        drop(file);
        if let Some(perms) = existing_perms {
            let _ = fs::set_permissions(&temp_path, perms);
        }
        fs::rename(&temp_path, target).with_context(|| {
            format!(
                "replace {} with temporary file {}",
                target.display(),
                temp_path.display()
            )
        })?;
        Ok(())
    })();

    if write_res.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    write_res
}

/// Appearance preference persisted in per-user state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppearanceMode {
    System,
    Light,
    Dark,
}

impl AppearanceMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value.trim() {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }
}

/// Per-user persisted session state (last workspace, selected note, pane widths, appearance).
#[derive(Debug, Clone, PartialEq)]
pub struct SessionState {
    pub last_workspace: Option<PathBuf>,
    pub recent_workspaces: Vec<PathBuf>,
    pub selected_note: Option<PathBuf>,
    pub sidebar_width: f32,
    pub note_list_width: f32,
    pub appearance: AppearanceMode,
}

impl Default for SessionState {
    fn default() -> Self {
        Self {
            last_workspace: None,
            recent_workspaces: Vec::new(),
            selected_note: None,
            sidebar_width: 220.0,
            note_list_width: 280.0,
            appearance: AppearanceMode::System,
        }
    }
}

impl SessionState {
    pub fn default_path() -> Option<PathBuf> {
        Self::session_path("md")
    }

    pub fn load_default() -> Self {
        let Some(path) = Self::default_path() else {
            return Self::default();
        };
        if path.exists() {
            return Self::load_from(&path);
        }
        let previous = if cfg!(target_os = "macos") {
            "Marginalia"
        } else {
            "marginalia"
        };
        Self::session_path(previous)
            .as_deref()
            .map(Self::load_from)
            .unwrap_or_default()
    }

    fn session_path(app: &str) -> Option<PathBuf> {
        #[cfg(target_os = "macos")]
        {
            let home = std::env::var_os("HOME")?;
            Some(
                PathBuf::from(home)
                    .join("Library/Application Support")
                    .join(app)
                    .join("session.conf"),
            )
        }
        #[cfg(not(target_os = "macos"))]
        {
            if let Some(state_home) = std::env::var_os("XDG_STATE_HOME") {
                return Some(PathBuf::from(state_home).join(app).join("session.conf"));
            }
            let home = std::env::var_os("HOME")?;
            Some(
                PathBuf::from(home)
                    .join(".local/state")
                    .join(app)
                    .join("session.conf"),
            )
        }
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(content) = fs::read_to_string(path) else {
            return Self::default();
        };
        let mut state = Self::default();
        for line in content.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let value = value.trim();
            match key {
                "last_workspace" if !value.is_empty() => {
                    state.last_workspace = Some(PathBuf::from(value));
                }
                "recent_workspace" if !value.is_empty() => {
                    let path = PathBuf::from(value);
                    if !state.recent_workspaces.contains(&path) {
                        state.recent_workspaces.push(path);
                    }
                }
                "selected_note" if !value.is_empty() => {
                    state.selected_note = Some(PathBuf::from(value));
                }
                "sidebar_width" => {
                    if let Ok(w) = value.parse::<f32>() {
                        state.sidebar_width = w.clamp(160.0, 480.0);
                    }
                }
                "note_list_width" => {
                    if let Ok(w) = value.parse::<f32>() {
                        state.note_list_width = w.clamp(200.0, 560.0);
                    }
                }
                "appearance" => {
                    state.appearance = AppearanceMode::parse(value);
                }
                _ => {}
            }
        }
        state
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        let mut out = String::new();
        if let Some(ws) = &self.last_workspace {
            out.push_str(&format!("last_workspace={}\n", ws.display()));
        }
        for recent in self.recent_workspaces.iter().take(10) {
            out.push_str(&format!("recent_workspace={}\n", recent.display()));
        }
        if let Some(note) = &self.selected_note {
            out.push_str(&format!("selected_note={}\n", note.display()));
        }
        out.push_str(&format!("sidebar_width={:.1}\n", self.sidebar_width));
        out.push_str(&format!("note_list_width={:.1}\n", self.note_list_width));
        out.push_str(&format!("appearance={}\n", self.appearance.as_str()));
        atomic_write(path, out.as_bytes())
    }

    pub fn record_workspace(&mut self, workspace: &Path) {
        let path = workspace.to_path_buf();
        self.last_workspace = Some(path.clone());
        self.recent_workspaces.retain(|p| p != &path);
        self.recent_workspaces.insert(0, path);
        self.recent_workspaces.truncate(10);
    }
}

/// Format a `SystemTime` as `"30 November 2026"` (UTC civil date).
pub fn format_date(time: SystemTime) -> String {
    let secs = time
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs();
    let days = (secs / 86_400) as i64;
    let (year, month, day) = civil_from_days(days);
    let month_name = match month {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        _ => "January",
    };
    format!("{day} {month_name} {year}")
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_workspace(name: &str) -> PathBuf {
        let pid = std::process::id();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("md-test-{name}-{pid}-{nanos}"));
        fs::create_dir_all(&dir).expect("create temp workspace");
        dir
    }

    #[test]
    fn indexes_nested_folders_duplicate_titles_and_empty_collections() {
        let root = temp_workspace("index");
        fs::create_dir_all(root.join("Fieldwork/Walks")).unwrap();
        fs::create_dir_all(root.join("Fieldwork/Observations")).unwrap();
        fs::create_dir_all(root.join("EmptyFolder")).unwrap();

        fs::write(
            root.join("Fieldwork/Observations/field-notes.md"),
            "# Field Notes\n\nThe city is quieter before the shops open.\n",
        )
        .unwrap();
        fs::write(
            root.join("Fieldwork/Walks/duplicate.md"),
            "# Field Notes\n\nA clear, cold morning on the river.\n",
        )
        .unwrap();
        fs::write(
            root.join("reading.markdown"),
            "# Reading List\n\nBooks, papers, and essays to follow.\n",
        )
        .unwrap();

        let ws = Workspace::open(&root).unwrap();
        assert_eq!(ws.total_notes(), 3);
        assert_eq!(ws.collections.len(), 2); // EmptyFolder, Fieldwork

        // Duplicate titles are flagged and expose their folder context.
        let dupes: Vec<_> = ws
            .notes
            .iter()
            .filter(|n| n.title == "Field Notes")
            .collect();
        assert_eq!(dupes.len(), 2);
        assert!(dupes.iter().all(|n| n.has_duplicate_title));
        assert!(
            dupes
                .iter()
                .any(|n| n.rel_path == Path::new("Fieldwork/Walks/duplicate.md"))
        );

        // Scoping to Fieldwork/Walks only returns that folder's note.
        let walks_scope = CollectionScope::Folder(PathBuf::from("Fieldwork/Walks"));
        let walks_notes = ws.visible_notes(&walks_scope, "");
        assert_eq!(walks_notes.len(), 1);
        assert_eq!(
            walks_notes[0].excerpt,
            "A clear, cold morning on the river."
        );

        // Empty folder and no-match search have distinct empty states.
        let empty_scope = CollectionScope::Folder(PathBuf::from("EmptyFolder"));
        assert_eq!(
            ws.empty_state(&empty_scope, ""),
            Some(EmptyListState::EmptyCollection("EmptyFolder".into()))
        );
        assert_eq!(
            ws.empty_state(&CollectionScope::AllNotes, "nonexistent term"),
            Some(EmptyListState::NoSearchMatches("nonexistent term".into()))
        );

        // Search matches filename, title, and body text case-insensitively.
        assert_eq!(
            ws.visible_notes(&CollectionScope::AllNotes, "QUIETER")
                .len(),
            1
        );
        assert_eq!(
            ws.visible_notes(&CollectionScope::AllNotes, "reading.markdown")
                .len(),
            1
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn creating_notes_chooses_unique_filenames() {
        let root = temp_workspace("create");
        let mut ws = Workspace::open(&root).unwrap();
        let first = ws
            .create_note(&CollectionScope::AllNotes, "Untitled")
            .unwrap();
        let second = ws
            .create_note(&CollectionScope::AllNotes, "Untitled")
            .unwrap();
        assert_ne!(first, second);
        assert!(first.ends_with("Untitled.md"));
        assert!(second.ends_with("Untitled 2.md"));
        assert_eq!(ws.total_notes(), 2);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn untouched_note_leaves_bytes_intact_and_dirty_buffer_handles_external_conflicts() {
        let root = temp_workspace("buffer");
        let path = root.join("note.md");
        let raw_bytes = b"# Original\r\n\r\nKeep exact CRLF bytes.\r\n";
        fs::write(&path, raw_bytes).unwrap();

        let mut clean_buf = NoteBuffer::open(&path).unwrap();
        assert!(!clean_buf.is_dirty());
        assert!(!clean_buf.save().unwrap());
        assert_eq!(fs::read(&path).unwrap(), raw_bytes);

        // External edit while clean reloads automatically.
        fs::write(&path, "# Updated externally\n\nFresh content.\n").unwrap();
        assert_eq!(clean_buf.check_external(), ExternalCheck::ReloadedClean);
        assert!(clean_buf.text().contains("Updated externally"));

        // External edit while dirty preserves both versions until resolved.
        clean_buf.set_text("# My local dirty edit\n\nUnsaved work.\n");
        assert!(clean_buf.is_dirty());
        fs::write(
            &path,
            "# Concurrent external edit\n\nOther tool wrote this.\n",
        )
        .unwrap();
        assert_eq!(clean_buf.check_external(), ExternalCheck::ConflictWithDirty);
        assert_eq!(clean_buf.text(), "# My local dirty edit\n\nUnsaved work.\n");

        // Saving a copy preserves both files on disk.
        let copy_path = clean_buf.save_copy().unwrap();
        assert!(copy_path.exists());
        assert_eq!(
            fs::read_to_string(&copy_path).unwrap(),
            "# My local dirty edit\n\nUnsaved work.\n"
        );
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "# Concurrent external edit\n\nOther tool wrote this.\n"
        );

        // External deletion while dirty leaves dirty content recoverable in memory.
        let mut deleted_buf = NoteBuffer::open(&path).unwrap();
        deleted_buf.set_text("# Recoverable after delete\n");
        fs::remove_file(&path).unwrap();
        assert_eq!(
            deleted_buf.check_external(),
            ExternalCheck::DeletedWhileDirty
        );
        assert!(deleted_buf.is_dirty());
        assert_eq!(deleted_buf.text(), "# Recoverable after delete\n");
        deleted_buf.overwrite_disk().unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "# Recoverable after delete\n"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn session_state_round_trips() {
        let root = temp_workspace("session");
        let state_file = root.join("session.conf");
        let mut state = SessionState::default();
        state.record_workspace(Path::new("/tmp/notes"));
        state.selected_note = Some(PathBuf::from("/tmp/notes/Field Notes.md"));
        state.sidebar_width = 236.0;
        state.note_list_width = 304.0;
        state.appearance = AppearanceMode::Dark;
        state.save_to(&state_file).unwrap();

        let loaded = SessionState::load_from(&state_file);
        assert_eq!(loaded.last_workspace, Some(PathBuf::from("/tmp/notes")));
        assert_eq!(
            loaded.selected_note,
            Some(PathBuf::from("/tmp/notes/Field Notes.md"))
        );
        assert_eq!(loaded.sidebar_width, 236.0);
        assert_eq!(loaded.note_list_width, 304.0);
        assert_eq!(loaded.appearance, AppearanceMode::Dark);
        let _ = fs::remove_dir_all(&root);
    }
}
