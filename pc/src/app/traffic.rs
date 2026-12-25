use super::*;
use crate::types::Traffic;
use url::{Host, Url};

#[derive(Default)]
pub(super) struct Editor {
    pub(super) active: Option<Traffic>,
    running: Vec<String>,
    query: String,
    domain: String,
    error: Option<&'static str>,
}

fn normalize_site(input: &str) -> Option<String> {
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

fn exe_name(value: &str) -> Option<String> {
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

fn processes() -> Vec<String> {
    let mut names = std::collections::BTreeSet::new();
    for (_, file) in crate::runner::process_snapshot() {
        if let Some(name) = exe_name(&file) {
            names.insert(name);
        }
    }
    names.into_iter().collect()
}

fn open_site(host: &str, port: u16) -> Result<(), String> {
    let host = normalize_site(host).ok_or("Проверьте домен сайта.")?;
    let browser = ["ProgramFiles", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(std::env::var_os)
        .flat_map(|base| {
            [
                r"Microsoft\Edge\Application\msedge.exe",
                r"Google\Chrome\Application\chrome.exe",
            ]
            .map(|file| PathBuf::from(&base).join(file))
        })
        .find(|path| path.is_file())
        .ok_or("Для отдельного окна требуется Microsoft Edge или Google Chrome.")?;
    // Separate profile prevents an existing browser instance from discarding our proxy flags.
    let profile = crate::embed::get_app_dir().join(format!("browser-{port}"));
    std::process::Command::new(browser)
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(format!("--proxy-server=http://127.0.0.1:{port}"))
        .args([
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-quic",
            "--disable-background-networking",
            "--force-webrtc-ip-handling-policy=disable_non_proxied_udp",
            "--new-window",
        ])
        .arg(format!("https://{host}/"))
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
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
        let traffic = &mut self.settings.core_config.traffic;
        let editor = &mut self.traffic;
        let before = traffic.clone();
        let mut launch = None;
        ui.label(title("Что идёт через VPN", 21.));
        panel(c, 16.).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.columns(3, |cols| {
                let narrow = cols[0].available_width() < 150.;
                for (i, (mode, label)) in [
                    (TrafficMode::All, if narrow { "Всё" } else { "Весь трафик" }),
                    (TrafficMode::Apps, "Приложения"),
                    (TrafficMode::Sites, "Сайты"),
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
            let hint = match traffic.mode {
                TrafficMode::All => "Обычный режим с учётом ваших исключений. На главном экране можно выбрать TUN или прокси.",
                TrafficMode::Apps => "VPN для программ с выбранными именами .exe. Остальные подключатся напрямую.",
                TrafficMode::Sites => "Нажмите «Открыть через VPN», чтобы видео и другие ресурсы с любых доменов тоже шли через VPN. В обычном браузере правило охватывает только указанные сайты и поддомены.",
            };
            ui.label(RichText::new(hint).color(c.text_secondary));
            if traffic.mode != TrafficMode::All {
                ui.label(RichText::new("Выборочный VPN использует TUN. Для прокси выберите «Весь трафик».").size(13.).color(c.text_muted));
            }
            if running && editor.active.as_ref() != Some(traffic) {
                ui.colored_label(c.warning, "Для применения изменений переподключите VPN.");
            }
        });
        if traffic.mode != TrafficMode::All {
            panel(c, 16.).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let apps = traffic.mode == TrafficMode::Apps;
                ui.label(title(traffic.summary(), 16.));
                let (values, input, hint) = if apps {
                    (&mut traffic.apps, &mut editor.query, "Поиск или имя .exe")
                } else {
                    (&mut traffic.sites, &mut editor.domain, "Домен или ссылка")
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
                        ui.button("Добавить").clicked()
                            || (field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    })
                    .inner;
                if add {
                    editor.error = match if apps {
                        exe_name(input)
                    } else {
                        normalize_site(input)
                    } {
                        Some(value) if values.contains(&value) => Some("Уже в списке"),
                        Some(value) => {
                            values.push(value);
                            input.clear();
                            None
                        }
                        None if apps => Some("Укажите имя или путь, например firefox.exe"),
                        None => Some("Укажите домен, например example.com"),
                    };
                }
                if let Some(err) = editor.error {
                    ui.colored_label(c.warning, err);
                } else if values.is_empty() {
                    ui.colored_label(c.warning, "Чтобы подключиться, заполните список.");
                }
                values.retain(|value| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(value).color(c.accent));
                        if !apps && ui.button("Открыть через VPN").clicked() {
                            launch = Some(value.clone());
                        }
                        !ui.button("Убрать").clicked()
                    })
                    .inner
                });
                if apps {
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.label(title("Запущенные программы", 15.));
                        if ui.button("Обновить").clicked() {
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
                        ui.label("Нет совпадений. Можно добавить имя .exe вручную.");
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
        }
        if let Some(host) = launch {
            if running && self.traffic.active.as_ref().map(|t| t.mode) != Some(TrafficMode::Sites) {
                self.error_banner = Some("Переподключите VPN в режиме «Сайты».".into());
                return;
            }
            if !running {
                self.toggle_connection();
            }
            if let Some(port) = self.runner.active_port() {
                if let Err(error) = open_site(&host, port) {
                    self.error_banner = Some(error);
                }
            }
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
