#[cfg(feature = "desktop")]
mod desktop;
mod fasttext;
mod images;
mod page;
mod pager;
mod protocol;
mod render;
mod terminal;

pub use md::{change, document, nav};

use std::fs;
use std::io::{self, IsTerminal, Read};
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use clap::Parser;

use crate::render::ThemeChoice;

#[derive(Parser, Debug)]
#[command(name = "md", version, about)]
struct Cli {
    /// Markdown file to preview. Reads stdin when it is a pipe.
    file: Option<PathBuf>,

    /// Color theme. Auto follows the terminal background.
    #[arg(long, value_enum, default_value = "auto")]
    theme: ThemeChoice,

    /// Open the Marginalia desktop workspace (requires desktop support).
    #[arg(long, conflicts_with_all = ["file", "theme"])]
    desktop: bool,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    if cli.desktop {
        #[cfg(feature = "desktop")]
        {
            desktop::run();
            return Ok(());
        }
        #[cfg(not(feature = "desktop"))]
        bail!(
            "desktop support requires the `desktop` feature. Install with \
             `cargo install md --features desktop` or run \
             `cargo run --features desktop -- --desktop` from a checkout"
        );
    }

    let (path, source) = match cli.file {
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
    pager::run(path, source, cli.theme)
}
