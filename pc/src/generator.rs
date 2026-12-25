use crate::types::{CoreConfig, Node, NodeType, RunMode, Traffic, TrafficMode};
use serde_json::{json, Value};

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
        json!({
            "protocol": "dns",
            "action": "hijack-dns"
        }),
        json!({
            "ip_is_private": true,
            "outbound": "direct"
        }),
    ];

    // Keep the offline RU list scoped to the default profile.
    if core_cfg.enable_geosite_ru {
        let domains = json!([
            ".ru",
            ".su",
            ".xn--p1ai",
            "vk.com",
            "vk.ru",
            "mail.ru",
            "yandex.ru",
            "ya.ru",
            "yandex.net",
            "yastatic.net",
            "yandex.com",
            "tbank.ru",
            "tinkoff.ru",
            "t-static.ru",
            "cdn-tinkoff.ru",
            "sberbank.ru",
            "sber.ru",
            "vtb.ru",
            "alfabank.ru",
            "alfa-bank.ru",
            "gosuslugi.ru",
            "nalog.gov.ru",
            "mos.ru",
            "avito.ru",
            "avito.st",
            "ozon.ru",
            "ozonusercontent.com",
            "wildberries.ru",
            "wb.ru",
            "wbpay.ru",
            "wbbasket.ru",
            "2gis.ru",
            "2gis.com",
            "kinopoisk.ru",
            "rutube.ru",
            "rzd.ru"
        ]);
        config["route"]["rule_set"] = json!([{
            "type":"inline", "tag":"geosite-ru",
            "rules":[{"domain_suffix": domains}]
        }]);
        route_rules.push(json!({"rule_set":"geosite-ru", "outbound":"direct"}));
    }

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
}

fn apply_selection(config: &mut Value, traffic: &Traffic) {
    let mut matcher = match traffic.mode {
        TrafficMode::All => return,
        TrafficMode::Apps => json!({"process_path_regex": process_patterns(&traffic.apps)}),
        TrafficMode::Sites => json!({"domain_suffix": traffic.sites}),
    };
    let mut routes = vec![json!({"port": 53, "action":"hijack-dns"})];
    if traffic.mode == TrafficMode::Sites {
        // A browser launched from the site list uses the explicit local proxy.
        // Its media, API calls and redirects must not depend on the destination host.
        routes.insert(0, json!({"inbound":["mixed-in"],"outbound":"proxy-out"}));
        routes.push(json!({"action":"sniff", "timeout":"500ms"}));
        routes.push(json!({"protocol":"dns", "action":"hijack-dns"}));
        config["dns"]["reverse_mapping"] = json!(true);
    }
    routes.push(json!({"ip_is_private":true, "outbound":"direct"}));
    let mut dns_rules = vec![];
    if !traffic.empty() {
        let mut dns_match = matcher.clone();
        dns_match["server"] = json!("dns-remote");
        dns_rules.push(dns_match);
        matcher["outbound"] = json!("proxy-out");
        routes.push(matcher);
    }
    config["route"]["rules"] = json!(routes);
    config["route"]["final"] = json!("direct");
    config["dns"]["rules"] = json!(dns_rules);
    config["dns"]["final"] = json!("dns-direct");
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
                "172.19.0.1/30"
            ],
            "mtu": core_cfg.mtu,
            "auto_route": core_cfg.auto_route || core_cfg.traffic.mode != TrafficMode::All,
            "strict_route": core_cfg.strict_route,
            "stack": core_cfg.stack
        }));
    }

    let mut outbounds = vec![
        json!({
            "type": "direct",
            "tag": "direct"
        }),
        json!({
            "type": "block",
            "tag": "block"
        }),
    ];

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
            "level": core_cfg.log_level,
            "timestamp": true
        },
        "dns": {
            "servers": [
                {
                    "type": "udp",
                    "tag": "dns-remote",
                    "server": dns_server,
                    "detour": target_tag
                },
                {
                    "type": "udp",
                    "tag": "dns-direct",
                    "server": "77.88.8.8"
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
    config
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
        });
        let rules = cfg["route"]["rules"].as_array().unwrap();
        assert_eq!(cfg["route"]["final"], "direct");
        assert_eq!(cfg["dns"]["final"], "dns-direct");
        assert_eq!(rules[0]["inbound"], json!(["mixed-in"]));
        assert_eq!(rules[0]["outbound"], "proxy-out");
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
        let last = cfg["route"]["rules"].as_array().unwrap().last().unwrap();
        assert_eq!(
            last["process_path_regex"][0],
            r"(?i)(?:^|[\\/])a\+b \(1\)\.exe$"
        );
        assert_eq!(last["outbound"], "proxy-out");
    }
}
