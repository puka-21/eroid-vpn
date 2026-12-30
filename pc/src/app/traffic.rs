use super::*;
use crate::i18n::tr;
use crate::types::Traffic;
use url::{Host, Url};
use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    System::Diagnostics::ToolHelp::*,
};

#[derive(Default)]
pub(super) struct Editor {
    pub(super) active: Option<Traffic>,
    running: Vec<String>,
    query: String,
    domain: String,
    error: Option<&'static str>,
}

pub(super) fn normalize_site(input: &str) -> Option<String> {
    let value = input.trim();
    let value = value
        .strip_prefix("*.")
        .or_else(|| value.strip_prefix('.'))
        .unwrap_or(value);
    if value.contains('\\') || value.chars().any(char::is_whitespace) {
        return None;
    }
    let url = if value.contains("://") {
        Url::parse(value)
    } else {
        Url::parse(&format!("https://{value}"))
    }
    .ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let Host::Domain(name) = url.host()? else {
        return None;
    };
    let name = name.strip_suffix('.').unwrap_or(name);
    if name.len() > 253
        || !name.contains('.')
        || name.split('.').any(|label| {
            !(1..=63).contains(&label.len())
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return None;
    }
    Some(name.to_owned())
}

pub(super) fn exe_name(value: &str) -> Option<String> {
    let path = value.trim().trim_matches('"');
    let name = std::path::Path::new(path)
        .file_name()?
        .to_str()?
        .to_lowercase();
    if name.len() <= 4
        || !name.ends_with(".exe")
        || name == "sing-box.exe"
        || name
            .chars()
            .any(|ch| ch.is_control() || "<>:\"|?*".contains(ch))
    {
        return None;
    }
    Some(name)
}

pub(super) fn processes() -> Vec<String> {
    let mut names = std::collections::BTreeSet::new();
    // A local snapshot contains the executable basename even for processes
    // whose command line or full path we cannot access.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return vec![];
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snapshot, &mut entry);
        while ok != 0 {
            let end = entry
                .szExeFile
                .iter()
                .position(|&v| v == 0)
                .unwrap_or(entry.szExeFile.len());
            if let Some(name) = exe_name(&String::from_utf16_lossy(&entry.szExeFile[..end])) {
                names.insert(name);
            }
            ok = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
    }
    names.into_iter().collect()
}

impl VpnApp {
    pub(super) fn open_traffic(&mut self) {
        self.current_screen = ViewScreen::Traffic;
        self.traffic.error = None;
        self.traffic.query.clear();
        if self.settings.core_config.traffic.mode == TrafficMode::Apps {
            self.traffic.running = processes();
        }
    }

    pub(super) fn render_traffic(&mut self, ui: &mut egui::Ui, c: &ThemeColors, running: bool) {
        let nodes = &self.settings.nodes;
        let traffic = &mut self.settings.core_config.traffic;
        let editor = &mut self.traffic;
        let before = traffic.clone();
        if ui.button(tr("‹  Маршрутизация")).clicked() {
            self.current_screen = ViewScreen::Protection;
        }
        ui.label(title(tr("Приложения и сайты"), 21.));
        panel(c, 16.).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.columns(3, |cols| {
                let narrow = cols[0].available_width() < 150.;
                for (i, (mode, label)) in [
                    (TrafficMode::All, if narrow { tr("Всё") } else { tr("Весь трафик") }),
                    (TrafficMode::Apps, tr("Приложения")),
                    (TrafficMode::Sites, tr("Сайты")),
                ].into_iter().enumerate() {
                    let selected = mode == traffic.mode;
                    let button = egui::Button::new(title(label, if narrow { 12. } else { 15. })
                        .color(if selected { c.accent } else { c.text_primary }))
                        .fill(if selected { c.accent.gamma_multiply(0.12) } else { c.surface_elevated })
                        .stroke(Stroke::new(1.0_f32, if selected { c.accent } else { c.border }));
                    if cols[i].add_sized([cols[i].available_width(),42.],button).clicked() && !selected {
                        traffic.mode = mode;
                        editor.error = None;
                        if mode == TrafficMode::Apps { editor.running = processes(); }
                    }
                }
            });
            if traffic.mode==TrafficMode::Apps {
            ui.checkbox(&mut traffic.exclude,tr("Всё через VPN, кроме выбранных приложений"));
        }
        let hint = match traffic.mode {
            TrafficMode::Apps if traffic.exclude => tr("Отмеченные программы подключатся напрямую. Остальные — через VPN."),
                TrafficMode::All => tr("Работают правила маршрутизации. Выбрать TUN или прокси можно на главной."),
                TrafficMode::Apps => tr("VPN для программ с выбранными именами .exe. Остальные подключатся напрямую."),
                TrafficMode::Sites => tr("VPN для выбранных доменов и их поддоменов. Остальной трафик идёт напрямую. Если браузер скрывает домен, выберите сам браузер в разделе «Приложения»."),
            };
            ui.label(RichText::new(hint).color(c.text_secondary));
            if traffic.mode != TrafficMode::All {
                ui.label(RichText::new(tr("Выборочный VPN использует TUN. Для прокси выберите «Весь трафик».")).size(13.).color(c.text_muted));
            }
            if running && editor.active.as_ref() != Some(traffic) {
                ui.colored_label(c.warning, tr("Для применения изменений переподключите VPN."));
            }
        });
        if traffic.mode != TrafficMode::All {
            panel(c, 16.).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let apps = traffic.mode == TrafficMode::Apps;
                ui.label(title(traffic.summary(), 16.));
                let (values, input, hint) = if apps {
                    (
                        &mut traffic.apps,
                        &mut editor.query,
                        tr("Поиск или имя .exe"),
                    )
                } else {
                    (
                        &mut traffic.sites,
                        &mut editor.domain,
                        tr("Домен или ссылка"),
                    )
                };
                let add = ui
                    .horizontal(|ui| {
                        let field = ui.add(
                            egui::TextEdit::singleline(input)
                                .hint_text(hint)
                                .desired_width((ui.available_width() - 105.).max(60.)),
                        );
                        if field.changed() {
                            editor.error = None;
                        }
                        ui.button(tr("Добавить")).clicked()
                            || (field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    })
                    .inner;
                if add {
                    editor.error = match if apps {
                        exe_name(input)
                    } else {
                        normalize_site(input)
                    } {
                        Some(value) if values.contains(&value) => Some(tr("Уже в списке")),
                        Some(value) => {
                            values.push(value);
                            input.clear();
                            None
                        }
                        None if apps => Some(tr("Укажите имя или путь, например firefox.exe")),
                        None => Some(tr("Укажите домен, например example.com")),
                    };
                }
                if let Some(err) = editor.error {
                    ui.colored_label(c.warning, err);
                } else if values.is_empty() && !(apps && traffic.exclude) {
                    ui.colored_label(c.warning, tr("Чтобы подключиться, заполните список."));
                }
                values.retain(|value| {
                    let keep = ui
                        .horizontal(|ui| {
                            let remove = ui.button(tr("Убрать")).clicked();
                            ui.add(
                                egui::Label::new(RichText::new(value).color(c.accent)).truncate(),
                            )
                            .on_hover_text(value);
                            !remove
                        })
                        .inner;
                    if apps && !traffic.exclude && keep {
                        super::advanced::server_picker(ui, value, nodes, &mut traffic.assigned);
                    }
                    if apps && !keep {
                        traffic.assigned.remove(value);
                    }
                    keep
                });
                if apps {
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.label(title(tr("Запущенные программы"), 15.));
                        if ui.button(tr("Обновить")).clicked() {
                            editor.running = processes();
                        }
                    });
                    let search = input.trim().to_lowercase();
                    let mut found = false;
                    for name in &editor.running {
                        if name.contains(&search) && !values.contains(name) {
                            found = true;
                            if ui.selectable_label(false, format!("+  {name}")).clicked() {
                                values.push(name.clone());
                                input.clear();
                                editor.error = None;
                            }
                        }
                    }
                    if !found {
                        ui.label(tr("Нет совпадений. Можно добавить имя .exe вручную."));
                    }
                }
            });
        }
        if *traffic != before {
            if traffic.mode != TrafficMode::All {
                self.settings.mode = RunMode::Tun;
            }
            self.syntax_check_result = None;
            self.save_settings();
            self.features.result.clear();
            self.features.check = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn site_accepts_links_idn_and_subdomains() {
        assert_eq!(
            normalize_site("https://EXAMPLE.com:8443/a?b=1").as_deref(),
            Some("example.com")
        );
        assert_eq!(
            normalize_site("*.Пример.РФ").as_deref(),
            Some("xn--e1afmkfd.xn--p1ai")
        );
        for bad in [
            "localhost",
            "http://a@b.com",
            "file://example.org",
            "127.0.0.1",
            "bad..com",
            "-bad.ru",
            "bad domain",
        ] {
            assert!(normalize_site(bad).is_none(), "{bad}");
        }
    }
    #[test]
    fn windows_names_are_normalized() {
        assert_eq!(
            exe_name(r#""C:\Program Files\App (1).EXE""#).as_deref(),
            Some("app (1).exe")
        );
        assert!(exe_name("*.exe").is_none());
        assert!(exe_name("sing-box.exe").is_none());
        assert!(exe_name("readme.txt").is_none());
    }
}
