use super::*;
use crate::{
    geo,
    runner::probe::Probe,
    types::{Node, NodeType},
};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Default)]
pub(super) struct Features {
    pub page: Option<(ViewScreen, Instant)>,
    pub probe: Option<Probe>,
    pub auto: Option<Receiver<Vec<(String, Option<i64>)>>>,
    pub skip_once: bool,
    pub starred: bool,
    location: Option<Receiver<Option<String>>>,
    ip: String,
    identity: Option<Instant>,
    editor: Option<String>,
    save: Option<Receiver<Result<Vec<geo::Rule>, String>>>,
    status: String,
    site: String,
    pub check: Option<Receiver<Result<String, String>>>,
    pub result: String,
    trigger: String,
    processes: Vec<String>,
    last: Option<Instant>,
    open: Option<Vec<String>>,
    pub dirty: Option<Instant>,
    reminders: Option<Instant>,
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn threshold(expires: u64, time: u64) -> Option<u64> {
    let d = expires.saturating_sub(time).div_ceil(86400);
    [0, 1, 3, 7].into_iter().find(|&n| d <= n)
}
fn best(nodes: &[Node]) -> Option<usize> {
    nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.node_type != NodeType::Endpoint && crate::generator::supported_node(n))
        .filter_map(|(i, n)| n.ping.filter(|p| *p > 0).map(|p| (i, p)))
        .min_by_key(|(_, p)| *p)
        .map(|(i, _)| i)
}
impl VpnApp {
    pub(super) fn pick_best(&mut self) {
        let nodes = self.settings.nodes.clone();
        let (tx, rx) = channel();
        self.features.auto = Some(rx);
        self.error_banner = None;
        thread::spawn(move || {
            let keys: Vec<_> = nodes.iter().map(Node::key).collect();
            let (send, recv) = channel();
            test_all_nodes(nodes, send);
            let mut list = vec![None; keys.len()];
            for (i, ping) in recv {
                list[i] = ping
            }
            let _ = tx.send(keys.into_iter().zip(list).collect());
        });
    }
    pub(super) fn tick_features(&mut self, running: bool) {
        if let Some(results) = self.features.auto.as_ref().and_then(|r| r.try_recv().ok()) {
            self.features.auto = None;
            if !running && self.recovery.is_none() && !self.runner.blocked() {
                if !self
                    .settings
                    .nodes
                    .iter()
                    .map(Node::key)
                    .eq(results.iter().map(|(k, _)| k.clone()))
                {
                    self.error_banner = Some("Список обновился. Подключитесь ещё раз.".into())
                } else {
                    for (n, (_, p)) in self.settings.nodes.iter_mut().zip(results) {
                        n.ping = p
                    }
                    if let Some(i) = best(&self.settings.nodes) {
                        self.settings.selected_idx = Some(i);
                        self.save_settings();
                        self.features.skip_once = true;
                        self.toggle_connection();
                        self.features.skip_once = false;
                    } else {
                        self.error_banner =
                            Some("Нет ответа по TCP. Для WireGuard выберите сервер вручную.".into())
                    }
                }
            }
        }
        let today = now() / 86400;
        let delta = std::mem::take(&mut self.session.pending);
        if delta != [0, 0] {
            let counters = &mut self.settings.options.counters;
            counters.retain(|d, _| *d <= today && today - *d < 30);
            let v = counters.entry(today).or_default();
            v[0] += delta[0];
            v[1] += delta[1];
            self.features.dirty.get_or_insert_with(Instant::now);
        }
        if self
            .features
            .dirty
            .is_some_and(|t| !running || t.elapsed().as_secs() >= 30)
        {
            self.save_settings();
            self.features.dirty = None;
        }
        if let Some(saved) = self.features.save.as_ref().and_then(|r| r.try_recv().ok()) {
            self.features.save = None;
            match saved {
                Ok(rules) => {
                    self.settings.core_config.custom_rules = rules;
                    self.features.editor = None;
                    self.features.result.clear();
                    self.features.check = None;
                    self.save_settings();
                    self.features.status = if running {
                        "Сохранено. Переподключите VPN."
                    } else {
                        "Правила обновлены"
                    }
                    .into();
                }
                Err(e) => self.features.status = e,
            }
        }
        if let Some(answer) = self.features.check.as_ref().and_then(|r| r.try_recv().ok()) {
            self.features.check = None;
            self.features.result = answer.unwrap_or_else(|e| e);
        }
        if self.settings.options.reminders
            && self
                .features
                .reminders
                .is_none_or(|t| t.elapsed().as_secs() >= 60)
        {
            self.features.reminders = Some(Instant::now());
            let mut alerts = vec![];
            let mut keep = vec![];
            for (i, s) in self.settings.subscriptions.iter().enumerate() {
                if let Some(expires) = s.quota.as_ref().and_then(|q| q.expires) {
                    let key = crate::types::hex_digest(format!("{}-{expires}", s.url).as_bytes());
                    keep.push(key.clone());
                    if let Some(days) = threshold(expires, now()) {
                        if self
                            .settings
                            .options
                            .notified
                            .get(&key)
                            .is_none_or(|&before| days < before)
                        {
                            self.settings.options.notified.insert(key, days);
                            let note = if days == 0 {
                                "срок истёк".into()
                            } else {
                                format!("осталось не более {days} дн.")
                            };
                            alerts.push(format!("Подписка №{} · {note}", i + 1));
                        }
                    }
                }
            }
            self.settings
                .options
                .notified
                .retain(|k, _| keep.contains(k));
            if !alerts.is_empty() {
                let msg = alerts.join("\n");
                self.desktop.remind(&msg);
                if self.error_banner.is_none() {
                    self.error_banner = Some(msg.clone())
                }
                self.log_lines.push(msg);
                self.save_settings();
            }
        }
        if !self.settings.options.triggers.is_empty()
            && self
                .features
                .last
                .is_none_or(|t| t.elapsed().as_millis() >= 1200)
        {
            self.features.last = Some(Instant::now());
            let matches = traffic::processes()
                .into_iter()
                .filter(|s| self.settings.options.triggers.contains(s))
                .collect::<Vec<_>>();
            let start = self
                .features
                .open
                .as_ref()
                .is_some_and(|a| matches.iter().any(|k| !a.contains(k)));
            self.features.open = Some(matches);
            if start
                && !running
                && self.recovery.is_none()
                && !self.runner.blocked()
                && self.features.auto.is_none()
                && !self.advanced.locked
                && !self.bench.busy()
            {
                self.toggle_connection();
            }
        }
    }

    pub(super) fn extra_settings(&mut self, ui: &mut egui::Ui, c: &ThemeColors) {
        panel(c,16.).show(ui,|ui|{
            ui.set_width(ui.available_width());
            ui.label(title("Автоподключение",16.));
            ui.label("При запуске программы, пока EROID открыт и разблокирован. Первые запросы могут пройти до подключения.");
            let mut changed=false;
            ui.horizontal(|ui|{
                ui.add(egui::TextEdit::singleline(&mut self.features.trigger).desired_width((ui.available_width()-112.).max(60.)).hint_text("browser.exe"));
                if ui.button("Добавить").clicked(){
                    if let Some(name)=traffic::exe_name(&self.features.trigger){
                        if !self.settings.options.triggers.contains(&name){
                            self.settings.options.triggers.push(name);changed=true;
                        }
                        self.features.trigger.clear();
                    }else{self.error_banner=Some("Введите имя программы с .exe".into());}
                }
            });
            if ui.button("Из запущенных программ").clicked(){self.features.processes=traffic::processes();}
            if !self.features.processes.is_empty(){
                let mut picked=None;
                egui::ScrollArea::vertical().id_source("triggers").max_height(122.).show(ui,|ui|{
                    for name in &self.features.processes{
                        if ui.selectable_label(false,name).clicked(){picked=Some(name.clone());}
                    }
                });
                if let Some(name)=picked{self.features.trigger=name;self.features.processes.clear();}
            }
            self.settings.options.triggers.retain(|v|{
                let remove=ui.button(format!("×  {v}")).clicked();changed|=remove;!remove
            });
            if changed{self.features.open=None;self.save_settings();}
            if ui.checkbox(&mut self.settings.options.reminders,"Напоминать о сроке подписки").changed(){self.features.reminders=None;self.save_settings();}
            ui.small("В трее за 7, 3 и 1 день и по истечении срока, если провайдер сообщил дату.");
        });
        panel(c, 16.).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title("Трафик TUN", 16.));
            ui.small("Интерфейс туннеля, включая исключения. Дни по UTC.");
            let today = now() / 86400;
            for (days, label) in [(1, "Сегодня"), (7, "7 дней"), (30, "30 дней")] {
                let [a, b] = self
                    .settings
                    .options
                    .counters
                    .iter()
                    .filter(|(d, _)| **d <= today && today - **d < days)
                    .fold([0u64; 2], |[a, b], (_, v)| [a + v[0], b + v[1]]);
                ui.label(format!(
                    "{label}   ↓ {:.2}   ↑ {:.2} МиБ",
                    a as f64 / 1048576.,
                    b as f64 / 1048576.
                ));
            }
            if ui.button("Сбросить статистику").clicked() {
                self.settings.options.counters.clear();
                self.save_settings();
            }
        });
    }

    pub(super) fn ip_panel(&mut self, ui: &mut egui::Ui, running: bool) {
        let f = &mut self.features;
        if f.identity != self.session.start {
            f.identity = self.session.start;
            f.ip.clear();
            f.location = None;
        }
        if f.auto.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Выбор сервера…");
                if ui.button("Отмена").clicked() {
                    f.auto = None
                }
            });
        }
        if self.runner.blocked() || (!running && self.recovery.is_some()) {
            return;
        }
        if let Some(res) = f.location.as_ref().and_then(|r| r.try_recv().ok()) {
            f.ip = res.unwrap_or_else(|| "IP недоступен".into());
            f.location = None;
        }
        ui.horizontal_wrapped(|ui| {
            let label = if running {
                "IP выхода VPN"
            } else {
                "Внешний IP"
            };
            if ui
                .add_enabled(f.location.is_none(), egui::Button::new(label))
                .clicked()
            {
                let probe = if running { f.probe.clone() } else { None };
                if running && probe.is_none() {
                    return;
                }
                let (tx, rx) = channel();
                f.location = Some(rx);
                thread::spawn(move || {
                    let _ = tx.send(crate::runner::probe::location(probe));
                });
            }
            if f.location.is_some() {
                ui.spinner();
            } else if !f.ip.is_empty() {
                ui.label(&f.ip);
            }
            ui.small("ipinfo.io · примерный город");
        });
    }
    pub(super) fn rule_panel(&mut self, ui: &mut egui::Ui, c: &ThemeColors) {
        let f = &mut self.features;
        let core = &self.settings.core_config;
        panel(c,14.).show(ui,|ui|{
            ui.set_width(ui.available_width());
            ui.label(title("Проверка маршрута",16.));
            ui.horizontal(|ui|{
                if ui.add(egui::TextEdit::singleline(&mut f.site).hint_text("example.org").desired_width((ui.available_width()-120.).max(60.))).changed(){f.result.clear();f.check=None;}
                if ui.add_enabled(f.check.is_none(),egui::Button::new("Проверить")).clicked(){
                    if let Some(name)=traffic::normalize_site(&f.site){
                        let core=core.clone();
                        let(tx,rx)=channel();f.check=Some(rx);
                        thread::spawn(move||{let _=tx.send(geo::preview(&core,&name));});
                    }else{f.result="Введите адрес сайта".into()}
                }
            });
            ui.small("Оценка по сохранённым правилам. Для IP используется системный DNS.");
            if f.check.is_some(){ui.spinner();}else if !f.result.is_empty(){ui.colored_label(c.accent,&f.result);}
            ui.collapsing(format!("Редактор пользовательских правил ({})",core.custom_rules.len()),|ui|{
                ui.label("Только для режима «Всё». Первое совпадение сверху. Наборы GeoSite и GeoIP загружаются с GitHub при сохранении.");
                ui.monospace("vpn geosite:youtube\ndirect geoip:in\nblock domain:example.org\nvpn ip:203.0.113.0/24");
                let input=f.editor.get_or_insert_with(||core.custom_rules.iter().map(geo::Rule::line).collect::<Vec<_>>().join("\n"));
                ui.add_enabled(f.save.is_none(),egui::TextEdit::multiline(input).hint_text("По одному правилу на строку").desired_rows(5).desired_width(f32::INFINITY));
                if f.save.is_some(){ui.spinner();}else if ui.button("Сохранить и обновить наборы").clicked(){
                    let value=input.clone();let (tx,rx)=channel();f.save=Some(rx);f.status.clear();
                    thread::spawn(move||{let _=tx.send(geo::prepare(&value));});
                }
                if !f.status.is_empty(){ui.label(&f.status);}
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn best_skips_missing_and_expiry_rounds_up() {
        assert_eq!(threshold(8 * 86400, 0), None);
        assert_eq!(threshold(3 * 86400, 0), Some(3));
        assert_eq!(threshold(60, 0), Some(1));
        assert_eq!(threshold(60, 100), Some(0));
        let n = crate::parser::parse_vless("vless://test@one.example.org?security=tls").unwrap();
        let mut nodes = vec![n; 3];
        nodes[0].ping = Some(55);
        nodes[2].ping = Some(18);
        assert_eq!(best(&nodes), Some(2));
    }
}
