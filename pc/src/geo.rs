use crate::i18n::tr;
use crate::types::{hex_digest, CoreConfig, TrafficMode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    net::{IpAddr, ToSocketAddrs},
    path::PathBuf,
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Rule {
    pub action: String,
    pub kind: String,
    pub key: String,
    pub hash: String,
}
impl Rule {
    pub fn line(&self) -> String {
        format!("{} {}:{}", self.action, self.kind, self.key)
    }
}
#[derive(Default)]
struct Set {
    suffix: Vec<String>,
    exact: Vec<String>,
    nets: Vec<String>,
}
const LIMIT: usize = 8 * 1024 * 1024;
fn cache() -> PathBuf {
    crate::embed::get_app_dir().join("rules-v2")
}
fn domain(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 253
        && s.split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && l.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
}
fn cidr(s: &str) -> Option<(IpAddr, u8)> {
    let (ip, n) = s.split_once('/')?;
    let addr = ip.parse::<IpAddr>().ok()?;
    let bits = n.parse::<u8>().ok()?;
    (bits <= if addr.is_ipv4() { 32 } else { 128 }).then_some((addr, bits))
}
fn contains(s: &str, ip: IpAddr) -> bool {
    match (cidr(s), ip) {
        (Some((IpAddr::V4(a), n)), IpAddr::V4(b)) => {
            n == 0 || (u32::from(a) ^ u32::from(b)).leading_zeros() >= u32::from(n)
        }
        (Some((IpAddr::V6(a), n)), IpAddr::V6(b)) => {
            n == 0 || (u128::from(a) ^ u128::from(b)).leading_zeros() >= u32::from(n)
        }
        _ => false,
    }
}
fn parse(kind: &str, data: &str) -> Result<Set, String> {
    let mut out = Set::default();
    for line in data
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
    {
        if kind == "geoip" || kind == "ip" {
            cidr(line).ok_or(tr("Неверная подсеть CIDR"))?;
            out.nets.push(line.into());
        } else {
            let name = line.trim_start_matches("+.").to_ascii_lowercase();
            if !domain(&name) {
                return Err(tr("Неподдерживаемая запись GeoSite").into());
            }
            if kind == "domain" || line.starts_with("+.") {
                out.suffix.push(name)
            } else {
                out.exact.push(name)
            }
        }
    }
    if out.nets.is_empty() && out.exact.is_empty() && out.suffix.is_empty() {
        return Err(tr("Пустой набор правил").into());
    }
    Ok(out)
}
pub fn prepare(text: &str) -> Result<Vec<Rule>, String> {
    let mut out = Vec::new();
    let mut size = 0;
    for (i, s) in text.lines().enumerate() {
        let line = s.trim().to_ascii_lowercase();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let err = crate::i18n::message(
            "Строка {0}. Пример — vpn geosite:youtube",
            &[format!("{}", i + 1)],
        );
        let (action, body) = line.split_once(' ').ok_or(&err)?;
        let (kind, key) = body.trim().split_once(':').ok_or(&err)?;
        if !matches!(action, "vpn" | "direct" | "block") || out.len() >= 32 {
            return Err(err);
        }
        let hash = match kind {
            "domain" | "ip" => {
                parse(kind, key)?;
                String::new()
            }
            "geosite" | "geoip" => {
                if key.is_empty()
                    || key.len() > 80
                    || key.contains("..")
                    || !key
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_@.!".contains(&b))
                {
                    return Err(err);
                }
                let url=format!("https://api.github.com/repos/MetaCubeX/meta-rules-dat/contents/geo/{kind}/{key}.list?ref=meta");
                let mut raw = String::new();
                let resp = ureq::AgentBuilder::new()
                    .redirects(0)
                    .timeout(std::time::Duration::from_secs(30))
                    .build()
                    .get(&url)
                    .set("Accept", "application/vnd.github.raw+json")
                    .set("User-Agent", "EROID-VPN/1.8")
                    .call()
                    .map_err(|_| {
                        crate::i18n::message(
                            "{0}:{1} — проверьте имя набора и доступ к GitHub",
                            &[format!("{}", kind), format!("{}", key)],
                        )
                    })?;
                resp.into_reader()
                    .take(LIMIT as u64 + 1)
                    .read_to_string(&mut raw)
                    .map_err(|_| tr("Ошибка чтения набора"))?;
                size += raw.len();
                if size > LIMIT {
                    return Err(tr("Суммарный лимит наборов 8 МиБ").into());
                }
                parse(kind, &raw)?;
                let hash = hex_digest(raw.as_bytes());
                let dir = cache();
                std::fs::create_dir_all(&dir).map_err(|_| tr("Папка правил недоступна"))?;
                let mut temp =
                    tempfile::NamedTempFile::new_in(&dir).map_err(|_| tr("Ошибка записи"))?;
                temp.write_all(raw.as_bytes())
                    .map_err(|_| tr("Ошибка записи"))?;
                temp.persist(dir.join(&hash))
                    .map_err(|_| tr("Ошибка сохранения правил"))?;
                hash
            }
            _ => return Err(err),
        };
        out.push(Rule {
            action: action.into(),
            kind: kind.into(),
            key: key.into(),
            hash,
        });
    }
    Ok(out)
}
fn load(r: &Rule) -> Result<Set, String> {
    if matches!(r.kind.as_str(), "ip" | "domain") {
        return parse(&r.kind, &r.key);
    }
    let err = tr("Набор правил недоступен. Пересохраните правила.");
    if r.hash.len() != 64 || !r.hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(err.into());
    }
    let raw = std::fs::read_to_string(cache().join(&r.hash)).map_err(|_| err)?;
    if raw.len() > LIMIT || hex_digest(raw.as_bytes()) != r.hash {
        return Err(err.into());
    }
    parse(&r.kind, &raw)
}
fn suffix(name: &str, key: &str) -> bool {
    name == key || name.strip_suffix(key).is_some_and(|s| s.ends_with('.'))
}
pub fn attach(cfg: &mut Value, core: &CoreConfig) -> Result<(), String> {
    if core.traffic.mode != TrafficMode::All || core.custom_rules.is_empty() {
        return Ok(());
    }
    let mut route = vec![];
    let mut dns = vec![];
    let mut sets = vec![];
    let mut resolved = false;
    for (i, r) in core.custom_rules.iter().enumerate() {
        let set = load(r)?;
        let is_ip = !set.nets.is_empty();
        let tag = format!("user-{i}");
        let mut head = vec![];
        if !set.suffix.is_empty() {
            head.push(json!({"domain_suffix":set.suffix}))
        }
        if !set.exact.is_empty() {
            head.push(json!({"domain":set.exact}))
        }
        if is_ip {
            head.push(json!({"ip_cidr":set.nets}));
            if !resolved {
                route.push(json!({"action":"resolve","server":"dns-remote"}));
                resolved = true;
            }
        }
        sets.push(json!({"type":"inline","tag":tag,"rules":head}));
        let block = r.action == "block";
        let direct = r.action == "direct";
        route.push(if block {
            json!({"rule_set":tag,"action":"reject"})
        } else {
            json!({"rule_set":tag,"outbound":if direct{"direct"}else{"proxy-out"}})
        });
        if !is_ip {
            dns.push(if block {
                json!({"rule_set":tag,"action":"reject"})
            } else {
                json!({"rule_set":tag,"server":if direct{"dns-direct"}else{"dns-remote"}})
            });
        }
    }
    cfg["route"]["rule_set"] = json!(sets);
    let rules = cfg["route"]["rules"].as_array_mut().unwrap();
    let start = rules
        .iter()
        .position(|v| v["ip_is_private"] == true)
        .unwrap()
        + 1;
    rules.splice(start..start, route);
    if !cfg["dns"]["rules"].is_array() {
        cfg["dns"]["rules"] = json!([]);
    }
    cfg["dns"]["rules"].as_array_mut().unwrap().extend(dns);
    Ok(())
}
pub fn preview(core: &CoreConfig, name: &str) -> Result<String, String> {
    let mode = core.traffic.mode;
    if mode == TrafficMode::Apps {
        return Ok(tr("Маршрут определяется приложением, а не только сайтом.").into());
    }
    let domain_match = |s: &str| suffix(name, s.trim());
    if core.enable_adblock
        && crate::generator::AD_DOMAINS
            .split_whitespace()
            .any(domain_match)
    {
        return Ok(tr("Блокировка · локальный DNS").into());
    }
    if mode == TrafficMode::Sites {
        return Ok(if core.traffic.sites.iter().any(|d| domain_match(d)) {
            tr("VPN · выбранный сайт")
        } else {
            tr("Напрямую · вне списка")
        }
        .into());
    }
    let mut ips = vec![];
    if core.custom_rules.iter().any(|r| r.kind.ends_with("ip")) {
        ips = (name, 443)
            .to_socket_addrs()
            .map_err(|_| tr("Не удалось получить IP через DNS"))?
            .map(|a| a.ip())
            .collect();
        if ips.is_empty() {
            return Err(tr("Нет IP для GeoIP").into());
        }
    }
    let sets = core
        .custom_rules
        .iter()
        .map(load)
        .collect::<Result<Vec<_>, _>>()?;
    let mut answers = vec![];
    for ip in if ips.is_empty() {
        vec![None]
    } else {
        ips.into_iter().map(Some).collect()
    } {
        let mut result = if core
            .custom_bypass_domains
            .split(',')
            .filter(|s| !s.is_empty())
            .any(domain_match)
        {
            tr("Напрямую · исключение").into()
        } else {
            tr("VPN · по умолчанию").to_string()
        };
        for (r, set) in core.custom_rules.iter().zip(&sets) {
            if set.exact.iter().any(|s| s == name)
                || set.suffix.iter().any(|s| domain_match(s))
                || ip.is_some_and(|addr| set.nets.iter().any(|n| contains(n, addr)))
            {
                result = format!(
                    "{} · {}:{}",
                    match r.action.as_str() {
                        "direct" => tr("Напрямую"),
                        "block" => tr("Блокировка"),
                        _ => "VPN",
                    },
                    r.kind,
                    r.key
                );
                break;
            }
        }
        if let Some(addr) = ip {
            if match addr {
                IpAddr::V4(v) => v.is_private() || v.is_loopback() || v.is_link_local(),
                IpAddr::V6(v) => {
                    v.is_loopback() || v.is_unique_local() || v.is_unicast_link_local()
                }
            } {
                result = tr("Напрямую · локальная сеть").into()
            }
            result = format!("{addr} → {result}");
        }
        if !answers.contains(&result) {
            answers.push(result)
        }
    }
    Ok(answers.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{generator, parser, runner, types::AppSettings};

    #[test]
    fn imports_multiple_reality_nodes_and_unicode() {
        let text = r#"{"outbounds":[null,{"type":"vless","tag":"Germany","server":"de.example.org","uuid":"test","tls":{"enabled":true}},{"protocol":"vless","tag":"India · Mumbai","settings":{"vnext":[{},{"address":"in.example.org","port":"443","users":[{},{"id":"test"}]}]},"streamSettings":{"security":"reality","realitySettings":{"password":"dummy-public","serverName":"example.org","shortId":"ab12"}}}]}"#;
        for data in [
            text.to_string(),
            base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, text),
        ] {
            let result = parser::fetch_and_parse_subscription(&data, "").unwrap();
            assert_eq!(result.nodes.len(), 2);
            let n = &result.nodes[1];
            assert_eq!(n.name, "India · Mumbai");
            assert_eq!(n.config["tls"]["reality"]["public_key"], "dummy-public");
        }
        let node = parser::parse_vless(
            "vless://test@in.example.org?security=reality&pbk=dummy#🇮🇳 India & Delhi",
        )
        .unwrap();
        assert_eq!(node.name, "🇮🇳 India & Delhi");
    }

    fn validate(rules: Vec<Rule>) {
        let mut settings = AppSettings::default();
        settings.core_config.custom_rules = rules;
        let node = parser::parse_vless(
            "vless://00000000-0000-4000-8000-000000000001@edge.example.org?security=tls",
        )
        .unwrap();
        let cfg = generator::routed(&settings, &node).unwrap();
        assert_eq!(
            cfg["route"]["rule_set"].as_array().unwrap().len(),
            settings.core_config.custom_rules.len()
        );
        runner::check(&cfg).unwrap();
    }
    #[test]
    fn ordered_rules_and_matching() {
        assert!(prepare("direct geoip:../x").is_err());
        assert!(prepare("vpn ip:127.0.0.1/65").is_err());
        assert!(contains("203.0.113.0/24", "203.0.113.4".parse().unwrap()));
        assert!(!contains("203.0.113.0/24", "203.0.114.4".parse().unwrap()));
        let mut core = CoreConfig::default();
        core.custom_rules =
            prepare("block domain:ads.example.org\ndirect domain:example.org").unwrap();
        assert!(preview(&core, "a.ads.example.org")
            .unwrap()
            .contains("Блокировка"));
        assert!(preview(&core, "x.example.org")
            .unwrap()
            .contains("Напрямую"));
        assert!(preview(&core, "fakeexample.org").unwrap().contains("VPN"));
        core.custom_rules
            .extend(prepare("vpn ip:203.0.113.0/24").unwrap());
        validate(core.custom_rules);
    }
    #[test]
    #[ignore = "downloads MetaCubeX data from GitHub"]
    fn live_rules() {
        let rules = prepare("vpn geosite:youtube\ndirect geoip:in").unwrap();
        assert!(load(&rules[0])
            .unwrap()
            .suffix
            .iter()
            .any(|d| d == "youtube.com"));
        assert!(load(&rules[1]).unwrap().nets.len() > 1000);
        validate(rules);
    }
}
