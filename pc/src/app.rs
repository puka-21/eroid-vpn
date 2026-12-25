use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;

use eframe::egui::{self, Color32, Frame, Layout, Margin, RichText, Stroke, Vec2};
mod subscriptions;
mod traffic;
mod widgets;
use crate::generator::generate_singbox_config;
use crate::parser::{fetch_and_parse_subscription, SubscriptionResult};
use crate::pinger::test_all_nodes;
use crate::runner::{is_admin, restart_as_admin, SingBoxRunner};
use crate::theme::{get_theme_colors, ThemeColors};
use crate::types::{AppSettings, AppTheme, RunMode, TrafficMode};
use widgets::*;

#[derive(PartialEq, Eq, Clone, Copy, Hash)]
enum ViewScreen {
    Main,
    Servers,
    Protection,
    Traffic,
    Settings,
    Subscription,
}

pub struct VpnApp {
    settings: AppSettings,
    settings_path: PathBuf,
    runner: SingBoxRunner,

    log_lines: Vec<String>,
    log_tx: Sender<String>,
    log_rx: Receiver<String>,

    ping_rx: Receiver<(usize, Option<i64>)>,

    subs: subscriptions::Manager,
    traffic: traffic::Editor,
    current_screen: ViewScreen,
    search_query: String,
    pings_left: usize,
    status_text: String,
    error_banner: Option<String>,
    syntax_check_result: Option<(bool, String)>,
}

impl VpnApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fonts(&cc.egui_ctx);

        let app_dir = crate::embed::get_app_dir();
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()));
        let settings_path = if let Some(ref d) = exe_dir {
            let local = d.join("settings.json");
            if local.exists() {
                local
            } else {
                app_dir.join("settings.json")
            }
        } else {
            app_dir.join("settings.json")
        };

        let mut settings: AppSettings = if settings_path.exists() {
            std::fs::read_to_string(&settings_path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default()
        } else {
            AppSettings::default()
        };

        settings.prepare_subscriptions();
        if settings.core_config.traffic.mode != TrafficMode::All {
            settings.mode = RunMode::Tun;
        }
        // Apply theme to Context
        apply_theme_to_ctx(&cc.egui_ctx, settings.theme);

        let (log_tx, log_rx) = channel();
        let (_, ping_rx) = channel();

        let mut app = Self {
            settings,
            settings_path,
            runner: SingBoxRunner::new(app_dir),
            log_lines: Vec::new(),
            log_tx,
            log_rx,
            ping_rx,
            subs: subscriptions::Manager::default(),
            traffic: traffic::Editor::default(),
            current_screen: ViewScreen::Main,
            search_query: String::new(),
            pings_left: 0,
            status_text: "Отключено".to_string(),
            error_banner: None,
            syntax_check_result: None,
        };

        let missing: Vec<_> = app
            .settings
            .subscriptions
            .iter()
            .enumerate()
            .filter_map(|(i, s)| (s.node_count == 0).then_some(i))
            .collect();
        app.load_sources(missing);

        app
    }

    fn colors(&self) -> ThemeColors {
        get_theme_colors(self.settings.theme)
    }

    fn save_settings(&self) {
        if let Ok(data) = serde_json::to_string_pretty(&self.settings) {
            let _ = std::fs::write(&self.settings_path, data);
        }
    }

    fn update_channels(&mut self) {
        while let Ok(line) = self.log_rx.try_recv() {
            if line.contains("FATAL") && self.error_banner.is_none() {
                self.error_banner = Some(
                    "Ядро не запустилось. Подробности в настройках, в журнале sing-box.".into(),
                );
            }
            if self.log_lines.len() > 1000 {
                self.log_lines.remove(0);
            }
            self.log_lines.push(line);
        }

        while let Ok((idx, lat)) = self.ping_rx.try_recv() {
            self.pings_left = self.pings_left.saturating_sub(1);
            if idx < self.settings.nodes.len() {
                self.settings.nodes[idx].ping = lat;
            }
        }

        self.poll_sources();
    }

    fn start_ping_all(&mut self) {
        // Drop the previous receiver so stale results cannot reach a new list.
        let (tx, rx) = channel();
        self.ping_rx = rx;
        self.pings_left = self.settings.nodes.len();
        if self.pings_left > 0 {
            test_all_nodes(self.settings.nodes.clone(), tx);
        }
    }

    fn current_generated_config(&self) -> Option<serde_json::Value> {
        let idx = self.settings.selected_idx.unwrap_or(0);
        let node = self.settings.nodes.get(idx)?;
        Some(generate_singbox_config(
            node,
            self.settings.mode,
            self.settings.port,
            &self.settings.dns,
            &self.settings.core_config,
        ))
    }

    fn check_active_config_syntax(&mut self) {
        if let Some(cfg) = self.current_generated_config() {
            let bin_dir = match crate::embed::ensure_binaries_extracted() {
                Ok(dir) => dir,
                Err(error) => {
                    self.syntax_check_result =
                        Some((false, format!("Не удалось подготовить ядро: {error}")));
                    return;
                }
            };
            let bin = bin_dir.join("sing-box.exe");
            let temp_path = bin_dir.join(format!("check-{}.json", std::process::id()));

            if let Ok(s) = serde_json::to_string_pretty(&cfg) {
                if let Err(error) = std::fs::write(&temp_path, s) {
                    self.syntax_check_result =
                        Some((false, format!("Ошибка записи конфигурации: {error}")));
                    return;
                }
                let mut cmd = std::process::Command::new(bin);
                cmd.args(["check", "-c"]).arg(&temp_path);

                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(0x08000000);
                }

                match cmd.output() {
                    Ok(out) => {
                        let _ = std::fs::remove_file(temp_path);
                        if out.status.success() {
                            self.syntax_check_result = Some((
                                true,
                                "Конфиг ядра sing-box 1.14 полностью валиден!".to_string(),
                            ));
                        } else {
                            let err = String::from_utf8_lossy(&out.stderr).to_string();
                            self.syntax_check_result =
                                Some((false, format!("Ошибка проверки: {err}")));
                        }
                    }
                    Err(e) => {
                        let _ = std::fs::remove_file(temp_path);
                        self.syntax_check_result =
                            Some((false, format!("Не удалось вызвать sing-box: {e}")));
                    }
                }
            }
        } else {
            self.syntax_check_result = Some((
                false,
                "Нет выбранного сервера для генерации конфига".to_string(),
            ));
        }
    }

    fn toggle_connection(&mut self) {
        if self.runner.is_running() {
            self.runner.stop();
            self.status_text = "Отключено".to_string();
            let _ = self.log_tx.send("[INFO] VPN отключен".to_string());
        } else {
            if self.settings.core_config.traffic.empty() {
                self.open_traffic();
                return;
            }
            if self.settings.nodes.is_empty() {
                self.current_screen = ViewScreen::Subscription;
                return;
            }
            let idx = self.settings.selected_idx.unwrap_or(0);
            if idx >= self.settings.nodes.len() {
                return;
            }
            let node = &self.settings.nodes[idx];
            let cfg = generate_singbox_config(
                node,
                self.settings.mode,
                self.settings.port,
                &self.settings.dns,
                &self.settings.core_config,
            );

            let node_name = display_name(&node.name);
            let mode = self.settings.mode;
            let port = self.settings.port;
            let tx = self.log_tx.clone();

            match self.runner.start(&cfg, mode, port, tx) {
                Ok(actual_port) => {
                    self.error_banner = None;
                    if actual_port != port {
                        let _ = self.log_tx.send(format!(
                            "[INFO] Порт {port} занят. На время подключения выбран {actual_port}."
                        ));
                    }
                    self.traffic.active = Some(self.settings.core_config.traffic.clone());
                    self.status_text = format!("Подключено: {node_name}");
                }
                Err(e) => {
                    self.error_banner = Some(format!("Ошибка запуска: {e}"));
                }
            }
        }
    }

    fn header(&mut self, ui: &mut egui::Ui, c: &ThemeColors) {
        let home = self.current_screen == ViewScreen::Main;
        ui.horizontal(|ui| {
            if !home && header_button(ui, c, Icon::Back, "На главную", false).clicked() {
                self.current_screen = ViewScreen::Main;
            }
            if brand(ui, c).clicked() {
                self.current_screen = ViewScreen::Main;
            }
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                if header_button(
                    ui,
                    c,
                    Icon::Sliders,
                    "Настройки",
                    self.current_screen == ViewScreen::Settings,
                )
                .clicked()
                {
                    self.current_screen = ViewScreen::Settings;
                }
                if header_button(
                    ui,
                    c,
                    Icon::Link,
                    "Подписки",
                    self.current_screen == ViewScreen::Subscription,
                )
                .clicked()
                {
                    self.current_screen = ViewScreen::Subscription;
                }
            });
        });
    }

    fn render_main_screen(&mut self, ui: &mut egui::Ui, c: &ThemeColors, running: bool) {
        let node = self
            .settings
            .nodes
            .get(self.settings.selected_idx.unwrap_or(0));
        let protocol = node.map_or("—", |n| n.protocol.as_str());
        let latency = node.and_then(|n| n.ping).map_or_else(
            || {
                if self.pings_left > 0 {
                    "Замер…".into()
                } else {
                    "—".into()
                }
            },
            |ms| format!("{ms} мс"),
        );
        let has_server = node.is_some();
        let name = node.map(|n| display_name(&n.name));
        let count = self.settings.nodes.len();
        let padding = (ui.available_width() * 0.04).clamp(14., 28.);
        let blue = Color32::from_rgb(76, 174, 255);
        ui.columns(2, |cols| {
            if metric(
                &mut cols[0],
                c,
                Icon::Servers,
                blue,
                "СЕРВЕРЫ",
                &count.to_string(),
                true,
            )
            .on_hover_text("Открыть список серверов")
            .clicked()
            {
                self.current_screen = ViewScreen::Servers;
            }
            let (icon, tint, state) = if running {
                (Icon::Check, c.success, "Подключено")
            } else {
                (Icon::Power, c.text_muted, "Отключено")
            };
            metric(&mut cols[1], c, icon, tint, "СТАТУС", state, false).on_hover_text(if running {
                &self.status_text
            } else {
                state
            });
        });
        let ping_requested = ui.columns(2, |cols| {
            metric(
                &mut cols[0],
                c,
                Icon::Lock,
                c.warning,
                "ПРОТОКОЛ",
                protocol,
                false,
            )
            .on_hover_text(protocol);
            let can_ping = count > 0 && self.pings_left == 0 && !self.subs.busy();
            let response = metric(
                &mut cols[1],
                c,
                Icon::Pulse,
                c.accent,
                "ЗАДЕРЖКА",
                &latency,
                can_ping,
            );
            can_ping
                && response
                    .on_hover_text("Измерить задержку для всех серверов")
                    .clicked()
        });
        if ping_requested {
            self.start_ping_all();
        }

        ui.add_space(12.);
        panel(c, padding).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(title("Подключение", 21.));
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new("Windows").size(14.).color(c.text_secondary));
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(18.), egui::Sense::hover());
                    icon(ui.painter(), r.center(), Icon::Windows, 18., c.text_muted);
                });
            });
            ui.add_space(5.);
            ui.columns(2, |cols| {
                for (col, mode, label, kind, hint) in [
                    (
                        0,
                        RunMode::Tun,
                        "VPN (TUN)",
                        Icon::Windows,
                        "Туннель для выбранного трафика",
                    ),
                    (
                        1,
                        RunMode::Proxy,
                        "Прокси",
                        Icon::Globe,
                        "Для программ, использующих системный прокси Windows",
                    ),
                ] {
                    let active = self.settings.mode == mode;
                    if mode_tile(&mut cols[col], c, label, kind, active)
                        .on_hover_text(hint)
                        .clicked()
                        && !active
                    {
                        if mode == RunMode::Proxy
                            && self.settings.core_config.traffic.mode != TrafficMode::All
                        {
                            self.open_traffic();
                            return;
                        }
                        self.settings.mode = mode;
                        self.save_settings();
                    }
                }
            });
            ui.add_space(5.);
            if let Some(name) = name {
                if row(ui, c, Icon::Globe, &name, "Выбрать сервер")
                    .on_hover_text(&name)
                    .clicked()
                {
                    self.current_screen = ViewScreen::Servers;
                }
            } else if count > 0 {
                if row(
                    ui,
                    c,
                    Icon::Globe,
                    "Выбрать сервер",
                    "Открыть список серверов",
                )
                .clicked()
                {
                    self.current_screen = ViewScreen::Servers;
                }
            } else {
                let info = if self.subs.busy() {
                    "Загружаем серверы…"
                } else {
                    "Загрузить серверы по ссылке"
                };
                if row(ui, c, Icon::Link, "Добавить подписку", info).clicked() {
                    self.current_screen = ViewScreen::Subscription;
                }
            }
            if running || has_server {
                if connect_button(ui, c, running).clicked() {
                    self.toggle_connection();
                }
            }
            if running {
                if let Some(port) = self
                    .runner
                    .active_port()
                    .filter(|p| *p != self.settings.port)
                {
                    ui.colored_label(c.warning, format!("Временный порт Mixed — {port}"));
                }
                ui.label(
                    RichText::new("Изменения вступят в силу при следующем подключении.")
                        .size(13.)
                        .color(c.text_secondary),
                );
            }
        });
        ui.add_space(6.);
        let traffic = &self.settings.core_config.traffic;
        let detail = match &self.traffic.active {
            Some(active) if running && traffic != active => {
                format!("Сейчас — {} · Переподключитесь", active.summary())
            }
            _ if traffic.empty() => "Список пуст · Нажмите для выбора".into(),
            _ => traffic.summary(),
        };
        if row(ui, c, Icon::Sliders, "Что идёт через VPN", &detail).clicked() {
            self.open_traffic();
        }
        if row(
            ui,
            c,
            Icon::Shield,
            "Маршрутизация и защита",
            "Исключения и параметры ядра",
        )
        .clicked()
        {
            self.current_screen = ViewScreen::Protection;
        }
        if let Some(ann) = self
            .settings
            .source_index(self.settings.selected_idx.unwrap_or(0))
            .and_then(|i| self.settings.subscriptions[i].announce.as_ref())
        {
            ui.label(RichText::new(ann).color(c.accent));
        }
        if !is_admin() && self.settings.mode == RunMode::Tun {
            ui.colored_label(c.warning, "Для режима TUN требуются права администратора.");
            if ui.button("Перезапустить").clicked() {
                restart_as_admin();
            }
        }
    }

    fn render_servers_screen(&mut self, ui: &mut egui::Ui, c: &ThemeColors, running: bool) {
        ui.horizontal_wrapped(|ui| {
            ui.label(title(
                format!("Серверы · {}", self.settings.nodes.len()),
                21.,
            ));
            if !self.settings.nodes.is_empty() {
                let ping = if self.pings_left > 0 {
                    "Замер…"
                } else {
                    "Замерить пинг"
                };
                if ui
                    .add_enabled(
                        self.pings_left == 0 && !self.subs.busy(),
                        egui::Button::new(ping),
                    )
                    .clicked()
                {
                    self.start_ping_all();
                }
                self.refresh_button(ui);
            }
        });
        if self.settings.nodes.is_empty() {
            if row(
                ui,
                c,
                Icon::Link,
                "Добавить подписку",
                "Список серверов пуст",
            )
            .clicked()
            {
                self.current_screen = ViewScreen::Subscription;
            }
            return;
        }

        if self.settings.subscriptions.len() > 1 {
            let label = self.subs.filter.map_or_else(
                || "Все подписки".into(),
                |i| self.settings.subscriptions[i].label(i),
            );
            egui::ComboBox::from_id_source("source_filter")
                .width(ui.available_width())
                .selected_text(label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.subs.filter, None, "Все подписки");
                    for (i, sub) in self.settings.subscriptions.iter().enumerate() {
                        ui.selectable_value(
                            &mut self.subs.filter,
                            Some(i),
                            format!("{} ({})", sub.label(i), sub.node_count),
                        );
                    }
                });
        }
        ui.add(
            egui::TextEdit::singleline(&mut self.search_query)
                .hint_text("Поиск по названию, адресу или протоколу")
                .desired_width(f32::INFINITY),
        );
        let hint = if running {
            "Выберите сервер для следующего подключения."
        } else {
            "Двойной щелчок по серверу для подключения."
        };
        ui.label(RichText::new(hint).size(13.).color(c.text_secondary));
        let filter = self.search_query.trim().to_lowercase();
        let range = self.subs.filter.map_or(0..self.settings.nodes.len(), |i| {
            self.settings.source_range(i)
        });
        let visible: Vec<_> = range
            .map(|i| (i, &self.settings.nodes[i]))
            .filter(|(_, n)| {
                filter.is_empty()
                    || [&n.name, &n.protocol, &n.address]
                        .iter()
                        .any(|s| s.to_lowercase().contains(&filter))
            })
            .collect();

        let mut selection = None;
        if visible.is_empty() {
            ui.label("По вашему запросу ничего не найдено.");
        } else {
            egui::ScrollArea::vertical()
                .id_source("server_rows")
                .auto_shrink([false, false])
                .show_rows(ui, SERVER_HEIGHT, visible.len(), |ui, range| {
                    for &(i, node) in &visible[range] {
                        let source = (self.settings.subscriptions.len() > 1
                            && self.subs.filter.is_none())
                        .then(|| self.settings.source_index(i))
                        .flatten();
                        let resp = server(
                            ui,
                            c,
                            node,
                            self.settings.selected_idx.unwrap_or(0) == i,
                            source,
                        );
                        if resp.clicked() {
                            selection = Some((i, resp.double_clicked()));
                        }
                    }
                });
        }
        if let Some((idx, connect)) = selection {
            self.settings.selected_idx = Some(idx);
            self.save_settings();
            if connect {
                self.current_screen = ViewScreen::Main;
                if !running {
                    self.toggle_connection();
                }
            }
        }
    }

    fn render_protection_screen(&mut self, ui: &mut egui::Ui, c: &ThemeColors) {
        ui.label(title("Маршрутизация и защита", 21.));
        let core = &mut self.settings.core_config;
        let mut changed = false;
        panel(c, 18.).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title("Правила маршрутизации", 16.));
            if core.traffic.mode != TrafficMode::All {
                ui.label("Исключения действуют только в режиме «Весь трафик».");
                return;
            }
            changed |= ui
                .checkbox(
                    &mut core.enable_geosite_ru,
                    "Открывать сайты РФ напрямую (GeoSite RU)",
                )
                .changed();
            changed |= ui
                .checkbox(
                    &mut core.enable_geoip_ru,
                    "Российские IP-адреса напрямую (GeoIP RU)",
                )
                .on_hover_text(
                    "Параметр сохраняется, но текущий генератор не добавляет правила GeoIP.",
                )
                .changed();
            changed |= ui
                .checkbox(&mut core.enable_adblock, "Блокировка рекламы")
                .on_hover_text(
                    "Параметр сохраняется, но текущий генератор не добавляет правила блокировки.",
                )
                .changed();
            ui.label(RichText::new("Домены без VPN через запятую").color(c.text_secondary));
            changed |= ui
                .add(
                    egui::TextEdit::singleline(&mut core.custom_bypass_domains)
                        .desired_width(f32::INFINITY),
                )
                .changed();
        });
        panel(c, 18.).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title("Параметры sing-box", 16.));
            for (name, value, options) in [
                (
                    "Стек адаптера",
                    &mut core.stack,
                    &["mixed", "gvisor", "system"][..],
                ),
                (
                    "Отпечаток uTLS",
                    &mut core.utls_fingerprint,
                    &["chrome", "firefox", "safari", "ios", "random"][..],
                ),
            ] {
                ui.horizontal(|ui| {
                    ui.label(name);
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        egui::ComboBox::from_id_source(name)
                            .width(138.)
                            .selected_text(value.as_str())
                            .show_ui(ui, |ui| {
                                for &option in options {
                                    changed |= ui
                                        .selectable_value(value, option.to_owned(), option)
                                        .changed();
                                }
                            });
                    });
                });
            }
            ui.horizontal_wrapped(|ui| {
                changed |= ui
                    .checkbox(&mut core.strict_route, "Strict Route")
                    .changed();
                if core.traffic.mode == TrafficMode::All {
                    changed |= ui.checkbox(&mut core.auto_route, "Auto Route").changed();
                } else {
                    ui.label("Auto Route включён для выборочного VPN");
                }
            });
        });
        if changed {
            self.save_settings();
            self.syntax_check_result = None;
        }
        panel(c, 18.).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title("Конфигурация", 16.));
            ui.horizontal_wrapped(|ui| {
                if ui.button("Проверить синтаксис").clicked() {
                    self.check_active_config_syntax();
                }
                if ui.button("Скопировать JSON").clicked() {
                    if let Some(json) = self.config_text() {
                        ui.output_mut(|o| o.copied_text = json);
                    }
                }
            });
            if let Some((valid, ref msg)) = self.syntax_check_result {
                ui.colored_label(if valid { c.success } else { c.danger }, msg);
            }
            ui.collapsing("Просмотреть config.json", |ui| {
                let json = self.config_text().unwrap_or_else(|| "{}".to_string());
                ui.label(
                    RichText::new(json)
                        .monospace()
                        .size(12.)
                        .color(c.text_secondary),
                );
            });
        });
    }

    fn config_text(&self) -> Option<String> {
        serde_json::to_string_pretty(&self.current_generated_config()?).ok()
    }

    fn render_settings_screen(&mut self, ui: &mut egui::Ui, c: &ThemeColors) {
        ui.label(title("Настройки", 21.));
        if row(
            ui,
            c,
            Icon::Link,
            "Подписки",
            "Добавление и обновление серверов",
        )
        .clicked()
        {
            self.current_screen = ViewScreen::Subscription;
        }
        panel(c, 18.).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title("Тема оформления", 16.));
            ui.horizontal_wrapped(|ui| {
                for (theme, label) in [
                    (AppTheme::Nordic, "Nordic"),
                    (AppTheme::Void, "Void"),
                    (AppTheme::Cyberpunk, "Cyberpunk"),
                    (AppTheme::Emerald, "Emerald"),
                    (AppTheme::TokyoNight, "Tokyo Night"),
                ] {
                    let active = self.settings.theme == theme;
                    let tint = get_theme_colors(theme).accent;
                    let button = egui::Button::new(title(label, 14.).color(if active {
                        tint
                    } else {
                        c.text_secondary
                    }))
                    .stroke(Stroke::new(1.0_f32, if active { tint } else { c.border }))
                    .fill(if active {
                        tint.gamma_multiply(0.10)
                    } else {
                        c.surface_elevated
                    });
                    if ui.add(button).clicked() {
                        self.settings.theme = theme;
                        self.save_settings();
                        apply_theme_to_ctx(ui.ctx(), theme);
                    }
                }
            });
        });
        panel(c, 18.).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title("Идентификатор устройства (HWID)", 16.));
            ui.label(
                RichText::new("Провайдер использует его для авторизации устройства.")
                    .color(c.text_secondary),
            );
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.settings.hwid)
                        .desired_width(f32::INFINITY),
                )
                .changed()
            {
                self.save_settings();
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("Скопировать").clicked() {
                    ui.output_mut(|o| o.copied_text = self.settings.hwid.clone());
                }
                if ui.button("Восстановить HWID").clicked() {
                    self.settings.hwid = crate::types::get_or_create_default_hwid();
                    self.save_settings();
                }
                if ui.button("Бот @ruvpn").clicked() {
                    ui.ctx()
                        .open_url(egui::OpenUrl::new_tab("https://t.me/ruvpn"));
                }
            });
        });
        panel(c, 18.).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title("Параметры сети", 16.));
            ui.horizontal_wrapped(|ui| {
                ui.label("DNS");
                ui.add(egui::TextEdit::singleline(&mut self.settings.dns).desired_width(125.));
                ui.label("Порт Mixed");
                ui.add(egui::DragValue::new(&mut self.settings.port).range(1..=65535));
                if ui.button("Сохранить").clicked() {
                    self.save_settings();
                }
            });
        });
        panel(c, 18.).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.collapsing(title("Журнал sing-box", 16.), |ui| {
                if ui.button("Очистить журнал").clicked() {
                    self.log_lines.clear();
                }
                egui::ScrollArea::vertical()
                    .id_source("logs")
                    .max_height(180.)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for line in &self.log_lines {
                            let color = if line.contains("ERROR") || line.contains("FATAL") {
                                c.danger
                            } else {
                                c.text_secondary
                            };
                            ui.label(RichText::new(line).monospace().size(12.).color(color));
                        }
                    });
            });
        });
    }

    fn error_notice(&mut self, ui: &mut egui::Ui, c: &ThemeColors) {
        let Some(err) = &self.error_banner else {
            return;
        };
        let mut dismiss = false;
        panel(c, 14.)
            .stroke(Stroke::new(1.0_f32, c.danger))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.colored_label(c.danger, err);
                ui.horizontal_wrapped(|ui| {
                    if self.current_screen != ViewScreen::Subscription
                        && self
                            .settings
                            .subscriptions
                            .iter()
                            .any(|s| s.error.is_some())
                        && ui.button("Подписки").clicked()
                    {
                        self.current_screen = ViewScreen::Subscription;
                        dismiss = true;
                    }
                    dismiss |= ui.button("Закрыть").clicked();
                });
            });
        if dismiss {
            self.error_banner = None;
        }
    }

    fn draw(&mut self, ctx: &egui::Context, running: bool) {
        let c = self.colors();
        egui::CentralPanel::default()
            .frame(Frame::none().fill(c.bg))
            .show(ctx, |ui| {
                let screen = ui.max_rect();
                let gutter = (screen.width() * 0.06)
                    .clamp(14., 42.)
                    .max((screen.width() - 800.) / 2.);
                let mut area = screen;
                area.min.y += 76.;
                background(ui.painter(), area, &c);
                Frame::none()
                    .fill(c.bg)
                    .inner_margin(Margin::symmetric(gutter, 17.))
                    .show(ui, |ui| {
                        self.header(ui, &c);
                    });
                ui.painter().hline(
                    screen.x_range(),
                    area.top(),
                    Stroke::new(1.0_f32, c.border_subtle),
                );
                let page = self.current_screen;
                let mut body = ui.child_ui(area, Layout::top_down(egui::Align::Min), None);
                body.set_clip_rect(area);
                egui::ScrollArea::vertical()
                    .id_source(page)
                    .auto_shrink([false, false])
                    .show(&mut body, |ui| {
                        Frame::none()
                            .inner_margin(Margin::symmetric(gutter, 24.))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                self.error_notice(ui, &c);
                                match page {
                                    ViewScreen::Main => self.render_main_screen(ui, &c, running),
                                    ViewScreen::Servers => {
                                        self.render_servers_screen(ui, &c, running)
                                    }
                                    ViewScreen::Traffic => self.render_traffic(ui, &c, running),
                                    ViewScreen::Protection => self.render_protection_screen(ui, &c),
                                    ViewScreen::Settings => self.render_settings_screen(ui, &c),
                                    ViewScreen::Subscription => self.render_subscription(ui, &c),
                                }
                            });
                    });
            });
    }
}

fn apply_theme_to_ctx(ctx: &egui::Context, theme: AppTheme) {
    let c = get_theme_colors(theme);
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = c.bg;
    visuals.window_fill = c.surface;
    visuals.faint_bg_color = c.surface;
    visuals.extreme_bg_color = c.bg;
    visuals.selection.bg_fill = c.accent_dark;
    visuals.selection.stroke = Stroke::new(1.5_f32, c.accent);
    visuals.hyperlink_color = c.accent;
    visuals.widgets.noninteractive.fg_stroke.color = c.text_primary;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, c.border);
    let widgets = &mut visuals.widgets;
    for w in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        w.rounding = egui::Rounding::same(7.);
        w.bg_fill = c.surface_elevated;
        w.weak_bg_fill = c.surface_elevated;
        w.bg_stroke = Stroke::new(1.0_f32, c.border);
        w.fg_stroke.color = c.text_primary;
        w.expansion = 0.;
    }
    for w in [&mut widgets.hovered, &mut widgets.active, &mut widgets.open] {
        w.bg_stroke = Stroke::new(1.0_f32, c.accent);
        w.bg_fill = c.surface_hover;
        w.weak_bg_fill = c.surface_hover;
        w.fg_stroke.color = c.accent;
    }
    ctx.style_mut(|s| {
        s.visuals = visuals;
        s.spacing.item_spacing = Vec2::new(10., 10.);
        s.spacing.button_padding = Vec2::new(11., 6.);
        s.spacing.interact_size.y = 32.;
        for style in [egui::TextStyle::Body, egui::TextStyle::Button] {
            s.text_styles.insert(style, egui::FontId::proportional(14.));
        }
    });
}

impl eframe::App for VpnApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.update_channels();
        ctx.request_repaint_after(std::time::Duration::from_millis(150));
        self.draw(ctx, self.runner.is_running());
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.runner.stop();
    }
}
