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
    pub ping: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunMode {
    Tun,
    Proxy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppTheme {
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
}

impl Traffic {
    pub fn summary(&self) -> String {
        match self.mode {
            TrafficMode::All => "Весь трафик".into(),
            TrafficMode::Apps => format!("Только приложения · {}", self.apps.len()),
            TrafficMode::Sites => format!("Только сайты · {}", self.sites.len()),
        }
    }
    pub fn empty(&self) -> bool {
        match self.mode {
            TrafficMode::All => false,
            TrafficMode::Apps => self.apps.is_empty(),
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
    pub enable_geosite_ru: bool,
    pub enable_geoip_ru: bool,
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
            enable_geosite_ru: false,
            enable_geoip_ru: false,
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
    #[serde(skip)]
    pub error: Option<String>,
    #[serde(skip)]
    pub announce: Option<String>,
    #[serde(skip)]
    pub loading: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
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
