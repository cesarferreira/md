<div align="center">
  <h1>md</h1>

  <p><strong>Preview Markdown in your terminal or browse and edit notes in Marginalia</strong></p>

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
</div>

---

## Install

Requires [Rust](https://rustup.rs) **1.85+** and `~/.cargo/bin` on your `PATH`.

```bash
cargo install md
```

Verify:

```bash
md --help
```

<details>
<summary><strong>Build from source</strong> — for development or unreleased changes</summary>

```bash
git clone https://github.com/cesarferreira/md.git
cd md
cargo install --path . --locked
# or
make install-release
```

Debug install (faster compile, larger binary):

```bash
make install
```

Run without installing:

```bash
make build-release
./target/release/md
```

</details>

<a id="quickstart"></a>
## Quickstart

`md` renders a Markdown file into the terminal with the kitty graphics protocol. It works in kitty, Ghostty, WezTerm, and any other terminal that speaks that protocol.

```bash
md README.md
md < README.md
```

`j`/`k` scroll, click a link, drag and press `y` to copy, `+`/`-` zoom, `?` lists every key, `q` quits. Saving the file updates the preview, scrolls to the first block that changed, and marks it. `--theme dark|light|auto` follows the terminal background by default. Remote images such as badges are fetched in the background and cached, so the next open shows them immediately.

## Marginalia (desktop, preview)

Marginalia is `md`'s desktop workspace. It opens an existing folder of Markdown notes in place and uses the same Markdown library as the terminal preview.

```bash
md --desktop
```

The macOS release binary includes desktop support. To install it with Cargo, use `cargo install md --features desktop` on a recent stable Rust toolchain. On macOS, building requires Xcode with the Metal toolchain. From a checkout, run `make marginalia` or `cargo run --features desktop -- --desktop`.

- Sidebar with **All notes** and real folders under **Collections**; a note list with title, excerpt, and modified date; search across filenames, titles, and text.
- **Source / Preview** editor: `⌘S` save, `⌘N` new note, `⌘F` search, `⌘E` switch mode, `⌘O` open folder (Ctrl on other platforms).
- Saves are atomic. Unsaved edits prompt to Save / Discard / Cancel before switching notes, folders, or quitting. External edits reload clean notes; if a note changes or disappears while you're editing, both versions are kept until you choose.
- Follows the system appearance; the sidebar toggles Light / Dark. Session state (last folder, note, pane widths, appearance) lives in `~/Library/Application Support/Marginalia/` on macOS.

Building with desktop support on Linux requires the X11/Wayland, xkbcommon, and fontconfig development packages. Use `cargo install md` for a terminal-only install.

## License

MIT
