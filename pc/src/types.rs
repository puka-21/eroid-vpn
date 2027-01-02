use crate::i18n::tr;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum NodeType {
    Outbound,
    Endpoint,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    pub name: String,
    pub node_type: NodeType,
    pub protocol: String,
    pub config: serde_json::Value,
    pub address: String,
    pub port: u16,
    #[serde(skip)]
    pub ping: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunMode {
    Tun,
    Proxy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppTheme {
    Glass,
    Nordic,
    Void,
    Cyberpunk,
    Emerald,
    TokyoNight,
}

impl Default for AppTheme {
    fn default() -> Self {
        AppTheme::Nordic
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrafficMode {
    #[default]
    All,
    Apps,
    Sites,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Traffic {
    pub mode: TrafficMode,
    pub apps: Vec<String>,
    pub sites: Vec<String>,
    pub exclude: bool,
    pub assigned: std::collections::BTreeMap<String, String>,
}

impl Traffic {
    pub fn summary(&self) -> String {
        match self.mode {
            TrafficMode::All => tr("Весь трафик").into(),
            TrafficMode::Apps if self.exclude => {
                crate::i18n::message("Кроме приложений · {0}", &[format!("{}", self.apps.len())])
            }
            TrafficMode::Apps => {
                crate::i18n::message("Только приложения · {0}", &[format!("{}", self.apps.len())])
            }
            TrafficMode::Sites => {
                crate::i18n::message("Только сайты · {0}", &[format!("{}", self.sites.len())])
            }
        }
    }
    pub fn empty(&self) -> bool {
        match self.mode {
            TrafficMode::All => false,
            TrafficMode::Apps => !self.exclude && self.apps.is_empty(),
            TrafficMode::Sites => self.sites.is_empty(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreConfig {
    #[serde(default)]
    pub traffic: Traffic,
    pub log_level: String,
    pub stack: String,
    pub mtu: u32,
    pub strict_route: bool,
    pub auto_route: bool,
    pub utls_fingerprint: String,
    #[serde(default)]
    pub custom_rules: Vec<crate::geo::Rule>,
    pub enable_adblock: bool,
    pub custom_bypass_domains: String,
}

impl Default for CoreConfig {
    fn default() -> Self {
        Self {
            traffic: Traffic::default(),
            log_level: "warn".to_string(),
            stack: "mixed".to_string(),
            mtu: 9000,
            strict_route: true,
            auto_route: true,
            utls_fingerprint: "chrome".to_string(),
            custom_rules: Vec::new(),
            enable_adblock: false,
            custom_bypass_domains: String::new(),
        }
    }
}

// Nodes stay in the original flat cache in subscription order. This keeps
// selected_idx and the connection code compatible with existing settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Subscription {
    pub url: String,
    #[serde(default)]
    pub hwid: String,
    pub node_count: usize,
    #[serde(default)]
    pub quota: Option<Quota>,
    #[serde(skip)]
    pub error: Option<String>,
    #[serde(skip)]
    pub announce: Option<String>,
    #[serde(skip)]
    pub loading: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default)]
    pub options: Options,
    #[serde(default = "tray_default")]
    pub minimize_to_tray: bool,
    #[serde(default)]
    pub hotkeys: bool,
    #[serde(default)]
    pub block_outside_tun: bool,
    #[serde(default)]
    pub sub_url: String,
    #[serde(default)]
    pub subscriptions: Vec<Subscription>,
    pub mode: RunMode,
    pub dns: String,
    pub port: u16,
    pub selected_idx: Option<usize>,
    pub theme: AppTheme,
    pub core_config: CoreConfig,
    pub nodes: Vec<Node>,
}

fn tray_default() -> bool {
    true
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            options: Default::default(),
            minimize_to_tray: true,
            hotkeys: false,
            block_outside_tun: false,
            sub_url: String::new(),
            subscriptions: Vec::new(),
            mode: RunMode::Tun,
            dns: "8.8.8.8".to_string(),
            port: 2080,
            selected_idx: None,
            theme: AppTheme::Nordic,
            core_config: CoreConfig::default(),
            nodes: Vec::new(),
        }
    }
}
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub language: String,
    pub hide_meter: bool,
    pub favorites: Vec<String>,
    pub sort: u8,
    pub auto_best: bool,
    pub triggers: Vec<String>,
    pub counters: std::collections::BTreeMap<u64, [u64; 2]>,
    pub reminders: bool,
    pub notified: std::collections::BTreeMap<String, u64>,
    pub fallback: String,
    pub reconnect: bool,
    pub compact: bool,
    pub accent: u32,
    pub updates: bool,
    pub lock: Option<Pin>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pin {
    pub salt: [u8; 16],
    pub hash: [u8; 32],
    pub failures: u32,
    pub retry_after: u64,
    #[serde(skip)]
    pub retry_deadline: Option<std::time::Instant>,
}
impl Node {
    pub fn key(&self) -> String {
        let v = serde_json::to_vec(&(
            &self.name,
            &self.config,
            &self.protocol,
            &self.address,
            self.port,
        ))
        .unwrap_or_default();
        hex_digest(&v)
    }
}
pub fn hex_digest(bytes: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, bytes)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Quota {
    pub left: Option<u64>,
    pub expires: Option<u64>,
}
impl Quota {
    pub fn parse(h: &str) -> Option<Self> {
        let val = |k: &str| {
            h.split(';')
                .filter_map(|s| s.split_once('='))
                .find(|(n, _)| n.trim().eq_ignore_ascii_case(k))?
                .1
                .trim()
                .parse::<u64>()
                .ok()
        };
        let left = val("total").filter(|v| *v > 0).and_then(|v| {
            Some(
                v.saturating_sub(val("upload")?)
                    .saturating_sub(val("download")?),
            )
        });
        let expires = val("expire").filter(|s| (1..=253402300799).contains(s));
        (expires.is_some() || left.is_some()).then_some(Self { left, expires })
    }
    pub fn label(&self) -> String {
        let mut info = vec![];
        if let Some(size) = self.left {
            info.push(if size >= 1 << 30 {
                crate::i18n::message(
                    "Осталось {0} ГиБ",
                    &[format!("{:.1}", size as f64 / 1073741824.)],
                )
            } else {
                crate::i18n::message(
                    "Осталось {0} МиБ",
                    &[format!("{:.1}", size as f64 / 1048576.)],
                )
            });
        }
        if let Some(s) = self.expires {
            use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
            #[link(name = "kernel32")]
            extern "system" {
                fn FileTimeToSystemTime(ft: *const FILETIME, st: *mut SYSTEMTIME) -> i32;
                fn SystemTimeToTzSpecificLocalTime(
                    tz: *const std::ffi::c_void,
                    utc: *const SYSTEMTIME,
                    st: *mut SYSTEMTIME,
                ) -> i32;
            }
            let t = (s + 11644473600) * 10000000;
            let file = FILETIME {
                dwLowDateTime: t as u32,
                dwHighDateTime: (t >> 32) as u32,
            };
            unsafe {
                let mut utc = std::mem::zeroed();
                let mut local: SYSTEMTIME = std::mem::zeroed();
                if FileTimeToSystemTime(&file, &mut utc) != 0
                    && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) != 0
                {
                    info.push(crate::i18n::message(
                        "до {0}.{1}.{2}",
                        &[
                            format!("{:02}", local.wDay),
                            format!("{:02}", local.wMonth),
                            format!("{}", local.wYear),
                        ],
                    ));
                }
            }
        }
        info.join(" · ")
    }
}
