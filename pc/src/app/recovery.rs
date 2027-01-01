use super::*;
use crate::i18n::tr;
use crate::{
    runner::probe::{self, Probe},
    types::Node,
};
use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

struct Plan {
    key: String,
    name: String,
    config: serde_json::Value,
}

pub(super) struct Recovery {
    plans: Vec<Plan>,
    index: usize,
    mode: RunMode,
    port: u16,
    guard: bool,
    pub(super) probe: Probe,
    traffic: crate::types::Traffic,
    next: Instant,
    network_at: Instant,
    network: Vec<(u64, u32)>,
    pending: Option<Receiver<bool>>,
    misses: u8,
    retries: u8,
    restart: bool,
}
impl Recovery {
    pub fn prepare(
        s: &AppSettings,
        n: &Node,
        cfg: &mut serde_json::Value,
        guard: bool,
    ) -> Result<Option<Self>, String> {
        let backup = if s.options.fallback.is_empty() {
            None
        } else {
            s.nodes
                .iter()
                .find(|it| it.key() == s.options.fallback && it.key() != n.key())
        };
        if !s.options.reconnect && backup.is_none() {
            return Ok(None);
        }
        let probe = Probe::new()?;
        probe.attach(cfg, false);
        let mut plans = vec![Plan {
            key: n.key(),
            name: display_name(&n.name),
            config: cfg.clone(),
        }];
        if let Some(other) = backup {
            let mut config = crate::generator::routed(s, other)?;
            probe.attach(&mut config, false);
            plans.push(Plan {
                key: other.key(),
                name: display_name(&other.name),
                config,
            });
        }
        let now = Instant::now();
        Ok(Some(Self {
            plans,
            index: 0,
            mode: s.mode,
            port: s.port,
            guard,
            probe,
            traffic: s.core_config.traffic.clone(),
            network_at: now,
            network: probe::network(),
            next: now + Duration::from_secs(3),
            pending: None,
            misses: 0,
            retries: 0,
            restart: false,
        }))
    }
    pub fn backup(&self) -> bool {
        self.index != 0
    }
    pub fn recovering(&self) -> bool {
        self.restart
    }
    fn retry(&mut self, now: Instant, switch: bool) {
        if switch {
            self.index = (self.index + 1) % self.plans.len();
        }
        self.pending = None;
        self.misses = 0;
        self.restart = true;
        self.next = now + Duration::from_secs(1 << self.retries.min(5));
        self.retries = self.retries.saturating_add(1);
    }
}

impl VpnApp {
    pub(super) fn maintain(&mut self, failed: bool) {
        let Some(rec) = self.recovery.as_mut() else {
            return;
        };
        let now = Instant::now();
        if failed {
            rec.retry(now, true);
            self.error_banner = Some(
                if self.runner.blocked() {
                    tr("Ядро остановлено. Блокировка активна, повторяем подключение.")
                } else {
                    tr("Ядро остановлено. До восстановления VPN возможен прямой доступ.")
                }
                .into(),
            );
        }
        if now >= rec.network_at {
            rec.network_at = now + Duration::from_secs(3);
            let network = probe::network();
            if rec.network != network {
                rec.network = network;
                rec.pending = None;
                rec.misses = 0;
                rec.next = now + Duration::from_secs(1);
                if !rec.network.is_empty() {
                    let _ = self
                        .log_tx
                        .send(tr("Сеть изменилась. Проверяем туннель").into());
                    // sing-box auto_detect_interface migrates sockets. Test before restarting.
                }
            }
        }
        if rec.network.is_empty() && !rec.restart {
            return;
        }
        if let Some(rx) = &rec.pending {
            let Ok(ok) = rx.try_recv() else { return };
            rec.pending = None;
            if ok {
                rec.misses = 0;
                rec.retries = 0;
                rec.next = now + Duration::from_secs(30);
            } else {
                rec.misses += 1;
                rec.next = now + Duration::from_secs(4);
                let _ = self.log_tx.send(crate::i18n::message(
                    "Туннель не отвечает на проверку ({0}/2)",
                    &[format!("{}", rec.misses)],
                ));
                if rec.misses >= 2 {
                    rec.retry(now, true);
                }
            }
        }
        if now < rec.next {
            return;
        }
        if rec.restart {
            let plan = &mut rec.plans[rec.index];
            // Recreate check-in for every attempt. A stale port can be taken
            // while the network is down or the previous process is exiting.
            let fresh = match Probe::new().and_then(|probe| {
                probe.renew(&mut plan.config)?;
                Ok(probe)
            }) {
                Ok(p) => p,
                Err(e) => {
                    self.error_banner = Some(e);
                    rec.retry(now, false);
                    return;
                }
            };
            match self.runner.start(
                &plan.config,
                rec.mode,
                rec.port,
                rec.guard,
                self.log_tx.clone(),
            ) {
                Ok(()) => {
                    self.session
                        .begin(rec.mode, plan.name.clone(), plan.key.clone());
                    self.features.probe = Some(fresh.clone());
                    rec.probe = fresh;
                    self.traffic.active = Some(rec.traffic.clone());
                    self.error_banner = None;
                    let _ = self.log_tx.send(
                        if rec.backup() {
                            tr("Включён резервный сервер")
                        } else {
                            tr("Подключение восстановлено")
                        }
                        .into(),
                    );
                    rec.restart = false;
                    rec.next = now + Duration::from_secs(4);
                }
                Err(e) => {
                    self.error_banner = Some(crate::i18n::message(
                        "{0}. Повторяем подключение.",
                        &[format!("{}", e)],
                    ));
                    rec.retry(now, true);
                }
            }
        } else {
            let (tx, rx) = channel();
            rec.pending = Some(rx);
            let probe = rec.probe.clone();
            thread::spawn(move || {
                let _ = tx.send(probe.healthy());
            });
        }
    }
}

#[derive(Default)]
pub(super) struct Bench {
    rx: Option<Receiver<(String, Result<f64, String>)>>,
    cancel: Arc<AtomicBool>,
    pub(super) scores: HashMap<String, Result<f64, String>>,
    done: usize,
    total: usize,
    all: bool,
}
impl Drop for Bench {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
impl Bench {
    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }
    pub fn poll(&mut self) {
        if let Some(rx) = &self.rx {
            loop {
                match rx.try_recv() {
                    Ok((key, value)) => {
                        self.scores.insert(key, value);
                        self.done += 1;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        self.rx = None;
                        break;
                    }
                    Err(_) => break,
                }
            }
        }
    }
    pub fn ui(&mut self, ui: &mut egui::Ui, s: &AppSettings, idle: bool, c: &ThemeColors) {
        let Some(node) = s.nodes.get(s.selected_idx.unwrap_or(0)) else {
            return;
        };
        ui.collapsing(tr("Скорость через VPN"),|ui|{
            ui.label(tr("Тест загрузки через выбранный сервер. 4 МиБ с Cloudflare или GitHub на сервер. Перед замером отключите VPN."));
            if self.busy(){
                ui.label(crate::i18n::message("Проверено {0} из {1}",&[format!("{}", self.done), format!("{}", self.total)]));
                if ui.button(tr("Остановить после замера")).clicked(){self.cancel.store(true,Ordering::Relaxed);}
            }else{
                ui.checkbox(&mut self.all,crate::i18n::message("Все серверы · {0} МиБ",&[format!("{}", 4*s.nodes.len())]));
                if ui.add_enabled(idle,egui::Button::new(if self.all{tr("Проверить все")}else{tr("Проверить выбранный")})).clicked(){
                    let nodes=if self.all{s.nodes.clone()}else{vec![node.clone()]};
                    self.done=0;self.total=nodes.len();
                    let (tx,rx)=channel();self.rx=Some(rx);
                    self.cancel=Default::default();
                    let cancel=self.cancel.clone();let dns=s.dns.clone();
                    let batch = probe::Batch::default();
                    thread::spawn(move||for node in nodes{
                        if cancel.load(Ordering::Relaxed){break;}
                        if tx.send((node.key(),batch.measure(&node,&dns))).is_err(){break;}
                    });
                }
            }
            if !self.scores.is_empty(){
                egui::ScrollArea::vertical().id_source("bench-results").max_height(155.).show(ui,|ui|{
                    for item in &s.nodes {
                        if let Some(value)=self.scores.get(&item.key()){
                            let (tint,rate)=match value{Ok(v)=>(c.accent,crate::i18n::message("{0} Мбит/с",&[format!("{:.1}", v)])),Err(e)=>(c.warning,e.clone())};
                            ui.colored_label(tint,format!("{} · {rate}",display_name(&item.name)));
                        }
                    }
                });
            }
        });
    }
}
