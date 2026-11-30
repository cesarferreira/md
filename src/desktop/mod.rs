mod app;
mod pane;
mod preview;
mod theme;
mod view;

use gpui_kit::{
    App, AppContext as _, Bounds, KeyBinding, Menu, MenuItem, TitlebarOptions, WindowBounds,
    WindowOptions, point, px, size,
};

use self::app::*;

/// The platform's primary shortcut modifier: ⌘ on macOS, Ctrl elsewhere.
#[cfg(target_os = "macos")]
macro_rules! primary {
    ($key:literal) => {
        concat!("cmd-", $key)
    };
}
#[cfg(not(target_os = "macos"))]
macro_rules! primary {
    ($key:literal) => {
        concat!("ctrl-", $key)
    };
}

fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new(primary!("s"), Save, None),
        KeyBinding::new(primary!("n"), NewNote, None),
        KeyBinding::new(primary!("f"), FocusSearch, None),
        KeyBinding::new(primary!("o"), OpenFolder, None),
        KeyBinding::new(primary!("e"), ToggleMode, None),
        KeyBinding::new(primary!("q"), Quit, None),
        KeyBinding::new("down", SelectNext, Some("Sidebar")),
        KeyBinding::new("up", SelectPrev, Some("Sidebar")),
        KeyBinding::new("right", Expand, Some("Sidebar")),
        KeyBinding::new("left", Collapse, Some("Sidebar")),
        KeyBinding::new("down", SelectNext, Some("NoteList")),
        KeyBinding::new("up", SelectPrev, Some("NoteList")),
        KeyBinding::new("enter", FocusEditor, Some("NoteList")),
    ]);
    cx.set_menus([
        Menu::new("Marginalia").items([MenuItem::action("Quit Marginalia", Quit)]),
        Menu::new("File").items([
            MenuItem::action("New Note", NewNote),
            MenuItem::action("Open Folder…", OpenFolder),
            MenuItem::separator(),
            MenuItem::action("Save", Save),
        ]),
        Menu::new("View").items([
            MenuItem::action("Toggle Source / Preview", ToggleMode),
            MenuItem::action("Search Notes", FocusSearch),
        ]),
    ]);
}

pub(super) fn run() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            bind_keys(cx);
            // Closing the only window ends the app; the window's close guard runs first.
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1240.), px(800.)),
                    cx,
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Marginalia".into()),
                    appears_transparent: cfg!(target_os = "macos"),
                    traffic_light_position: Some(point(px(18.), px(18.))),
                }),
                window_min_size: Some(size(px(760.), px(480.))),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| Marginalia::new(window, cx))
            })
            .expect("open Marginalia window");
            cx.activate(true);
        });
}
