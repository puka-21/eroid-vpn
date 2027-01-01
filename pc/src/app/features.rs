use super::*;
use crate::i18n::tr;
use crate::{geo, runner::probe::Probe, types::Node};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const ACTIONS: [&str; 3] = ["block", "vpn", "direct"];
fn captions() -> [&'static str; 3] {
    [tr("Блокировать"), tr("Через VPN"), tr("Напрямую")]
}
struct Draft {
    groups: [String; 3],
    expanded: [bool; 3],
    order: Vec<usize>,
    sorted: bool,
}
impl Draft {
    fn new(core: &crate::types::CoreConfig) -> Self {
        let mut groups: [Vec<String>; 3] = Default::default();
        let mut order = vec![];
        let mut sorted = false;
        for r in &core.custom_rules {
            if let Some(i) = ACTIONS.iter().position(|s| *s == r.action) {
                if !order.contains(&i) {
                    order.push(i)
                }
                groups[i].push(if r.kind == "domain" {
                    r.key.clone()
                } else {
                    format!("{}:{}", r.kind, r.key)
                });
            }
        }
        for s in core
            .custom_bypass_domains
            .split(',')
            .map(str::trim)
            .filter(|v| !v.is_empty())
        {
            groups[2].push(s.to_owned())
        }
        for i in 0..3 {
            if !order.contains(&i) {
                order.push(i)
            }
        }
        if core.custom_rules.is_empty() {
            sorted = true
        }
        Self {
            groups: groups.map(|a| a.join("\n")),
            expanded: [false; 3],
            order,
            sorted,
        }
    }
    fn lines(&self, core: &crate::types::CoreConfig) -> Result<String, String> {
        let mut parts = vec![];
        for &i in &self.order {
            for (line, s) in self.groups[i].lines().map(str::trim).enumerate() {
                if s.is_empty() {
                    continue;
                }
                let raw = s.to_ascii_lowercase();
                let target = if ["domain:", "ip:", "geosite:", "geoip:"]
                    .iter()
                    .any(|p| raw.starts_with(p))
                {
                    raw
                } else if raw.contains('/')
                    && !raw.contains("://")
                    && raw
                        .split('/')
                        .next()
                        .unwrap_or("")
                        .parse::<std::net::IpAddr>()
                        .is_ok()
                {
                    format!("ip:{raw}")
                } else if let Ok(ip) = raw.parse::<std::net::IpAddr>() {
                    format!("ip:{ip}/{}", if ip.is_ipv4() { 32 } else { 128 })
                } else {
                    format!(
                        "domain:{}",
                        traffic::normalize_site(s).ok_or_else(|| crate::i18n::message(
                            "{0} · проверьте строку {1}",
                            &[format!("{}", captions()[i]), format!("{}", line + 1)]
                        ))?
                    )
                };
                let row = format!("{} {target}", ACTIONS[i]);
                if !parts.contains(&row) {
                    parts.push(row)
                }
            }
        }
        // Older user lists may interleave actions. Preserve existing precedence until explicit reordering.
        if !self.sorted {
            let original: Vec<_> = core.custom_rules.iter().map(geo::Rule::line).collect();
            parts.sort_by_key(|s| original.iter().position(|r| r == s).unwrap_or(usize::MAX));
        }
        Ok(parts.join("\n"))
    }
}

#[derive(Default)]
pub(super) struct Features {
    pub section: u8,
    confirm_reset: bool,
    pub copied_at: Option<Instant>,
    pub page: Option<(ViewScreen, Instant)>,
    pub probe: Option<Probe>,
    pub samples: std::collections::HashMap<String, (i64, Instant)>,
    pub ping_message: String,
    pub auto: Option<Receiver<Vec<(String, Option<i64>)>>>,
    pub skip_once: bool,
    pub starred: bool,
    location: Option<Receiver<Option<String>>>,
    ip: String,
    identity: Option<Instant>,
    editor: Option<Draft>,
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
fn best(nodes: &[Node], latency: impl Fn(usize) -> Option<i64>) -> Option<usize> {
    nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| crate::generator::supported_node(n))
        .filter_map(|(i, _)| latency(i).filter(|p| *p > 0).map(|p| (i, p)))
        .min_by_key(|(_, p)| *p)
        .map(|(i, _)| i)
}
impl VpnApp {
    pub(super) fn pick_best(&mut self) {
        let nodes = self.settings.nodes.clone();
        let samples = &self.features.samples;
        if let Some((idx, _)) = nodes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| {
                let (ms, ts) = samples.get(&n.key())?;
                (*ms > 0 && ts.elapsed().as_secs() < 600).then_some((i, *ms))
            })
            .min_by_key(|v| v.1)
        {
            self.settings.selected_idx = Some(idx);
            self.save_settings();
            self.features.skip_once = true;
            self.toggle_connection();
            self.features.skip_once = false;
            return;
        }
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
                    self.error_banner = Some(tr("Список обновился. Подключитесь ещё раз.").into())
                } else {
                    // TCP fallback scores are never displayed as end-to-end VPN latency.
                    let measured = self
                        .settings
                        .nodes
                        .iter()
                        .enumerate()
                        .filter(|(_, n)| crate::pinger::udp_only(n))
                        .filter_map(|(i, n)| {
                            self.bench
                                .scores
                                .get(&n.key())?
                                .as_ref()
                                .ok()
                                .map(|v| (i, *v))
                        })
                        .max_by(|a, b| a.1.total_cmp(&b.1))
                        .map(|(i, _)| i);
                    if let Some(i) = best(&self.settings.nodes, |i| results[i].1).or(measured) {
                        self.settings.selected_idx = Some(i);
                        self.save_settings();
                        self.features.skip_once = true;
                        self.toggle_connection();
                        self.features.skip_once = false;
                    } else {
                        self.error_banner =
                            Some(tr("Нет ответа по TCP. Выполните «Пинг через VPN» или выберите сервер вручную.").into())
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
                    self.settings.core_config.custom_bypass_domains.clear();
                    self.syntax_check_result = None;
                    self.features.editor = None;
                    self.features.result.clear();
                    self.features.check = None;
                    self.save_settings();
                    self.features.status = if running {
                        tr("Сохранено. Переподключите VPN.")
                    } else {
                        tr("Правила обновлены")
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
                                tr("срок истёк").into()
                            } else {
                                crate::i18n::message(
                                    "осталось не более {0} дн.",
                                    &[format!("{}", days)],
                                )
                            };
                            alerts.push(crate::i18n::message(
                                "Подписка №{0} · {1}",
                                &[format!("{}", i + 1), format!("{}", note)],
                            ));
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
        if self.features.section == 1 {
            panel(c,16.).show(ui,|ui|{
            ui.set_width(ui.available_width());
            ui.label(title(tr("Автоподключение"),16.));
            ui.label(tr("При запуске программы, пока EROID открыт и разблокирован. Первые запросы могут пройти до подключения."));
            let mut changed=false;
            ui.horizontal(|ui|{
                ui.add(egui::TextEdit::singleline(&mut self.features.trigger).desired_width((ui.available_width()-112.).max(60.)).hint_text("browser.exe"));
                if ui.button(tr("Добавить")).clicked(){
                    if let Some(name)=traffic::exe_name(&self.features.trigger){
                        if !self.settings.options.triggers.contains(&name){
                            self.settings.options.triggers.push(name);changed=true;
                        }
                        self.features.trigger.clear();
                    }else{self.error_banner=Some(tr("Введите имя программы с .exe").into());}
                }
            });
            if ui.button(tr("Из запущенных программ")).clicked(){self.features.processes=traffic::processes();}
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
            if ui.checkbox(&mut self.settings.options.reminders,tr("Напоминать о сроке подписки")).changed(){self.features.reminders=None;self.save_settings();}
            ui.small(tr("В трее за 7, 3 и 1 день и по истечении срока, если провайдер сообщил дату."));
        });
        } else if self.features.section == 2 {
            panel(c, 16.).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(title(tr("Трафик TUN"), 16.));
                ui.small(tr("Интерфейс туннеля, включая исключения. Дни по UTC."));
                let today = now() / 86400;
                for (days, label) in [(1, tr("Сегодня")), (7, tr("7 дней")), (30, tr("30 дней"))]
                {
                    let [a, b] = self
                        .settings
                        .options
                        .counters
                        .iter()
                        .filter(|(d, _)| **d <= today && today - **d < days)
                        .fold([0u64; 2], |[a, b], (_, v)| [a + v[0], b + v[1]]);
                    ui.label(crate::i18n::message(
                        "{0}   ↓ {1}   ↑ {2} МиБ",
                        &[
                            format!("{}", label),
                            format!("{:.2}", a as f64 / 1048576.),
                            format!("{:.2}", b as f64 / 1048576.),
                        ],
                    ));
                }
                if self.features.confirm_reset {
                    ui.label(tr("Сбросить статистику?"));
                    ui.small(tr(
                        "История расхода трафика на этом устройстве будет удалена.",
                    ));
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(tr("Отмена")).clicked() {
                            self.features.confirm_reset = false;
                        }
                        if ui
                            .button(RichText::new(tr("Сбросить")).color(c.danger))
                            .clicked()
                        {
                            self.settings.options.counters.clear();
                            self.features.confirm_reset = false;
                            self.save_settings();
                        }
                    });
                } else if ui.button(tr("Сбросить статистику")).clicked() {
                    self.features.confirm_reset = true;
                }
            });
        }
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
                ui.label(tr("Выбор сервера…"));
                if ui.button(tr("Отмена")).clicked() {
                    f.auto = None
                }
            });
        }
        if self.runner.blocked() || (!running && self.recovery.is_some()) {
            return;
        }
        if let Some(res) = f.location.as_ref().and_then(|r| r.try_recv().ok()) {
            f.ip = res.unwrap_or_else(|| tr("IP недоступен").into());
            f.location = None;
        }
        ui.horizontal_wrapped(|ui| {
            let label = if running {
                tr("IP выхода VPN")
            } else {
                tr("Внешний IP")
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
            ui.small(tr("ipinfo.io · примерный город"));
        });
    }
    pub(super) fn rule_panel(&mut self, ui: &mut egui::Ui, c: &ThemeColors) {
        let f = &mut self.features;
        let core = &self.settings.core_config;
        if core.traffic.mode == TrafficMode::All {
            let draft = f.editor.get_or_insert_with(|| Draft::new(core));
            ui.horizontal(|ui| {
                ui.label(title(tr("Правила"), 17.));
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.small(tr("Первое совпадение"));
                });
            });
            let labels = ["ads.example.org", "geosite:youtube", "geoip:in"];
            let palettes = [c.danger, c.accent, Color32::from_rgb(98, 183, 255)];
            for (rank, i) in draft.order.clone().into_iter().enumerate() {
                ui.push_id(("route-group",i),|ui|{
                    let color=palettes[i];
                    panel(c,12.).stroke(Stroke::new(1.0_f32,if draft.expanded[i]{color}else{c.border})).show(ui,|ui|{
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui|{
                            let n=draft.groups[i].lines().filter(|s|!s.trim().is_empty()).count();
                            let caption=format!("{}  {}   ·   {n}",if draft.expanded[i]{"−"}else{"+"},captions()[i]);
                            if ui.add_sized([(ui.available_width()-48.).max(115.),36.],egui::Button::new(title(caption,15.).color(color)).fill(color.gamma_multiply(0.09))).clicked(){draft.expanded[i]=!draft.expanded[i];}
                            if ui.add_enabled(rank>0 && f.save.is_none(),egui::Button::new("↑")).on_hover_text(tr("Повысить приоритет группы")).clicked(){draft.order.swap(rank,rank-1);draft.sorted=true;f.status.clear();}
                        });
                        if draft.expanded[i]{
                            if ui.add_enabled(f.save.is_none(),egui::TextEdit::multiline(&mut draft.groups[i]).hint_text(labels[i]).desired_rows(3).desired_width(f32::INFINITY)).changed(){f.status.clear();}
                            ui.small(tr("Домен, IP, подсеть, geosite:имя или geoip:код. По одному на строку."));
                        }else if !draft.groups[i].is_empty(){
                            ui.add(egui::Label::new(RichText::new(draft.groups[i].lines().take(3).collect::<Vec<_>>().join("   ·   ")).color(c.text_secondary).size(12.)).truncate());
                        }
                    });
                });
            }
            if !draft.sorted {
                ui.small(tr("Сохранён прежний порядок. Новые записи идут в конец. Стрелка задаёт порядок по группам."));
            }
            ui.small(tr(
                "При сохранении наборы обновляются с GitHub. Остальные адреса идут через VPN.",
            ));
            if f.save.is_some() {
                ui.spinner();
            } else {
                ui.horizontal_wrapped(|ui| {
                    if ui.button(tr("Сохранить правила")).clicked() {
                        match draft.lines(core) {
                            Ok(value) => {
                                let (tx, rx) = channel();
                                f.save = Some(rx);
                                f.status = tr("Загрузка наборов…").into();
                                thread::spawn(move || {
                                    let _ = tx.send(geo::prepare(&value));
                                });
                            }
                            Err(e) => f.status = e,
                        }
                    }
                    if ui.button(tr("Отменить")).clicked() {
                        *draft = Draft::new(core);
                        f.status.clear();
                    }
                });
            }
            if !f.status.is_empty() {
                ui.label(&f.status);
            }
        } else {
            ui.label(tr("Для правил по доменам и IP выберите «Весь трафик»."));
        }
        panel(c, 14.).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title(tr("Проверка маршрута"), 16.));
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut f.site)
                            .hint_text("example.org")
                            .desired_width((ui.available_width() - 120.).max(60.)),
                    )
                    .changed()
                {
                    f.result.clear();
                    f.check = None;
                }
                if ui
                    .add_enabled(f.check.is_none(), egui::Button::new(tr("Проверить")))
                    .clicked()
                {
                    if let Some(name) = traffic::normalize_site(&f.site) {
                        let core = core.clone();
                        let (tx, rx) = channel();
                        f.check = Some(rx);
                        thread::spawn(move || {
                            let _ = tx.send(geo::preview(&core, &name));
                        });
                    } else {
                        f.result = tr("Введите адрес сайта").into()
                    }
                }
            });
            ui.small(tr(
                "Оценка по сохранённым правилам. Для IP используется системный DNS.",
            ));
            if f.check.is_some() {
                ui.spinner();
            } else if !f.result.is_empty() {
                ui.colored_label(c.accent, &f.result);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn draft_preserves_precedence_and_combines_old_exceptions() {
        let mut core = crate::types::CoreConfig::default();
        let text = "direct domain:one.example\nvpn domain:example.org\ndirect domain:two.example";
        core.custom_rules = geo::prepare(text).unwrap();
        core.custom_bypass_domains = "legacy.example".into();
        let mut d = Draft::new(&core);
        assert_eq!(
            d.lines(&core).unwrap(),
            format!("{text}\ndirect domain:legacy.example")
        );
        d.groups[0] = "198.51.100.1\nhttps://ads.example/path".into();
        assert!(d
            .lines(&core)
            .unwrap()
            .ends_with("block ip:198.51.100.1/32\nblock domain:ads.example"));
    }
    #[test]
    fn invalid_site_reports_the_physical_line_inside_its_group() {
        let core = crate::types::CoreConfig::default();
        let mut d = Draft::new(&core);
        d.groups[0] = "one.example\ntwo.example".into();
        d.groups[1] = "\ninvalid site".into();
        assert!(d.lines(&core).unwrap_err().ends_with(" 2"));
        assert_eq!(
            traffic::normalize_site("ADS.EXAMPLE.ORG").unwrap(),
            "ads.example.org"
        );
    }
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
        assert_eq!(best(&nodes, |i| nodes[i].ping), Some(2));
    }
}
