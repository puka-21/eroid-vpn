use crate::types::AppTheme;
use eframe::egui::Color32;

pub struct ThemeColors {
    pub bg: Color32,
    pub surface: Color32,
    pub surface_elevated: Color32,
    pub surface_hover: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub accent_dark: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
}

pub fn get_theme_colors(theme: AppTheme) -> ThemeColors {
    match theme {
        AppTheme::Glass => ThemeColors {
            bg: Color32::from_rgb(8, 15, 33),
            surface: Color32::from_rgba_unmultiplied(32, 50, 80, 130),
            surface_elevated: Color32::from_rgb(38, 57, 90),
            surface_hover: Color32::from_rgb(52, 73, 111),
            border: Color32::from_rgba_unmultiplied(194, 222, 255, 78),
            accent: Color32::from_rgb(129, 241, 230),
            text_primary: Color32::from_rgb(244, 250, 255),
            text_secondary: Color32::from_rgb(212, 223, 247),
            text_muted: Color32::from_rgb(168, 187, 217),
            accent_dark: Color32::from_rgb(129, 241, 230).gamma_multiply(0.38),
            success: Color32::from_rgb(129, 241, 230),
            warning: Color32::from_rgb(255, 199, 112),
            danger: Color32::from_rgb(255, 145, 158),
        },
        AppTheme::Nordic => ThemeColors {
            bg: Color32::from_rgb(11, 14, 19),
            surface: Color32::from_rgb(21, 25, 31),
            surface_elevated: Color32::from_rgb(27, 33, 41),
            border: Color32::from_rgb(43, 48, 57),
            accent: Color32::from_rgb(178, 255, 102),
            text_primary: Color32::from_rgb(247, 248, 252),
            text_secondary: Color32::from_rgb(188, 196, 206),
            text_muted: Color32::from_rgb(156, 166, 179),
            surface_hover: Color32::from_rgb(27, 33, 41),
            accent_dark: Color32::from_rgb(178, 255, 102).gamma_multiply(0.38),
            success: Color32::from_rgb(178, 255, 102),
            warning: Color32::from_rgb(255, 164, 64),
            danger: Color32::from_rgb(255, 114, 125),
        },
        AppTheme::Void => ThemeColors {
            bg: Color32::from_rgb(0, 0, 0),
            surface: Color32::from_rgb(10, 10, 10),
            surface_elevated: Color32::from_rgb(20, 20, 20),
            border: Color32::from_rgb(34, 34, 34),
            accent: Color32::from_rgb(255, 255, 255),
            text_primary: Color32::from_rgb(255, 255, 255),
            text_secondary: Color32::from_rgb(176, 176, 176),
            text_muted: Color32::from_rgb(112, 112, 112),
            surface_hover: Color32::from_rgb(20, 20, 20),
            accent_dark: Color32::from_rgb(255, 255, 255).gamma_multiply(0.38),
            success: Color32::from_rgb(62, 219, 126),
            warning: Color32::from_rgb(255, 164, 64),
            danger: Color32::from_rgb(255, 114, 125),
        },
        AppTheme::Cyberpunk => ThemeColors {
            bg: Color32::from_rgb(5, 5, 10),
            surface: Color32::from_rgb(18, 15, 31),
            surface_elevated: Color32::from_rgb(30, 23, 54),
            border: Color32::from_rgb(61, 35, 74),
            accent: Color32::from_rgb(255, 0, 127),
            text_primary: Color32::from_rgb(253, 232, 243),
            text_secondary: Color32::from_rgb(224, 180, 206),
            text_muted: Color32::from_rgb(150, 110, 135),
            surface_hover: Color32::from_rgb(30, 23, 54),
            accent_dark: Color32::from_rgb(255, 0, 127).gamma_multiply(0.38),
            success: Color32::from_rgb(62, 219, 126),
            warning: Color32::from_rgb(255, 164, 64),
            danger: Color32::from_rgb(255, 114, 125),
        },
        AppTheme::Emerald => ThemeColors {
            bg: Color32::from_rgb(6, 18, 14),
            surface: Color32::from_rgb(12, 36, 28),
            surface_elevated: Color32::from_rgb(21, 56, 45),
            border: Color32::from_rgb(28, 77, 59),
            accent: Color32::from_rgb(0, 230, 118),
            text_primary: Color32::from_rgb(232, 253, 243),
            text_secondary: Color32::from_rgb(180, 224, 204),
            text_muted: Color32::from_rgb(110, 150, 130),
            surface_hover: Color32::from_rgb(21, 56, 45),
            accent_dark: Color32::from_rgb(0, 230, 118).gamma_multiply(0.38),
            success: Color32::from_rgb(62, 219, 126),
            warning: Color32::from_rgb(255, 164, 64),
            danger: Color32::from_rgb(255, 114, 125),
        },
        AppTheme::TokyoNight => ThemeColors {
            bg: Color32::from_rgb(16, 16, 26),
            surface: Color32::from_rgb(26, 27, 46),
            surface_elevated: Color32::from_rgb(36, 39, 66),
            border: Color32::from_rgb(50, 55, 89),
            accent: Color32::from_rgb(122, 162, 247),
            text_primary: Color32::from_rgb(192, 202, 245),
            text_secondary: Color32::from_rgb(169, 177, 214),
            text_muted: Color32::from_rgb(86, 95, 137),
            surface_hover: Color32::from_rgb(36, 39, 66),
            accent_dark: Color32::from_rgb(122, 162, 247).gamma_multiply(0.38),
            success: Color32::from_rgb(62, 219, 126),
            warning: Color32::from_rgb(255, 164, 64),
            danger: Color32::from_rgb(255, 114, 125),
        },
    }
}

use eframe::egui::{Mesh, Painter, Pos2, Rect, Vec2};
pub fn glow(p: &Painter, center: Pos2, radius: f32, tint: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, tint);
    for i in 0..=64u32 {
        let v = Vec2::angled(std::f32::consts::TAU * i as f32 / 64.);
        mesh.colored_vertex(center + v * radius, Color32::TRANSPARENT);
        if i > 0 {
            mesh.add_triangle(0, i, i + 1);
        }
    }
    p.add(mesh);
}
pub fn aurora(p: &Painter, r: Rect, focus: f32) {
    let size = r.width().max(r.height() * 0.55);
    for (x, y, spread, col) in [
        (focus, 0.02, 0.81, [60, 161, 181, 128]),
        (1.02, 0.50, 0.77, [99, 86, 197, 158]),
        (0.02, 0.84, 0.67, [53, 108, 178, 102]),
    ] {
        let [red, g, b, a] = col;
        glow(
            p,
            r.min + Vec2::new(r.width() * x, r.height() * y),
            size * spread,
            Color32::from_rgba_unmultiplied(red, g, b, a),
        );
    }
}
