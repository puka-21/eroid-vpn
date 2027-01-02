use crate::i18n::tr;
use crate::types::{CoreConfig, Node, NodeType, RunMode, Traffic, TrafficMode};
use serde_json::{json, Value};

pub const AD_DOMAINS:&str="doubleclick.net googleadservices.com googlesyndication.com googletagservices.com adservice.google.com google-analytics.com analytics.google.com app-measurement.com ads.yahoo.com ads.twitter.com ads.linkedin.com adfox.ru an.yandex.ru mc.yandex.ru mc.yandex.com metrika.yandex.ru ads.adfox.ru adriver.ru ad.mail.ru top.mail.ru pixel.vk.com ads.vk.com top-fwz1.mail.ru criteo.com criteo.net hotjar.com hotjar.io mouseflow.com scorecardresearch.com quantserve.com taboola.com outbrain.com adnxs.com rubiconproject.com pubmatic.com openx.net adsrvr.org smartadserver.com adform.net casalemedia.com adsymptotic.com amazon-adsystem.com unityads.unity3d.com ads.unity.com applovin.com applvn.com ads.mopub.com adcolony.com inmobi.com vungle.com chartboost.com analytics.tiktok.com app.adjust.com api.amplitude.com api.mixpanel.com api.segment.io";
pub fn valid_dns(value: &str) -> bool {
    value
        .parse::<std::net::Ipv4Addr>()
        .is_ok_and(|v| (1..=223).contains(&v.octets()[0]) && !v.is_loopback())
}

pub fn supported_node(node: &Node) -> bool {
    let cfg = &node.config;
    if node.address.is_empty()
        || node.address.len() > 253
        || node
            .address
            .chars()
            .any(|c| c.is_control() || c.is_whitespace())
        || node.port == 0
        || node.address == "0.0.0.0"
    {
        return false;
    }
    let present = |field: &Value| field.as_str().is_some_and(|s| !s.trim().is_empty());
    let tls = cfg["tls"]["enabled"] == true && cfg["tls"]["insecure"] != true;
    match cfg["type"].as_str() {
        Some("vless") => {
            tls && present(&cfg["uuid"])
                && (cfg["tls"]["reality"]["enabled"] != true
                    || present(&cfg["tls"]["reality"]["public_key"]))
        }
        Some("trojan") => tls && present(&cfg["password"]),
        Some("shadowsocks") => {
            present(&cfg["password"])
                && matches!(
                    cfg["method"].as_str(),
                    Some(
                        "aes-128-gcm"
                            | "aes-192-gcm"
                            | "aes-256-gcm"
                            | "chacha20-ietf-poly1305"
                            | "xchacha20-ietf-poly1305"
                            | "2022-blake3-aes-128-gcm"
                            | "2022-blake3-aes-256-gcm"
                            | "2022-blake3-chacha20-poly1305"
                    )
                )
        }
        Some("hysteria") => tls,
        Some("anytls" | "hysteria2") => tls && present(&cfg["password"]),
        Some("tuic") => tls && present(&cfg["uuid"]) && present(&cfg["password"]),
        Some("vmess") => {
            present(&cfg["uuid"])
                && matches!(
                    cfg["security"].as_str(),
                    Some("auto" | "aes-128-gcm" | "chacha20-poly1305")
                )
        }
        Some("naive" | "http") => tls && present(&cfg["username"]) && present(&cfg["password"]),
        Some("snell") => present(&cfg["psk"]) && matches!(cfg["version"].as_u64(), Some(4 | 6)),
        Some("ssh") => {
            present(&cfg["host_key"][0]) && present(&cfg["user"]) && present(&cfg["password"])
        }
        Some("openvpn-client") => {
            present(&cfg["tls"]["peer_fingerprint"][0])
                && present(&cfg["username"])
                && present(&cfg["password"])
        }
        Some("openconnect") => {
            cfg["system"] == false && present(&cfg["username"]) && present(&cfg["password"])
        }
        Some("wireguard") => {
            present(&cfg["private_key"]) && present(&cfg["peers"][0]["public_key"])
        }
        _ => false,
    }
}

// Windows resolves process paths with their original case. Quote every
// executable name and anchor it at a path separator to avoid partial matches.
fn process_patterns(apps: &[String]) -> Vec<String> {
    apps.iter()
        .map(|name| {
            let escaped: String = name
                .chars()
                .flat_map(|ch| {
                    [r"\.+*?()|[]{}^$".contains(ch).then_some('\\'), Some(ch)]
                        .into_iter()
                        .flatten()
                })
                .collect();
            format!(r"(?i)(?:^|[\\/]){escaped}$")
        })
        .collect()
}

fn apply_default_routes(
    config: &mut Value,
    core_cfg: &CoreConfig,
    mode: RunMode,
    target_tag: &str,
) {
    let inbound_tags = if mode == RunMode::Proxy {
        vec!["mixed-in"]
    } else {
        vec!["mixed-in", "tun-in"]
    };

    // Build Route Rules & Rule Sets (GeoSite / GeoIP)
    let mut route_rules = vec![
        json!({"port":53,"action":"hijack-dns"}),
        json!({"action":"sniff","timeout":"300ms"}),
        json!({
            "protocol": "dns",
            "action": "hijack-dns"
        }),
        json!({
            "ip_is_private": true,
            "outbound": "direct"
        }),
    ];

    // Custom bypass domains
    let custom_domains: Vec<&str> = core_cfg
        .custom_bypass_domains
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();

    if !custom_domains.is_empty() {
        route_rules.push(json!({
            "domain_suffix": custom_domains,
            "outbound": "direct"
        }));
    }

    // Default route through proxy
    route_rules.push(json!({
        "inbound": inbound_tags,
        "outbound": target_tag
    }));

    config["route"]["rules"] = json!(route_rules);
    config["route"]["final"] = json!(target_tag);
    config["dns"]["reverse_mapping"] = json!(true);
    config["dns"]["final"] = json!("dns-remote");
}

fn apply_selection(config: &mut Value, traffic: &Traffic) {
    let mut matcher = match traffic.mode {
        TrafficMode::All => return,
        TrafficMode::Apps => json!({"process_path_regex": process_patterns(&traffic.apps)}),
        TrafficMode::Sites => json!({"domain_suffix": traffic.sites}),
    };
    let mut routes = vec![json!({"port": 53, "action":"hijack-dns"})];
    if traffic.mode == TrafficMode::Sites {
        routes.push(json!({"action":"sniff", "timeout":"500ms"}));
        routes.push(json!({"protocol":"dns", "action":"hijack-dns"}));
        config["dns"]["reverse_mapping"] = json!(true);
    }
    routes.push(json!({"ip_is_private":true, "outbound":"direct"}));
    let mut dns_rules = vec![];
    let excluding = traffic.mode == TrafficMode::Apps && traffic.exclude;
    if !traffic.empty() {
        let mut dns_match = matcher.clone();
        dns_match["server"] = json!("dns-remote");
        dns_rules.push(dns_match);
        matcher["outbound"] = json!(if excluding { "direct" } else { "proxy-out" });
        routes.push(matcher);
    }
    config["route"]["rules"] = json!(routes);
    config["route"]["final"] = json!(if excluding { "proxy-out" } else { "direct" });
    config["dns"]["rules"] = json!(dns_rules);
    // The Windows DNS Client service may own DNS packets on behalf of a
    // selected app. Never send those queries to the direct resolver.
    config["dns"]["final"] = json!(if traffic.mode == TrafficMode::Apps {
        "dns-remote"
    } else {
        "dns-direct"
    });
}

pub fn generate_singbox_config(
    node: &Node,
    mode: RunMode,
    mixed_port: u16,
    dns_server: &str,
    core_cfg: &CoreConfig,
) -> Value {
    let mut node_config = node.config.clone();
    let node_tag = "proxy-out";
    node_config["tag"] = json!(node_tag);

    // Override uTLS fingerprint if applicable
    if let Some(tls) = node_config.get_mut("tls") {
        if let Some(utls) = tls.get_mut("utls") {
            utls["fingerprint"] = json!(core_cfg.utls_fingerprint);
        }
    }

    let mut inbounds = vec![json!({
        "type": "mixed",
        "tag": "mixed-in",
        "listen": "127.0.0.1",
        "listen_port": mixed_port
    })];

    if mode == RunMode::Tun || core_cfg.traffic.mode != TrafficMode::All {
        inbounds.push(json!({
            "type": "tun",
            "tag": "tun-in",
            "interface_name": "singbox-tun",
            "address": [
                "172.19.0.1/30", "fdfe:dcba:9876::1/126"
            ],
            "mtu": core_cfg.mtu,
            "auto_route": true,
            "strict_route": true,
            "stack": core_cfg.stack
        }));
    }

    let mut outbounds = vec![json!({
        "type": "direct",
        "tag": "direct"

    })];

    let mut endpoints = Vec::new();

    match node.node_type {
        NodeType::Outbound => {
            outbounds.insert(0, node_config);
        }
        NodeType::Endpoint => {
            endpoints.push(node_config);
        }
    }

    let target_tag = node_tag;

    let mut config = json!({
        "log": {
            "disabled": true
        },
        "dns": {
            "servers": [
                {
                    "type": if matches!(dns_server,"1.1.1.1"|"1.0.0.1"|"8.8.8.8"|"8.8.4.4") {"https"} else {"udp"},
                    "tag": "dns-remote",
                    "server": dns_server,
                    "detour": target_tag
                },
                {
                    "type": "https",
                    "tag": "dns-direct",
                    "server": "1.1.1.1"
                }
            ],
            "strategy": "prefer_ipv4"
        },
        "inbounds": inbounds,
        "outbounds": outbounds,
        "route": {
            "auto_detect_interface": true,
            "default_domain_resolver": "dns-direct"
        }
    });

    if !endpoints.is_empty() {
        config["endpoints"] = json!(endpoints);
    }

    if core_cfg.traffic.mode == TrafficMode::All {
        apply_default_routes(&mut config, core_cfg, mode, target_tag);
    } else {
        apply_selection(&mut config, &core_cfg.traffic);
    }
    if core_cfg.enable_adblock {
        let domains: Vec<_> = AD_DOMAINS.split_whitespace().collect();
        let mut rules = config["dns"]["rules"]
            .take()
            .as_array()
            .cloned()
            .unwrap_or_default();
        rules.insert(
            0,
            json!({"domain_suffix":domains,"action":"reject","method":"default"}),
        );
        config["dns"]["rules"] = json!(rules);
    }
    config
}

pub fn routed(s: &crate::types::AppSettings, node: &Node) -> Result<Value, String> {
    if !supported_node(node) || !valid_dns(&s.dns) || s.core_config.traffic.empty() {
        return Err(tr("Проверьте сервер, DNS и выбор приложений").into());
    }
    let mut cfg = generate_singbox_config(node, s.mode, s.port, &s.dns, &s.core_config);
    crate::geo::attach(&mut cfg, &s.core_config)?;
    let t = &s.core_config.traffic;
    if t.mode == TrafficMode::Apps && !t.exclude && !t.assigned.is_empty() {
        let mut grouped = std::collections::BTreeMap::<String, Vec<String>>::new();
        for app in &t.apps {
            if let Some(key) = t.assigned.get(app) {
                grouped.entry(key.clone()).or_default().push(app.clone());
            }
        }
        let by_key: std::collections::HashMap<_, _> =
            s.nodes.iter().map(|n| (n.key(), n)).collect();
        for (i, (key, apps)) in grouped.into_iter().enumerate() {
            let n = by_key
                .get(&key)
                .filter(|n| supported_node(n))
                .ok_or_else(|| {
                    tr("Назначенный сервер исчез. Выберите его заново в разделе «Маршруты».")
                        .to_owned()
                })?;
            let tag = format!("app-{i}");
            let mut item = n.config.clone();
            item["tag"] = json!(tag);
            let section = if n.node_type == NodeType::Endpoint {
                "endpoints"
            } else {
                "outbounds"
            };
            if cfg[section].is_null() {
                cfg[section] = json!([]);
            }
            cfg[section].as_array_mut().unwrap().push(item);
            // Use the same encrypted/UDP resolver settings as the primary exit.
            // Keep reject rules first and the generic apps matcher last.
            let dns_tag = format!("dns-{tag}");
            let mut resolver = cfg["dns"]["servers"][0].clone();
            resolver["tag"] = json!(dns_tag);
            resolver["detour"] = json!(tag);
            cfg["dns"]["servers"].as_array_mut().unwrap().push(resolver);
            let dns_rules = cfg["dns"]["rules"].as_array_mut().unwrap();
            let before = dns_rules
                .iter()
                .position(|rule| rule["server"] == "dns-remote")
                .unwrap_or(dns_rules.len());
            dns_rules.insert(
                before,
                json!({"process_path_regex":process_patterns(&apps),"server":dns_tag}),
            );
            let rules = cfg["route"]["rules"].as_array_mut().unwrap();
            let index = rules.len() - 1;
            rules.insert(
                index,
                json!({"process_path_regex":process_patterns(&apps),"outbound":tag}),
            );
        }
    }
    Ok(cfg)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(traffic: Traffic) -> Value {
        let core = CoreConfig {
            traffic,
            ..Default::default()
        };
        let node = Node {
            name: "Local".into(),
            address: "127.0.0.1".into(),
            port: 9,
            node_type: NodeType::Outbound,
            protocol: "socks".into(),
            ping: None,
            config: json!({"type":"socks", "server":"127.0.0.1", "server_port":9}),
        };
        generate_singbox_config(&node, RunMode::Tun, 2080, "8.8.8.8", &core)
    }

    #[test]
    fn old_settings_keep_full_routing() {
        let mut old = serde_json::to_value(CoreConfig::default()).unwrap();
        old.as_object_mut().unwrap().remove("traffic");
        let core: CoreConfig = serde_json::from_value(old).unwrap();
        assert_eq!(core.traffic.mode, TrafficMode::All);
        let cfg = config(core.traffic);
        assert_eq!(cfg["route"]["final"], "proxy-out");
        assert_eq!(cfg["dns"]["final"], "dns-remote");
        assert_eq!(cfg["dns"]["servers"][0]["type"], "https");
        assert_eq!(
            cfg["route"]["rules"].as_array().unwrap().last().unwrap()["outbound"],
            "proxy-out"
        );
    }

    #[test]
    fn selected_sites_override_existing_exclusions_and_match_dns() {
        let cfg = config(Traffic {
            mode: TrafficMode::Sites,
            sites: vec!["vk.com".into(), "example.ru".into()],
            apps: vec!["other.exe".into()],
            ..Default::default()
        });
        let rules = cfg["route"]["rules"].as_array().unwrap();
        assert_eq!(cfg["route"]["final"], "direct");
        assert_eq!(cfg["dns"]["final"], "dns-direct");
        assert!(rules.iter().any(|r| r["action"] == "sniff"));
        let selected = rules.last().unwrap();
        assert_eq!(selected["domain_suffix"], json!(["vk.com", "example.ru"]));
        assert_eq!(selected["outbound"], "proxy-out");
        assert_eq!(
            cfg["dns"]["rules"][0]["domain_suffix"],
            selected["domain_suffix"]
        );
        assert!(!cfg.to_string().contains("other.exe"));
        assert_eq!(
            rules
                .iter()
                .filter(|r| r.get("domain_suffix").is_some())
                .count(),
            1
        );
    }

    #[test]
    fn process_is_a_literal_basename_and_empty_list_does_not_proxy_everything() {
        let mut traffic = Traffic {
            mode: TrafficMode::Apps,
            ..Default::default()
        };
        assert!(traffic.empty());
        let cfg = config(traffic.clone());
        assert!(!cfg["route"].to_string().contains("proxy-out"));
        traffic.apps.push("a+b (1).exe".into());
        let cfg = config(traffic);
        assert_eq!(cfg["route"]["final"], "direct");
        assert_eq!(cfg["dns"]["final"], "dns-remote");
        let last = cfg["route"]["rules"].as_array().unwrap().last().unwrap();
        assert_eq!(
            last["process_path_regex"][0],
            r"(?i)(?:^|[\\/])a\+b \(1\)\.exe$"
        );
        assert_eq!(last["outbound"], "proxy-out");
    }
}
