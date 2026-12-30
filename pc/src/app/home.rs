use super::*;
use crate::i18n::tr;
use egui::{pos2, vec2, Align2, FontId, Rect, Sense};
use std::time::Instant;
use windows_sys::Win32::NetworkManagement::IpHelper::{
    ConvertInterfaceAliasToLuid, GetIfEntry2, MIB_IF_ROW2,
};

#[derive(Default)]
pub(super) struct Session {
    pub(super) pending: [u64; 2],
    pub(super) start: Option<Instant>,
    mode: Option<RunMode>,
    pub(super) name: String,
    pub(super) key: String,
    sampled: Option<Instant>,
    totals: Option<(u64, u64)>,
    pub(super) rates: Option<(u64, u64)>,
    history: std::collections::VecDeque<(u64, u64)>,
}

fn counters() -> Option<(u64, u64)> {
    // Read the tunnel alone. System-wide counters include unrelated applications.
    let alias: Vec<u16> = "singbox-tun".encode_utf16().chain(Some(0)).collect();
    unsafe {
        let mut row: MIB_IF_ROW2 = std::mem::zeroed();
        if ConvertInterfaceAliasToLuid(alias.as_ptr(), &mut row.InterfaceLuid) != 0
            || GetIfEntry2(&mut row) != 0
        {
            return None;
        }
        Some((row.InOctets, row.OutOctets))
    }
}

impl Session {
    pub(super) fn begin(&mut self, mode: RunMode, name: String, key: String) {
        *self = Self {
            start: Some(Instant::now()),
            mode: Some(mode),
            name,
            key,
            ..Default::default()
        };
    }
    pub(super) fn sample(&mut self, running: bool) {
        if !running {
            if self.start.is_some() {
                *self = Self::default()
            }
            return;
        }
        if self.mode != Some(RunMode::Tun)
            || self.sampled.is_some_and(|t| t.elapsed().as_millis() < 950)
        {
            return;
        }
        let now = Instant::now();
        let totals = counters();
        self.rates = match (self.sampled, self.totals, totals) {
            (Some(t), Some((a, b)), Some((x, y))) if x >= a && y >= b => {
                self.pending = [x - a, y - b];
                let elapsed = (now - t).as_secs_f64();
                Some((
                    ((x - a) as f64 / elapsed) as u64,
                    ((y - b) as f64 / elapsed) as u64,
                ))
            }
            _ => None,
        };
        if let Some(value) = self.rates {
            self.history.push_back(value);
            if self.history.len() > 60 {
                self.history.pop_front();
            }
        }
        self.totals = totals;
        self.sampled = Some(now);
    }
}

pub(super) fn speed(value: Option<u64>) -> String {
    match value {
        Some(v) if v >= 1048576 => {
            crate::i18n::message("{0} МБ/с", &[format!("{:.1}", v as f64 / 1048576.)])
        }
        Some(v) if v >= 1024 => {
            crate::i18n::message("{0} КБ/с", &[format!("{:.1}", v as f64 / 1024.)])
        }
        Some(v) => crate::i18n::message("{0} Б/с", &[format!("{}", v)]),
        None => "—".to_owned(),
    }
}
impl VpnApp {
    pub(super) fn navigation(&mut self, ui: &mut egui::Ui, r: Rect, gutter: f32, c: &ThemeColors) {
        let left = r.left() + (gutter - 17.).max(0.);
        let y = r.bottom() - 58.;
        let w = (r.right() - left - (gutter - 17.).max(0.)) / 4.;
        ui.painter()
            .hline(r.x_range(), y, Stroke::new(1.0_f32, c.border));
        for (i, (page, kind, label)) in [
            (ViewScreen::Main, Icon::Home, tr("Главная")),
            (ViewScreen::Servers, Icon::Servers, tr("Серверы")),
            (ViewScreen::Protection, Icon::Route, tr("Маршруты")),
            (ViewScreen::Settings, Icon::Gear, tr("Настройки")),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = Rect::from_min_size(pos2(left + w * i as f32, y), vec2(w, 58.));
            let resp = ui
                .interact(rect, ui.id().with(("nav", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let active = self.current_screen == page
                || (i == 3 && self.current_screen == ViewScreen::Logs)
                || (i == 2 && self.current_screen == ViewScreen::Traffic)
                || (i == 1 && self.current_screen == ViewScreen::Subscription);
            let color = if active {
                c.accent
            } else if resp.hovered() {
                c.text_primary
            } else {
                c.text_muted
            };
            if active {
                ui.painter().rect_filled(
                    Rect::from_center_size(
                        rect.center() - vec2(0., 9.),
                        vec2((w - 10.).min(60.), 29.),
                    ),
                    14.,
                    c.accent.gamma_multiply(0.11),
                );
            }
            icon(ui.painter(), rect.center() - vec2(0., 9.), kind, 21., color);
            ui.painter().text(
                rect.center() + vec2(0., 12.),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(11.),
                color,
            );
            if resp.clicked() {
                self.current_screen = page;

                if i == 1 {
                    self.subs.filter = None;
                    self.search_query.clear();
                }
            }
        }
    }
    pub(super) fn header(&mut self, ui: &mut egui::Ui, c: &ThemeColors) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            if self.current_screen != ViewScreen::Main
                && header_button(ui, c, Icon::Back, tr("На главную"), false).clicked()
            {
                self.current_screen = ViewScreen::Main;
            }
            if brand(ui, c).clicked() {
                self.current_screen = ViewScreen::Main;
            }
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                if header_button(ui, c, Icon::Add, tr("Добавить подписку"), false).clicked()
                {
                    self.current_screen = ViewScreen::Subscription;
                }
                if header_button(ui, c, Icon::Scan, tr("Открыть QR-код из файла"), false).clicked()
                {
                    self.current_screen = ViewScreen::Subscription;
                    self.read_qr(false);
                }
            });
        });
    }
    pub(super) fn mode_select(&mut self, ui: &mut egui::Ui, c: &ThemeColors) {
        ui.columns(2, |cols| {
            for (col, mode, label, kind) in [
                (0, RunMode::Tun, "VPN (TUN)", Icon::Windows),
                (1, RunMode::Proxy, tr("Прокси"), Icon::Globe),
            ] {
                let active = self.settings.mode == mode;
                if mode_tile(&mut cols[col], c, label, kind, active).clicked() && !active {
                    if mode == RunMode::Proxy
                        && self.settings.core_config.traffic.mode != TrafficMode::All
                    {
                        self.error_banner=Some(tr("Для прокси выберите «Весь трафик». Настройки приложений и сайтов сохранятся.").into());
                    self.open_traffic();
                    return;
                    }
                    self.settings.mode = mode;
                    self.save_settings();
                }
            }
        });
    }
    pub(super) fn render_main_screen(&mut self, ui: &mut egui::Ui, c: &ThemeColors, running: bool) {
        ui.spacing_mut().item_spacing.y = 7.;
        let compact = self.settings.options.compact;
        let graph = running && self.session.mode == Some(RunMode::Tun);
        let (r, _) = ui.allocate_exact_size(
            vec2(
                ui.available_width(),
                if compact {
                    212.
                } else if graph {
                    352.
                } else {
                    315.
                },
            ),
            Sense::hover(),
        );
        let p = ui.painter();
        let center = pos2(r.center().x, r.top() + if compact { 88. } else { 110. });
        let blocked = self.runner.blocked();
        let resp = ui
            .interact(
                Rect::from_center_size(center, vec2(120., 120.)),
                ui.id().with("power"),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(if blocked {
                tr("Снять блокировку")
            } else if running {
                tr("Отключить")
            } else {
                tr("Подключить")
            });
        p.rect_filled(r, 22., c.surface);
        if self.settings.theme == AppTheme::Glass {
            p.rect_stroke(r, 22., Stroke::new(1.0_f32, Color32::from_white_alpha(74)));
            p.hline(
                (r.left() + 24.)..=(r.center().x + 8.),
                r.top(),
                Stroke::new(1.2_f32, Color32::from_white_alpha(100)),
            );
            crate::theme::glow(
                p,
                center,
                if compact { 87. } else { 125. },
                c.accent.gamma_multiply(0.18),
            );
        }
        let recovering = self.recovery.as_ref().is_some_and(|v| v.recovering());
        let backup = self.recovery.as_ref().is_some_and(|v| v.backup());
        let status = if self.features.auto.is_some() {
            tr("ВЫБОР СЕРВЕРА")
        } else if recovering {
            tr("ПЕРЕПОДКЛЮЧЕНИЕ")
        } else if blocked {
            tr("ТРАФИК ЗАБЛОКИРОВАН")
        } else if running {
            tr("ПОДКЛЮЧЕНО")
        } else {
            tr("ОТКЛЮЧЕНО")
        };
        let tint = if blocked {
            c.danger
        } else if running {
            c.accent
        } else {
            c.text_secondary
        };
        let label = p.text(
            pos2(r.center().x + 5., r.top() + 25.),
            Align2::CENTER_CENTER,
            status,
            bold(11.5),
            tint,
        );
        p.circle_filled(label.left_center() - vec2(9., 0.), 3., tint);
        let anim = ui
            .ctx()
            .animate_bool_with_time(ui.id().with("power-state"), running, 0.38);
        let hover =
            ui.ctx()
                .animate_bool_with_time(ui.id().with("power-hover"), resp.hovered(), 0.18);
        let scale = if compact { 0.68 } else { 1. };
        let radius = scale * (68. + 3. * anim);
        for i in 0..68 {
            let a = i as f32 * std::f32::consts::TAU / 68.;
            p.line_segment(
                [
                    center + Vec2::angled(a + anim * 0.25) * radius,
                    center + Vec2::angled(a + 0.032 + anim * 0.25) * radius,
                ],
                Stroke::new(1.0_f32, c.accent.gamma_multiply(0.3)),
            );
        }
        p.circle_stroke(
            center,
            scale * (57. + 3. * anim),
            Stroke::new(
                1.0_f32,
                c.accent.gamma_multiply(if running { 0.55 } else { 0.25 }),
            ),
        );
        p.circle_filled(
            center,
            scale * (49. + 1.5 * anim + 2. * hover),
            if blocked { c.danger } else { c.accent },
        );
        if self.settings.theme == AppTheme::Glass {
            crate::theme::glow(
                p,
                center + vec2(-13., -16.) * scale,
                30. * scale,
                Color32::from_white_alpha(156),
            );
            p.circle_stroke(
                center,
                scale * (49. + 1.5 * anim + 2. * hover),
                Stroke::new(1.2_f32, Color32::from_white_alpha(192)),
            );
        }
        icon(
            p,
            center,
            Icon::Power,
            56. * scale,
            Color32::from_rgb(14, 19, 12),
        );
        let secs = self.session.start.map_or(0, |t| t.elapsed().as_secs());
        p.text(
            center + vec2(0., if compact { 65. } else { 92. }),
            Align2::CENTER_CENTER,
            format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60),
            bold(22.),
            c.text_primary,
        );
        let selected = self
            .settings
            .nodes
            .get(self.settings.selected_idx.unwrap_or(0));
        let detail = if backup && running {
            tr("Подключён резервный сервер")
        } else if blocked {
            tr("Снять блокировку")
        } else if running {
            if self.session.mode != Some(self.settings.mode)
                || self.traffic.active.as_ref() != Some(&self.settings.core_config.traffic)
                || !selected.is_some_and(|n| display_name(&n.name) == self.session.name)
            {
                tr("Для смены профиля переподключитесь")
            } else if self.session.mode == Some(RunMode::Proxy) {
                tr("Системный прокси активен")
            } else {
                tr("Туннель активен")
            }
        } else if selected.is_none() {
            tr("Добавьте подписку для подключения")
        } else {
            tr("Нажмите, чтобы подключиться")
        };
        if !compact {
            p.text(
                center + vec2(0., 120.),
                Align2::CENTER_CENTER,
                detail,
                FontId::proportional(14.),
                c.text_secondary,
            );
        }
        if graph && self.session.history.len() > 1 {
            let rect = Rect::from_min_max(
                pos2(
                    r.left() + 22.,
                    r.bottom() - if compact { 64. } else { 111. },
                ),
                pos2(r.right() - 22., r.bottom() - if compact { 6. } else { 78. }),
            );
            let peak = self
                .session
                .history
                .iter()
                .map(|(x, y)| (*x).max(*y))
                .max()
                .unwrap_or(1)
                .max(1) as f32;
            for down in [true, false] {
                let points = self
                    .session
                    .history
                    .iter()
                    .rev()
                    .enumerate()
                    .map(|(i, (x, y))| {
                        let value = if down { *x } else { *y };
                        pos2(
                            rect.right() - i as f32 * rect.width() / 59.,
                            rect.bottom() - rect.height() * value as f32 / peak,
                        )
                    })
                    .collect();
                let color = if down {
                    c.accent
                } else {
                    Color32::from_rgb(113, 169, 255)
                };
                p.add(egui::Shape::line(
                    points,
                    Stroke::new(
                        1.7_f32,
                        color.gamma_multiply(if compact { 0.25 } else { 0.94 }),
                    ),
                ));
            }
        }
        p.hline(
            r.left() + 21.0..=r.right() - 21.,
            r.bottom() - 71.,
            Stroke::new(1.0_f32, c.border),
        );
        let rates = if running {
            self.session.rates
        } else {
            Some((0, 0))
        };
        for (x, align, label, value) in [
            (
                r.left() + 22.,
                Align2::LEFT_CENTER,
                tr("↓  Входящий"),
                rates.map(|s| s.0),
            ),
            (
                r.right() - 22.,
                Align2::RIGHT_CENTER,
                tr("↑  Исходящий"),
                rates.map(|s| s.1),
            ),
        ] {
            p.text(
                pos2(x, r.bottom() - 48.),
                align,
                label,
                FontId::proportional(13.),
                c.text_secondary,
            );
            p.text(
                pos2(x, r.bottom() - 26.),
                align,
                speed(value),
                bold(16.),
                c.text_primary,
            );
        }
        if resp.clicked() {
            self.toggle_connection();
        }
        self.mode_select(ui, c);
        if !compact {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(
                        false,
                        RichText::new(format!(
                            "{}  ›",
                            self.settings.core_config.traffic.summary()
                        ))
                        .color(c.accent),
                    )
                    .clicked()
                {
                    self.current_screen = ViewScreen::Protection;
                }
                let n = self.settings.core_config.custom_rules.len();
                if self.settings.core_config.traffic.mode == TrafficMode::All && n > 0 {
                    ui.small(crate::i18n::message("Правил · {0}", &[format!("{}", n)]));
                }
                if self.settings.mode == RunMode::Proxy {
                    let addr = format!(
                        "127.0.0.1:{}",
                        self.runner.current_port().unwrap_or(self.settings.port)
                    );
                    if ui
                        .small_button(&addr)
                        .on_hover_text(tr("Копировать адрес"))
                        .clicked()
                    {
                        ui.output_mut(|o| o.copied_text = addr);
                        self.features.copied_at = Some(std::time::Instant::now());
                    }
                    if self
                        .features
                        .copied_at
                        .is_some_and(|t| t.elapsed().as_secs() < 2)
                    {
                        ui.small(tr("Скопировано"));
                    }
                }
            });
        }
        self.ip_panel(ui, running);
        if compact {
            return;
        }
        ui.horizontal(|ui| {
            ui.label(title(tr("Профили"), 17.));
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let more = header_button(ui, c, Icon::More, tr("Управление профилями"), false);
                let id = ui.make_persistent_id("profiles-menu");
                if more.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(id));
                }
                egui::popup::popup_below_widget(
                    ui,
                    id,
                    &more,
                    egui::popup::PopupCloseBehavior::CloseOnClick,
                    |ui| {
                        ui.set_min_width(204.);
                        if ui
                            .button(if running {
                                tr("Пинг текущего VPN")
                            } else {
                                tr("Пинг выбранного через VPN")
                            })
                            .clicked()
                            && self.pings_left == 0
                            && !self.subs.busy()
                        {
                            self.start_ping(false);
                        }
                        if ui.button(tr("Управление подписками")).clicked() {
                            self.current_screen = ViewScreen::Subscription;
                        }
                        if ui.button(tr("Маршрутизация")).clicked() {
                            self.current_screen = ViewScreen::Protection;
                        }
                        if ui.button(tr("Журнал")).clicked() {
                            self.current_screen = ViewScreen::Logs;
                        }
                    },
                );
                if header_button(ui, c, Icon::Refresh, tr("Обновить все подписки"), false).clicked()
                {
                    self.load_sources(0..self.settings.subscriptions.len());
                }
                if self.subs.busy() || self.pings_left > 0 {
                    ui.spinner();
                }
            });
        });
        if self.settings.subscriptions.is_empty() {
            if row(
                ui,
                c,
                Icon::Add,
                tr("Добавить подписку"),
                tr("Ссылка, QR-код или изображение"),
            )
            .clicked()
            {
                self.current_screen = ViewScreen::Subscription;
            }
        }
        let mut start = 0;
        let mut picked = None;
        for (i, sub) in self.settings.subscriptions.iter().enumerate() {
            let id = ui.id().with(("collapsed", i));
            let collapsed = ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false));
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.), Sense::click());
            let p = ui.painter();
            icon(
                p,
                r.left_center() + vec2(11., 0.),
                Icon::Layers,
                19.,
                c.accent,
            );
            let name = if sub.url.starts_with("https://") {
                url::Url::parse(&sub.url)
                    .ok()
                    .and_then(|u| u.host_str().map(str::to_owned))
                    .unwrap_or_else(|| {
                        crate::i18n::message("Личный профиль {0}", &[format!("{}", i + 1)])
                    })
            } else {
                crate::i18n::message("Личный профиль {0}", &[format!("{}", i + 1)])
            };
            single_line(
                p,
                r.left_center() + vec2(33., -10.),
                r.width() - 72.,
                &name,
                bold(15.),
                c.text_primary,
            );
            single_line(
                p,
                r.left_center() + vec2(33., 11.),
                r.width() - 72.,
                &sub.quota.as_ref().map(|q| q.label()).unwrap_or_else(|| {
                    crate::i18n::message("Серверов — {0}", &[format!("{}", sub.node_count)])
                }),
                FontId::proportional(13.),
                c.text_secondary,
            );
            icon(
                p,
                r.right_center() - vec2(16., 0.),
                if collapsed { Icon::Down } else { Icon::Up },
                16.,
                c.text_secondary,
            );
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                ui.data_mut(|d| d.insert_temp(id, !collapsed));
            }
            if !collapsed {
                if sub.node_count == 0
                    && ui
                        .button(if sub.loading {
                            tr("Загрузка…")
                        } else {
                            tr("Проверить подписку")
                        })
                        .clicked()
                {
                    self.current_screen = ViewScreen::Subscription;
                }
                for j in start..start + sub.node_count {
                    if server(
                        ui,
                        c,
                        &self.settings.nodes[j],
                        self.settings.selected_idx == Some(j),
                        None,
                    )
                    .clicked()
                    {
                        picked = Some(j);
                    }
                }
            }
            start += sub.node_count;
        }
        if let Some(index) = picked {
            self.features.auto = None;
            self.settings.options.auto_best = false;
            self.settings.selected_idx = Some(index);
            self.save_settings();
        }
    }
}
