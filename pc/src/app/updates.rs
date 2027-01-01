use super::*;
use crate::i18n::tr;
use crate::types::hex_digest;
use std::io::{Read, Write};
use windows_sys::Win32::Security::Cryptography::*;

const RELEASES: &str = "https://github.com/puka-21/eroid-vpn/releases";
const PIN: &str = "42e232642b036dbdbb13caeef207e882441f7c3fb9c843ae409834db9f3405a1";
fn verify(body: &[u8], signature: &[u8]) -> bool {
    unsafe {
        let mut p: CRYPT_VERIFY_MESSAGE_PARA = std::mem::zeroed();
        p.cbSize = std::mem::size_of_val(&p) as u32;
        p.dwMsgAndCertEncodingType = X509_ASN_ENCODING | PKCS_7_ASN_ENCODING;
        let mut cert = std::ptr::null_mut();
        if CryptVerifyDetachedMessageSignature(
            &p,
            0,
            signature.as_ptr(),
            signature.len() as u32,
            1,
            &body.as_ptr(),
            &(body.len() as u32),
            &mut cert,
        ) == 0
            || cert.is_null()
        {
            return false;
        }
        let hash = hex_digest(std::slice::from_raw_parts(
            (*cert).pbCertEncoded,
            (*cert).cbCertEncoded as usize,
        ));
        CertFreeCertificateContext(cert);
        hash == PIN
    }
}
fn fetch(path: &str, limit: u64) -> Result<Vec<u8>, String> {
    let agent = ureq::AgentBuilder::new()
        .https_only(true)
        .redirects(5)
        .timeout(std::time::Duration::from_secs(240))
        .build();
    let mut bytes = vec![];
    let resp = agent
        .get(&format!("{RELEASES}/{path}"))
        .call()
        .map_err(|_| tr("Нет ответа от GitHub"))?;
    if resp.status() != 200 {
        return Err(tr("Ошибка загрузки с GitHub").into());
    }
    resp.into_reader()
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| tr("Загрузка прервалась"))?;
    if bytes.len() as u64 > limit {
        return Err(tr("Слишком большой файл").into());
    }
    Ok(bytes)
}
fn version(v: &str) -> Result<[u32; 3], String> {
    let values = v
        .split('.')
        .map(|s| s.parse::<u32>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| tr("Неверная версия"))?;
    let result: [u32; 3] = values.try_into().map_err(|_| tr("Неверная версия"))?;
    if v != format!("{}.{}.{}", result[0], result[1], result[2]) {
        return Err(tr("Неверная версия").into());
    }
    Ok(result)
}
fn stable_version(info: &serde_json::Value) -> Result<&str, String> {
    let v = info["version"].as_str().ok_or(tr("Нет версии"))?;
    let numbers = version(v)?;
    let channel_ok = match info.get("channel") {
        None => numbers <= [1, 8, 1], // Signed legacy manifests.
        Some(c) => c == "stable",
    };
    if !channel_ok
        || numbers.iter().any(|&n| n > 99999)
        || info["tag"] != format!("v{v}")
        || info["repository"] != "https://github.com/puka-21/eroid-vpn"
        || !info["commit"].as_str().is_some_and(|s| {
            s.len() == 40
                && s.bytes()
                    .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        })
    {
        return Err(tr("Неверная версия").into());
    }
    Ok(v)
}
struct Package {
    version: String,
    bytes: Vec<u8>,
}
fn check() -> Result<Option<Package>, String> {
    let bytes = fetch("latest/download/BUILD-INFO.json", 65536)?;
    let sig = fetch("latest/download/BUILD-INFO.p7s", 65536)?;
    if !verify(&bytes, &sig) {
        return Err(tr("Подпись сведений о сборке не прошла проверку").into());
    }
    let info: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|_| tr("Ошибка чтения сборки"))?;
    let v = stable_version(&info)?;
    if version(v)? <= version(env!("CARGO_PKG_VERSION"))? {
        return Ok(None);
    }
    let name = format!("EROID-VPN-{v}.exe");
    let file = fetch(&format!("download/v{v}/{name}"), 160 * 1024 * 1024)?;
    if info["sha256"][&name] != hex_digest(&file) {
        return Err(tr("Файл не совпадает с подписанной суммой SHA-256").into());
    }
    Ok(Some(Package {
        version: v.to_owned(),
        bytes: file,
    }))
}
fn install(bytes: &[u8]) -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    let dir = exe.parent().ok_or(std::io::ErrorKind::NotFound)?;
    let mut next = tempfile::Builder::new().suffix(".exe").tempfile_in(dir)?;
    next.write_all(bytes)?;
    next.as_file().sync_all()?;
    let old = tempfile::Builder::new()
        .prefix("eroid-previous-")
        .suffix(".bak")
        .tempfile_in(dir)?
        .into_temp_path();
    std::fs::rename(&exe, &old)?;
    let res = (|| -> std::io::Result<()> {
        next.persist_noclobber(&exe).map_err(|e| e.error)?;
        std::process::Command::new(&exe).spawn()?;
        Ok(())
    })();
    if res.is_err() && std::fs::rename(&old, &exe).is_err() {
        let _ = old.keep();
    }
    res
}
#[derive(Default)]
pub(super) struct Updater {
    rx: Option<Receiver<Result<Option<Package>, String>>>,
    ready: Option<Package>,
    message: String,
    started: bool,
}
impl Updater {
    fn start(&mut self) {
        if self.rx.is_some() {
            return;
        }
        self.started = true;
        self.message = tr("Проверяем GitHub…").into();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        thread::spawn(move || {
            let _ = tx.send(check());
        });
    }
    pub fn tick(&mut self, auto: bool) -> bool {
        if auto && !self.started {
            self.start();
        }
        if let Some(Ok(result)) = self.rx.as_ref().map(|r| r.try_recv()) {
            self.rx = None;
            self.message = match result {
                Ok(Some(item)) => {
                    self.message = crate::i18n::message(
                        "Версия {0} проверена и готова к установке",
                        &[format!("{}", item.version)],
                    );
                    self.ready = Some(item);
                    return true;
                }
                Ok(None) => tr("Установлена актуальная версия").into(),
                Err(e) => e,
            };
        }
        false
    }
    pub fn ui(&mut self, ui: &mut egui::Ui, idle: bool) {
        ui.label(&self.message);
        if let Some(package) = &self.ready {
            if ui
                .add_enabled(idle, egui::Button::new(tr("Установить и перезапустить")))
                .clicked()
            {
                if install(&package.bytes).is_ok() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                } else {
                    self.message = tr("Не удалось заменить файл. Проверьте права на папку.").into();
                }
            }
            if !idle {
                ui.label(tr("Перед установкой отключите VPN."));
            }
        } else if ui
            .add_enabled(
                self.rx.is_none(),
                egui::Button::new(tr("Проверить обновления")),
            )
            .clicked()
        {
            self.start()
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions_and_invalid_signatures() {
        assert!(version("1.11.0").unwrap() > version("1.9.4").unwrap());
        assert!(version("1.5.0/..").is_err());
        assert!(!verify(b"{}", b"not a signature"));
    }
    #[test]
    fn stable_update_requires_matching_signed_metadata() {
        let mut info = serde_json::json!({"version":"2.0.0", "tag":"v2.0.0", "channel":"stable",
            "repository":"https://github.com/puka-21/eroid-vpn","commit":"a".repeat(40)});
        assert_eq!(stable_version(&info).unwrap(), "2.0.0");
        for (field, invalid) in [
            ("tag", "v2.0.0-rc.1"),
            ("channel", "rc"),
            ("channel", "test"),
            ("version", "2.0.0-rc.1"),
            ("version", "2.0.0+build"),
            ("version", "02.0.0"),
            ("repository", "other"),
            ("commit", "short"),
            ("commit", "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"),
        ] {
            let mut bad = info.clone();
            bad[field] = invalid.into();
            assert!(stable_version(&bad).is_err());
        }
        info.as_object_mut().unwrap().remove("channel");
        assert!(stable_version(&info).is_err());
        info["version"] = "1.8.1".into();
        info["tag"] = "v1.8.1".into();
        assert_eq!(stable_version(&info).unwrap(), "1.8.1");
    }
    #[test]
    fn signed_fixture_if_supplied() {
        if let Ok(folder) = std::env::var("EROID_TEST_RELEASE") {
            let base = PathBuf::from(folder);
            let mut data = std::fs::read(base.join("BUILD-INFO.json")).unwrap();
            let sig = std::fs::read(base.join("BUILD-INFO.p7s")).unwrap();
            assert!(verify(&data, &sig));
            let info = serde_json::from_slice(&data).unwrap();
            assert!(stable_version(&info).is_ok());
            data.push(b' ');
            assert!(!verify(&data, &sig));
        }
    }
}
