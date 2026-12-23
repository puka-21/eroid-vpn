use crate::theme::ThemeColors;
use eframe::egui::{
    self, vec2, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin,
    Painter, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, Ui,
};

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let dir = std::path::PathBuf::from(
        std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()),
    )
    .join("Fonts");
    let mut family = fonts.families[&FontFamily::Proportional].clone();
    if let Ok(bytes) = std::fs::read(dir.join("segoeui.ttf")) {
        fonts
            .font_data
            .insert("ui".into(), FontData::from_owned(bytes));
        family.insert(0, "ui".into());
    }
    fonts
        .families
        .insert(FontFamily::Proportional, family.clone());
    if let Ok(bytes) = std::fs::read(dir.join("segoeuib.ttf")) {
        fonts
            .font_data
            .insert("bold".into(), FontData::from_owned(bytes));
        family.insert(0, "bold".into());
    }
    fonts
        .families
        .insert(FontFamily::Name("heading".into()), family);
    ctx.set_fonts(fonts);
}

fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("heading".into()))
}

pub fn title(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(bold(size))
}

pub fn panel(c: &ThemeColors, padding: f32) -> Frame {
    Frame::none()
        .fill(c.surface.gamma_multiply(0.82))
        .rounding(16.0)
        .stroke(Stroke::new(1.0_f32, c.border))
        .inner_margin(Margin::same(padding))
}

pub fn background(p: &Painter, area: Rect, c: &ThemeColors) {
    // Two soft pools of light, with the grid continuing behind the cards.
    for (center, color) in [
        (
            area.left_center() - vec2(0.0, area.height() * 0.13),
            c.accent_glow,
        ),
        (area.right_bottom(), c.accent),
    ] {
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(center, color.gamma_multiply(0.09));
        for n in 0..=48 {
            let v = egui::Vec2::angled(n as f32 * std::f32::consts::TAU / 48.0);
            mesh.colored_vertex(center + v * 410.0, Color32::TRANSPARENT);
            if n > 0 {
                mesh.add_triangle(0, n, n + 1);
            }
        }
        p.add(mesh);
    }
    let grid = Stroke::new(1.0_f32, Color32::from_additive_luminance(5));
    let mut x = area.center().x.floor() % 60.0 + 0.5;
    while x < area.right() {
        p.vline(x, area.y_range(), grid);
        x += 60.0;
    }
    let mut y = area.top() + 0.5;
    while y < area.bottom() {
        p.hline(area.x_range(), y, grid);
        y += 60.0;
    }
}

#[derive(Clone, Copy)]
pub enum Icon {
    Servers,
    Link,
    Sliders,
    Check,
    Power,
    Lock,
    Pulse,
    Shield,
    Globe,
    Windows,
    Next,
    Back,
}

// Icons share a 24-point coordinate system and scale with the Windows display.
pub fn icon(p: &Painter, center: Pos2, kind: Icon, size: f32, color: Color32) {
    let k = size / 24.0;
    let at = |x, y| center + vec2(x - 12.0, y - 12.0) * k;
    let stroke = Stroke::new(1.9 * k, color);
    let path = |points: &[(f32, f32)]| {
        p.add(Shape::line(
            points.iter().map(|&(x, y)| at(x, y)).collect(),
            stroke,
        ));
    };
    match kind {
        Icon::Servers => {
            for y in [3.0, 14.0] {
                p.rect_stroke(
                    Rect::from_min_max(at(2.5, y), at(21.5, y + 7.0)),
                    1.8 * k,
                    stroke,
                );
                p.circle_filled(at(6.5, y + 3.5), 1.1 * k, color);
            }
        }
        Icon::Link => {
            path(&[
                (12., 6.),
                (14., 4.),
                (16., 3.),
                (18., 3.),
                (20., 4.),
                (21., 6.),
                (21., 8.),
                (20., 10.),
                (16., 14.),
                (14., 15.),
                (12., 15.),
                (10., 14.),
            ]);
            path(&[
                (12., 18.),
                (10., 20.),
                (8., 21.),
                (6., 21.),
                (4., 20.),
                (3., 18.),
                (3., 16.),
                (4., 14.),
                (8., 10.),
                (10., 9.),
                (12., 9.),
                (14., 10.),
            ]);
        }
        Icon::Sliders => {
            for (x, y) in [(15., 5.), (8., 12.), (15., 19.)] {
                path(&[(2., y), (x - 2.5, y)]);
                path(&[(x + 2.5, y), (22., y)]);
                p.circle_stroke(at(x, y), 2.5 * k, stroke);
            }
        }
        Icon::Check => path(&[(4., 12.), (9.5, 17.5), (20., 6.5)]),
        Icon::Power => {
            let points = (0..=32)
                .map(|i| center + egui::Vec2::angled((i as f32 / 32.0 * 4.9) - 0.88) * (8.7 * k))
                .collect();
            p.add(Shape::line(points, stroke));
            path(&[(12., 1.), (12., 12.)]);
        }
        Icon::Lock => {
            p.rect_stroke(
                Rect::from_min_max(at(4., 10.), at(20., 21.)),
                2. * k,
                stroke,
            );
            path(&[
                (7., 10.),
                (7., 7.),
                (8., 4.),
                (10., 2.5),
                (14., 2.5),
                (16., 4.),
                (17., 7.),
                (17., 10.),
            ]);
            path(&[(12., 14.), (12., 17.)]);
        }
        Icon::Pulse => path(&[
            (1., 12.),
            (6., 12.),
            (9., 3.),
            (14., 21.),
            (17.5, 12.),
            (23., 12.),
        ]),
        Icon::Shield => {
            path(&[
                (12., 2.),
                (21., 5.5),
                (20.5, 12.),
                (19., 16.),
                (16., 19.),
                (12., 22.),
                (8., 19.),
                (5., 16.),
                (3.5, 12.),
                (3., 5.5),
                (12., 2.),
            ]);
            path(&[(8., 11.5), (11., 14.5), (16., 9.)]);
        }
        Icon::Globe => {
            p.circle_stroke(center, 9.5 * k, stroke);
            p.add(Shape::ellipse_stroke(center, vec2(4., 9.5) * k, stroke));
            path(&[(2.5, 12.), (21.5, 12.)]);
        }
        Icon::Windows => {
            for x in [2., 13.] {
                for y in [2., 13.] {
                    let warp = |x: f32, y: f32| at(x, 12. + (y - 12.) * (0.68 + x * 0.015));
                    p.add(Shape::convex_polygon(
                        vec![
                            warp(x, y),
                            warp(x + 9., y),
                            warp(x + 9., y + 9.),
                            warp(x, y + 9.),
                        ],
                        color,
                        Stroke::NONE,
                    ));
                }
            }
        }
        Icon::Next => path(&[(9., 5.), (16., 12.), (9., 19.)]),
        Icon::Back => {
            path(&[(11., 4.), (3., 12.), (11., 20.)]);
            path(&[(3., 12.), (21., 12.)]);
        }
    }
}

pub fn brand(ui: &mut Ui, c: &ThemeColors) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(165., 40.), Sense::click());
    let p = ui.painter();
    let center = r.left_center() + vec2(18., 0.);
    p.circle_filled(center, 18., Color32::from_rgb(6, 9, 13));
    for (y, len, color) in [
        (-7., 18., c.text_primary),
        (0., 13., c.accent),
        (7., 18., c.text_primary),
    ] {
        let a = center + vec2(-9.0, y);
        p.add(Shape::convex_polygon(
            vec![
                a + vec2(2., -2.),
                a + vec2(len + 2., -2.),
                a + vec2(len, 2.),
                a + vec2(0., 2.),
            ],
            color,
            Stroke::NONE,
        ));
    }
    p.text(
        center + vec2(29., -1.),
        Align2::LEFT_CENTER,
        "EROID VPN",
        bold(21.),
        c.text_primary,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn header_button(
    ui: &mut Ui,
    c: &ThemeColors,
    kind: Icon,
    label: &str,
    active: bool,
) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(42., 42.), Sense::click());
    let highlight = active || resp.hovered() || resp.has_focus();
    let p = ui.painter();
    p.rect(
        r,
        8.,
        if highlight {
            c.surface_hover
        } else {
            c.surface
        },
        Stroke::new(1.0_f32, if highlight { c.accent_dark } else { c.border }),
    );
    icon(
        p,
        r.center(),
        kind,
        21.,
        if highlight || matches!(kind, Icon::Sliders) {
            c.accent
        } else {
            c.text_primary
        },
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label)
}

fn badge(p: &Painter, center: Pos2, kind: Icon, tint: Color32, size: f32) {
    p.rect(
        Rect::from_center_size(center, vec2(size, size)),
        8.,
        tint.gamma_multiply(0.10),
        Stroke::new(1.0_f32, tint.gamma_multiply(0.32)),
    );
    icon(p, center, kind, size * 0.52, tint);
}

fn single_line(p: &Painter, start: Pos2, width: f32, text: &str, font: FontId, color: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap.max_width = width.max(1.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = p.layout_job(job);
    p.galley(start - vec2(0., galley.size().y * 0.5), galley, color);
}

pub fn metric(
    ui: &mut Ui,
    c: &ThemeColors,
    kind: Icon,
    tint: Color32,
    label: &str,
    value: &str,
    clickable: bool,
) -> Response {
    let (r, resp) = ui.allocate_exact_size(
        vec2(ui.available_width(), 64.),
        if clickable {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let p = ui.painter();
    let hover = clickable && (resp.hovered() || resp.has_focus());
    p.rect(
        r,
        9.,
        if hover {
            c.surface_hover
        } else {
            c.surface.gamma_multiply(0.76)
        },
        Stroke::new(1.0_f32, if hover { tint } else { c.border }),
    );
    let compact = r.width() < 216.;
    let dx = if compact { 48. } else { 60. };
    badge(
        p,
        r.left_center() + vec2(dx * 0.5, 0.),
        kind,
        tint,
        if compact { 31. } else { 36. },
    );
    p.text(
        r.left_center() + vec2(dx, -10.),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(if compact { 11. } else { 12. }),
        c.text_muted,
    );
    single_line(
        p,
        r.left_center() + vec2(dx, 9.),
        r.width() - dx - 7.,
        value,
        bold(if compact { 14. } else { 15. }),
        c.text_primary,
    );
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            if clickable {
                egui::WidgetType::Button
            } else {
                egui::WidgetType::Label
            },
            true,
            format!("{label} {value}"),
        )
    });
    if clickable {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

fn tile(ui: &mut Ui, c: &ThemeColors, height: f32, selected: bool, label: &str) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let p = ui.painter();
    let hover = resp.hovered() || resp.has_focus();
    p.rect(
        r,
        9.,
        if hover {
            c.surface_hover
        } else {
            c.surface_elevated.gamma_multiply(0.65)
        },
        Stroke::new(1.0_f32, if hover { c.accent } else { c.border }),
    );
    if selected {
        p.rect(
            r,
            9.,
            c.accent.gamma_multiply(0.075),
            Stroke::new(1.0_f32, c.accent.gamma_multiply(0.38)),
        );
        p.rect_filled(
            Rect::from_min_max(r.left_top() + vec2(0., 5.), r.left_bottom() + vec2(3., -5.)),
            2.,
            c.accent,
        );
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn mode_tile(ui: &mut Ui, c: &ThemeColors, label: &str, kind: Icon, active: bool) -> Response {
    let resp = tile(ui, c, 52., active, label);
    let r = resp.rect;
    let p = ui.painter();
    let color = if active { c.accent } else { c.text_secondary };
    let compact = r.width() < 210.;
    let x = if compact { 12. } else { 20. };
    p.text(
        r.left_center() + vec2(x, 0.),
        Align2::LEFT_CENTER,
        label,
        bold(if compact { 14. } else { 16. }),
        color,
    );
    let size = if compact { 27. } else { 47. };
    icon(
        p,
        r.right_center() - vec2(size * 0.55 + 5., 0.),
        kind,
        size,
        color.gamma_multiply(if active { 0.32 } else { 0.18 }),
    );
    resp
}

pub fn row(ui: &mut Ui, c: &ThemeColors, kind: Icon, label: &str, detail: &str) -> Response {
    let resp = tile(ui, c, 74., false, label);
    let r = resp.rect;
    let p = ui.painter();
    let center = r.left_center() + vec2(36., 0.);
    p.circle(
        center,
        21.,
        c.accent.gamma_multiply(0.09),
        Stroke::new(1.0_f32, c.accent.gamma_multiply(0.45)),
    );
    icon(p, center, kind, 22., c.accent);
    single_line(
        p,
        r.left_center() + vec2(70., -10.),
        r.width() - 112.,
        label,
        bold(16.),
        c.text_primary,
    );
    single_line(
        p,
        r.left_center() + vec2(70., 11.),
        r.width() - 112.,
        detail,
        FontId::proportional(14.),
        c.text_secondary,
    );
    icon(
        p,
        r.right_center() - vec2(23., 0.),
        Icon::Next,
        18.,
        c.text_secondary,
    );
    resp
}

pub fn connect_button(ui: &mut Ui, c: &ThemeColors, running: bool) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 50.), Sense::click());
    let (label, tint) = if running {
        ("Отключить", c.danger)
    } else {
        ("Подключить", c.accent)
    };
    let p = ui.painter();
    let hover = resp.hovered() || resp.has_focus();
    p.rect(
        r,
        9.,
        tint.gamma_multiply(if hover { 0.24 } else { 0.13 }),
        Stroke::new(1.0_f32, tint.gamma_multiply(if hover { 1. } else { 0.56 })),
    );
    let text = p.layout_no_wrap(label.to_string(), bold(17.), tint);
    let left = r.center() - vec2((text.size().x + 31.) * 0.5, 0.);
    icon(p, left + vec2(10., 0.), Icon::Power, 21., tint);
    p.galley(left + vec2(31., -text.size().y * 0.5), text, tint);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub const SERVER_HEIGHT: f32 = 60.0;

// egui renders individual glyphs, without composing flags and emoji sequences.
pub fn display_name(name: &str) -> String {
    name.chars()
        .filter(|ch| !matches!(*ch, '\u{fe0e}' | '\u{fe0f}' | '\u{200d}'))
        .map(|ch| match ch {
            '🇦'..='🇿' => (b'A' + (ch as u32 - '🇦' as u32) as u8) as char,
            _ => ch,
        })
        .collect()
}

pub fn server(
    ui: &mut Ui,
    c: &ThemeColors,
    node: &crate::types::Node,
    selected: bool,
    source: Option<usize>,
) -> Response {
    let name = display_name(&node.name);
    let resp = tile(ui, c, SERVER_HEIGHT, selected, &name);
    let r = resp.rect;
    if ui.is_rect_visible(r) {
        let p = ui.painter();
        let tint = if selected { c.accent } else { c.text_primary };
        single_line(
            p,
            r.left_center() + vec2(16., -10.),
            r.width() - 92.,
            &name,
            bold(15.),
            tint,
        );
        let detail = source.map(|i| format!("{}  ·  Подписка {}", node.protocol, i + 1));
        single_line(
            p,
            r.left_center() + vec2(16., 10.),
            r.width() - 92.,
            detail.as_deref().unwrap_or(&node.protocol),
            FontId::proportional(13.),
            c.text_secondary,
        );
        let (ping, col) = match node.ping {
            Some(ms) => (
                format!("{ms} мс"),
                if ms < 120 { c.success } else { c.warning },
            ),
            None => ("—".to_string(), c.text_muted),
        };
        p.text(
            r.right_center() - vec2(16., 0.),
            Align2::RIGHT_CENTER,
            ping,
            bold(14.),
            col,
        );
    }
    resp.on_hover_text(name)
}
