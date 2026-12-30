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

// Never execute a cached executable or DLL from a previous run.
pub fn extract_core() -> Result<tempfile::TempDir, String> {
    let dir = tempfile::Builder::new()
        .prefix("eroid-core-")
        .tempdir_in(get_app_dir())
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
