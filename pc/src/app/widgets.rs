use crate::i18n::tr;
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

pub(super) fn bold(size: f32) -> FontId {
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

#[derive(Clone, Copy)]
pub enum Icon {
    Home,
    Add,
    Scan,
    Refresh,
    More,
    Down,
    Servers,
    Link,
    Check,
    Power,
    Up,
    Route,
    Gear,
    Layers,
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
        Icon::Home => {
            path(&[(2., 11.), (12., 3.), (22., 11.)]);
            path(&[
                (5., 10.),
                (5., 21.),
                (10., 21.),
                (10., 15.),
                (14., 15.),
                (14., 21.),
                (19., 21.),
                (19., 10.),
            ]);
        }
        Icon::Add => {
            path(&[(4., 12.), (20., 12.)]);
            path(&[(12., 4.), (12., 20.)]);
        }
        Icon::Scan => {
            for (x, y) in [(1., 1.), (-1., 1.), (1., -1.), (-1., -1.)] {
                path(&[
                    (12. + x * 9., 12. + y * 4.),
                    (12. + x * 9., 12. + y * 9.),
                    (12. + x * 4., 12. + y * 9.),
                ]);
            }
            for (x, y) in [(7., 7.), (14., 7.), (7., 14.)] {
                p.rect_filled(Rect::from_min_max(at(x, y), at(x + 3., y + 3.)), 0., color);
            }
            path(&[(14., 14.), (16., 14.), (16., 17.)]);
        }
        Icon::Refresh => {
            for a in [0., std::f32::consts::PI] {
                p.add(Shape::line(
                    (0..=24)
                        .map(|i| {
                            center + egui::Vec2::angled(a + 0.25 + i as f32 * 0.099) * (8. * k)
                        })
                        .collect(),
                    stroke,
                ));
            }
            path(&[(3., 15.), (5., 19.), (9., 17.)]);
            path(&[(21., 9.), (19., 5.), (15., 7.)]);
        }
        Icon::More => {
            for x in [4., 12., 20.] {
                p.circle_filled(at(x, 12.), 1.65 * k, color);
            }
        }
        Icon::Down => path(&[(6., 9.), (12., 15.), (18., 9.)]),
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
        Icon::Check => path(&[(4., 12.), (9.5, 17.5), (20., 6.5)]),
        Icon::Power => {
            let points = (0..=32)
                .map(|i| center + egui::Vec2::angled((i as f32 / 32.0 * 4.9) - 0.88) * (8.7 * k))
                .collect();
            p.add(Shape::line(points, stroke));
            path(&[(12., 1.), (12., 12.)]);
        }
        Icon::Up => path(&[(6., 15.), (12., 9.), (18., 15.)]),
        Icon::Route => {
            path(&[(12., 21.), (12., 16.), (19., 9.), (19., 4.)]);
            path(&[(15., 8.), (19., 4.), (23., 8.)]);
            path(&[(5., 4.), (5., 9.), (8., 12.)]);
            path(&[(1., 8.), (5., 4.), (9., 8.)]);
        }
        Icon::Layers => {
            path(&[(2., 9.), (12., 2.), (22., 9.), (12., 16.), (2., 9.)]);
            path(&[(2., 14.), (12., 21.), (22., 14.)]);
        }
        Icon::Gear => {
            let points = (0..=48)
                .map(|i| {
                    let angle = i as f32 * std::f32::consts::TAU / 48.;
                    let radius = if matches!(i % 6, 0 | 1 | 5) { 8. } else { 10.5 };
                    center + egui::Vec2::angled(angle) * radius * k
                })
                .collect();
            p.add(Shape::line(points, stroke));
            p.circle_stroke(center, 3.6 * k, stroke);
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
    let (r, resp) = ui.allocate_exact_size(vec2(99., 42.), Sense::click());
    let p = ui.painter();
    let word = p.text(
        r.left_center(),
        Align2::LEFT_CENTER,
        "eroid",
        bold(26.),
        c.text_primary,
    );
    p.circle_filled(word.right_center() + vec2(4., 8.), 2.5, c.accent);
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
    if highlight {
        p.rect_filled(r, 10., c.surface_hover);
    }
    icon(
        p,
        r.center(),
        kind,
        21.,
        if highlight { c.accent } else { c.text_primary },
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label)
}

pub(super) fn single_line(
    p: &Painter,
    start: Pos2,
    width: f32,
    text: &str,
    font: FontId,
    color: Color32,
) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap.max_width = width.max(1.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = p.layout_job(job);
    p.galley(start - vec2(0., galley.size().y * 0.5), galley, color);
}

fn tile(ui: &mut Ui, c: &ThemeColors, height: f32, selected: bool, label: &str) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let p = ui.painter();
    let hover = resp.hovered() || resp.has_focus();
    let fill = if selected {
        c.accent.gamma_multiply(0.095)
    } else if hover {
        c.surface_hover
    } else {
        c.surface
    };
    let border = if selected || hover {
        c.accent
    } else {
        c.border
    };
    p.rect(r, 13., fill, Stroke::new(1.0_f32, border));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn mode_tile(ui: &mut Ui, c: &ThemeColors, label: &str, kind: Icon, active: bool) -> Response {
    let resp = tile(ui, c, 41., active, label);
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
    let size = if compact { 24. } else { 32. };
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

pub fn display_name(name: &str) -> String {
    name.chars()
        .filter(|ch| !matches!(*ch, '\u{fe0e}' | '\u{fe0f}' | '\u{200d}'))
        .map(|ch| match ch {
            '🇦'..='🇿' => (b'A' + (ch as u32 - '🇦' as u32) as u8) as char,
            _ => ch,
        })
        .collect()
}

pub const SERVER_HEIGHT: f32 = 64.;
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
        let tint = c.text_primary;
        let code = name.get(..2).filter(|c| {
            c.bytes().all(|b| b.is_ascii_uppercase())
                && name.as_bytes().get(2).is_some_and(|c| (b" -|").contains(c))
        });
        let label = if code.is_some() {
            name[2..].trim_start_matches([' ', '-', '|'])
        } else {
            &name
        };
        if let Some(prefix) = code.or_else(|| super::flags::detect(&name)) {
            if !super::flags::draw(p, r.left_center() + vec2(26., 0.), prefix) {
                p.text(
                    r.left_center() + vec2(26., 0.),
                    Align2::CENTER_CENTER,
                    prefix,
                    bold(13.),
                    c.text_secondary,
                );
            }
        } else {
            icon(
                p,
                r.left_center() + vec2(26., 0.),
                Icon::Globe,
                18.,
                c.text_secondary,
            );
        }
        let dot = r.right_center() - vec2(22., 0.);
        if selected {
            p.circle_stroke(dot, 7., Stroke::new(1.3_f32, c.accent));
            icon(p, dot, Icon::Check, 12., c.accent);
        } else {
            p.circle_filled(dot, 6.5, c.text_muted.gamma_multiply(0.5));
        }
        single_line(
            p,
            r.left_center() + vec2(49., -10.),
            r.width() - 153.,
            label,
            bold(15.),
            tint,
        );
        let protocol = match node.protocol.as_str() {
            "VLESS-Reality" => "VLESS · REALITY",
            "VLESS" if node.config["tls"]["enabled"] == true => "VLESS · TLS",
            other => other,
        };
        let detail = source.map(|i| {
            crate::i18n::message(
                "{0}  ·  Подписка {1}",
                &[format!("{}", protocol), format!("{}", i + 1)],
            )
        });
        single_line(
            p,
            r.left_center() + vec2(49., 10.),
            r.width() - 153.,
            detail.as_deref().unwrap_or(protocol),
            FontId::proportional(12.),
            c.text_secondary,
        );
        let (ping, col) = match node.ping {
            Some(ms) if ms < 0 => (tr("Сбой").into(), c.warning),
            Some(ms) => (
                crate::i18n::message("{0} мс", &[format!("{}", ms)]),
                if ms <= 180 { c.success } else { c.warning },
            ),
            None if crate::pinger::udp_only(node) => ("UDP".to_string(), c.text_secondary),
            None => ("—".to_string(), c.text_muted),
        };
        p.text(
            r.right_center() - vec2(42., 0.),
            Align2::RIGHT_CENTER,
            ping,
            bold(12.),
            col,
        );
    }
    resp.on_hover_text(name)
}
