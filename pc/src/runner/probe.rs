use super::*;
use crate::i18n::tr;
use crate::types::{CoreConfig, Node};
use ring::rand::{SecureRandom, SystemRandom};
use serde_json::{json, Value};
use std::io::Read;
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct Probe {
    pub(super) port: u16,
    pub(super) password: String,
}
impl Probe {
    pub fn new() -> Result<Self, String> {
        let mut secret = [0u8; 24];
        SystemRandom::new()
            .fill(&mut secret)
            .map_err(|_| tr("Нет источника случайных данных"))?;
        let port = std::net::TcpListener::bind(("127.0.0.1", 0))
            .and_then(|l| l.local_addr())
            .map_err(|_| tr("Нет свободного порта"))?
            .port();
        Ok(Self {
            port,
            password: crate::types::hex_digest(&secret),
        })
    }
    pub fn attach(&self, cfg: &mut Value, only: bool) {
        let inbound = json!({"type":"mixed","tag":"check-in","listen":"127.0.0.1","listen_port":self.port,
            "users":[{"username":"eroid","password":self.password}]});
        if only {
            cfg["inbounds"] = json!([inbound]);
        } else {
            cfg["inbounds"].as_array_mut().unwrap().push(inbound);
        }
        // Never let site/app exceptions send a measurement through the ISP.
        cfg["route"]["rules"]
            .as_array_mut()
            .unwrap()
            .insert(0, json!({"inbound":"check-in","outbound":"proxy-out"}));
    }
    pub fn renew(&self, cfg: &mut Value) -> Result<(), String> {
        let inbound = cfg["inbounds"]
            .as_array_mut()
            .and_then(|list| list.iter_mut().find(|i| i["tag"] == "check-in"))
            .ok_or(tr("Нет входящего соединения"))?;
        inbound["listen_port"] = self.port.into();
        inbound["users"] = json!([{"username":"eroid","password":self.password}]);
        Ok(())
    }
    fn request(&self, speed: bool, alternate: bool) -> Option<ureq::Response> {
        let proxy = ureq::Proxy::new(format!(
            "http://eroid:{}@127.0.0.1:{}",
            self.password, self.port
        ))
        .ok()?;
        let agent = ureq::AgentBuilder::new()
            .proxy(proxy)
            .https_only(true)
            .redirects(if speed && alternate { 4 } else { 0 })
            .timeout(Duration::from_secs(if speed { 28 } else { 9 }))
            .build();
        let (url,code)=match (speed,alternate) {
            (false,false)=>("https://cp.cloudflare.com/generate_204",204),
            (false,true)=>("https://github.com/puka-21/eroid-vpn/releases/latest",302),
            (true,false)=>("https://speed.cloudflare.com/__down?bytes=4194304",200),
            (true,true)=>("https://github.com/puka-21/eroid-vpn/releases/download/v1.4.0/EROID-VPN-1.4.0-arm.apk",206),
        };
        let mut req = agent
            .get(url)
            .set("Accept-Encoding", "identity")
            .set("Cache-Control", "no-store");
        if alternate && speed {
            req = req.set("Range", "bytes=0-4194303");
        }
        let resp = req.call().ok()?;
        (resp.status() == code).then_some(resp)
    }
    pub fn latency(&self) -> Option<i64> {
        for alternate in [false, true] {
            let at = Instant::now();
            if self.request(false, alternate).is_some() {
                return Some(at.elapsed().as_millis().max(1) as i64);
            }
        }
        None
    }
    pub fn healthy(&self) -> bool {
        self.request(false, false)
            .or_else(|| self.request(false, true))
            .is_some()
    }
    fn download(&self) -> Option<f64> {
        let mut reader = self
            .request(true, false)
            .or_else(|| self.request(true, true))?
            .into_reader()
            .take(4194305);
        let start = Instant::now();
        let len = std::io::copy(&mut reader, &mut std::io::sink()).ok()?;
        (len == 4194304).then(|| len as f64 * 8. / 1e6 / start.elapsed().as_secs_f64().max(0.001))
    }
}
// Lifetime is one button press. Workers share only the extracted binaries.
// Each test still uses a separate process, random port and random credentials.
#[derive(Default)]
pub struct Batch {
    directory: std::sync::OnceLock<Result<std::sync::Arc<crate::embed::CoreDir>, String>>,
    // Only this batch's temporary processes are registered.
    active: std::sync::Mutex<Workers>,
}
#[derive(Default)]
struct Workers {
    cancelled: bool,
    engines: Vec<std::sync::Weak<std::sync::Mutex<Engine>>>,
}
impl Batch {
    pub fn cancelled(&self) -> bool {
        self.active.lock().unwrap().cancelled
    }
    pub fn cancel(&self) {
        let mut active = self.active.lock().unwrap();
        active.cancelled = true;
        for engine in active.engines.drain(..).filter_map(|weak| weak.upgrade()) {
            let _ = engine.lock().unwrap().child.kill();
        }
    }
    fn track(&self, engine: Engine) -> Option<std::sync::Arc<std::sync::Mutex<Engine>>> {
        let mut active = self.active.lock().unwrap();
        if active.cancelled {
            return None;
        }
        active.engines.retain(|entry| entry.strong_count() > 0);
        let engine = std::sync::Arc::new(std::sync::Mutex::new(engine));
        active.engines.push(std::sync::Arc::downgrade(&engine));
        Some(engine)
    }
    fn directory(&self) -> Result<std::sync::Arc<crate::embed::CoreDir>, String> {
        self.directory
            .get_or_init(|| crate::embed::extract_core().map(std::sync::Arc::new))
            .clone()
    }
    pub fn measure(&self, node: &Node, dns: &str) -> Result<f64, String> {
        self.trial(node, dns, Probe::download)
    }
    pub fn latency(&self, node: &Node, dns: &str) -> Option<i64> {
        self.trial(node, dns, Probe::latency).ok()
    }
    fn trial<T>(&self, node: &Node, dns: &str, run: fn(&Probe) -> Option<T>) -> Result<T, String> {
        if !crate::generator::supported_node(node) || !crate::generator::valid_dns(dns) {
            return Err(tr("Проверьте TLS и DNS").into());
        }
        let probe = Probe::new()?;
        let mut cfg = crate::generator::generate_singbox_config(
            node,
            RunMode::Proxy,
            probe.port,
            dns,
            &CoreConfig::default(),
        );
        probe.attach(&mut cfg, true);
        let dir = self.directory()?;
        if self.cancelled() {
            return Err(tr("Остановить").into());
        }
        let child = spawn(&dir, "run", &cfg)?;
        let pid = child.id();
        let engine = self
            .track(Engine {
                child,
                _directory: dir,
                _proxy: None,
            })
            .ok_or(tr("Остановить"))?;
        for _ in 0..75 {
            if self.cancelled() || !matches!(engine.lock().unwrap().child.try_wait(), Ok(None)) {
                break;
            }
            if super::ports::owned(probe.port, pid) {
                return run(&probe)
                    .ok_or_else(|| tr("Нет ответа от сервера или узла проверки").into());
            }
            thread::sleep(Duration::from_millis(60));
        }
        Err(tr("Ядро не открыло порт теста").into())
    }
}

pub fn network() -> Vec<(u64, u32)> {
    use windows_sys::Win32::NetworkManagement::IpHelper::*;
    use windows_sys::Win32::Networking::WinSock::AF_INET;
    let mut ids = vec![];
    unsafe {
        let mut table = std::ptr::null_mut();
        if GetIpForwardTable2(AF_INET, &mut table) == 0 && !table.is_null() {
            let mut tun = std::mem::zeroed();
            let name: Vec<u16> = "singbox-tun\0".encode_utf16().collect();
            ConvertInterfaceAliasToLuid(name.as_ptr(), &mut tun);
            let rows =
                std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
            for route in rows {
                if route.DestinationPrefix.PrefixLength == 0
                    && route.InterfaceLuid.Value != tun.Value
                {
                    ids.push((
                        route.InterfaceLuid.Value,
                        route.NextHop.Ipv4.sin_addr.S_un.S_addr,
                    ));
                }
            }
            FreeMibTable(table as _);
        }
    }
    ids.sort_unstable();
    ids
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancel_terminates_only_the_temporary_engine() {
        let batch = Batch::default();
        let dir = batch.directory().unwrap();
        let probe = Probe::new().unwrap();
        let mut cfg =
            json!({"outbounds":[{"type":"direct","tag":"proxy-out"}],"route":{"rules":[]}});
        probe.attach(&mut cfg, true);
        let child = spawn(&dir, "run", &cfg).unwrap();
        let engine = batch
            .track(Engine {
                child,
                _directory: dir,
                _proxy: None,
            })
            .unwrap();
        assert!(!batch.cancelled());
        let pid = engine.lock().unwrap().child.id();
        for _ in 0..80 {
            if super::super::ports::owned(probe.port, pid) {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        assert!(super::super::ports::owned(probe.port, pid));
        batch.cancel();
        assert!(batch.cancelled());
        for _ in 0..80 {
            if engine.lock().unwrap().child.try_wait().unwrap().is_some() {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
        panic!("probe process still running");
    }
    #[test]
    fn recovery_replaces_a_busy_probe_and_rotates_credentials() {
        let mut old = Probe::new().unwrap();
        let occupied = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        old.port = occupied.local_addr().unwrap().port();
        let mut cfg = json!({"inbounds":[], "route":{"rules":[]}});
        old.attach(&mut cfg, false);
        let fresh = Probe::new().unwrap();
        fresh.renew(&mut cfg).unwrap();
        assert_ne!(fresh.port, old.port);
        assert_eq!(cfg["inbounds"][0]["listen_port"], fresh.port);
        assert_eq!(cfg["inbounds"][0]["users"][0]["password"], fresh.password);
        assert_eq!(cfg["route"]["rules"].as_array().unwrap().len(), 1);
    }
    #[test]
    fn batch_shares_one_core_and_cleans_up_after_workers() {
        let batch = Batch::default();
        let dirs = thread::scope(|s| {
            let other = s.spawn(|| batch.directory().unwrap());
            [batch.directory().unwrap(), other.join().unwrap()]
        });
        assert!(std::sync::Arc::ptr_eq(&dirs[0], &dirs[1]));
        let path = dirs[0].path().to_owned();
        if super::super::is_admin() {
            assert!(!path.starts_with(crate::embed::get_app_dir()));
        }
        for dir in &dirs {
            assert!(spawn(dir, "check", &json!({}))
                .unwrap()
                .wait()
                .unwrap()
                .success());
        }
        drop(batch);
        assert!(path.exists());
        drop(dirs);
        assert!(!path.exists());
    }
    #[test]
    #[ignore = "explicit connectivity test with ephemeral loopback proxy"]
    fn real_local_benchmark() {
        let p = Probe::new().unwrap();
        let mut cfg = json!({"log":{"disabled":true},"outbounds":[{"type":"direct","tag":"proxy-out"}],"route":{"rules":[]}});
        p.attach(&mut cfg, true);
        let dir = crate::embed::extract_core().unwrap();
        let child = spawn(&dir, "run", &cfg).unwrap();
        let _engine = Engine {
            child,
            _directory: dir.into(),
            _proxy: None,
        };
        thread::sleep(Duration::from_secs(1));
        println!("{}", super::super::probe_net::diagnose(&p));
        assert!(p.healthy());
        let mbps = p.download().unwrap();
        println!("Local loopback download {mbps:.1} Mbit/s");
        assert!(mbps.is_finite() && mbps > 0.);
    }
}

pub fn location(probe: Option<Probe>) -> Option<String> {
    let mut builder = ureq::AgentBuilder::new()
        .https_only(true)
        .redirects(0)
        .timeout(Duration::from_secs(10));
    if let Some(p) = probe {
        builder = builder.proxy(
            ureq::Proxy::new(format!("http://eroid:{}@127.0.0.1:{}", p.password, p.port)).ok()?,
        );
    }
    let resp = builder.build().get("https://ipinfo.io/json").call().ok()?;
    let value: Value = serde_json::from_reader(resp.into_reader().take(16384)).ok()?;
    let ip = value["ip"].as_str()?.parse::<std::net::IpAddr>().ok()?;
    let place = ["city", "country"]
        .into_iter()
        .filter_map(|k| {
            value[k]
                .as_str()
                .filter(|s| s.len() <= 100 && !s.chars().any(char::is_control))
        })
        .collect::<Vec<_>>()
        .join(", ");
    Some(format!("{ip}  {place}"))
}
