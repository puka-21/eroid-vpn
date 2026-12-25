use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader};
use std::net::{Ipv4Addr, TcpListener};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use std::thread;
use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    System::{Diagnostics::ToolHelp::*, Threading::*},
};

use crate::sysproxy::{disable_system_proxy, enable_system_proxy};
use crate::types::RunMode;

const CREATE_NO_WINDOW: u32 = 0x08000000;

#[link(name = "shell32")]
extern "system" {
    fn IsUserAnAdmin() -> i32;
    fn ShellExecuteW(
        hwnd: *mut std::ffi::c_void,
        lp_operation: *const u16,
        lp_file: *const u16,
        lp_parameters: *const u16,
        lp_directory: *const u16,
        n_show_cmd: i32,
    ) -> isize;
}

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

pub fn restart_as_admin() {
    if let Ok(exe) = std::env::current_exe() {
        use std::os::windows::ffi::OsStrExt;
        let op: Vec<u16> = std::ffi::OsStr::new("runas")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let file: Vec<u16> = exe
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                op.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            );
        }
        std::process::exit(0);
    }
}

pub fn process_snapshot() -> Vec<(u32, String)> {
    let mut result = Vec::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return result;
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
            result.push((
                entry.th32ProcessID,
                String::from_utf16_lossy(&entry.szExeFile[..end]),
            ));
            ok = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
    }
    result
}

fn same_binary(pid: u32, path: &std::path::Path) -> bool {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut buf = vec![0u16; 32768];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut n);
        CloseHandle(handle);
        ok != 0
            && String::from_utf16_lossy(&buf[..n as usize]).to_lowercase()
                == path.to_string_lossy().to_lowercase()
    }
}

const BUSY: &str =
    "VPN уже работает в другом окне EROID. Отключите его там и повторите подключение.";

fn claim_core(dir: &std::path::Path, bin: &std::path::Path) -> Result<File, String> {
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(dir.join("connection.lock"))
        .map_err(|e| {
            if e.raw_os_error() == Some(32) {
                BUSY.to_string()
            } else {
                e.to_string()
            }
        })?;
    // Pre-1.2.1 builds have no lock. Only check our own copy of sing-box.
    if process_snapshot()
        .into_iter()
        .any(|(pid, name)| name.eq_ignore_ascii_case("sing-box.exe") && same_binary(pid, bin))
    {
        return Err(BUSY.into());
    }
    Ok(lock)
}

fn available_port(preferred: u16) -> Result<u16, String> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, preferred))
        .or_else(|_| TcpListener::bind((Ipv4Addr::LOCALHOST, 0)))
        .and_then(|s| s.local_addr())
        .map(|a| a.port())
        .map_err(|e| e.to_string())
}

fn owns_listener(pid: u32, port: u16) -> bool {
    use windows_sys::Win32::NetworkManagement::IpHelper::*;
    // The table is DWORD-aligned: one count followed by a variable number of rows.
    let mut size = 0;
    unsafe {
        GetExtendedTcpTable(
            std::ptr::null_mut(),
            &mut size,
            0,
            2,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        );
        let mut table = vec![0u32; size as usize / 4 + 64];
        size = (table.len() * 4) as u32;
        if GetExtendedTcpTable(
            table.as_mut_ptr().cast(),
            &mut size,
            0,
            2,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        ) != 0
        {
            return false;
        }
        let count = table[0] as usize;
        if count > (table.len() - 1) * 4 / std::mem::size_of::<MIB_TCPROW_OWNER_PID>() {
            return false;
        }
        let rows =
            std::slice::from_raw_parts(table.as_ptr().add(1).cast::<MIB_TCPROW_OWNER_PID>(), count);
        rows.iter().any(|r| {
            r.dwOwningPid == pid
                && u16::from_be(r.dwLocalPort as u16) == port
                && r.dwLocalAddr.to_ne_bytes() == Ipv4Addr::LOCALHOST.octets()
        })
    }
}

struct Session {
    child: Child,
    _guard: File,
    config: PathBuf,
    port: u16,
    proxy: bool,
}
impl Drop for Session {
    fn drop(&mut self) {
        if self.proxy {
            let _ = disable_system_proxy();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.config);
    }
}

pub struct SingBoxRunner {
    base_dir: PathBuf,
    session: Mutex<Option<Session>>,
}

impl SingBoxRunner {
    pub fn new(base_dir: PathBuf) -> Self {
        Self {
            base_dir,
            session: Mutex::new(None),
        }
    }

    pub fn is_running(&self) -> bool {
        let mut lock = self.session.lock().unwrap();
        if let Some(s) = lock.as_mut() {
            if matches!(s.child.try_wait(), Ok(None)) {
                return true;
            }
            *lock = None;
        }
        false
    }

    pub fn active_port(&self) -> Option<u16> {
        self.session.lock().unwrap().as_ref().map(|s| s.port)
    }

    pub fn start(
        &self,
        config: &serde_json::Value,
        mode: RunMode,
        mixed_port: u16,
        log_tx: Sender<String>,
    ) -> Result<u16, String> {
        self.stop();
        let dir = crate::embed::ensure_binaries_extracted()?;
        let bin = dir.join("sing-box.exe");
        let guard = claim_core(&self.base_dir, &bin)?;
        let port = available_port(mixed_port)?;
        let mut cfg = config.clone();
        let mixed = cfg["inbounds"]
            .as_array_mut()
            .and_then(|items| items.iter_mut().find(|i| i["tag"] == "mixed-in"))
            .ok_or("Не найден локальный вход Mixed")?;
        mixed["listen_port"] = port.into();
        let path = dir.join(format!("runtime-{}.json", std::process::id()));
        std::fs::write(&path, serde_json::to_vec(&cfg).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let mut child = Command::new(&bin)
            .args(["run", "-c"])
            .arg(&path)
            .arg("-D")
            .arg(&dir)
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                let _ = std::fs::remove_file(&path);
                e.to_string()
            })?;
        let read = |stream: Box<dyn std::io::Read + Send>| {
            let tx = log_tx.clone();
            thread::spawn(move || {
                for line in BufReader::new(stream).lines().map_while(Result::ok) {
                    let _ = tx.send(line);
                }
            });
        };
        if let Some(stream) = child.stdout.take() {
            read(Box::new(stream));
        }
        if let Some(stream) = child.stderr.take() {
            read(Box::new(stream));
        }
        let mut current = Session {
            child,
            _guard: guard,
            config: path,
            port,
            proxy: false,
        };
        // Never point the Windows proxy or the dedicated browser at someone else's listener.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
        loop {
            if current
                .child
                .try_wait()
                .map_err(|e| e.to_string())?
                .is_some()
            {
                return Err("Ядро остановилось. Подробности в журнале sing-box.".into());
            }
            if owns_listener(current.child.id(), port) {
                break;
            }
            if std::time::Instant::now() >= deadline {
                return Err("Ядро не открыло локальный порт.".into());
            }
            thread::sleep(std::time::Duration::from_millis(40));
        }
        if mode == RunMode::Proxy {
            enable_system_proxy(port)?;
            current.proxy = true;
        }
        *self.session.lock().unwrap() = Some(current);
        Ok(port)
    }

    pub fn stop(&self) {
        self.session.lock().unwrap().take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conflict_uses_another_loopback_port() {
        let held = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = held.local_addr().unwrap().port();
        assert!(owns_listener(std::process::id(), port));
        assert!(!owns_listener(0, port));
        assert_ne!(available_port(port).unwrap(), port);
        assert!(same_binary(
            std::process::id(),
            &std::env::current_exe().unwrap()
        ));
    }
    #[test]
    fn only_one_session_at_a_time() {
        let dir = std::env::temp_dir().join(format!("eroid-lock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("sing-box.exe");
        let guard = claim_core(&dir, &bin).unwrap();
        assert_eq!(claim_core(&dir, &bin).unwrap_err(), BUSY);
        drop(guard);
        drop(claim_core(&dir, &bin).unwrap());
        let _ = std::fs::remove_file(dir.join("connection.lock"));
        let _ = std::fs::remove_dir(dir);
    }
}
