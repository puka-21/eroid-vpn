use crate::i18n::tr;
use std::path::PathBuf;

const SING_BOX_GZ: &[u8] = include_bytes!("../bin/sing-box.exe.gz");
const WINTUN_GZ: &[u8] = include_bytes!("../bin/wintun.dll.gz");
const LIB_CRONET_GZ: &[u8] = include_bytes!("../bin/libcronet.dll.gz");

pub fn get_app_dir() -> PathBuf {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let dir = PathBuf::from(local_app_data).join("EROID VPN");
        let _ = std::fs::create_dir_all(&dir);
        dir
    } else {
        let dir = std::env::temp_dir().join("eroid_vpn");
        let _ = std::fs::create_dir_all(&dir);
        dir
    }
}

// Elevated clients must never search a user-writable profile for the executable
// or its DLLs. Use a fresh directory under the protected system installation root.
fn core_root() -> Result<PathBuf, String> {
    if !crate::runner::is_admin() {
        return Ok(get_app_dir());
    }
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath};
    let mut raw = std::ptr::null_mut();
    unsafe {
        let hr = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, 0, std::ptr::null_mut(), &mut raw);
        if hr < 0 || raw.is_null() {
            CoTaskMemFree(raw.cast());
            return Err(tr("Не удалось создать рабочий каталог ядра").into());
        }
        let mut len = 0;
        while *raw.add(len) != 0 {
            len += 1;
        }
        let path = PathBuf::from(std::ffi::OsString::from_wide(std::slice::from_raw_parts(
            raw, len,
        )));
        CoTaskMemFree(raw.cast());
        if !path.is_absolute() {
            return Err(tr("Не удалось создать рабочий каталог ядра").into());
        }
        Ok(path)
    }
}

// Never execute a cached executable or DLL from a previous run.
pub fn extract_core() -> Result<tempfile::TempDir, String> {
    let dir = tempfile::Builder::new()
        .prefix("eroid-core-")
        .tempdir_in(core_root()?)
        .map_err(|_| tr("Не удалось создать рабочий каталог ядра"))?;
    for (name, data) in [
        ("sing-box.exe", SING_BOX_GZ),
        ("wintun.dll", WINTUN_GZ),
        ("libcronet.dll", LIB_CRONET_GZ),
    ] {
        let mut output = std::fs::File::create_new(dir.path().join(name))
            .map_err(|_| tr("Ошибка создания файла ядра"))?;
        std::io::copy(&mut flate2::read::GzDecoder::new(data), &mut output)
            .map_err(|_| tr("Ошибка распаковки встроенного ядра"))?;
    }
    Ok(dir)
}
