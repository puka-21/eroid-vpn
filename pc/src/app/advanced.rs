use super::*;
use crate::types::{Node, Pin};
use ring::{
    pbkdf2,
    rand::{SecureRandom, SystemRandom},
};
use std::collections::BTreeMap;
use std::num::NonZeroU32;

const COST: NonZeroU32 = NonZeroU32::new(600000).unwrap();
fn timestamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
impl Pin {
    fn new(value: &str) -> Option<Self> {
        if value.len() != 6 || !value.bytes().all(|v| v.is_ascii_digit()) {
            return None;
        }
        let mut pin = Self {
            salt: [0; 16],
            hash: [0; 32],
            failures: 0,
            retry_after: 0,
        };
        SystemRandom::new().fill(&mut pin.salt).ok()?;
        pbkdf2::derive(
            pbkdf2::PBKDF2_HMAC_SHA256,
            COST,
            &pin.salt,
            value.as_bytes(),
            &mut pin.hash,
        );
        Some(pin)
    }
    fn check(&mut self, value: &str) -> bool {
        if self.retry_after > timestamp() {
            return false;
        }
        let ok = pbkdf2::verify(
            pbkdf2::PBKDF2_HMAC_SHA256,
            COST,
            &self.salt,
            value.as_bytes(),
            &self.hash,
        )
        .is_ok();
        if ok {
            self.failures = 0;
            self.retry_after = 0
        } else {
            self.failures = self.failures.saturating_add(1);
            if self.failures >= 5 {
                self.retry_after = timestamp() + 30;
            }
        }
        ok
    }
}
#[derive(Default)]
pub(super) struct Advanced {
    pub locked: bool,
    pin: String,
    confirm: String,
    message: String,
    diagnostic: String,
    report: Option<Receiver<String>>,
    pub updates: super::updates::Updater,
}
pub(super) fn pick(
    ui: &mut egui::Ui,
    id: &str,
    nodes: &[Node],
    value: &mut String,
    label: &str,
) -> bool {
    let old = value.clone();
    let chosen = if value.is_empty() {
        label.into()
    } else {
        nodes
            .iter()
            .find(|n| n.key() == *value)
            .map(|n| display_name(&n.name))
            .unwrap_or_else(|| "Сервер удалён — выберите другой".into())
    };
    egui::ComboBox::from_id_source(id)
        .width(ui.available_width())
        .selected_text(chosen)
        .show_ui(ui, |ui| {
            ui.selectable_value(value, String::new(), label);
            for (i, n) in nodes.iter().enumerate() {
                ui.selectable_value(
                    value,
                    n.key(),
                    format!("{} · {}", i + 1, display_name(&n.name)),
                );
            }
        });
    *value != old
}
pub(super) fn server_picker(
    ui: &mut egui::Ui,
    id: &str,
    nodes: &[Node],
    map: &mut BTreeMap<String, String>,
) {
    let mut value = map.get(id).cloned().unwrap_or_default();
    if pick(ui, id, nodes, &mut value, "Основной сервер") {
        if value.is_empty() {
            map.remove(id);
        } else {
            map.insert(id.to_owned(), value);
        }
    }
}
fn field(ui: &mut egui::Ui, s: &mut String, hint: &str) -> egui::Response {
    let r = ui.add(
        egui::TextEdit::singleline(s)
            .password(true)
            .hint_text(hint)
            .char_limit(6),
    );
    s.retain(|c| c.is_ascii_digit());
    r
}
impl VpnApp {
    pub(super) fn lock(&mut self) {
        if self.settings.options.lock.is_some() && !self.advanced.locked {
            self.advanced.locked = true;
            self.advanced.pin.clear();
            self.advanced.confirm.clear();
            self.advanced.message.clear();
        }
    }
    pub(super) fn unlock_screen(&mut self, ctx: &egui::Context) {
        let c = self.colors();
        egui::CentralPanel::default()
            .frame(Frame::none().fill(c.bg))
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.22);
                    ui.label(title("eroid.", 30.).color(c.accent));
                    ui.label("Введите PIN для доступа к клиенту");
                    let input = field(ui, &mut self.advanced.pin, "6 цифр");
                    input.request_focus();
                    let wait = self
                        .settings
                        .options
                        .lock
                        .as_ref()
                        .map_or(0, |p| p.retry_after.saturating_sub(timestamp()));
                    if wait > 0 {
                        ui.label(format!("Повтор через {wait} с"));
                    } else if ui.button("Разблокировать").clicked()
                        || ui.input(|i| i.key_pressed(egui::Key::Enter))
                    {
                        let ok = self
                            .settings
                            .options
                            .lock
                            .as_mut()
                            .is_some_and(|p| p.check(&self.advanced.pin));
                        self.advanced.pin.clear();
                        self.advanced.locked = !ok;
                        self.advanced.message = if ok {
                            String::new()
                        } else {
                            "Неверный PIN".into()
                        };
                        self.save_settings();
                    }
                    ui.colored_label(c.warning, &self.advanced.message);
                });
            });
    }
    pub(super) fn extras(&mut self, ui: &mut egui::Ui, c: &ThemeColors) {
        let idle = !self.runner.is_running()
            && !self.runner.blocked()
            && self.recovery.is_none()
            && !self.bench.busy();
        let mut save = false;
        if self.features.section == 1 {
            panel(c,16.).show(ui,|ui|{
            ui.set_width(ui.available_width());ui.label(title("Соединение",16.));
            save|=ui.checkbox(&mut self.settings.options.reconnect,"Автопереподключение").changed();
            ui.label("Резервный сервер");
            save|=pick(ui,"backup",&self.settings.nodes,&mut self.settings.options.fallback,"Не использовать");
            ui.label("При включении любой опции проверяем туннель через Cloudflare (при сбое — GitHub) каждые 30 с. После двух ошибок — переподключение. Изменения действуют со следующего сеанса.");
            if let Some(report)=self.advanced.report.as_ref().and_then(|r|r.try_recv().ok()){
                self.advanced.diagnostic=report;self.advanced.report=None;
            }
            ui.small("При подключении проверяем TCP и UDP по ответу DNS 1.1.1.1 на example.com, TLS — по HTTPS через VPN.");
            if ui.add_enabled(self.advanced.report.is_none(),egui::Button::new("Диагностика подключения")).clicked(){
                let cfg=self.current_generated_config();
                let probe=if self.runner.is_running(){self.features.probe.clone()}else{None};
                let active_port=self.runner.current_port();
                let port=self.settings.port;
                let (tx,rx)=channel();
                self.advanced.report=Some(rx);
                self.advanced.diagnostic="Проверка…".to_owned();
                thread::spawn(move||{
                    let test=match cfg{
                        None=>"Проверьте выбранный сервер, DNS и назначения программ".to_owned(),
                        Some(cfg)=>match crate::runner::check(&cfg){Ok(())=>"Конфигурация принята".to_owned(),Err(e)=>e}
                    };
                    let net=if crate::runner::probe::network().is_empty(){"Нет основного IPv4-маршрута"}else{"Сетевой маршрут найден"};
                    let port=if let Some(p)=active_port{format!("Порт сеанса · {p}")}else if std::net::TcpListener::bind(("127.0.0.1",port)).is_ok(){"Порт свободен".into()}else{"При запуске будет выбран свободный порт".into()};
                    let checks=probe.map_or_else(||"Для проверки TCP, UDP, DNS и TLS подключитесь к серверу.".to_string(),|p|crate::runner::probe_net::diagnose(&p));
                    let _=tx.send(format!("{net}\n{test}\n{port}\n{checks}"));
                });
            }
            if !self.advanced.diagnostic.is_empty(){ui.label(&self.advanced.diagnostic);}
        });
        } else if self.features.section == 0 {
            panel(c, 16.).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(title("Оформление", 16.));
                ui.label("Цвет акцента");
                ui.horizontal_wrapped(|ui| {
                    for value in [
                        0u32, 0xb2ff66, 0x45dffc, 0xffac63, 0xc799ff, 0xff7299, 0xffffff,
                    ] {
                        let [_, r, g, b] = value.to_be_bytes();
                        if value == 0 {
                            save |= ui
                                .selectable_value(&mut self.settings.options.accent, 0, "По теме")
                                .changed();
                            continue;
                        }
                        let color = Color32::from_rgb(r, g, b);
                        if ui
                            .add_sized(
                                [25., 26.],
                                egui::Button::new(if self.settings.options.accent == value {
                                    "•"
                                } else {
                                    ""
                                })
                                .fill(color),
                            )
                            .clicked()
                        {
                            self.settings.options.accent = value;
                            save = true;
                        }
                    }
                });
                if ui
                    .checkbox(&mut self.settings.options.compact, "Компактное окно")
                    .changed()
                {
                    save = true;
                    self.current_screen = ViewScreen::Main;
                    let compact = self.settings.options.compact;
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::InnerSize(if compact {
                            Vec2::new(334., 380.)
                        } else {
                            Vec2::new(400., 784.)
                        }));
                }
            });
        } else {
            panel(c, 16.).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(title("Доступ к приложению", 16.));
                let enabled = self.settings.options.lock.is_some();
                if enabled {
                    if ui.button("Заблокировать сейчас").clicked() {
                        self.lock();
                    }
                    ui.label("При запуске и сворачивании потребуется PIN.");
                }
                field(
                    ui,
                    &mut self.advanced.pin,
                    if enabled {
                        "Текущий PIN"
                    } else {
                        "Новый PIN · 6 цифр"
                    },
                );
                if !enabled {
                    field(ui, &mut self.advanced.confirm, "Повторите PIN");
                }
                if ui
                    .button(if enabled {
                        "Убрать PIN"
                    } else {
                        "Установить PIN"
                    })
                    .clicked()
                {
                    let valid = if let Some(lock) = &mut self.settings.options.lock {
                        let ok = lock.check(&self.advanced.pin);
                        save = true;
                        if ok {
                            self.settings.options.lock = None;
                        }
                        ok
                    } else if self.advanced.pin == self.advanced.confirm {
                        self.settings.options.lock = Pin::new(&self.advanced.pin);
                        self.settings.options.lock.is_some()
                    } else {
                        false
                    };
                    save |= valid;
                    self.advanced.pin.clear();
                    self.advanced.confirm.clear();
                    self.advanced.message = if valid {
                        "Настройки доступа изменены"
                    } else {
                        "Проверьте PIN или подождите 30 с после 5 ошибок"
                    }
                    .into();
                }
                ui.label(&self.advanced.message);
            });
        }
        if self.features.section == 0 {
            panel(c, 16.).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(title(
                    concat!("Обновления · ", env!("CARGO_PKG_VERSION")),
                    16.,
                ));
                save |= ui
                    .checkbox(
                        &mut self.settings.options.updates,
                        "Автозагрузка с GitHub при запуске",
                    )
                    .changed();
                ui.label("Проверяем подпись и SHA-256. Установка после подтверждения.");
                self.advanced.updates.ui(ui, idle);
            });
        }
        if save {
            self.save_settings();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pin_is_salted_and_verified() {
        assert!(Pin::new("42").is_none());
        let mut p = Pin::new("983471").unwrap();
        assert!(!p.check("123456"));
        assert!(p.check("983471"));
    }
}
