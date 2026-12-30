use crate::i18n::tr;
use winreg::enums::*;
use winreg::RegKey;

const INTERNET_OPTION_SETTINGS_CHANGED: u32 = 39;
const INTERNET_OPTION_REFRESH: u32 = 37;

#[link(name = "wininet")]
extern "system" {
    fn InternetSetOptionW(
        h_internet: *mut std::ffi::c_void,
        dw_option: u32,
        lp_buffer: *mut std::ffi::c_void,
        dw_buffer_length: u32,
    ) -> i32;
}

pub fn refresh_system_proxy() {
    unsafe {
        InternetSetOptionW(
            std::ptr::null_mut(),
            INTERNET_OPTION_SETTINGS_CHANGED,
            std::ptr::null_mut(),
            0,
        );
        InternetSetOptionW(
            std::ptr::null_mut(),
            INTERNET_OPTION_REFRESH,
            std::ptr::null_mut(),
            0,
        );
    }
}

const INTERNET_SETTINGS: &str = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";
const FIELDS: [&str; 3] = ["ProxyServer", "ProxyOverride", "ProxyEnable"];

pub struct ProxyGuard {
    previous: [Option<winreg::RegValue>; 3],
    server: String,
}

impl ProxyGuard {
    pub fn enable(port: u16) -> Result<Self, String> {
        let key = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(INTERNET_SETTINGS, KEY_READ | KEY_SET_VALUE)
            .map_err(|_| tr("Нет доступа к системному прокси"))?;
        let mut previous = [None, None, None];
        for (i, name) in FIELDS.iter().enumerate() {
            match key.get_raw_value(name) {
                Ok(value) => previous[i] = Some(value),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err(tr("Не удалось сохранить параметры системного прокси").into()),
            }
        }
        let guard = Self {
            previous,
            server: format!("http=127.0.0.1:{port};https=127.0.0.1:{port};socks=127.0.0.1:{port}"),
        };
        key.set_value("ProxyServer", &guard.server)
            .and_then(|_| {
                key.set_value(
                    "ProxyOverride",
                    &"localhost;127.*;10.*;172.16.*;192.168.*;*.local;<local>",
                )
            })
            .and_then(|_| key.set_value("ProxyEnable", &1u32))
            .map_err(|_| tr("Ошибка настройки системного прокси"))?;
        refresh_system_proxy();
        Ok(guard)
    }
}
impl Drop for ProxyGuard {
    fn drop(&mut self) {
        if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(INTERNET_SETTINGS, KEY_READ | KEY_SET_VALUE)
        {
            // Don't overwrite a new proxy set by the user or another application.
            if key.get_value::<String, _>("ProxyServer").ok().as_ref() != Some(&self.server) {
                return;
            }
            for (name, old) in FIELDS.iter().zip(self.previous.iter()) {
                let _ = match old {
                    Some(value) => key.set_raw_value(name, value),
                    None => key.delete_value(name),
                };
            }
            refresh_system_proxy();
        }
    }
}
