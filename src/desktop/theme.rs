//! Cool Mist light palette and matching dark palette for the desktop app.

use md::workspace::AppearanceMode;
use rune::{Color, color::srgb_decode};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub is_dark: bool,
    pub sidebar_bg: Color,
    pub sidebar_selected_bg: Color,
    pub sidebar_hover_bg: Color,
    pub note_list_bg: Color,
    pub note_selected_bg: Color,
    pub note_hover_bg: Color,
    pub editor_bg: Color,
    pub surface_subtle: Color,
    pub pill_track_bg: Color,
    pub pill_active_bg: Color,
    pub border: Color,
    pub border_subtle: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_muted: Color,
    pub warning_bg: Color,
    pub warning_border: Color,
    pub warning_text: Color,
    pub danger_bg: Color,
    pub danger_text: Color,
    pub code_bg: Color,
}

impl Palette {
    pub fn for_mode(mode: AppearanceMode, system_dark: bool) -> Self {
        let is_dark = match mode {
            AppearanceMode::Light => false,
            AppearanceMode::Dark => true,
            AppearanceMode::System => system_dark,
        };
        if is_dark {
            Self::dark()
        } else {
            Self::cool_mist_light()
        }
    }

    /// Cool Mist light palette.
    pub fn cool_mist_light() -> Self {
        Self {
            is_dark: false,
            sidebar_bg: rgb(0xdfe5ef),
            sidebar_selected_bg: rgb(0xc6cff1),
            sidebar_hover_bg: rgb(0xd4dceb),
            note_list_bg: rgb(0xf2f4f9),
            note_selected_bg: rgb(0xdde1f9),
            note_hover_bg: rgb(0xe8ecf5),
            editor_bg: rgb(0xfafbfd),
            surface_subtle: rgb(0xf0f3f9),
            pill_track_bg: rgb(0xe4e8f1),
            pill_active_bg: rgb(0xffffff),
            border: rgb(0xd2d9e6),
            border_subtle: rgb(0xe4e8f0),
            text_primary: rgb(0x181d2a),
            text_secondary: rgb(0x4a5368),
            text_muted: rgb(0x6c758b),
            accent: rgb(0x4f56c8),
            accent_muted: rgb(0x636ad9),
            warning_bg: rgb(0xfef7e6),
            warning_border: rgb(0xf0d08a),
            warning_text: rgb(0x7c530b),
            danger_bg: rgb(0xfdecec),
            danger_text: rgb(0xa62626),
            code_bg: rgb(0xeef1f7),
        }
    }

    /// Matching cool slate-indigo dark palette.
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            sidebar_bg: rgb(0x161922),
            sidebar_selected_bg: rgb(0x282f4c),
            sidebar_hover_bg: rgb(0x1e2330),
            note_list_bg: rgb(0x1b1f2a),
            note_selected_bg: rgb(0x252c46),
            note_hover_bg: rgb(0x212635),
            editor_bg: rgb(0x202430),
            surface_subtle: rgb(0x272c3a),
            pill_track_bg: rgb(0x171a24),
            pill_active_bg: rgb(0x2d3347),
            border: rgb(0x2d3344),
            border_subtle: rgb(0xffffff).alpha(0.07),
            text_primary: rgb(0xECEFF7),
            text_secondary: rgb(0xA3ACBF),
            text_muted: rgb(0x70798F),
            accent: rgb(0x7D85F7),
            accent_muted: rgb(0x6870E0),
            warning_bg: rgb(0x332814),
            warning_border: rgb(0x664f22),
            warning_text: rgb(0xf3c979),
            danger_bg: rgb(0x381c20),
            danger_text: rgb(0xf58b8b),
            code_bg: rgb(0x181b25),
        }
    }

    /// Selectively colored icon accent for a folder collection by name/index.
    pub fn collection_icon_color(&self, name: &str, index: usize) -> Color {
        let lower = name.to_ascii_lowercase();
        if lower.contains("field") || lower.contains("walk") || lower.contains("obs") {
            return if self.is_dark {
                rgb(0x4cc378)
            } else {
                rgb(0x25894a)
            };
        }
        if lower.contains("project") || lower.contains("idea") {
            return if self.is_dark {
                rgb(0xe8a54b)
            } else {
                rgb(0xc7801c)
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
            dark_cycle[index % dark_cycle.len()]
        } else {
            light_cycle[index % light_cycle.len()]
        }
    }
}

fn rgb(hex: u32) -> Color {
    let channel = |shift| srgb_decode(((hex >> shift) & 0xff_u32) as f32 / 255.0);
    Color {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a: 1.0,
    }
}
