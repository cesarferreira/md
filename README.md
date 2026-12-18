<div align="center">
  <img src="desktop/app-icon.png" alt="md app icon" width="128">
  <h1>md</h1>

  <p><strong>Browse and edit Markdown on the desktop or preview it in your terminal</strong></p>

  <p>
    <img alt="License" src="https://img.shields.io/badge/license-MIT-green">
    <img alt="Rust" src="https://img.shields.io/badge/rust-1.85%2B-orange">
    <img alt="Edition" src="https://img.shields.io/badge/edition-2024-blue">
    <a href="https://crates.io/crates/md"><img alt="crates.io" src="https://img.shields.io/crates/v/md.svg"></a>
  </p>

  <p>
    <a href="#install">Install</a>
    &nbsp;·&nbsp;
    <a href="#quickstart">Quickstart</a>
  </p>
  <img src="docs/desktop-preview.jpg" alt="md on macOS showing the Field Notes demo workspace, with collections, a note list, and a rendered Markdown preview">
</div>

---

## Install

On macOS, download the `.pkg` for Apple silicon (`aarch64`) or Intel (`x86_64`) and open it in Finder. It installs `md.app` in `/Applications` and the `md` command in `/usr/local/bin`. Find **md** in Spotlight or your app launcher. [GitHub releases](https://github.com/cesarferreira/md/releases)

From a checkout on macOS, run `make install` with a recent stable Rust toolchain. This installs `md.app` in `~/Applications` and the command in `~/.cargo/bin` by default. The build uses Cargo's configured target directory.

For a terminal-only build, run `cargo install md` and make sure `~/.cargo/bin` is on your `PATH`.

<a id="quickstart"></a>
## Quickstart

```bash
md README.md           # Open a file in the desktop app
md ~/Notes            # Open a folder of notes
md                    # Reopen the last desktop workspace
md --tui README.md     # Preview a file in the terminal
md --tui < README.md   # Preview Markdown piped to stdin
```

The terminal preview uses the kitty graphics protocol and works in kitty, Ghostty, and WezTerm. Use `j`/`k` to scroll, drag and press `y` to copy, and press `?` to see all shortcuts. Saving the file updates the preview and marks the first changed block. The theme follows the terminal background by default. Override it with `--theme dark|light|auto`. Remote images are fetched in the background and cached.

## Desktop workspace

The desktop app opens Markdown notes in place. From a checkout, run `make desktop` to launch it without installing.

- Sidebar with **All notes** and real folders under **Collections**; a note list with title, excerpt, and modified date; search across filenames, titles, and text.
- Select a collection to open its `README.md` in the right pane if the file is directly inside that folder.
- The preview animates GIF, APNG, and WebP images, local or remote. Videos (`.mp4`, `.m4v`, `.mov`, `.webm`) linked as `![](clip.mp4)` or `<video src>` show their first frame; click to play or pause.
- **Source / Preview** editor: `⌘S` save, `⌘N` new note, `⌘F` search, `⌘E` switch mode, `⌘O` open folder (Ctrl on other platforms).
- Saves are atomic. Unsaved edits prompt to Save / Discard / Cancel before switching notes, folders, or quitting. External edits reload clean notes; if a note changes or disappears while you're editing, both versions are kept until you choose.
- Follows the system appearance. Use the sidebar to switch to Light or Dark. The app stores the last folder, selected note, pane widths, and appearance in `~/Library/Application Support/md/` on macOS.

## License

MIT
