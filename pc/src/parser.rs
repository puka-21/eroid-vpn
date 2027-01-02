use crate::i18n::tr;
use crate::types::{Node, NodeType};
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE},
    Engine as _,
};
use std::collections::HashMap;
use url::Url;

pub fn safe_b64decode(input: &str) -> Option<String> {
    let clean = input.trim().replace('\r', "").replace('\n', "");
    let mut padded = clean.clone();
    while padded.len() % 4 != 0 {
        padded.push('=');
    }
    if let Ok(bytes) = STANDARD.decode(&padded) {
        if let Ok(s) = String::from_utf8(bytes) {
            return Some(s);
        }
    }
    if let Ok(bytes) = URL_SAFE.decode(&padded) {
        if let Ok(s) = String::from_utf8(bytes) {
            return Some(s);
        }
    }
    None
}

// VPN links encode URI data, not form submissions. Literal '+' belongs to the key or path.
fn query_params(url: &Url) -> HashMap<String, String> {
    let raw = url.query().unwrap_or_default().replace('+', "%2B");
    url::form_urlencoded::parse(raw.as_bytes())
        .into_owned()
        .collect()
}

pub fn parse_vless(raw: &str) -> Option<Node> {
    let parsed = Url::parse(raw).ok()?;
    if parsed.scheme() != "vless" {
        return None;
    }

    let uuid = parsed.username().to_string();
    let host = parsed.host_str()?.to_string();
    let port = parsed.port().unwrap_or(443);
    let tag = parsed
        .fragment()
        .map(|f| urlencoding_decode(f))
        .unwrap_or_else(|| format!("VLESS-{host}:{port}"));

    // Filter out dummy/stub provider warning nodes (e.g. 0.0.0.0:1)
    if host == "0.0.0.0" || uuid == "00000000-0000-0000-0000-000000000000" {
        return None;
    }

    let params = query_params(&parsed);
    let sec = params
        .get("security")
        .map(|s| s.as_str())
        .unwrap_or("none")
        .to_lowercase();
    let flow = params.get("flow").cloned().unwrap_or_default();
    let sni = params
        .get("sni")
        .or_else(|| params.get("peer"))
        .cloned()
        .unwrap_or_else(|| host.clone());
    let fp = params
        .get("fp")
        .cloned()
        .unwrap_or_else(|| "chrome".to_string());
    let pbk = params
        .get("pbk")
        .or_else(|| params.get("publicKey"))
        .or_else(|| params.get("public_key"))
        .cloned()
        .unwrap_or_default();
    let sid = params
        .get("sid")
        .or_else(|| params.get("shortId"))
        .cloned()
        .unwrap_or_default();
    let net = params
        .get("type")
        .map(|s| s.as_str())
        .unwrap_or("tcp")
        .to_lowercase();
    let path = params
        .get("path")
        .cloned()
        .unwrap_or_else(|| "/".to_string());

    let mut outbound = serde_json::json!({
        "type": "vless",
        "tag": tag,
        "server": host,
        "server_port": port,
        "uuid": uuid
    });

    if !flow.is_empty() {
        outbound["flow"] = serde_json::Value::String(flow);
    }

    let mut is_reality = false;
    if sec == "tls" || sec == "reality" {
        let mut tls = serde_json::json!({
            "enabled": true,
            "server_name": sni,
            "utls": {
                "enabled": true,
                "fingerprint": fp
            }
        });
        if sec == "reality" {
            is_reality = true;
            tls["reality"] = serde_json::json!({
                "enabled": true,
                "public_key": pbk,
                "short_id": sid
            });
        }
        outbound["tls"] = tls;
    }

    if net == "ws" {
        outbound["transport"] = serde_json::json!({
            "type": "ws",
            "path": path,
            "headers": {
                "Host": params.get("host").unwrap_or(&sni)
            }
        });
    } else if net == "grpc" {
        outbound["transport"] = serde_json::json!({"type":"grpc","service_name":params.get("serviceName").or_else(||params.get("path")).map(String::as_str).unwrap_or("")});
    }
    Some(Node {
        name: tag.clone(),
        node_type: NodeType::Outbound,
        protocol: if is_reality {
            "VLESS-Reality".to_string()
        } else {
            "VLESS".to_string()
        },
        config: outbound,
        address: host,
        port,
        ping: None,
    })
}

pub fn parse_trojan(raw: &str) -> Option<Node> {
    let parsed = Url::parse(raw).ok()?;
    if parsed.scheme() != "trojan" {
        return None;
    }

    let mut password = urlencoding_decode(parsed.username());
    if let Some(tail) = parsed.password() {
        password.push(':');
        password.push_str(&urlencoding_decode(tail));
    }
    if password.is_empty() {
        return None;
    }
    let host = parsed.host_str()?.to_string();
    let port = parsed.port().unwrap_or(443);
    let tag = parsed
        .fragment()
        .map(|f| urlencoding_decode(f))
        .unwrap_or_else(|| format!("Trojan-{host}:{port}"));

    if host == "0.0.0.0" {
        return None;
    }

    let params = query_params(&parsed);
    let sni = params
        .get("sni")
        .or_else(|| params.get("peer"))
        .cloned()
        .unwrap_or_else(|| host.clone());

    let mut outbound = serde_json::json!({
        "type": "trojan",
        "tag": tag,
        "server": host,
        "server_port": port,
        "password": password,
        "tls": {
            "enabled": true,
            "server_name": sni
        }
    });

    match params
        .get("type")
        .map(String::as_str)
        .unwrap_or("tcp")
        .to_ascii_lowercase()
        .as_str()
    {
        "tcp" | "raw" => {}
        "ws" => {
            let path = params.get("path").map(String::as_str).unwrap_or("/");
            outbound["transport"] = serde_json::json!({"type":"ws","path":path});
            if let Some(host) = params.get("host") {
                if host.chars().any(char::is_control) {
                    return None;
                }
                outbound["transport"]["headers"] = serde_json::json!({"Host":host});
            }
        }
        "grpc" => {
            let service = params
                .get("serviceName")
                .or_else(|| params.get("path"))
                .map(String::as_str)
                .unwrap_or("");
            outbound["transport"] = serde_json::json!({"type":"grpc","service_name":service});
        }
        _ => return None,
    }
    Some(Node {
        name: tag,
        node_type: NodeType::Outbound,
        protocol: "Trojan".to_string(),
        config: outbound,
        address: host,
        port,
        ping: None,
    })
}

pub fn parse_shadowsocks(raw: &str) -> Option<Node> {
    crate::protocols::link(raw)
}

pub fn parse_wireguard_or_awg(raw: &str) -> Option<Node> {
    let parsed = Url::parse(raw).ok()?;
    let scheme = parsed.scheme().to_lowercase();
    if scheme != "wireguard" && scheme != "awg" && scheme != "wg" {
        return None;
    }

    let private_key = urlencoding_decode(parsed.username());
    let host = parsed.host_str()?.to_string();
    let port = parsed.port().unwrap_or(51820);
    let tag = parsed
        .fragment()
        .map(|f| urlencoding_decode(f))
        .unwrap_or_else(|| format!("WG-{host}:{port}"));

    if host == "0.0.0.0" {
        return None;
    }

    let params = query_params(&parsed);
    let public_key = params
        .get("publickey")
        .or_else(|| params.get("peer_public_key"))
        .or_else(|| params.get("pubkey"))
        .cloned()
        .unwrap_or_default();
    let preshared_key = params
        .get("presharedkey")
        .or_else(|| params.get("psk"))
        .cloned();
    let address = params
        .get("address")
        .or_else(|| params.get("ip"))
        .cloned()
        .unwrap_or_else(|| "10.0.0.2/32".to_string());
    let mtu: u32 = params
        .get("mtu")
        .and_then(|m| m.parse().ok())
        .unwrap_or(1420);

    let is_amnezia = scheme == "awg" || params.contains_key("jc") || params.contains_key("jmin");

    let mut peer = serde_json::json!({
        "address": host,
        "port": port,
        "public_key": public_key,
        "allowed_ips": ["0.0.0.0/0", "::/0"]
    });

    if let Some(psk) = preshared_key {
        peer["pre_shared_key"] = serde_json::Value::String(psk);
    }

    let mut endpoint = serde_json::json!({
        "type": "wireguard",
        "tag": tag,
        "system": false,
        "address": [address],
        "private_key": private_key,
        "mtu": mtu,
        "peers": [peer]
    });

    if let Some(jc) = params.get("jc").and_then(|v| v.parse::<i64>().ok()) {
        endpoint["junk_packet_count"] = serde_json::Value::Number(jc.into());
    }
    if let Some(jmin) = params.get("jmin").and_then(|v| v.parse::<i64>().ok()) {
        endpoint["junk_packet_min_size"] = serde_json::Value::Number(jmin.into());
    }
    if let Some(jmax) = params.get("jmax").and_then(|v| v.parse::<i64>().ok()) {
        endpoint["junk_packet_max_size"] = serde_json::Value::Number(jmax.into());
    }

    Some(Node {
        name: tag,
        node_type: NodeType::Endpoint,
        protocol: if is_amnezia {
            "AmneziaWG".to_string()
        } else {
            "WireGuard".to_string()
        },
        config: endpoint,
        address: host,
        port,
        ping: None,
    })
}

pub fn parse_link(line: &str) -> Option<Node> {
    let t = line.trim();
    if t.starts_with("vless://") {
        parse_vless(t)
    } else if t.starts_with("trojan://") {
        parse_trojan(t)
    } else if t.starts_with("ss://") {
        parse_shadowsocks(t)
    } else if t.starts_with("wireguard://") || t.starts_with("awg://") || t.starts_with("wg://") {
        parse_wireguard_or_awg(t)
    } else {
        crate::protocols::link(t)
    }
}

pub struct SubscriptionResult {
    pub quota: Option<crate::types::Quota>,
    pub nodes: Vec<Node>,
    pub announce: Option<String>,
    pub max_devices_reached: bool,
}

pub fn valid_hwid(value: &str) -> bool {
    value.len() <= 128
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.:".contains(&c))
}

fn subscription_request(input: &str, hwid: &str) -> Result<ureq::Request, String> {
    let url = Url::parse(input).map_err(|_| tr("Проверьте ссылку"))?;
    if url.scheme() != "https"
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
        || input.len() > 16384
        || input.chars().any(|c| c.is_whitespace() || c.is_control())
        || !valid_hwid(hwid)
    {
        return Err(
            tr("Нужна HTTPS-подписка без логина и пароля в адресе и корректный HWID.").into(),
        );
    }
    let req = ureq::AgentBuilder::new()
        .redirects(0)
        .build()
        .get(url.as_str())
        .set("User-Agent", "EROID-VPN/1.8")
        .timeout(std::time::Duration::from_secs(20));
    Ok(if hwid.is_empty() {
        req
    } else {
        req.set("X-HWID", hwid)
    })
}

pub fn fetch_and_parse_subscription(input: &str, hwid: &str) -> Result<SubscriptionResult, String> {
    if input.len() > 2_097_152 {
        return Err(tr("Подписка превышает 2 МиБ").into());
    }
    let mut result = parse_subscription(input, hwid)?;
    result.nodes.retain(crate::generator::supported_node);
    result.nodes.truncate(512);
    if result.nodes.is_empty() {
        return Err(tr("Нет защищённых серверов. Для VLESS требуется TLS или Reality.").into());
    }
    Ok(result)
}

fn parse_subscription(input: &str, hwid: &str) -> Result<SubscriptionResult, String> {
    let mut quota = None;
    let mut announce = None;
    let mut max_devices_reached = false;

    let content = if input.starts_with("http://") || input.starts_with("https://") {
        use std::io::Read;
        let resp = subscription_request(input, hwid)?
            .call()
            .map_err(|e| match e {
                ureq::Error::Status(code, _) => {
                    crate::i18n::message("Провайдер вернул HTTP {0}", &[format!("{}", code)])
                }
                _ => tr("Не удалось загрузить подписку по HTTPS").to_owned(),
            })?;
        if !(200..300).contains(&resp.status()) {
            return Err(tr(
                "Перенаправление запрещено. Используйте конечный HTTPS-адрес подписки.",
            )
            .into());
        }
        quota = resp
            .header("subscription-userinfo")
            .and_then(crate::types::Quota::parse);
        if let Some(ann) = resp.header("announce") {
            if let Some(stripped) = ann.strip_prefix("base64:") {
                if let Some(decoded) = safe_b64decode(stripped) {
                    announce = Some(decoded);
                }
            } else {
                announce = Some(ann.to_string());
            }
        }

        if let Some(val) = resp.header("x-hwid-max-devices-reached") {
            if val.eq_ignore_ascii_case("true") {
                max_devices_reached = true;
            }
        }

        let mut data = String::new();
        resp.into_reader()
            .take(2_097_153)
            .read_to_string(&mut data)
            .map_err(|_| tr("Ошибка чтения подписки"))?;
        if data.len() > 2_097_152 {
            return Err(tr("Подписка превышает 2 МиБ").into());
        }
        data
    } else {
        input.to_string()
    };

    parse_body(content, quota, announce, max_devices_reached)
}

fn parse_body(
    content: String,
    quota: Option<crate::types::Quota>,
    announce: Option<String>,
    mut max_devices_reached: bool,
) -> Result<SubscriptionResult, String> {
    let mut nodes = Vec::new();

    // 0. Try a JSON subscription with outbound definitions
    let content = content.trim_start_matches('\u{feff}').to_owned();
    let content = safe_b64decode(&content)
        .filter(|s| s.trim().starts_with(['[', '{']) || s.contains("proxies:"))
        .unwrap_or(content);
    if content.trim().starts_with(['[', '{']) {
        let json_nodes = parse_remnawave_json(&content);
        if !json_nodes.is_empty() {
            return Ok(SubscriptionResult {
                quota,
                nodes: json_nodes,
                announce,
                max_devices_reached,
            });
        }
    }

    // 1. Try Clash YAML
    if content.contains("proxies:") {
        if let Ok(yaml_val) = serde_yaml::from_str::<serde_yaml::Value>(&content) {
            if let Some(proxies) = yaml_val.get("proxies").and_then(|p| p.as_sequence()) {
                for p in proxies.iter().take(4096) {
                    if nodes.len() >= 512 {
                        break;
                    }
                    if let Ok(value) = serde_json::to_value(p) {
                        if let Some(node) = crate::protocols::profile_node(&value, None) {
                            nodes.push(node);
                            continue;
                        }
                    }
                    let p_type = p
                        .get("type")
                        .and_then(|t| t.as_str())
                        .unwrap_or("")
                        .to_lowercase();
                    let name = p
                        .get("name")
                        .and_then(|n| n.as_str())
                        .unwrap_or("Proxy")
                        .to_string();
                    let server = p
                        .get("server")
                        .and_then(|s| s.as_str())
                        .unwrap_or("")
                        .to_string();
                    let Ok(port) =
                        u16::try_from(p.get("port").and_then(|pt| pt.as_u64()).unwrap_or(443))
                    else {
                        continue;
                    };

                    if server == "0.0.0.0" {
                        continue;
                    }

                    if p_type == "trojan" {
                        if let Some(pass) = p.get("password").and_then(|v| v.as_str()) {
                            let tls = p.get("sni").and_then(|s| s.as_str()).unwrap_or(&server);
                            let config = serde_json::json!({"type":"trojan","server":server,"server_port":port,"password":pass,"tls":{"enabled":true,"server_name":tls}});
                            nodes.push(Node {
                                name,
                                address: server,
                                port,
                                node_type: NodeType::Outbound,
                                protocol: "Trojan".into(),
                                config,
                                ping: None,
                            });
                        }
                    } else if p_type == "vless" {
                        let uuid = p
                            .get("uuid")
                            .and_then(|u| u.as_str())
                            .unwrap_or("")
                            .to_string();
                        let reality = p.get("reality-opts");
                        let mut outbound = serde_json::json!({
                            "type": "vless",
                            "tag": name,
                            "server": server,
                            "server_port": port,
                            "uuid": uuid
                        });
                        let mut is_reality = false;
                        if let Some(ropts) = reality {
                            is_reality = true;
                            let pbk = ropts
                                .get("public-key")
                                .and_then(|k| k.as_str())
                                .unwrap_or("");
                            let sid = ropts.get("short-id").and_then(|k| k.as_str()).unwrap_or("");
                            outbound["tls"] = serde_json::json!({
                                "enabled": true,
                                "server_name": p.get("servername").and_then(|s| s.as_str()).unwrap_or(&server),
                                "utls": {
                                    "enabled": true,
                                    "fingerprint": "chrome"
                                },
                                "reality": {
                                    "enabled": true,
                                    "public_key": pbk,
                                    "short_id": sid
                                }
                            });
                        }
                        if !is_reality && p.get("tls").and_then(|v| v.as_bool()) == Some(true) {
                            outbound["tls"] = serde_json::json!({"enabled":true,"server_name":p.get("servername").and_then(|v|v.as_str()).unwrap_or(&server)});
                        }
                        nodes.push(Node {
                            name,
                            node_type: NodeType::Outbound,
                            protocol: if is_reality {
                                "VLESS-Reality".to_string()
                            } else {
                                "VLESS".to_string()
                            },
                            config: outbound,
                            address: server,
                            port,
                            ping: None,
                        });
                    }
                }
                if !nodes.is_empty() {
                    return Ok(SubscriptionResult {
                        quota,
                        nodes,
                        announce,
                        max_devices_reached,
                    });
                }
            }
        }
    }

    // 2. Try Base64 or plain lines
    let text_to_parse = if let Some(decoded) = safe_b64decode(&content) {
        if decoded.contains("://") {
            decoded
        } else {
            content.clone()
        }
    } else {
        content
    };

    if text_to_parse.contains("Лимит устройств")
        || text_to_parse.contains("максимального количества устройств")
        || text_to_parse.contains("X-Hwid-Max-Devices-Reached")
    {
        max_devices_reached = true;
    }

    for line in text_to_parse.lines().take(4096) {
        if line.len() > 16384 {
            continue;
        }
        if let Some(node) = parse_link(line) {
            nodes.push(node);
        }
    }

    if nodes.is_empty() {
        if max_devices_reached {
            Err(
                tr("Провайдер сообщил о лимите устройств. Обратитесь к нему для уточнения.")
                    .to_owned(),
            )
        } else if text_to_parse.contains("Приложение не подходит") {
            Err(tr("Провайдер не поддерживает этот клиент.").to_string())
        } else {
            Err(tr("Сервер не вернул доступных узлов для подключения. Проверьте правильность ссылки на подписку.").to_string())
        }
    } else {
        Ok(SubscriptionResult {
            quota,
            nodes,
            announce,
            max_devices_reached,
        })
    }
}

pub(crate) fn urlencoding_decode(s: &str) -> String {
    let query = format!("v={}", s.replace('+', "%2B").replace('&', "%26"));
    url::form_urlencoded::parse(query.as_bytes())
        .next()
        .map(|(_, v)| v.into_owned())
        .unwrap_or_default()
}

pub fn parse_remnawave_json(content: &str) -> Vec<Node> {
    use serde_json::{json, Value};
    fn field<'a>(obj: &'a Value, keys: &[&str]) -> Option<&'a str> {
        keys.iter()
            .find_map(|k| obj[*k].as_str().filter(|v| !v.is_empty()))
    }
    let mut nodes = Vec::new();
    let Ok(val) = serde_json::from_str::<Value>(content) else {
        return nodes;
    };
    for item in val
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_else(|| std::slice::from_ref(&val))
    {
        let mut list: Vec<_> = ["outbounds", "endpoints", "proxies"]
            .iter()
            .filter_map(|k| item[*k].as_array())
            .flatten()
            .collect();
        if list.is_empty() {
            list.push(item)
        }
        let title = field(item, &["remarks", "name"]);
        for &ob in &list {
            if nodes.len() >= 512 {
                return nodes;
            }
            if let Some(n) = crate::protocols::profile_node(ob, title) {
                nodes.push(n);
                continue;
            }
            let protocol = field(ob, &["protocol", "type"])
                .unwrap_or("")
                .to_ascii_lowercase();
            if protocol == "vmess" {
                for endpoint in ob["settings"]["vnext"].as_array().into_iter().flatten() {
                    for user in endpoint["users"].as_array().into_iter().flatten() {
                        let v = json!({"type":"vmess","name":field(ob,&["tag"]).or(title),"server":endpoint["address"],"port":endpoint["port"],"id":user["id"],"aid":user["alterId"],"scy":user["security"],"streamSettings":ob["streamSettings"]});
                        if let Some(n) = crate::protocols::profile_node(&v, title) {
                            nodes.push(n);
                            if nodes.len() >= 512 {
                                return nodes;
                            }
                        }
                    }
                }
                continue;
            }
            if !matches!(protocol.as_str(), "vless" | "trojan" | "shadowsocks") {
                continue;
            }
            let stream = &ob["streamSettings"];
            let tls = stream.get("tlsSettings").unwrap_or(&ob["tls"]);
            let reality = stream.get("realitySettings").unwrap_or(&tls["reality"]);
            let sec = field(stream, &["security"]).unwrap_or(if tls["enabled"] == true {
                if reality["enabled"] == true {
                    "reality"
                } else {
                    "tls"
                }
            } else {
                "none"
            });
            let transport = &ob["transport"];
            let net = field(stream, &["network"])
                .or_else(|| field(transport, &["type"]))
                .unwrap_or("tcp");
            let tag = field(ob, &["remarks", "tag"])
                .filter(|s| !matches!(*s, "proxy" | "outbound" | "Proxy"));
            let servers = &ob["settings"][if protocol == "vless" {
                "vnext"
            } else {
                "servers"
            }];
            for endpoint in servers
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_else(|| std::slice::from_ref(ob))
            {
                let Some(address) = field(endpoint, &["address", "server"]) else {
                    continue;
                };
                let port = endpoint
                    .get("server_port")
                    .or_else(|| endpoint.get("port"))
                    .map(|v| {
                        v.as_u64()
                            .and_then(|p| u16::try_from(p).ok())
                            .or_else(|| v.as_str()?.parse().ok())
                            .unwrap_or(0)
                    })
                    .unwrap_or(443);
                for user in endpoint["users"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_else(|| std::slice::from_ref(endpoint))
                {
                    let name = if list.len() > 1 {
                        tag.or(title)
                    } else {
                        title.or(tag)
                    }
                    .unwrap_or(address);
                    let mut cfg =
                        json!({"type":protocol,"tag":name,"server":address,"server_port":port});
                    if protocol == "vless" {
                        cfg["uuid"] = json!(field(user, &["id", "uuid"]));
                        if let Some(flow) = field(user, &["flow"]) {
                            cfg["flow"] = json!(flow);
                        }
                    } else {
                        cfg["password"] = json!(field(user, &["password"]));
                        if protocol == "shadowsocks" {
                            cfg["method"] = json!(field(user, &["method"]));
                        }
                    }
                    if matches!(sec, "reality" | "tls") {
                        let params = if sec == "reality" { reality } else { tls };
                        let sni = field(params, &["serverName", "server_name"])
                            .or_else(|| field(tls, &["server_name"]))
                            .unwrap_or(address);
                        let fp = field(params, &["fingerprint"])
                            .or_else(|| field(&tls["utls"], &["fingerprint"]))
                            .unwrap_or("chrome");
                        cfg["tls"] = json!({"enabled":true,"server_name":sni,"utls":{"enabled":true,"fingerprint":fp}});
                        if sec == "reality" {
                            cfg["tls"]["reality"] = json!({"enabled":true,"public_key":field(reality,&["publicKey","public_key","password"]),"short_id":field(reality,&["shortId","short_id"]).unwrap_or("")});
                        }
                    }
                    match net.to_ascii_lowercase().as_str() {
                        "ws" => {
                            let ws = stream.get("wsSettings").unwrap_or(transport);
                            cfg["transport"] =
                                json!({"type":"ws","path":field(ws,&["path"]).unwrap_or("/")});
                            if let Some(host) = field(ws, &["host"])
                                .or_else(|| field(&ws["headers"], &["Host", "host"]))
                            {
                                cfg["transport"]["headers"] = json!({"Host":host});
                            }
                        }
                        "grpc" => {
                            let grpc = stream.get("grpcSettings").unwrap_or(transport);
                            cfg["transport"] = json!({"type":"grpc","service_name":field(grpc,&["serviceName","service_name"]).unwrap_or("")});
                        }
                        "tcp" | "raw" => {}
                        _ => continue,
                    }
                    let node = Node {
                        name: name.to_string(),
                        node_type: NodeType::Outbound,
                        protocol: if protocol == "vless" && sec == "reality" {
                            "VLESS-Reality".to_owned()
                        } else {
                            protocol.to_uppercase()
                        },
                        config: cfg,
                        address: address.into(),
                        port,
                        ping: None,
                    };
                    if crate::generator::supported_node(&node) {
                        nodes.push(node);
                        if nodes.len() >= 512 {
                            return nodes;
                        }
                    }
                }
            }
        }
    }
    nodes
}

#[cfg(test)]
mod privacy_tests {
    use super::*;
    #[test]
    fn trojan_uri_preserves_transport_and_tls() {
        for kind in ["WS", "ws", "gRpC", "GRPC", "tcp", "RAW"] {
            let uri = format!("trojan://demo@127.0.0.1:443?type={kind}&path=%2Fa+b&host=CDN.example&serviceName=Echo%2B1&sni=demo.example");
            let n = parse_trojan(&uri).unwrap();
            let tr = &n.config["transport"];
            assert_eq!(n.config["tls"]["enabled"], true);
            assert_eq!(n.config["tls"]["server_name"], "demo.example");
            match kind.to_ascii_lowercase().as_str() {
                "ws" => {
                    assert_eq!(tr["type"], "ws");
                    assert_eq!(tr["path"], "/a+b");
                    assert_eq!(tr["headers"]["Host"], "CDN.example");
                }
                "grpc" => {
                    assert_eq!(tr["type"], "grpc");
                    assert_eq!(tr["service_name"], "Echo+1");
                }
                _ => assert!(tr.is_null()),
            }
            if matches!(kind, "WS" | "GRPC") {
                let cfg = crate::generator::generate_singbox_config(
                    &n,
                    crate::types::RunMode::Proxy,
                    2080,
                    "8.8.8.8",
                    &Default::default(),
                );
                crate::runner::check(&cfg).unwrap();
            }
        }
        assert!(parse_trojan("trojan://demo@demo.example?type=unknown").is_none());
        assert_eq!(
            parse_trojan("trojan://a%2Bb%40c@demo.example")
                .unwrap()
                .config["password"],
            "a+b@c"
        );
        assert!(parse_trojan("trojan://demo@demo.example?type=ws&host=a%0Ab").is_none());
        assert_eq!(
            parse_trojan("trojan://demo@demo.example?type=grpc&path=Fallback")
                .unwrap()
                .config["transport"]["service_name"],
            "Fallback"
        );
        assert!(parse_trojan("trojan://demo@demo.example")
            .unwrap()
            .config
            .get("transport")
            .is_none());
    }
    #[test]
    fn uri_query_values_are_not_form_fields() {
        let n = parse_wireguard_or_awg("wg://key@example.org?publickey=a+b%2Bc%20d%252B=&psk=+")
            .unwrap();
        assert_eq!(n.config["peers"][0]["public_key"], "a+b+c d%2B=");
        assert_eq!(n.config["peers"][0]["pre_shared_key"], "+");
    }
    #[test]
    fn json_preserves_device_limit_header() {
        let body =
            r#"{"type":"hysteria2","server":"example.org","server_port":443,"password":"demo"}"#;
        for flag in [true, false] {
            let result = parse_body(body.to_owned(), None, None, flag).unwrap();
            assert_eq!(result.max_devices_reached, flag);
        }
    }
    #[test]
    fn provider_receives_only_explicit_id() {
        let req = subscription_request("https://example.org/demo", "").unwrap();
        assert!(req.header("X-HWID").is_none());
        assert!(req.header("X-Device-OS").is_none());
        assert_eq!(
            subscription_request("https://example.org/demo", "manual-id")
                .unwrap()
                .header("X-HWID"),
            Some("manual-id")
        );
        assert!(subscription_request("https://example.org/demo", "injected\r\nheader").is_err());
    }
}
