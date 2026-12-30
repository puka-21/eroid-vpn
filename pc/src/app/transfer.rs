use super::*;
use crate::i18n::tr;
use crate::types::Traffic;
use serde::{Deserialize, Serialize};
use std::{fs, io::Read, os::windows::ffi::OsStringExt};
use windows_sys::Win32::UI::{Controls::Dialogs::*, Input::KeyboardAndMouse::GetActiveWindow};

const LIMIT: usize = 1_048_576;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Backup {
    format: String,
    platform: String,
    theme: String,
    routing: String,
    #[serde(default)]
    exclude: bool,
    sites: Vec<String>,
    apps: Vec<String>,
    geo_site: bool,
    geo_ip: bool,
    ad_block: bool,
    bypass: Vec<String>,
    dns: String,
    fingerprint: String,
    links: Vec<String>,
    windows: Option<WindowsOptions>,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WindowsOptions {
    port: u16,
    mode: RunMode,
    stack: String,
    mtu: u32,
    strict_route: bool,
    auto_route: bool,
    minimize_to_tray: bool,
}

fn valid_link(s: &str) -> bool {
    if s.len() <= 16384
        && !s.chars().any(char::is_control)
        && s.split_once("://")
            .is_some_and(|(key, _)| crate::protocols::kind(key).is_some())
    {
        return crate::protocols::link(s).is_some();
    }
    s.len() <= 16384
        && !s.chars().any(char::is_control)
        && !s
            .split('#')
            .next()
            .unwrap_or("")
            .chars()
            .any(char::is_whitespace)
        && (!s.starts_with("https:") || !s.chars().any(char::is_whitespace))
        && url::Url::parse(s).is_ok_and(|u| {
            u.has_host()
                && (u.scheme() != "https" || (u.username().is_empty() && u.password().is_none()))
                && matches!(
                    u.scheme(),
                    "https" | "vless" | "trojan" | "wireguard" | "wg" | "awg"
                )
        })
}

fn theme(name: &str) -> Option<AppTheme> {
    Some(match name {
        "NORDIC" => AppTheme::Nordic,
        "OLED" => AppTheme::Void,
        "CYBERPUNK" => AppTheme::Cyberpunk,
        "EMERALD" => AppTheme::Emerald,
        "GLASS" => AppTheme::Glass,
        "TOKYO" => AppTheme::TokyoNight,
        _ => return None,
    })
}

impl Backup {
    fn from_settings(s: &AppSettings, include: bool) -> Self {
        let c = &s.core_config;
        let t = &c.traffic;
        Self {
            format: "eroid-settings-v1".into(),
            platform: "windows".into(),
            theme: match s.theme {
                AppTheme::Nordic => "NORDIC",
                AppTheme::Void => "OLED",
                AppTheme::Cyberpunk => "CYBERPUNK",
                AppTheme::Emerald => "EMERALD",
                AppTheme::Glass => "GLASS",
                AppTheme::TokyoNight => "TOKYO",
            }
            .into(),
            exclude: c.traffic.exclude,
            routing: match t.mode {
                TrafficMode::All => "ALL",
                TrafficMode::Sites => "SITES",
                TrafficMode::Apps => "APPS",
            }
            .into(),
            sites: t.sites.clone(),
            apps: t.apps.clone(),
            geo_site: false,
            geo_ip: false,
            ad_block: c.enable_adblock,
            bypass: c
                .custom_bypass_domains
                .split(',')
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
                .collect(),
            dns: s.dns.clone(),
            fingerprint: c.utls_fingerprint.clone(),
            links: s
                .subscriptions
                .iter()
                .filter(|v| include && valid_link(&v.url))
                .map(|v| v.url.clone())
                .collect(),
            windows: Some(WindowsOptions {
                port: s.port,
                mode: s.mode,
                stack: c.stack.clone(),
                mtu: c.mtu,
                strict_route: c.strict_route,
                auto_route: c.auto_route,
                minimize_to_tray: s.minimize_to_tray,
            }),
        }
    }
    fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > LIMIT {
            return None;
        }
        let s: Self =
            serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes))
                .ok()?;
        if s.format != "eroid-settings-v1"
            || !matches!(s.platform.as_str(), "windows" | "android")
            || theme(&s.theme).is_none()
            || !matches!(s.routing.as_str(), "SITES" | "APPS" | "ALL")
            || !crate::generator::valid_dns(&s.dns)
            || !matches!(
                s.fingerprint.as_str(),
                "chrome" | "firefox" | "safari" | "ios" | "random"
            )
            || s.links.len() > 256
            || !s.links.iter().all(|s| valid_link(s))
            || [s.sites.len(), s.apps.len(), s.bypass.len()]
                .iter()
                .any(|n| *n > 2048)
            || !s
                .sites
                .iter()
                .all(|v| traffic::normalize_site(v).as_ref() == Some(v))
            || s.bypass
                .iter()
                .any(|v| traffic::normalize_site(v).as_ref() != Some(v))
        {
            return None;
        }
        if s.platform == "windows" {
            let w = s.windows.as_ref()?;
            if !s
                .apps
                .iter()
                .all(|v| traffic::exe_name(v).as_ref() == Some(v))
                || w.port == 0
                || !(1280..=9000).contains(&w.mtu)
                || !matches!(w.stack.as_str(), "system" | "mixed" | "gvisor")
            {
                return None;
            }
        }
        Some(s)
    }
    fn apply(self, s: &mut AppSettings) -> std::ops::Range<usize> {
        s.theme = theme(&self.theme).unwrap_or(s.theme);
        s.dns = self.dns;
        let c = &mut s.core_config;
        // Legacy regional flags no longer change routing.
        c.enable_adblock = self.ad_block;
        c.custom_bypass_domains = self.bypass.join(", ");
        c.utls_fingerprint = self.fingerprint;
        let local = self.platform == "windows";
        if let Some(w) = self.windows.filter(|_| local) {
            s.port = w.port;
            s.mode = w.mode;
            s.minimize_to_tray = w.minimize_to_tray;
            c.stack = w.stack;
            c.mtu = w.mtu;
            c.strict_route = w.strict_route;
            c.auto_route = w.auto_route;
        }
        c.traffic = Traffic {
            mode: match self.routing.as_str() {
                "SITES" => TrafficMode::Sites,
                "APPS" if local => TrafficMode::Apps,
                "APPS" => c.traffic.mode,
                _ => TrafficMode::All,
            },
            apps: if local {
                self.apps
            } else {
                std::mem::take(&mut c.traffic.apps)
            },
            sites: self.sites,
            exclude: if local {
                self.exclude
            } else {
                c.traffic.exclude
            },
            assigned: if local {
                Default::default()
            } else {
                std::mem::take(&mut c.traffic.assigned)
            },
        };
        if c.traffic.mode != TrafficMode::All {
            s.mode = RunMode::Tun;
        }
        s.add_sources(&self.links.join("\n"))
    }
}

fn choose(save: bool, image: bool) -> Result<Option<PathBuf>, String> {
    let mut path = [0u16; 32768];
    if save {
        for (i, v) in "eroid-settings.json".encode_utf16().enumerate() {
            path[i] = v;
        }
    }
    let filters: Vec<_> = if image {
        tr("Изображения\0*.png;*.jpg;*.jpeg;*.bmp\0\0")
    } else {
        tr("Настройки EROID\0*.json\0\0")
    }
    .encode_utf16()
    .collect();
    let ext: Vec<_> = "json\0".encode_utf16().collect();
    unsafe {
        let mut dialog: OPENFILENAMEW = std::mem::zeroed();
        dialog.lStructSize = std::mem::size_of_val(&dialog) as u32;
        dialog.hwndOwner = GetActiveWindow();
        dialog.lpstrFilter = filters.as_ptr();
        dialog.lpstrFile = path.as_mut_ptr();
        dialog.nMaxFile = path.len() as u32;
        dialog.Flags = OFN_NOCHANGEDIR
            | OFN_EXPLORER
            | OFN_PATHMUSTEXIST
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            };
        if save {
            dialog.lpstrDefExt = ext.as_ptr();
        }
        let ok = if save {
            GetSaveFileNameW(&mut dialog)
        } else {
            GetOpenFileNameW(&mut dialog)
        };
        if ok == 0 {
            return if CommDlgExtendedError() == 0 {
                Ok(None)
            } else {
                Err(tr("Не удалось открыть диалог выбора файла.").into())
            };
        }
    }
    let len = path.iter().position(|v| *v == 0).unwrap_or(path.len());
    Ok(Some(std::ffi::OsString::from_wide(&path[..len]).into()))
}

fn qr_file(path: &std::path::Path) -> Result<image::GrayImage, String> {
    let reader = image::ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|_| tr("Ошибка чтения изображения"))?;
    let (w, h) = reader
        .into_dimensions()
        .map_err(|_| tr("Нужен PNG, JPEG или BMP"))?;
    if u64::from(w) * u64::from(h) > 25_000_000 {
        return Err(tr("Слишком большое изображение. Обрежьте его вокруг кода.").into());
    }
    image::open(path)
        .map(qr_luma)
        .map_err(|_| tr("Не удалось открыть изображение").into())
}
fn qr_luma(image: image::DynamicImage) -> image::GrayImage {
    if image.width().max(image.height()) > 2304 {
        image.thumbnail(2304, 2304).into_luma8()
    } else {
        image.into_luma8()
    }
}
fn decode_qr(mut gray: image::GrayImage) -> Result<String, String> {
    for _ in 0..2 {
        let mut img = rqrr::PreparedImage::prepare(gray.clone());
        let mut codes = Vec::new();
        for grid in img.detect_grids() {
            if let Ok((_, s)) = grid.decode() {
                let link = s.trim().to_string();
                if valid_link(&link) && !codes.contains(&link) {
                    codes.push(link);
                }
            }
        }
        if !codes.is_empty() {
            return Ok(codes.join("\n"));
        }
        image::imageops::invert(&mut gray);
    }
    Err(tr("QR-код с поддерживаемой ссылкой не найден").into())
}
fn qr_image(path: Option<PathBuf>) -> Result<String, String> {
    let gray = if let Some(path) = path {
        qr_file(&path)?
    } else {
        let data = arboard::Clipboard::new()
            .and_then(|mut c| c.get_image())
            .map_err(|_| tr("Скопируйте изображение QR-кода в буфер обмена"))?;
        let img = image::RgbaImage::from_raw(
            data.width as u32,
            data.height as u32,
            data.bytes.into_owned(),
        )
        .ok_or(tr("Ошибка чтения изображения"))?;
        qr_luma(image::DynamicImage::ImageRgba8(img))
    };
    decode_qr(gray)
}

#[derive(Default)]
pub(super) struct TransferUi {
    include: bool,
    draft: Option<Backup>,
    message: Option<String>,
    qr: Option<Receiver<Result<String, String>>>,
}
impl VpnApp {
    pub(super) fn read_qr(&mut self, clipboard: bool) {
        if self.transfer.qr.is_some() {
            return;
        }
        let path = if clipboard {
            None
        } else {
            match choose(false, true) {
                Ok(Some(p)) => Some(p),
                Ok(None) => return,
                Err(e) => {
                    self.subs.message = Some(e);
                    return;
                }
            }
        };
        let (tx, rx) = channel();
        self.transfer.qr = Some(rx);
        self.subs.message = Some(tr("Распознавание…").into());
        thread::spawn(move || {
            let _ = tx.send(qr_image(path));
        });
    }
    pub(super) fn poll_qr(&mut self) {
        let Some(rx) = &self.transfer.qr else { return };
        let result = match rx.try_recv() {
            Ok(v) => v,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => Err(tr("Ошибка чтения QR-кода").into()),
        };
        self.transfer.qr = None;
        self.subs.message = Some(match result {
            Ok(links) => {
                for link in links.lines() {
                    if !self.subs.input.lines().any(|v| v.trim() == link) {
                        if !self.subs.input.is_empty() {
                            self.subs.input.push('\n');
                        }
                        self.subs.input.push_str(link);
                    }
                }
                tr("Проверьте ссылку и нажмите «Добавить».").into()
            }
            Err(e) => e,
        });
    }
    fn transfer_file(&mut self, save: bool) -> Result<Option<String>, String> {
        let Some(path) = choose(save, false)? else {
            return Ok(None);
        };
        if save {
            let backup = Backup::from_settings(&self.settings, self.transfer.include);
            let data = serde_json::to_vec_pretty(&backup).map_err(|e| e.to_string())?;
            if Backup::parse(&data).is_none() {
                return Err(tr("Проверьте DNS и правила. Размер файла ограничен 1 МБ.").into());
            }
            fs::write(path, data).map_err(|e| e.to_string())?;
            self.transfer.include = false;
            Ok(Some(crate::i18n::message(
                "Сохранено. Ссылок — {0}",
                &[format!("{}", backup.links.len())],
            )))
        } else {
            let mut bytes = Vec::new();
            fs::File::open(path)
                .and_then(|f| f.take((LIMIT + 1) as u64).read_to_end(&mut bytes))
                .map_err(|e| e.to_string())?;
            self.transfer.draft =
                Some(Backup::parse(&bytes).ok_or(tr("Нужен файл настроек EROID до 1 МБ."))?);
            Ok(None)
        }
    }
    pub(super) fn transfer_panel(&mut self, ui: &mut egui::Ui, c: &ThemeColors) {
        panel(c,18.).show(ui,|ui|{
            ui.set_width(ui.available_width());
            ui.label(title(tr("Перенос настроек"),16.));
            ui.label(RichText::new(tr("Тема, DNS и правила для Windows и Android. Программы и системные параметры переносятся между ПК.")).color(c.text_secondary));
            ui.checkbox(&mut self.transfer.include,tr("Включить ссылки подписок"));
            if self.transfer.include{ui.colored_label(c.warning,tr("Ссылки с ключами сохраняются без шифрования. Сырые конфигурации и кэш серверов не переносятся."));}
            ui.horizontal_wrapped(|ui|{
                for (label,save) in [(tr("Экспорт"),true),(tr("Импорт"),false)]{
                    if ui.add_enabled(!self.subs.busy(),egui::Button::new(label)).clicked(){
                        self.transfer.draft=None;
                        self.transfer.message=self.transfer_file(save).unwrap_or_else(Some);
                    }
                }
            });
            if let Some(d)=&self.transfer.draft{
                ui.label(crate::i18n::message("Сайтов — {0}, ссылок — {1}. Тема, DNS и правила изменятся. Новые ссылки загрузятся после подтверждения. Используйте только доверенные файлы.",&[format!("{}", d.sites.len()), format!("{}", d.links.len())]));
                ui.horizontal_wrapped(|ui|{
                    if ui.add_enabled(!self.subs.busy(),egui::Button::new(tr("Применить"))).clicked(){
                        let added=self.transfer.draft.take().unwrap().apply(&mut self.settings);
                        self.desktop.sync_minimize(self.settings.minimize_to_tray);
                        self.save_settings();
                        self.syntax_check_result=None;
                        apply_theme_to_ctx(ui.ctx(),self.settings.theme);
                        self.transfer.message=Some(crate::i18n::message("Готово. Новых подписок — {0}. Изменения применятся при следующем подключении.",&[format!("{}", added.len())]));
                        self.load_sources(added);
                    }
                    if ui.button(tr("Отмена")).clicked(){self.transfer.draft=None;}
                });
            }
            if let Some(msg)=&self.transfer.message{ui.colored_label(c.text_secondary,msg);}
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backup_is_private_by_default_and_merges_links() {
        let mut source = AppSettings::default();
        source.add_sources("https://example.org/test-secret");
        source.subscriptions[0].hwid = "private-identity".into();
        source.theme = AppTheme::TokyoNight;
        let private = serde_json::to_string(&Backup::from_settings(&source, false)).unwrap();
        assert!(!private.contains("private-identity") && !private.contains("test-secret"));
        let data = serde_json::to_vec(&Backup::from_settings(&source, true)).unwrap();
        let mut dest = AppSettings::default();
        dest.add_sources("https://example.com/other");
        assert_eq!(Backup::parse(&data).unwrap().apply(&mut dest).len(), 1);
        assert_eq!(Backup::parse(&data).unwrap().apply(&mut dest).len(), 0);
        assert_eq!(dest.subscriptions.len(), 2);
        assert_eq!(dest.theme, AppTheme::TokyoNight);
        assert!(dest.subscriptions[1].hwid.is_empty());
    }
    #[test]
    fn rejects_invalid_links_and_preserves_device_rules() {
        let mut dest = AppSettings::default();
        dest.core_config.traffic.apps.push("firefox.exe".into());
        let mut source = Backup::from_settings(&dest, false);
        source.platform = "android".into();
        source.windows = None;
        source.apps = vec!["org.sample.app".into()];
        source.sites = vec!["example.org".into()];
        source.routing = "SITES".into();
        Backup::parse(&serde_json::to_vec(&source).unwrap())
            .unwrap()
            .apply(&mut dest);
        assert_eq!(dest.core_config.traffic.apps, ["firefox.exe"]);
        assert_eq!(dest.core_config.traffic.mode, TrafficMode::Sites);
        source.links.push("file:///local".into());
        assert!(Backup::parse(&serde_json::to_vec(&source).unwrap()).is_none());
        assert!(Backup::parse(b"{}").is_none());
    }
    #[test]
    fn qr_input_is_validated() {
        assert!(!valid_link("file:///test"));
        assert!(valid_link("https://example.org/link"));
        assert!(decode_qr(image::GrayImage::new(240, 240)).is_err());
    }
}
