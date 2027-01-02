use crate::i18n::tr;
mod guard;
mod ports;
pub mod probe;
pub mod probe_net;
use std::cell::{Cell, RefCell};
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Sender;
use std::thread;

use crate::sysproxy::ProxyGuard;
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
        let tray: Vec<u16> = "--tray\0".encode_utf16().collect();
        let args = if std::env::args_os().any(|s| s == "--tray") {
            tray.as_ptr()
        } else {
            std::ptr::null()
        };
        unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                op.as_ptr(),
                file.as_ptr(),
                args,
                std::ptr::null(),
                1,
            );
        }
        std::process::exit(0);
    }
}

struct Engine {
    child: Child,
    _proxy: Option<ProxyGuard>,
    _directory: std::sync::Arc<crate::embed::CoreDir>,
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// Pass the configuration through an anonymous pipe. Neither the command
// line nor a runtime file contains credentials.
fn spawn(
    dir: &crate::embed::CoreDir,
    action: &str,
    config: &serde_json::Value,
) -> Result<Child, String> {
    let mut child = Command::new(dir.path().join("sing-box.exe"))
        .args([action, "-c", "stdin"])
        .current_dir(dir.path())
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| tr("Не удалось запустить ядро"))?;
    let bytes = config.to_string();
    let sent = child
        .stdin
        .take()
        .is_some_and(|mut pipe| pipe.write_all(bytes.as_bytes()).is_ok());
    if !sent {
        let _ = child.kill();
        let _ = child.wait();
        return Err(tr("Ошибка передачи настроек ядру").into());
    }
    Ok(child)
}

pub fn check(config: &serde_json::Value) -> Result<(), String> {
    let dir = crate::embed::extract_core()?;
    if spawn(&dir, "check", config)?
        .wait()
        .is_ok_and(|status| status.success())
    {
        Ok(())
    } else {
        Err(tr("Ядро отклонило конфигурацию. Проверьте профиль и параметры сети.").into())
    }
}

pub struct SingBoxRunner {
    engine: RefCell<Option<Engine>>,
    actual: Cell<u16>,
    unexpected: Cell<bool>,
    guard: RefCell<Option<guard::Guard>>,
}

impl SingBoxRunner {
    pub fn new(_base_dir: PathBuf) -> Self {
        Self {
            engine: RefCell::new(None),
            actual: Cell::new(0),
            unexpected: Cell::new(false),
            guard: RefCell::new(None),
        }
    }
    pub fn is_running(&self) -> bool {
        let mut engine = self.engine.borrow_mut();
        let Some(session) = engine.as_mut() else {
            return false;
        };
        if matches!(session.child.try_wait(), Ok(None)) {
            return true;
        }
        // Drop the proxy guard on all exits, including abnormal termination.
        *engine = None;
        self.unexpected.set(true);
        false
    }
    pub fn current_port(&self) -> Option<u16> {
        self.engine.borrow().as_ref().map(|_| self.actual.get())
    }
    pub fn blocked(&self) -> bool {
        self.engine.borrow().is_none() && self.guard.borrow().is_some()
    }
    pub fn take_failure(&self) -> bool {
        self.unexpected.replace(false)
    }
    pub fn start(
        &self,
        config: &serde_json::Value,
        mode: RunMode,
        mixed_port: u16,
        guard_enabled: bool,
        log_tx: Sender<String>,
    ) -> Result<(), String> {
        // During recovery retain the previous WFP session until the new filters have committed.
        self.engine.borrow_mut().take();
        if !guard_enabled {
            self.guard.borrow_mut().take();
        }
        self.unexpected.set(false);
        let mut config = config.clone();
        let mut probe_port = 0;
        for inbound in config["inbounds"]
            .as_array()
            .ok_or(tr("Нет входящего соединения"))?
        {
            if inbound["tag"] == "check-in" {
                probe_port = inbound["listen_port"].as_u64().unwrap_or(0) as u16;
            }
        }
        let preferred = mixed_port;
        let dir = std::sync::Arc::new(crate::embed::extract_core()?);
        for attempt in 0..3 {
            let mixed_port =
                ports::available(if attempt == 0 { preferred } else { 0 }, probe_port)?;
            let mixed = config["inbounds"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|i| i["tag"] == "mixed-in")
                .ok_or(tr("Нет входа Mixed"))?;
            mixed["listen_port"] = serde_json::json!(mixed_port);
            let child = spawn(&dir, "run", &config)?;
            let mut engine = Engine {
                child,
                _proxy: None,
                _directory: dir.clone(),
            };
            // Do not switch the system proxy until the core is listening.
            let mut collision = false;
            for _ in 0..80 {
                if !matches!(engine.child.try_wait(), Ok(None)) {
                    if std::net::TcpListener::bind(("127.0.0.1", mixed_port)).is_err() {
                        collision = true;
                        break;
                    }
                    return Err(tr("Ядро не запустилось. Проверьте настройки VPN и права.").into());
                }
                if ports::owned(mixed_port, engine.child.id())
                    && (probe_port == 0 || ports::owned(probe_port, engine.child.id()))
                {
                    if mode == RunMode::Proxy {
                        engine._proxy = Some(ProxyGuard::enable(mixed_port)?);
                    }
                    if guard_enabled && mode == RunMode::Tun {
                        let path = engine._directory.path().join("sing-box.exe");
                        *self.guard.borrow_mut() = Some(guard::Guard::enable(&path)?);
                    }
                    self.actual.set(mixed_port);
                    if preferred != mixed_port {
                        let _ = log_tx.send(crate::i18n::message(
                            "Порт {0} занят. На этот сеанс выбран {1}.",
                            &[format!("{}", preferred), format!("{}", mixed_port)],
                        ));
                    }
                    *self.engine.borrow_mut() = Some(engine);
                    let _ = log_tx.send(tr("Ядро запущено").into());
                    return Ok(());
                }
                thread::sleep(std::time::Duration::from_millis(40));
            }
            if !collision {
                break;
            }
        }
        Err(tr("Ядро не открыло локальный порт. Запуск отменён.").into())
    }
    pub fn stop(&self) {
        self.engine.borrow_mut().take();
        self.guard.borrow_mut().take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{generator::generate_singbox_config, types::*};

    #[test]
    fn new_modes_use_only_the_expected_egress() {
        let one = crate::parser::parse_trojan("trojan://test@127.0.0.1:9?security=tls#NL").unwrap();
        let other =
            crate::parser::parse_trojan("trojan://test@127.0.0.1:10?security=tls#DE").unwrap();
        let mut settings = AppSettings::default();
        settings.nodes = vec![one.clone(), other.clone()];
        settings.core_config.enable_adblock = true;
        settings.core_config.traffic = Traffic {
            mode: TrafficMode::Apps,
            apps: vec!["browser.exe".into(), "m.exe".into()],
            ..Default::default()
        };
        settings
            .core_config
            .traffic
            .assigned
            .insert("m.exe".into(), other.key());
        let mut cfg = crate::generator::routed(&settings, &one).unwrap();
        assert_eq!(cfg["dns"]["rules"][0]["action"], "reject");
        let routes = cfg["route"]["rules"].as_array().unwrap();
        assert_eq!(routes[routes.len() - 2]["outbound"], "app-0");
        assert_eq!(cfg["outbounds"][2]["server_port"], 10);
        let dns = &cfg["dns"];
        assert_eq!(
            dns["rules"][1]["process_path_regex"],
            routes[routes.len() - 2]["process_path_regex"]
        );
        assert_eq!(dns["rules"][1]["server"], "dns-app-0");
        assert_eq!(dns["servers"][2]["tag"], "dns-app-0");
        assert_eq!(dns["servers"][2]["detour"], "app-0");
        assert_eq!(dns["rules"][2]["server"], "dns-remote");
        assert_eq!(dns["final"], "dns-remote");
        let probe = probe::Probe::new().unwrap();
        probe.attach(&mut cfg, false);
        assert_eq!(cfg["route"]["rules"][0]["outbound"], "proxy-out");
        check(&cfg).unwrap();
        settings.nodes.pop();
        assert!(crate::generator::routed(&settings, &one).is_err());
        settings.core_config.traffic.exclude = true;
        let mut cfg = crate::generator::routed(&settings, &one).unwrap();
        assert_eq!(cfg["route"]["final"], "proxy-out");
        assert_eq!(cfg["route"]["rules"][2]["outbound"], "direct");
        assert_eq!(cfg["dns"]["servers"].as_array().unwrap().len(), 2);
        check(&cfg).unwrap();
        cfg = generate_singbox_config(
            &one,
            RunMode::Proxy,
            2080,
            "8.8.8.8",
            &CoreConfig::default(),
        );
        probe.attach(&mut cfg, true);
        assert_eq!(cfg["inbounds"].as_array().unwrap().len(), 1);
        assert_eq!(cfg["inbounds"][0]["listen"], "127.0.0.1");
        check(&cfg).unwrap();
    }
    #[test]
    fn quota_saturates_and_ignores_unknown_data() {
        let q = Quota::parse("total=100; upload=30; download=85; expire=1800000000").unwrap();
        assert_eq!(q.left, Some(0));
        assert!(q.label().contains("2027"));
        assert!(Quota::parse("total=0; expire=0").is_none());
        assert!(Quota::parse("total=100; upload=bad; download=0").is_none());
    }
    #[test]
    fn bundled_core_accepts_all_profiles_over_stdin() {
        let node = Node {
            name: "Loopback".into(),
            protocol: "socks".into(),
            node_type: NodeType::Outbound,
            config: serde_json::json!({"type":"socks","server":"127.0.0.1","server_port":9}),
            address: "127.0.0.1".into(),
            port: 9,
            ping: None,
        };
        for mode in [TrafficMode::All, TrafficMode::Sites, TrafficMode::Apps] {
            let core = CoreConfig {
                traffic: Traffic {
                    mode,
                    sites: vec!["example.org".into()],
                    apps: vec!["sample.exe".into()],
                    ..Default::default()
                },
                ..Default::default()
            };
            let cfg = generate_singbox_config(&node, RunMode::Tun, 2080, "8.8.8.8", &core);
            check(&cfg).unwrap_or_else(|e| panic!("{mode:?}: {e}"));
        }
    }

    #[test]
    fn reroutes_an_occupied_port_without_system_changes() {
        let busy = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let requested = busy.local_addr().unwrap().port();
        let mut cfg = serde_json::json!({"log":{"disabled":true},"outbounds":[{"type":"direct","tag":"proxy-out"}],
            "route":{"rules":[]},"inbounds":[{"type":"mixed","tag":"mixed-in","listen":"127.0.0.1","listen_port":requested}]});
        probe::Probe::new().unwrap().attach(&mut cfg, false);
        let runner = SingBoxRunner::new(PathBuf::new());
        let (tx, _) = std::sync::mpsc::channel();
        runner
            .start(&cfg, RunMode::Tun, requested, false, tx)
            .unwrap();
        let actual = runner.current_port().unwrap();
        assert_ne!(requested, actual);
        assert!(ports::owned(requested, std::process::id()));
        assert!(std::net::TcpStream::connect(("127.0.0.1", actual)).is_ok());
        runner.stop();
        assert!(runner.current_port().is_none());
    }
    #[test]
    fn detects_unexpected_exit_once() {
        let dir = crate::embed::extract_core().unwrap();
        // Only execute the local config checker — no VPN, proxy or interface changes.
        let mut child = spawn(&dir, "check", &serde_json::json!({})).unwrap();
        child.wait().unwrap();
        let runner = SingBoxRunner::new(dir.path().to_owned());
        *runner.engine.borrow_mut() = Some(Engine {
            child,
            _proxy: None,
            _directory: dir.into(),
        });
        assert!(!runner.is_running());
        assert!(runner.take_failure());
        assert!(!runner.take_failure());
        runner.stop();
        assert!(!runner.take_failure());
    }
}
