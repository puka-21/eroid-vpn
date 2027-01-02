use crate::i18n::tr;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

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
        return Ok(get_app_dir()); // Already scoped to this app.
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
        Ok(path.join("EROID VPN"))
    }
}

const LEASE: &str = ".eroid-session-v1";
const FILES: [&str; 3] = ["sing-box.exe", "wintun.dll", "libcronet.dll"];

// The exclusive handle is released before TempDir, even during unwinding.
// After a crash Windows releases it, allowing the next run to reclaim the files.
pub struct CoreDir {
    _lease: File,
    dir: tempfile::TempDir,
}
impl CoreDir {
    pub fn path(&self) -> &Path {
        self.dir.path()
    }
}

fn plain(path: &Path, directory: bool) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| {
        m.file_attributes() & 0x400 == 0 && // FILE_ATTRIBUTE_REPARSE_POINT
        if directory { m.is_dir() } else { m.is_file() }
    })
}

fn reclaim(path: &Path) -> io::Result<()> {
    let marker = path.join(LEASE);
    if !plain(path, true) || !plain(&marker, false) {
        return Ok(());
    }
    let lease = OpenOptions::new().read(true).share_mode(0).open(&marker)?;
    // Never recurse, follow junctions, or remove unexpected files.
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let name = entry.file_name();
        if !plain(&entry.path(), false) || (name != LEASE && !FILES.iter().any(|s| name == *s)) {
            return Ok(());
        }
    }
    for file in FILES {
        match fs::remove_file(path.join(file)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    drop(lease);
    fs::remove_file(marker)?;
    fs::remove_dir(path)
}

fn session(base: &Path) -> io::Result<CoreDir> {
    let mut root = base.to_owned();
    for component in [None, Some("runtime-v1")] {
        if let Some(name) = component {
            root.push(name);
        }
        match fs::create_dir(&root) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
        if !plain(&root, true) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
    }
    for entry in fs::read_dir(&root)?.flatten() {
        if entry
            .file_name()
            .to_string_lossy()
            .starts_with("eroid-core-")
        {
            let _ = reclaim(&entry.path());
        }
    }
    let dir = tempfile::Builder::new()
        .prefix("eroid-core-")
        .tempdir_in(root)?;
    let lease = OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(dir.path().join(LEASE))?;
    Ok(CoreDir { _lease: lease, dir })
}

// Never execute a cached executable or DLL from a previous run.
pub fn extract_core() -> Result<CoreDir, String> {
    let dir = session(&core_root()?).map_err(|_| tr("Не удалось создать рабочий каталог ядра"))?;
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reclaims_only_abandoned_owned_sessions() {
        let base = tempfile::tempdir().unwrap();
        let live = session(base.path()).unwrap();
        let root = live.path().parent().unwrap();
        assert_eq!(root, base.path().join("runtime-v1"));
        let orphan = root.join("eroid-core-abandoned");
        let unknown = root.join("eroid-core-other");
        for path in [&orphan, &unknown, live.path()] {
            fs::create_dir_all(path).unwrap();
            fs::write(path.join(FILES[0]), b"test").unwrap();
        }
        fs::write(orphan.join(LEASE), b"").unwrap();
        let _second = session(base.path()).unwrap();
        assert!(!orphan.exists());
        assert!(live.path().join(FILES[0]).exists());
        assert!(unknown.join(FILES[0]).exists());
        fs::write(unknown.join(LEASE), b"").unwrap();
        fs::write(unknown.join("unrelated"), b"keep").unwrap();
        let _third = session(base.path()).unwrap();
        assert!(unknown.join("unrelated").exists());
        assert!(unknown.join(FILES[0]).exists());
    }
}
