//! Cool Mist light palette and matching dark palette for Marginalia.

use gpui_kit::{Hsla, Window, WindowAppearance, rgb, rgba};
use md::workspace::AppearanceMode;

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub is_dark: bool,
    pub sidebar_bg: Hsla,
    pub sidebar_selected_bg: Hsla,
    pub sidebar_hover_bg: Hsla,
    pub note_list_bg: Hsla,
    pub note_selected_bg: Hsla,
    pub note_hover_bg: Hsla,
    pub editor_bg: Hsla,
    pub surface_subtle: Hsla,
    pub pill_track_bg: Hsla,
    pub pill_active_bg: Hsla,
    pub border: Hsla,
    pub border_subtle: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub accent: Hsla,
    pub accent_muted: Hsla,
    pub warning_bg: Hsla,
    pub warning_border: Hsla,
    pub warning_text: Hsla,
    pub danger_bg: Hsla,
    pub danger_text: Hsla,
    pub code_bg: Hsla,
}

impl Palette {
    pub fn for_mode(mode: AppearanceMode, window: &Window) -> Self {
        let is_dark = match mode {
            AppearanceMode::Light => false,
            AppearanceMode::Dark => true,
            AppearanceMode::System => matches!(
                window.appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
        };
        if is_dark {
            Self::dark()
        } else {
            Self::cool_mist_light()
        }
    }

    /// Light palette matching "Marginalia's cool mist workspace".
    pub fn cool_mist_light() -> Self {
        Self {
            is_dark: false,
            sidebar_bg: rgb(0xdfe5ef).into(),
            sidebar_selected_bg: rgb(0xc6cff1).into(),
            sidebar_hover_bg: rgb(0xd4dceb).into(),
            note_list_bg: rgb(0xf2f4f9).into(),
            note_selected_bg: rgb(0xdde1f9).into(),
            note_hover_bg: rgb(0xe8ecf5).into(),
            editor_bg: rgb(0xfafbfd).into(),
            surface_subtle: rgb(0xf0f3f9).into(),
            pill_track_bg: rgb(0xe4e8f1).into(),
            pill_active_bg: rgb(0xffffff).into(),
            border: rgb(0xd2d9e6).into(),
            border_subtle: rgb(0xe4e8f0).into(),
            text_primary: rgb(0x181d2a).into(),
            text_secondary: rgb(0x4a5368).into(),
            text_muted: rgb(0x6c758b).into(),
            accent: rgb(0x4f56c8).into(),
            accent_muted: rgb(0x636ad9).into(),
            warning_bg: rgb(0xfef7e6).into(),
            warning_border: rgb(0xf0d08a).into(),
            warning_text: rgb(0x7c530b).into(),
            danger_bg: rgb(0xfdecec).into(),
            danger_text: rgb(0xa62626).into(),
            code_bg: rgb(0xeef1f7).into(),
        }
    }

    /// Matching cool slate-indigo dark palette.
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            sidebar_bg: rgb(0x161922).into(),
            sidebar_selected_bg: rgb(0x282f4c).into(),
            sidebar_hover_bg: rgb(0x1e2330).into(),
            note_list_bg: rgb(0x1b1f2a).into(),
            note_selected_bg: rgb(0x252c46).into(),
            note_hover_bg: rgb(0x212635).into(),
            editor_bg: rgb(0x202430).into(),
            surface_subtle: rgb(0x272c3a).into(),
            pill_track_bg: rgb(0x171a24).into(),
            pill_active_bg: rgb(0x2d3347).into(),
            border: rgb(0x2d3344).into(),
            border_subtle: rgba(0xffffff12).into(),
            text_primary: rgb(0xECEFF7).into(),
            text_secondary: rgb(0xA3ACBF).into(),
            text_muted: rgb(0x70798F).into(),
            accent: rgb(0x7D85F7).into(),
            accent_muted: rgb(0x6870E0).into(),
            warning_bg: rgb(0x332814).into(),
            warning_border: rgb(0x664f22).into(),
            warning_text: rgb(0xf3c979).into(),
            danger_bg: rgb(0x381c20).into(),
            danger_text: rgb(0xf58b8b).into(),
            code_bg: rgb(0x181b25).into(),
        }
    }

    /// Selectively colored icon accent for a folder collection by name/index.
    pub fn collection_icon_color(&self, name: &str, index: usize) -> Hsla {
        let lower = name.to_ascii_lowercase();
        if lower.contains("field") || lower.contains("walk") || lower.contains("obs") {
            return if self.is_dark {
                rgb(0x4cc378).into()
            } else {
                rgb(0x25894a).into()
            };
        }
        if lower.contains("project") || lower.contains("idea") {
            return if self.is_dark {
                rgb(0xe8a54b).into()
            } else {
                rgb(0xc7801c).into()
            };
        }
        if lower.contains("read") || lower.contains("book") {
            return self.accent;
        }
        let light_cycle = [
            rgb(0x25894a),
            rgb(0xc7801c),
            rgb(0x4f56c8),
            rgb(0x237b8c),
            rgb(0x9d4edd),
        ];
        let dark_cycle = [
            rgb(0x4cc378),
            rgb(0xe8a54b),
            rgb(0x7d85f7),
            rgb(0x4ebac9),
            rgb(0xb87cf2),
        ];
        if self.is_dark {
            dark_cycle[index % dark_cycle.len()].into()
        } else {
            light_cycle[index % light_cycle.len()].into()
        }
    }
}
