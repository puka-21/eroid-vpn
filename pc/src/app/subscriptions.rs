use super::*;
use crate::i18n::tr;
use crate::types::{Node, Subscription};
use std::ops::Range;

impl Subscription {
    fn new(url: String, node_count: usize) -> Self {
        Self {
            url,
            hwid: String::new(),
            quota: None,
            node_count,
            error: None,
            announce: None,
            loading: false,
        }
    }

    pub(super) fn label(&self, i: usize) -> String {
        let host = if self.url.starts_with("https://") || self.url.starts_with("http://") {
            url::Url::parse(&self.url)
                .ok()
                .and_then(|u| u.host_str().map(str::to_owned))
        } else {
            None
        };
        format!(
            "{} · {}",
            i + 1,
            host.as_deref().unwrap_or(tr("Локальный профиль"))
        )
    }
}

impl AppSettings {
    pub(super) fn prepare_subscriptions(&mut self) {
        if self.subscriptions.is_empty()
            && (!self.sub_url.trim().is_empty() || !self.nodes.is_empty())
        {
            self.subscriptions.push(Subscription::new(
                self.sub_url.trim().to_owned(),
                self.nodes.len(),
            ));
        }
        // If a settings file was edited by hand, never splice into an invalid range.
        let total = self
            .subscriptions
            .iter()
            .try_fold(0usize, |n, s| n.checked_add(s.node_count));
        if total != Some(self.nodes.len()) {
            for s in &mut self.subscriptions {
                s.node_count = 0;
            }
            self.subscriptions
                .push(Subscription::new(String::new(), self.nodes.len()));
        }
        self.selected_idx = self
            .selected_idx
            .filter(|&i| i < self.nodes.len())
            .or_else(|| (!self.nodes.is_empty()).then_some(0));
    }

    pub(super) fn add_sources(&mut self, input: &str) -> Range<usize> {
        // Subscription identifiers never carry over to a new source.
        let start = self.subscriptions.len();
        let input = input.trim();
        // Keep pasted JSON and Clash profiles intact.
        let entries = if input.starts_with(['[', '{'])
            || input
                .lines()
                .any(|s| s.trim_start().starts_with("proxies:"))
        {
            vec![input]
        } else {
            input.lines().map(str::trim).collect()
        };
        for url in entries {
            if !url.is_empty() && !self.subscriptions.iter().any(|s| s.url == url) {
                self.subscriptions
                    .push(Subscription::new(url.to_owned(), 0));
            }
        }
        self.sync_first_url();
        start..self.subscriptions.len()
    }

    fn sync_first_url(&mut self) {
        self.sub_url = self
            .subscriptions
            .first()
            .map(|s| s.url.clone())
            .unwrap_or_default();
    }

    pub(super) fn source_index(&self, index: usize) -> Option<usize> {
        let mut end = 0;
        self.subscriptions.iter().position(|s| {
            end += s.node_count;
            index < end
        })
    }

    pub(super) fn source_range(&self, i: usize) -> Range<usize> {
        let start = self.subscriptions[..i]
            .iter()
            .map(|s| s.node_count)
            .sum::<usize>();
        start..start + self.subscriptions[i].node_count
    }

    fn replace_nodes(&mut self, i: usize, nodes: Vec<Node>) {
        let range = self.source_range(i);
        let count = nodes.len();
        self.selected_idx = self.selected_idx.and_then(|idx| {
            if idx < range.start {
                return Some(idx);
            }
            if idx >= range.end {
                return Some(idx - range.len() + count);
            }
            let old = self.nodes.get(idx)?;
            let position = nodes
                .iter()
                .position(|n| n.config == old.config && n.name == old.name)
                .or_else(|| {
                    nodes.iter().position(|n| {
                        n.address == old.address
                            && n.port == old.port
                            && n.protocol == old.protocol
                            && n.name == old.name
                    })
                });
            (count > 0).then(|| range.start + position.unwrap_or(0))
        });
        self.subscriptions[i].node_count = count;
        self.nodes.splice(range, nodes);
        if self.selected_idx.is_none() && !self.nodes.is_empty() {
            self.selected_idx = Some(0);
        }
    }

    fn remove_source(&mut self, i: usize) {
        self.replace_nodes(i, Vec::new());
        self.subscriptions.remove(i);
        self.sync_first_url();
    }

    fn apply_result(&mut self, i: usize, result: Result<SubscriptionResult, String>) {
        self.subscriptions[i].loading = false;
        match result {
            Ok(data) => {
                self.replace_nodes(i, data.nodes);
                self.subscriptions[i].quota = data.quota;
                self.subscriptions[i].announce = data.announce;
                self.subscriptions[i].error = data
                    .max_devices_reached
                    .then(|| tr("Провайдер сообщил о лимите устройств.").to_string());
            }
            Err(error) => {
                // ureq errors may include the full private subscription URL.
                let sub = &mut self.subscriptions[i];
                sub.error = Some(if error.starts_with("HTTP request failed") {
                    tr("Не удалось загрузить подписку. Проверьте ссылку и соединение.").into()
                } else {
                    error
                });
            }
        }
    }
}

pub(super) type Download = (usize, Result<SubscriptionResult, String>);

#[derive(Default)]
pub(super) struct Manager {
    pub input: String,
    pub filter: Option<usize>,
    confirm_remove: Option<usize>,
    pub(super) message: Option<String>,
    downloads: Option<Receiver<Download>>,
    changed: bool,
}

impl Manager {
    pub fn busy(&self) -> bool {
        self.downloads.is_some()
    }
}

impl VpnApp {
    pub(super) fn load_sources(&mut self, indices: impl IntoIterator<Item = usize>) {
        if self.subs.busy() {
            return;
        }
        let mut jobs = Vec::new();
        for i in indices {
            let sub = &mut self.settings.subscriptions[i];
            if sub.url.is_empty() {
                continue;
            }
            sub.loading = true;
            sub.error = None;
            jobs.push((i, sub.url.clone(), sub.hwid.clone()));
        }
        if jobs.is_empty() {
            return;
        }
        self.subs.confirm_remove = None;
        self.subs.changed = false;
        self.error_banner = None;
        let (tx, rx) = channel();
        self.subs.downloads = Some(rx);
        // A slow provider must not block the other subscriptions or the UI.
        let workers = jobs.len().min(4);
        let queue = std::sync::Mutex::new(jobs.into_iter());
        thread::spawn(move || {
            thread::scope(|scope| {
                for _ in 0..workers {
                    scope.spawn(|| loop {
                        let Some((i, url, hwid)) = queue.lock().unwrap().next() else {
                            break;
                        };
                        if tx
                            .send((i, fetch_and_parse_subscription(&url, &hwid)))
                            .is_err()
                        {
                            break;
                        }
                    });
                }
            });
        });
    }

    pub(super) fn poll_sources(&mut self) {
        let Some(rx) = self.subs.downloads.as_ref() else {
            return;
        };
        loop {
            match rx.try_recv() {
                Ok((i, result)) => {
                    if result.is_ok() {
                        // Cached row indices can shift as each source finishes.
                        self.ping_rx = channel().1;
                        self.pings_left = 0;
                        self.subs.changed = true;
                        self.syntax_check_result = None;
                    }
                    self.settings.apply_result(i, result);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
            }
        }
        self.subs.downloads = None;
        let mut failed = 0;
        for sub in &mut self.settings.subscriptions {
            if sub.loading {
                sub.loading = false;
                sub.error = Some(tr("Загрузка прервана").to_owned());
            }
            if sub.error.is_some() {
                failed += 1;
            }
        }
        if failed > 0 && self.current_screen != ViewScreen::Subscription {
            self.error_banner = Some(crate::i18n::message(
                "Ошибок загрузки: {0}. Подробности в разделе «Подписки».",
                &[format!("{}", failed)],
            ));
        }
        if self.subs.changed {
            self.save_settings();
            self.features.samples.clear();
        }
    }

    pub(super) fn refresh_button(&mut self, ui: &mut egui::Ui) {
        let busy = self.subs.busy();
        let enabled = !busy
            && self
                .settings
                .subscriptions
                .iter()
                .any(|s| !s.url.is_empty());
        if ui
            .add_enabled(
                enabled,
                egui::Button::new(if busy {
                    tr("Загрузка…")
                } else {
                    tr("Обновить все")
                }),
            )
            .clicked()
        {
            self.subs.message = None;
            self.load_sources(0..self.settings.subscriptions.len());
        }
    }

    pub(super) fn render_subscription(&mut self, ui: &mut egui::Ui, c: &ThemeColors) {
        ui.horizontal_wrapped(|ui| {
            ui.label(title(tr("Подписки"), 21.));
            self.refresh_button(ui);
            if ui
                .button(crate::i18n::message(
                    "Серверы ({0})",
                    &[format!("{}", self.settings.nodes.len())],
                ))
                .clicked()
            {
                self.subs.filter = None;
                self.search_query.clear();
                self.current_screen = ViewScreen::Servers;
            }
        });
        let busy = self.subs.busy();
        panel(c, 18.).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title(tr("Добавить подписки"), 16.));
            ui.label(
                RichText::new(tr("HTTPS-подписка, QR или ссылки по одной на строку. Поддерживаются Hysteria 2, VLESS, VMess, TUIC, Shadowsocks и другие протоколы."))
                    .color(c.text_secondary),
            );
            egui::ScrollArea::vertical()
                .id_source("paste")
                .max_height(110.)
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.subs.input)
                            .desired_width(f32::INFINITY)
                            .desired_rows(3)
                            .hint_text("https://…\nhttps://…"),
                    );
                });
            ui.horizontal_wrapped(|ui| {
                let enabled = !busy && !self.subs.input.trim().is_empty();
                if ui
                    .add_enabled(
                        enabled,
                        egui::Button::new(title(tr("Добавить"), 14.).color(c.accent)),
                    )
                    .clicked()
                {
                    if self.subs.input.len() > 2_097_152 || self.subs.input.lines().count() > 4096 {
                        self.subs.message = Some(tr("Слишком большой список").into());
                        return;
                    }
                    let added = self.settings.add_sources(&self.subs.input);
                    if added.is_empty() {
                        self.subs.message = Some(tr("Эти подписки уже есть в списке.").into());
                    } else {
                        self.subs.message = Some(crate::i18n::message("Добавлено: {0}",&[format!("{}", added.len())]));
                        self.subs.input.clear();
                        self.search_query.clear();
                        self.subs.filter = None;
                        self.save_settings();
                        self.load_sources(added);
                    }
                }
                if ui
                    .add_enabled(!busy, egui::Button::new(tr("QR из файла")))
                    .clicked()
                {
                    self.read_qr(false);
                }
                if ui
                    .add_enabled(!busy, egui::Button::new(tr("QR из буфера")))
                    .clicked()
                {
                    self.read_qr(true);
                }
                if let Some(msg) = &self.subs.message {
                    ui.colored_label(c.text_secondary, msg);
                }
            });
        });
        let mut refresh = None;
        let mut remove = None;
        let mut changed_id = false;
        for (i, sub) in self.settings.subscriptions.iter_mut().enumerate() {
            panel(c, 16.).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(title(sub.label(i), 16.));
                if sub.url.starts_with("https://") {
                    ui.label(RichText::new(tr("HWID нужен только для привязки у провайдера. Если заполнить поле, значение уйдёт в X-HWID при обновлении этой подписки. Пустое поле отключает отправку.")).color(c.text_secondary));
                    ui.horizontal_wrapped(|ui| {
                        let mut value = sub.hwid.clone();
                        if ui.add_enabled(!busy,egui::TextEdit::singleline(&mut value).hint_text(tr("HWID (необязательно)")).password(true)).changed()
                            && crate::parser::valid_hwid(&value) {
                            sub.hwid = value;
                            changed_id = true;
                        }
                        if !sub.hwid.is_empty() && ui.add_enabled(!busy,egui::Button::new(tr("Отключить отправку HWID"))).clicked() {
                            sub.hwid.clear();
                            changed_id = true;
                        }
                    });
                }
                if let Some(q)=&sub.quota { ui.colored_label(c.accent,q.label()); }
                if sub.loading {
                    ui.colored_label(c.accent, tr("Загрузка…"));
                }
                if let Some(msg) = &sub.error {
                    ui.colored_label(c.danger, msg);
                    if sub.node_count > 0 {
                        ui.colored_label(
                            c.text_secondary,
                            tr("Оставлены серверы с последнего успешного обновления."),
                        );
                    }
                } else if let Some(ann) = &sub.announce {
                    ui.colored_label(c.text_secondary, ann);
                }
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            sub.node_count > 0,
                            egui::Button::new(crate::i18n::message("Серверы ({0})",&[format!("{}", sub.node_count)])),
                        )
                        .clicked()
                    {
                        self.subs.filter = Some(i);
                        self.search_query.clear();
                        self.current_screen = ViewScreen::Servers;
                    }
                    if self.subs.confirm_remove == Some(i) {
                        ui.colored_label(c.warning, tr("Удалить подписку и её серверы?"));
                        if ui.button(tr("Да, удалить")).clicked() {
                            remove = Some(i);
                        }
                        if ui.button(tr("Отмена")).clicked() {
                            self.subs.confirm_remove = None;
                        }
                    } else {
                        if !sub.url.is_empty() {
                            if ui
                                .add_enabled(!busy, egui::Button::new(tr("Обновить")))
                                .clicked()
                            {
                                refresh = Some(i);
                            }
                            if ui
                                .button(tr("Копировать"))
                                .on_hover_text(tr("Скопировать ссылку на подписку"))
                                .clicked()
                            {
                                ui.output_mut(|o| o.copied_text = sub.url.clone());
                            }
                        }
                        if ui
                            .add_enabled(
                                !busy,
                                egui::Button::new(RichText::new(tr("Удалить")).color(c.danger)),
                            )
                            .clicked()
                        {
                            self.subs.confirm_remove = Some(i);
                        }
                    }
                });
            });
        }
        if changed_id {
            self.save_settings();
        }
        if let Some(i) = refresh {
            self.subs.message = None;
            self.load_sources([i]);
        }
        if let Some(i) = remove {
            self.settings.remove_source(i);
            self.subs.confirm_remove = None;
            self.subs.message = None;
            self.subs.filter = None;
            self.syntax_check_result = None;
            self.ping_rx = channel().1;
            self.pings_left = 0;
            self.save_settings();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: &str = "https://one.example/profile";
    const B: &str = "https://two.example/profile";

    fn nodes(names: &[&str]) -> Vec<Node> {
        names
            .iter()
            .map(|name| Node {
                name: name.to_string(),
                address: "example.org".into(),
                port: 443,
                protocol: "VLESS".into(),
                ping: None,
                config: serde_json::json!({"tag":name}),
                node_type: crate::types::NodeType::Outbound,
            })
            .collect()
    }

    #[test]
    fn import_trims_and_deduplicates_across_batches() {
        let mut s = AppSettings::default();
        assert_eq!(s.add_sources(&format!(" {A} \r\n\r\n{B}\n{A}")), 0..2);
        assert!(s.add_sources(B).is_empty());
        assert_eq!(s.subscriptions.len(), 2);
        assert_eq!(s.sub_url, A);
        assert_eq!(s.add_sources("[\n  {}\n]"), 2..3);
        assert_eq!(s.add_sources("proxies:\n - name: Local"), 3..4);
    }

    #[test]
    fn legacy_cache_survives_migration_and_restart() {
        let mut json = serde_json::to_value(AppSettings::default()).unwrap();
        json.as_object_mut().unwrap().remove("subscriptions");
        json["sub_url"] = A.into();
        json["nodes"] = serde_json::to_value(nodes(&["a", "b"])).unwrap();
        json["selected_idx"] = 1.into();
        let mut s: AppSettings = serde_json::from_value(json).unwrap();
        s.prepare_subscriptions();
        assert_eq!(s.source_range(0), 0..2);
        s.add_sources(B);
        s.replace_nodes(1, nodes(&["c"]));
        let mut saved: AppSettings =
            serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        saved.prepare_subscriptions();
        assert_eq!(saved.subscriptions.len(), 2);
        assert_eq!(saved.source_range(1), 2..3);
        assert_eq!(saved.selected_idx, Some(1));
        assert_eq!(saved.nodes[1].name, "b");
    }

    #[test]
    fn out_of_order_results_and_removal_keep_selected_server() {
        let mut s = AppSettings::default();
        s.add_sources(&format!("{A}\n{B}"));
        s.replace_nodes(1, nodes(&["a", "b"]));
        s.selected_idx = Some(1);
        s.replace_nodes(0, nodes(&["c", "d"]));
        assert_eq!(s.selected_idx, Some(3));
        assert_eq!(s.source_index(3), Some(1));
        s.replace_nodes(1, nodes(&["b", "a"]));
        assert_eq!(s.selected_idx, Some(2));
        s.remove_source(0);
        assert_eq!(s.sub_url, B);
        assert_eq!(s.selected_idx, Some(0));
        assert_eq!(s.nodes[0].name, "b");
        s.remove_source(0);
        assert_eq!(s.selected_idx, None);
        assert!(s.nodes.is_empty() && s.sub_url.is_empty());
    }

    #[test]
    fn partial_failure_preserves_cache_and_redacts_link() {
        let mut s = AppSettings::default();
        s.add_sources(&format!("{A}\n{B}"));
        s.replace_nodes(0, nodes(&["old"]));
        s.apply_result(0, Err(format!("HTTP request failed: {A}")));
        s.apply_result(
            1,
            Ok(SubscriptionResult {
                quota: None,
                nodes: nodes(&["new"]),
                announce: None,
                max_devices_reached: false,
            }),
        );
        assert_eq!(s.nodes[0].name, "old");
        assert_eq!(s.nodes[1].name, "new");
        assert!(!s.subscriptions[0].error.as_deref().unwrap().contains(A));
        assert!(s.subscriptions[1].error.is_none());
    }
}
