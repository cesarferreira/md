use std::fs;
use std::io::{self, IsTerminal, Read};
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use clap::Parser;

use crate::render::ThemeChoice;

#[derive(Parser, Debug)]
#[command(name = "md", version, about)]
struct Cli {
    /// File or folder to open. With --tui, preview a file or read stdin.
    path: Option<PathBuf>,

    /// Preview in the terminal using kitty graphics.
    #[arg(long)]
    tui: bool,

    /// Terminal color theme. Auto follows the terminal background.
    #[arg(long, value_enum, requires = "tui")]
    theme: Option<ThemeChoice>,

    #[arg(long, hide = true, conflicts_with = "tui")]
    desktop: bool,
}

pub fn run(launch_desktop: Option<fn(Option<PathBuf>) -> Result<()>>) -> Result<()> {
    let cli = Cli::parse();
    if !cli.tui {
        return launch_desktop.unwrap_or(open_installed_app)(cli.path);
    }

    let (path, source) = match cli.path {
        Some(path) => {
            let source =
                fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
            (Some(path), source)
        }
        None => {
            if io::stdin().is_terminal() {
                bail!("pass a markdown file, or pipe markdown on stdin");
            }
            let mut source = String::new();
            io::stdin()
                .read_to_string(&mut source)
                .context("read markdown from stdin")?;
            (None, source)
        }
    };
    crate::pager::run(path, source, cli.theme.unwrap_or(ThemeChoice::Auto))
}

#[cfg(target_os = "macos")]
fn open_installed_app(path: Option<PathBuf>) -> Result<()> {
    let mut open = std::process::Command::new("/usr/bin/open");
    open.args(["-b", "com.github.cesarferreira.md"]);
    if let Some(path) = path {
        let path = path
            .canonicalize()
            .with_context(|| format!("open {}", path.display()))?;
        open.args(["-n", "--args"]).arg(path);
    }
    if open.status().context("launch md.app")?.success() {
        return Ok(());
    }
    bail!("install md.app to open the desktop workspace, or use `md --tui`");
}

#[cfg(not(target_os = "macos"))]
fn open_installed_app(_: Option<PathBuf>) -> Result<()> {
    bail!("this build supports terminal previews with `md --tui`");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_open_on_the_desktop_unless_tui_is_requested() {
        let desktop = Cli::try_parse_from(["md", "notes with spaces.md"]).unwrap();
        assert_eq!(desktop.path, Some(PathBuf::from("notes with spaces.md")));
        assert!(!desktop.tui);

        let terminal = Cli::try_parse_from(["md", "--tui", "--theme", "dark", "notes.md"]).unwrap();
        assert_eq!(terminal.path, Some(PathBuf::from("notes.md")));
        assert!(terminal.tui);
        assert!(matches!(terminal.theme, Some(ThemeChoice::Dark)));
        assert!(Cli::try_parse_from(["md", "--theme", "dark"]).is_err());
    }
}
