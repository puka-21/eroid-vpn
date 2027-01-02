use crate::i18n::tr;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;

use eframe::egui::{self, Color32, Frame, Layout, Margin, RichText, Stroke, Vec2};
mod advanced;
mod desktop;
mod features;
mod flags;
mod home;
mod meter;
mod recovery;
mod storage;
mod subscriptions;
mod traffic;
mod transfer;
mod updates;
mod widgets;

use crate::parser::{fetch_and_parse_subscription, SubscriptionResult};
use crate::pinger::test_all_nodes;
use crate::runner::SingBoxRunner;
use crate::theme::{get_theme_colors, ThemeColors};
use crate::types::{AppSettings, AppTheme, RunMode, TrafficMode};
use widgets::*;

#[derive(PartialEq, Eq, Clone, Copy, Hash)]
enum ViewScreen {
    Main,
    Servers,
    Protection,
    Logs,
    Traffic,
    Settings,
    Subscription,
}

pub struct VpnApp {
    features: features::Features,
    recovery: Option<recovery::Recovery>,
    bench: recovery::Bench,
    advanced: advanced::Advanced,
    session: home::Session,
    settings: AppSettings,
    desktop: desktop::Desktop,
    transfer: transfer::TransferUi,
    settings_path: PathBuf,
    storage_locked: bool,
    runner: SingBoxRunner,

    log_lines: Vec<String>,
    log_tx: Sender<String>,
    log_rx: Receiver<String>,

    ping_rx: Receiver<(String, Option<i64>)>,
    ping_batch: std::sync::Weak<crate::runner::probe::Batch>,

    subs: subscriptions::Manager,
    traffic: traffic::Editor,
    current_screen: ViewScreen,
    search_query: String,
    pings_left: usize,
    error_banner: Option<String>,
    syntax_check_result: Option<(bool, String)>,
}

impl VpnApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        Self::initialize(&cc.egui_ctx, Some(cc), crate::embed::get_app_dir())
    }

    fn initialize(
        ctx: &egui::Context,
        cc: Option<&eframe::CreationContext<'_>>,
        app_dir: PathBuf,
    ) -> Self {
        install_fonts(ctx);
        // Never load a config next to a downloaded executable. Only the
        // per-user, authenticated cache may contain ready-to-run nodes.
        let settings_path = app_dir.join("settings.dat");
        crate::i18n::select("");
        let mut notice = None;
        let mut settings = storage::load(&settings_path).unwrap_or_else(|_| {
            notice = Some(tr("Ошибка чтения защищённого хранилища. Закройте приложение и проверьте профиль Windows.").into());
            AppSettings::default()
        });
        crate::i18n::select(&settings.options.language);
        if let Some(lock) = settings.options.lock.as_mut() {
            lock.restore_delay();
        }
        let storage_locked = notice.is_some();
        if !settings_path.exists() && app_dir.join("settings.json").is_file() {
            // Carry forward user subscription URLs only, never legacy nodes or machine identifiers.
            let old = app_dir.join("settings.json");
            if old.metadata().is_ok_and(|m| m.len() <= 32 * 1024 * 1024) {
                if let Some(mut previous) = std::fs::read(old)
                    .ok()
                    .and_then(|bytes| serde_json::from_slice::<AppSettings>(&bytes).ok())
                {
                    previous.prepare_subscriptions();
                    for source in previous.subscriptions {
                        if source.url.starts_with("https://")
                            && source.url.len() <= 16384
                            && !source.url.chars().any(char::is_whitespace)
                        {
                            settings.add_sources(&source.url);
                        }
                    }
                }
            }
            notice = Some(tr("Обновите перенесённые HTTPS-подписки вручную. Проверьте правила VPN. Старый settings.json остался на диске.").into());
        }
        settings.prepare_subscriptions();
        if settings.core_config.traffic.mode != TrafficMode::All {
            settings.mode = RunMode::Tun;
        }
        // Apply theme to Context
        apply_theme_to_ctx(ctx, settings.theme);

        let (log_tx, log_rx) = channel();
        let (_, ping_rx) = channel();

        let mut advanced = advanced::Advanced::default();
        advanced.locked = settings.options.lock.is_some();
        if settings.options.compact {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(334., 380.)));
        }
        let app = Self {
            features: Default::default(),
            advanced,
            recovery: None,
            bench: Default::default(),
            desktop: desktop::Desktop::new(ctx, cc, &settings),
            transfer: transfer::TransferUi::default(),
            settings,
            settings_path,
            storage_locked,
            session: Default::default(),
            runner: SingBoxRunner::new(app_dir),
            log_lines: Vec::new(),
            log_tx,
            log_rx,
            ping_rx,
            ping_batch: Default::default(),
            subs: subscriptions::Manager::default(),
            traffic: traffic::Editor::default(),
            current_screen: ViewScreen::Main,
            search_query: String::new(),
            pings_left: 0,

            error_banner: notice,
            syntax_check_result: None,
        };

        app
    }

    fn colors(&self) -> ThemeColors {
        {
            let mut c = get_theme_colors(self.settings.theme);
            if self.settings.options.accent != 0 {
                let [_, r, g, b] = self.settings.options.accent.to_be_bytes();
                c.accent = Color32::from_rgb(r, g, b);
                c.accent_dark = c.accent.gamma_multiply(0.35);
            }
            c
        }
    }

    fn save_settings(&mut self) {
        if self.storage_locked || storage::save(&self.settings_path, &self.settings).is_err() {
            self.error_banner =
                Some(tr("Не удалось сохранить зашифрованные настройки Windows").into());
        }
    }

    fn update_channels(&mut self) {
        while let Ok(line) = self.log_rx.try_recv() {
            if self.log_lines.len() > 1000 {
                self.log_lines.remove(0);
            }
            self.log_lines.push(line);
        }

        while let Ok((key, lat)) = self.ping_rx.try_recv() {
            self.pings_left = self.pings_left.saturating_sub(1);
            let name = self
                .settings
                .nodes
                .iter_mut()
                .find(|n| n.key() == key)
                .map(|n| {
                    n.ping = Some(lat.unwrap_or(-1));
                    display_name(&n.name)
                })
                .unwrap_or_else(|| tr("Активный сервер").into());
            self.features
                .samples
                .insert(key, (lat.unwrap_or(-1), std::time::Instant::now()));
            self.features.ping_message = format!(
                "{} · {}",
                name,
                lat.map_or_else(
                    || tr("нет ответа").into(),
                    |ms| crate::i18n::message("{0} мс", &[format!("{}", ms)])
                )
            );
        }
        self.poll_sources();
        self.poll_qr();
    }

    fn start_ping(&mut self, all: bool) {
        if self.pings_left > 0
            || self.bench.busy()
            || self.features.auto.is_some()
            || self.runner.blocked()
            || self.recovery.as_ref().is_some_and(|r| r.recovering())
        {
            return;
        }
        let (tx, rx) = channel();
        self.ping_rx = rx;
        self.features.ping_message.clear();
        if self.runner.is_running() {
            if let Some(probe) = self.features.probe.clone() {
                let key = self.session.key.clone();
                self.pings_left = 1;
                thread::spawn(move || {
                    let _ = tx.send((key, probe.latency()));
                });
            }
            return;
        }
        let nodes: Vec<_> = self
            .settings
            .nodes
            .iter()
            .enumerate()
            .filter(|(i, _)| all || *i == self.settings.selected_idx.unwrap_or(0))
            .map(|(_, n)| n.clone())
            .collect();
        self.pings_left = nodes.len();
        let dns = self.settings.dns.clone();
        let workers = nodes.len().min(2);
        let queue = std::sync::Mutex::new(nodes.into_iter());
        let batch = std::sync::Arc::new(crate::runner::probe::Batch::default());
        self.ping_batch = std::sync::Arc::downgrade(&batch);
        thread::spawn(move || {
            thread::scope(|s| {
                for _ in 0..workers {
                    s.spawn(|| loop {
                        if batch.cancelled() {
                            break;
                        }
                        let Some(n) = queue.lock().unwrap().next() else {
                            break;
                        };
                        let lat = batch.latency(&n, &dns);
                        if tx.send((n.key(), lat)).is_err() {
                            break;
                        }
                    });
                }
            })
        });
    }
    fn current_generated_config(&self) -> Option<serde_json::Value> {
        let idx = self.settings.selected_idx.unwrap_or(0);
        let node = self.settings.nodes.get(idx)?;
        crate::generator::routed(&self.settings, node).ok()
    }

    fn check_active_config_syntax(&mut self) {
        if let Some(cfg) = self.current_generated_config() {
            self.syntax_check_result = Some(match crate::runner::check(&cfg) {
                Ok(()) => (true, tr("Ядро приняло конфигурацию").into()),
                Err(message) => (false, message),
            });
        } else {
            self.syntax_check_result = Some((
                false,
                tr("Нет выбранного сервера для генерации конфига").to_string(),
            ));
        }
    }

    fn toggle_connection(&mut self) {
        if self.features.auto.take().is_some() {
            return;
        }
        if self.bench.busy()
            || (self.pings_left > 0
                && !self.runner.is_running()
                && !self.runner.blocked()
                && self.recovery.is_none())
        {
            self.error_banner = Some(tr("Завершите проверку серверов").into());
            return;
        }
        if self.runner.is_running() || self.runner.blocked() || self.recovery.is_some() {
            self.recovery = None;
            self.runner.stop();
            self.error_banner = None;
            self.session = Default::default();

            let _ = self.log_tx.send(tr("[INFO] VPN отключен").to_string());
        } else {
            if self.settings.core_config.traffic.empty() {
                self.open_traffic();
                return;
            }
            if self.settings.nodes.is_empty() {
                self.current_screen = ViewScreen::Subscription;
                return;
            }
            if self.settings.options.auto_best && !self.features.skip_once {
                self.pick_best();
                return;
            }
            let idx = self.settings.selected_idx.unwrap_or(0);
            if idx >= self.settings.nodes.len() {
                return;
            }
            let node = &self.settings.nodes[idx];
            let core = &self.settings.core_config;
            if !crate::generator::supported_node(node)
                || !crate::generator::valid_dns(&self.settings.dns)
                || core
                    .custom_bypass_domains
                    .split(',')
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .any(|v| traffic::normalize_site(v).as_deref() != Some(v))
            {
                self.error_banner=Some(tr("Проверьте DNS, домены исключений и шифрование профиля. Для VLESS нужен TLS или Reality.").into());
                return;
            }
            let mut cfg = match crate::generator::routed(&self.settings, node) {
                Ok(v) => v,
                Err(e) => {
                    self.error_banner = Some(e);
                    return;
                }
            };

            let node_name = display_name(&node.name);
            let mode = self.settings.mode;
            let port = self.settings.port;
            let tx = self.log_tx.clone();

            let guard = self.settings.block_outside_tun
                && mode == RunMode::Tun
                && core.traffic.mode == TrafficMode::All;
            self.error_banner = None;
            let recovery = match recovery::Recovery::prepare(&self.settings, node, &mut cfg, guard)
            {
                Ok(r) => r,
                Err(e) => {
                    self.error_banner = Some(e);
                    return;
                }
            };
            self.features.probe = match &recovery {
                Some(r) => Some(r.probe.clone()),
                None => match crate::runner::probe::Probe::new() {
                    Ok(p) => {
                        p.attach(&mut cfg, false);
                        Some(p)
                    }
                    Err(e) => {
                        self.error_banner = Some(e);
                        return;
                    }
                },
            };
            match self.runner.start(&cfg, mode, port, guard, tx) {
                Ok(_) => {
                    self.recovery = recovery;
                    self.session.begin(mode, node_name, node.key());
                    self.traffic.active = Some(self.settings.core_config.traffic.clone());
                }
                Err(e) => {
                    self.error_banner = Some(crate::i18n::message(
                        "Ошибка запуска: {0}",
                        &[format!("{}", e)],
                    ));
                }
            }
        }
    }

    fn render_servers_screen(&mut self, ui: &mut egui::Ui, c: &ThemeColors, running: bool) {
        ui.horizontal_wrapped(|ui| {
            ui.label(title(
                crate::i18n::message("Серверы · {0}", &[format!("{}", self.settings.nodes.len())]),
                21.,
            ));
            if !self.settings.nodes.is_empty() {
                self.refresh_button(ui);
            }
        });
        if self.settings.nodes.is_empty() {
            if row(
                ui,
                c,
                Icon::Link,
                tr("Добавить подписку"),
                tr("Список серверов пуст"),
            )
            .clicked()
            {
                self.current_screen = ViewScreen::Subscription;
            }
            return;
        }

        let mut changed = ui.checkbox(
            &mut self.settings.options.auto_best,
                    tr("Лучший пинг при подключении"),
                )
                .on_hover_text(tr("Сначала пинг через VPN за 10 минут, затем быстрая проверка TCP или замер скорости UDP."))
                .changed();
        if changed {
            self.features.auto = None;
        }
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.features.starred, tr("Избранное"));
            let labels = [
                tr("Порядок подписки"),
                tr("По имени"),
                tr("По пингу"),
                tr("Избранные сверху"),
                tr("По скорости"),
            ];
            let sort = &mut self.settings.options.sort;
            egui::ComboBox::from_id_source("order")
                .width(ui.available_width())
                .selected_text(*labels.get(*sort as usize).unwrap_or(&labels[0]))
                .show_ui(ui, |ui| {
                    for (i, label) in labels.iter().enumerate() {
                        changed |= ui.selectable_value(sort, i as u8, *label).changed();
                    }
                });
            if changed {
                self.save_settings();
            }
        });
        panel(c,15.).show(ui,|ui|{
            ui.set_width(ui.available_width());
            ui.label(title(tr("Пинг через VPN"),16.));
            ui.small(tr("HTTPS через сервер, включая Hysteria и TUIC. Проверка Cloudflare, при сбое — GitHub."));
            ui.horizontal_wrapped(|ui|{
                if self.pings_left>0{
                    ui.spinner();ui.label(crate::i18n::message("Осталось · {0}",&[format!("{}", self.pings_left)]));
                    if ui.button(tr("Остановить")).clicked(){
                        if let Some(batch) = self.ping_batch.upgrade() { batch.cancel(); }
                        self.ping_rx=channel().1;
                        self.pings_left=0;
                    }
                }else{
                    let ready=!self.subs.busy()&&!self.bench.busy()&&self.features.auto.is_none()&&!self.runner.blocked()&&!self.recovery.as_ref().is_some_and(|r|r.recovering());
                    if ui.add_enabled(ready,egui::Button::new(if running{tr("Текущий сервер")}else{tr("Выбранный")})).clicked(){self.start_ping(false);}
                    if !running && self.settings.nodes.len()>1 && ui.add_enabled(ready,egui::Button::new(tr("Все серверы"))).clicked(){self.start_ping(true);}
                }
            });
            if !self.features.ping_message.is_empty(){ui.label(&self.features.ping_message);}
        });
        self.bench.ui(
            ui,
            &self.settings,
            !running
                && self.pings_left == 0
                && self.recovery.is_none()
                && !self.runner.blocked()
                && !self.subs.busy(),
            c,
        );
        if self.settings.subscriptions.len() > 1 {
            let label = self.subs.filter.map_or_else(
                || tr("Все подписки").into(),
                |i| self.settings.subscriptions[i].label(i),
            );
            egui::ComboBox::from_id_source("source_filter")
                .width(ui.available_width())
                .selected_text(label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.subs.filter, None, tr("Все подписки"));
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
                .hint_text(tr("Поиск по названию, адресу или протоколу"))
                .desired_width(f32::INFINITY),
        );
        let hint = if running {
            tr("Выберите сервер для следующего подключения.")
        } else {
            tr("Выберите сервер и нажмите кнопку подключения на главной.")
        };
        ui.label(RichText::new(hint).size(13.).color(c.text_secondary));
        let filter = self.search_query.trim().to_lowercase();
        let range = self.subs.filter.map_or(0..self.settings.nodes.len(), |i| {
            self.settings.source_range(i)
        });
        let mut visible: Vec<_> = range
            .map(|i| (i, &self.settings.nodes[i]))
            .filter(|(_, n)| {
                !self.features.starred || self.settings.options.favorites.contains(&n.key())
            })
            .filter(|(_, n)| {
                filter.is_empty()
                    || [&n.name, &n.protocol, &n.address]
                        .iter()
                        .any(|s| s.to_lowercase().contains(&filter))
            })
            .collect();

        match self.settings.options.sort {
            1 => visible.sort_by_cached_key(|(_, n)| n.name.to_lowercase()),
            2 => visible.sort_by_key(|(_, n)| n.ping.filter(|p| *p > 0).unwrap_or(i64::MAX)),
            3 => visible
                .sort_by_cached_key(|(_, n)| !self.settings.options.favorites.contains(&n.key())),
            4 => visible.sort_by_cached_key(|(_, n)| {
                std::cmp::Reverse(
                    self.bench
                        .scores
                        .get(&n.key())
                        .and_then(|v| v.as_ref().ok())
                        .map(|v| (*v * 1000.) as u64)
                        .unwrap_or(0),
                )
            }),
            _ => {}
        }
        let mut favorite = None;
        let mut selection = None;
        if visible.is_empty() {
            ui.label(tr("По вашему запросу ничего не найдено."));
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
                        ui.horizontal(|ui| {
                            let key = node.key();
                            let star = self.settings.options.favorites.contains(&key);
                            if ui
                                .add_sized(
                                    [33., SERVER_HEIGHT],
                                    egui::Button::new(
                                        RichText::new(if star { "★" } else { "☆" })
                                            .size(18.)
                                            .color(if star { c.accent } else { c.text_secondary }),
                                    ),
                                )
                                .on_hover_text(tr("Избранное"))
                                .clicked()
                            {
                                favorite = Some(key);
                            }
                            let resp = server(
                                ui,
                                c,
                                node,
                                self.settings.selected_idx.unwrap_or(0) == i,
                                source,
                            );
                            if resp.clicked() {
                                selection = Some(i);
                            }
                        });
                    }
                });
        }
        if let Some(key) = favorite {
            let fav = &mut self.settings.options.favorites;
            if fav.contains(&key) {
                fav.retain(|v| *v != key)
            } else {
                fav.push(key)
            }
            self.save_settings();
        }
        if let Some(idx) = selection {
            self.features.auto = None;
            self.settings.options.auto_best = false;
            self.settings.selected_idx = Some(idx);
            self.save_settings();
            self.current_screen = ViewScreen::Main;
        }
    }

    fn render_protection_screen(&mut self, ui: &mut egui::Ui, c: &ThemeColors) {
        ui.label(title(tr("Маршрутизация"), 21.));
        if row(
            ui,
            c,
            Icon::Route,
            tr("Приложения и сайты"),
            &self.settings.core_config.traffic.summary(),
        )
        .clicked()
        {
            self.open_traffic();
        }
        self.rule_panel(ui, c);
        ui.separator();
        ui.label(title(tr("Защита соединения"), 17.));
        let mut changed = false;
        if self.settings.mode == RunMode::Tun
            && self.settings.core_config.traffic.mode == TrafficMode::All
        {
            panel(c,16.).show(ui,|ui| {
                ui.set_width(ui.available_width());
                changed |= ui.checkbox(&mut self.settings.block_outside_tun,tr("Блокировать подключения в обход TUN")).changed();
                ui.label(RichText::new(tr("Для режима «Весь трафик». После запуска туннеля Windows блокирует новые подключения в обход VPN на всём ПК. При сбое ядра блокировка останется до нажатия кнопки питания или выхода из EROID. Изменения применяются при следующем подключении.")).size(13.).color(c.text_secondary));
            });
        } else {
            ui.colored_label(
                c.text_secondary,
                tr("Блокировка при обрыве доступна только для TUN в режиме «Весь трафик»."),
            );
        }
        let core = &mut self.settings.core_config;
        changed |= ui
            .checkbox(
                &mut core.enable_adblock,
                tr("Блокировать рекламу и трекеры через DNS"),
            )
            .changed();
        panel(c, 18.).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title(tr("Параметры sing-box"), 16.));
            for (name, value, options) in [
                (
                    tr("Стек адаптера"),
                    &mut core.stack,
                    &["mixed", "gvisor", "system"][..],
                ),
                (
                    tr("Отпечаток uTLS"),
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
                ui.label(tr("Для TUN всегда включены Auto Route и Strict Route."));
            });
        });
        if changed {
            self.save_settings();
            self.syntax_check_result = None;
        }
        panel(c, 18.).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title(tr("Конфигурация"), 16.));
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr("Проверить синтаксис")).clicked() {
                    self.check_active_config_syntax();
                }
                if ui.button(tr("Копировать без ключей")).clicked() {
                    if let Some(json) = self.config_text() {
                        ui.output_mut(|o| o.copied_text = json);
                    }
                }
            });
            if let Some((valid, ref msg)) = self.syntax_check_result {
                ui.colored_label(if valid { c.success } else { c.danger }, msg);
            }
            ui.collapsing(tr("Просмотреть без ключей"), |ui| {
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
        let mut cfg = self.current_generated_config()?;
        for key in ["outbounds", "endpoints"] {
            if let Some(servers) = cfg.get_mut(key).and_then(|s| s.as_array_mut()) {
                for server in servers {
                    if server["type"] != "direct" {
                        *server = serde_json::json!({"tag":server["tag"],"type":server["type"],"profile":tr("скрыто")});
                    }
                }
            }
        }
        serde_json::to_string_pretty(&cfg).ok()
    }

    fn render_settings_screen(&mut self, ui: &mut egui::Ui, c: &ThemeColors) {
        ui.label(title(tr("Настройки"), 21.));
        ui.columns(3, |cols| {
            for (i, label) in [tr("Общие"), tr("Сеть"), tr("Данные")].iter().enumerate()
            {
                let chosen = self.features.section == i as u8;
                let btn = egui::Button::new(title(*label, 14.).color(if chosen {
                    c.accent
                } else {
                    c.text_secondary
                }))
                .fill(if chosen {
                    c.accent.gamma_multiply(0.1)
                } else {
                    c.surface
                })
                .stroke(Stroke::new(
                    1.0_f32,
                    if chosen { c.accent } else { c.border },
                ));
                if cols[i]
                    .add_sized([cols[i].available_width(), 38.], btn)
                    .clicked()
                {
                    self.features.section = i as u8;
                }
            }
        });
        if self.features.section == 0 {
            if row(
                ui,
                c,
                Icon::Link,
                tr("Подписки"),
                tr("Ссылки и список серверов"),
            )
            .clicked()
            {
                self.current_screen = ViewScreen::Subscription;
            }
            panel(c, 16.).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(title(tr("Язык"), 16.));
                let mut language = self.settings.options.language.clone();
                let choices = [
                    ("", tr("Как в системе")),
                    ("ru", "Русский"),
                    ("en", "English"),
                ];
                let label = choices
                    .iter()
                    .find(|(code, _)| *code == language)
                    .unwrap_or(&choices[0])
                    .1;
                egui::ComboBox::from_id_source("language")
                    .width(ui.available_width())
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        for (code, name) in choices {
                            ui.selectable_value(&mut language, code.to_string(), name);
                        }
                    });
                if language != self.settings.options.language {
                    crate::i18n::select(&language);
                    self.settings.options.language = language;
                    self.desktop.refresh_language();
                    self.save_settings();
                    ui.ctx().request_repaint();
                }
                ui.add_space(6.);
                ui.label(title(tr("Тема оформления"), 16.));
                let themes = [
                    (AppTheme::Nordic, "EROID Lime"),
                    (AppTheme::Glass, "Aurora Glass"),
                    (AppTheme::Void, "Void OLED"),
                    (AppTheme::Cyberpunk, "Cyberpunk Neon"),
                    (AppTheme::Emerald, "Emerald Mint"),
                    (AppTheme::TokyoNight, "Tokyo Night"),
                ];
                let previous = self.settings.theme;
                let name = themes.iter().find(|(key, _)| *key == previous).unwrap().1;
                egui::ComboBox::from_id_source("theme")
                    .width(ui.available_width())
                    .selected_text(name)
                    .show_ui(ui, |ui| {
                        for (key, label) in themes {
                            ui.selectable_value(&mut self.settings.theme, key, label);
                        }
                    });
                if previous != self.settings.theme {
                    self.save_settings();
                    apply_theme_to_ctx(ui.ctx(), self.settings.theme);
                }
            });
        }
        self.extra_settings(ui, c);
        self.extras(ui, c);
        if self.features.section == 0 && self.desktop.settings(ui, c, &mut self.settings) {
            self.save_settings();
        }
        if self.features.section == 2 {
            self.transfer_panel(ui, c);
            panel(c, 18.).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title(tr("Конфиденциальность"),16.));
            ui.label(tr("Клиент не читает идентификаторы Windows. HWID можно указать отдельно в карточке HTTPS-подписки. В экспорт он не входит."));
        });
        } else if self.features.section == 1 {
            panel(c, 18.).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title(tr("Параметры сети"), 16.));
            ui.label(tr("DNS через VPN. Для 8.8.8.8, 8.8.4.4, 1.1.1.1 и 1.0.0.1 используется HTTPS. Другие адреса используют UDP внутри туннеля."));
            ui.horizontal_wrapped(|ui| {
                ui.label("DNS (IPv4)");
                ui.add(egui::TextEdit::singleline(&mut self.settings.dns).desired_width(125.));
                if let Some(port)=self.runner.current_port(){ui.label(crate::i18n::message("Сейчас · 127.0.0.1:{0}",&[format!("{}", port)]));}
                    ui.label(tr("Порт Mixed"));
                ui.add(egui::DragValue::new(&mut self.settings.port).range(1..=65535));
                if ui.button(tr("Сохранить")).clicked() {
                    self.save_settings();
                }
            });
        });
            if row(
                ui,
                c,
                Icon::Route,
                tr("Что идёт через VPN"),
                &self.settings.core_config.traffic.summary(),
            )
            .clicked()
            {
                self.open_traffic();
            }
            if row(
                ui,
                c,
                Icon::Shield,
                tr("Маршрутизация и защита"),
                tr("GeoSite, GeoIP, блокировка и DNS"),
            )
            .clicked()
            {
                self.current_screen = ViewScreen::Protection;
            }
        }
        if row(ui, c, Icon::Pulse, tr("Журнал"), tr("События подключения")).clicked()
        {
            self.current_screen = ViewScreen::Logs;
        }
    }

    fn render_log_screen(&mut self, ui: &mut egui::Ui, c: &ThemeColors) {
        ui.label(title(tr("Журнал"), 20.));
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Копировать")).clicked() {
                ui.output_mut(|o| o.copied_text = self.log_lines.join("\n"));
            }
            if ui.button(tr("Очистить")).clicked() {
                self.log_lines.clear();
            }
        });
        if self.log_lines.is_empty() {
            ui.colored_label(c.text_muted, tr("Здесь появятся события подключения."));
        }
        for line in &self.log_lines {
            ui.label(
                RichText::new(line)
                    .monospace()
                    .size(12.)
                    .color(c.text_secondary),
            );
        }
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
                        && ui.button(tr("Подписки")).clicked()
                    {
                        self.current_screen = ViewScreen::Subscription;
                        dismiss = true;
                    }
                    dismiss |= ui.button(tr("Закрыть")).clicked();
                });
            });
        if dismiss {
            self.error_banner = None;
        }
    }

    fn draw(&mut self, ctx: &egui::Context, running: bool) {
        if self.advanced.locked {
            self.unlock_screen(ctx);
            return;
        }
        let c = self.colors();
        egui::CentralPanel::default()
            .frame(Frame::none().fill(c.bg))
            .show(ctx, |ui| {
                let screen = ui.max_rect();
                let glass = self.settings.theme == AppTheme::Glass;
                if glass {
                    let x = match self.current_screen {
                        ViewScreen::Main => 0.18,
                        ViewScreen::Servers => 0.38,
                        ViewScreen::Protection | ViewScreen::Traffic => 0.64,
                        _ => 0.86,
                    };
                    let focus = ctx.animate_value_with_time(ui.id().with("glass"), x, 0.55);
                    crate::theme::aurora(ui.painter(), screen, focus);
                }
                let gutter = 17.0_f32.max((screen.width() - 666.) / 2.);
                let mut area = screen;
                area.min.y += 56.;
                area.max.y -= 58.;
                self.navigation(ui, screen, gutter, &c);
                Frame::none()
                    .fill(if glass { Color32::TRANSPARENT } else { c.bg })
                    .inner_margin(Margin {
                        left: gutter,
                        right: gutter - 10.,
                        top: 7.,
                        bottom: 7.,
                    })
                    .show(ui, |ui| {
                        self.header(ui, &c);
                    });
                let page = self.current_screen;
                let f = &mut self.features;
                if !f.page.is_some_and(|(p, _)| p == page) {
                    f.page = Some((page, std::time::Instant::now()));
                }
                let t = (f.page.unwrap().1.elapsed().as_secs_f32()
                    / (if glass { 0.34 } else { 0.18 }))
                .min(1.);
                let ease = 1. - (1. - t).powi(3);
                area.min.y += 6. * (1. - ease);
                let mut body = ui.child_ui(area, Layout::top_down(egui::Align::Min), None);
                body.set_clip_rect(area);
                if t < 1. {
                    body.set_opacity(0.35 + 0.65 * ease);
                    ctx.request_repaint();
                }
                egui::ScrollArea::vertical()
                    .id_source(page)
                    .auto_shrink([false, false])
                    .show(&mut body, |ui| {
                        Frame::none()
                            .inner_margin(Margin::symmetric(
                                gutter,
                                if page == ViewScreen::Main { 0. } else { 12. },
                            ))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                self.error_notice(ui, &c);
                                match page {
                                    ViewScreen::Main => self.render_main_screen(ui, &c, running),
                                    ViewScreen::Logs => self.render_log_screen(ui, &c),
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
        let was_running = self.runner.is_running();
        self.session.sample(was_running);
        self.tick_features(was_running);
        self.bench.poll();
        if self.desktop.hidden() || ctx.input(|i| i.viewport().minimized.unwrap_or(false)) {
            self.lock();
        }
        if self
            .advanced
            .updates
            .tick(self.settings.options.updates && !self.advanced.locked)
        {
            self.error_banner =
                Some(tr("Проверенное обновление готово. Откройте настройки.").into());
        }
        let failed = self.runner.take_failure();
        self.maintain(failed);
        if failed && self.recovery.is_none() {
            self.log_lines
                .push(tr("Ядро неожиданно завершило работу").into());

            self.traffic.active = None;
            self.error_banner=Some(if self.runner.blocked(){
                self.current_screen=ViewScreen::Main;
                tr("Ядро остановлено. Нажмите кнопку питания, чтобы снять блокировку и вернуть прямой доступ.")
            } else { tr("Ядро завершило работу. VPN отключён, трафик может идти напрямую. Переподключитесь.") }.into());
            self.desktop.show();
        }
        if self.desktop.poll(
            was_running,
            self.runner.blocked(),
            if self.settings.options.hide_meter || self.advanced.locked {
                None
            } else {
                self.session.rates
            },
        ) || self.mini_panel(ctx, was_running)
        {
            if self.advanced.locked {
                self.desktop.show();
                self.draw(ctx, was_running);
                return;
            }
            self.toggle_connection();
            if !was_running && !self.runner.is_running() {
                self.desktop.show();
            }
        }
        self.draw(ctx, self.runner.is_running());
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.runner.stop();
        if self.features.dirty.is_some() {
            self.save_settings();
        }
    }
}

#[cfg(test)]
mod navigation_tests {
    use super::*;
    use egui::{Event, PointerButton, Pos2, RawInput, Rect};

    #[test]
    fn compact_window_bottom_bar_and_power() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let mut app = VpnApp::initialize(&ctx, None, dir.path().to_path_buf());
        let frame = |app: &mut VpnApp, events: Vec<Event>| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400., 784.))),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.draw(ctx, false));
        };
        let click = |app: &mut VpnApp, x: f32, y: f32| {
            frame(app, vec![]);
            let pos = Pos2::new(x, y);
            for pressed in [true, false] {
                frame(
                    app,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Default::default(),
                        },
                    ],
                );
            }
        };
        for (x, page) in [
            (150., ViewScreen::Servers),
            (250., ViewScreen::Protection),
            (350., ViewScreen::Settings),
            (50., ViewScreen::Main),
        ] {
            click(&mut app, x, 750.);
            assert!(app.current_screen == page, "nav x={x}");
        }
        // The power button on a fresh install leads to subscription setup.
        click(&mut app, 200., 166.);
        assert!(app.current_screen == ViewScreen::Subscription);
        click(&mut app, 50., 750.);
        click(&mut app, 373., 28.);
        assert!(app.current_screen == ViewScreen::Subscription);
        let mut settings = AppSettings::default();
        settings.nodes = vec![
            crate::parser::parse_vless("vless://test@demo.example?security=tls").unwrap(),
            crate::protocols::link("hy2://private-marker@demo.example").unwrap(),
        ];
        let t = &mut settings.core_config.traffic;
        t.mode = TrafficMode::Apps;
        t.apps = vec!["demo.exe".into()];
        t.assigned
            .insert("demo.exe".into(), settings.nodes[1].key());
        app.settings = settings;
        let preview = app.config_text().unwrap();
        assert!(!preview.contains("private-marker") && preview.contains("app-0"));
    }
}
