mod app;
mod media;
mod preview;
mod theme;
mod view;

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use md::workspace::SessionState;
use rune::{App, AppSpec, Chrome, MenuItem, WindowOptions};

use self::app::State;

fn main() -> Result<()> {
    md::run_cli(Some(run))
}

fn run(path: Option<PathBuf>) -> Result<()> {
    let workspace = path.map(workspace_for_path).transpose()?;
    let mut state = State::new(SessionState::default_path());
    state.session = SessionState::load_default();
    let app = App::new(AppSpec {
        poll: Some(State::poll),
        setup: Some(State::setup),
        on_key: Some(State::keyboard),
        ..AppSpec::new("md", (1240.0, 800.0), || State::new(None), view::render)
    })
    .args([])
    .chrome(Chrome {
        full_size_content: false,
        ..Chrome::DEFAULT
    })
    .window_options(WindowOptions {
        min_size: Some((760.0, 480.0)),
        ..Default::default()
    })
    .color_scheme(state.color_scheme())
    .on_close_request(State::close_requested)
    .on_quit_request(State::quit_requested)
    .on_quit(|s, _| s.save_session())
    .menu_item(MenuItem::new("New Note", State::new_note).menu("File"))
    .menu_item(MenuItem::new("Open Folder…", State::pick_folder).menu("File"))
    .menu_item(
        MenuItem::new("Save", |s: &mut State, tx| {
            s.save(tx);
        })
        .menu("File"),
    )
    .menu_item(MenuItem::new("Search Notes", State::focus_search).menu("View"))
    .menu_item(MenuItem::new("Toggle Source / Preview", State::toggle_mode).menu("View"));

    let handle = app.handle();
    app.init(move || {
        state.start(handle, workspace);
        state
    })
    .try_run()
    .map_err(anyhow::Error::msg)
}

fn workspace_for_path(path: PathBuf) -> Result<(PathBuf, Option<PathBuf>)> {
    let path = path
        .canonicalize()
        .with_context(|| format!("open {}", path.display()))?;
    let metadata = path
        .metadata()
        .with_context(|| format!("read {}", path.display()))?;
    if metadata.is_dir() {
        return Ok((path, None));
    }
    if metadata.is_file() {
        let parent = path
            .parent()
            .context("locate the file's containing folder")?;
        return Ok((parent.to_path_buf(), Some(path)));
    }
    bail!("{} is neither a file nor a folder", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_a_file_selects_it_in_its_containing_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let file = root.join("sample note.md");
        std::fs::write(&file, "# Sample").unwrap();

        assert_eq!(
            workspace_for_path(file.clone()).unwrap(),
            (root.clone(), Some(file))
        );
        assert_eq!(workspace_for_path(root.clone()).unwrap(), (root, None));
        assert!(workspace_for_path(dir.path().join("missing.md")).is_err());
    }
}
