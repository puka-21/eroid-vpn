//! Import only protocol fields. Never pass subscription JSON or YAML straight to the core.
use crate::parser::{safe_b64decode, urlencoding_decode as decode};
use crate::types::{Node, NodeType};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value as V};

pub fn kind(s: &str) -> Option<&'static str> {
    Some(match s {
        "hy" | "hysteria" => "hysteria",
        "hy2" | "hysteria2" => "hysteria2",
        "vmess" => "vmess",
        "tuic" => "tuic",
        "anytls" => "anytls",
        "snell" => "snell",
        "naive" | "naive+https" | "naive+quic" => "naive",
        "https-proxy" | "http+tls" | "http" => "http",
        "openconnect" | "anyconnect" => "openconnect",
        "openvpn" | "openvpn-client" => "openvpn-client",
        "ssh" => "ssh",
        "ss" | "shadowsocks" => "shadowsocks",
        _ => return None,
    })
}
fn ports(raw: &str) -> Option<(u16, Vec<String>)> {
    let mut first = None;
    let mut list = vec![];
    for pair in raw.split(',') {
        let (lo, hi) = pair.split_once(['-', ':']).unwrap_or((pair, pair));
        let a = lo.parse::<u16>().ok()?;
        let b = hi.parse::<u16>().ok()?;
        if a == 0 || b < a || list.len() >= 32 {
            return None;
        }
        first.get_or_insert(a);
        list.push(format!("{a}:{b}"));
    }
    Some((first?, list))
}
pub fn link(raw: &str) -> Option<Node> {
    let (scheme, tail) = raw.split_once("://")?;
    let ty = kind(scheme)?;
    if scheme == "http" {
        return None;
    }
    let (base, label) = tail.split_once('#').unwrap_or((tail, ""));
    let (base, query) = base.split_once('?').unwrap_or((base, ""));
    if ty == "vmess" && !base.contains('@') {
        let mut profile: V = serde_json::from_str(&safe_b64decode(&decode(base))?).ok()?;
        if !profile.is_object() {
            return None;
        }
        profile["type"] = json!("vmess");
        return profile_node(&profile, None);
    }
    let decoded;
    let target = if ty == "shadowsocks" && !base.contains('@') {
        decoded = safe_b64decode(&decode(base))?;
        decoded.as_str()
    } else {
        base
    };
    let (cred, remote) = target.rsplit_once('@').unwrap_or(("", target));
    let remote = remote.trim_end_matches('/');
    let (host, port) = if remote.ends_with(']') || !remote.contains(':') {
        (remote, None)
    } else {
        let (h, p) = remote.rsplit_once(':')?;
        (h, Some(p))
    };
    let mut profile = json!({});
    for field in query.split('&') {
        if let Some((key, value)) = field.split_once('=') {
            profile[decode(key)] = json!(decode(value));
        }
    }
    let default = match ty {
        "ssh" => "22",
        "openvpn-client" => "1194",
        _ => "443",
    };
    if let Some(v) = profile.as_object_mut()?.remove("protocol") {
        profile["protocol-type"] = v;
    }
    profile["type"] = json!(scheme);
    profile["server"] = json!(host);
    profile["server_port"] = json!(port.unwrap_or(default));
    if !label.is_empty() {
        profile["name"] = json!(decode(label));
    }
    if !cred.is_empty() {
        let auth = decode(cred);
        match ty {
            "shadowsocks" => {
                let pair = safe_b64decode(&auth).unwrap_or(auth);
                let (method, pass) = pair.split_once(':')?;
                profile["method"] = json!(method);
                profile["password"] = json!(pass);
            }
            "tuic" | "naive" | "ssh" | "http" | "openvpn-client" | "openconnect" => {
                let (user, password) = cred.split_once(':')?;
                profile[if ty == "tuic" { "uuid" } else { "username" }] = json!(decode(user));
                profile["password"] = json!(decode(password));
            }
            "hysteria" => profile["auth_str"] = json!(auth),
            "vmess" => profile["uuid"] = json!(auth),
            "snell" => profile["psk"] = json!(auth),
            _ => profile["password"] = json!(auth),
        }
    }
    if ty == "hysteria" && profile["auth"].is_string() {
        profile["auth_str"] = profile["auth"].take();
    }
    profile_node(&profile, None)
}

pub fn profile_node(p: &V, title: Option<&str>) -> Option<Node> {
    let get = |keys: &str| {
        keys.split('|').find_map(|key| {
            let v = key.split('.').fold(p, |v, k| &v[k]);
            match v {
                V::String(s) if !s.is_empty() => Some(s.clone()),
                V::Number(n) => Some(n.to_string()),
                V::Bool(b) => Some(b.to_string()),
                _ => None,
            }
        })
    };
    let raw = get("type|protocol")?.to_ascii_lowercase();
    let mut ty = kind(&raw)?;
    if ty == "hysteria" && get("version|settings.version").as_deref() == Some("2") {
        ty = "hysteria2"
    }
    let mut server = get("server|address|add|settings.address")
        .or_else(|| p["servers"][0]["server"].as_str().map(String::from))?;
    let mut raw_port = get("server_port|port|settings.port")
        .or_else(|| {
            p["servers"][0]["server_port"]
                .as_u64()
                .map(|v| v.to_string())
        })
        .unwrap_or_else(|| {
            match ty {
                "ssh" => "22",
                "openvpn-client" => "1194",
                _ => "443",
            }
            .into()
        });
    if ty == "openconnect" && server.starts_with("https://") {
        let uri = url::Url::parse(&server).ok()?;
        if !uri.username().is_empty()
            || uri.password().is_some()
            || uri.path() != "/"
            || uri.query().is_some()
        {
            return None;
        }
        server = uri.host_str()?.into();
        raw_port = uri.port_or_known_default()?.to_string();
    }
    let host = server.trim_start_matches('[').trim_end_matches(']');
    if host.is_empty()
        || host.len() > 253
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_:".contains(&b))
        || (host.contains(':') && host.parse::<std::net::Ipv6Addr>().is_err())
    {
        return None;
    }
    let many = if let Some(arr) = p["server_ports"].as_array() {
        Some(
            arr.iter()
                .map(V::as_str)
                .collect::<Option<Vec<_>>>()?
                .join(","),
        )
    } else {
        get("server_ports|ports|mport")
    };
    let (port, ranges) = ports(many.as_deref().unwrap_or(&raw_port))?;
    let hopping = many.is_some() || raw_port.parse::<u16>().is_err();
    if hopping && !matches!(ty, "hysteria" | "hysteria2") {
        return None;
    }
    let mut cfg = json!({"type":ty,"server":host,"server_port":port});
    if hopping {
        cfg.as_object_mut()?.remove("server_port");
        cfg["server_ports"] = json!(ranges);
        if let Some(interval) = get("hop_interval|hop-interval|hopInterval") {
            let seconds = interval.trim_end_matches('s').parse::<u32>().ok()?;
            if seconds == 0 {
                return None;
            }
            cfg["hop_interval"] = json!(format!("{seconds}s"));
        }
    }
    let password = get("password|passwd|settings.password");
    let username = get("username|user");
    let sni =
        get("sni|peer|servername|serverName|tls.server_name|streamSettings.tlsSettings.serverName")
            .unwrap_or_else(|| host.into());
    if get("pinSHA256|pinsha256|tls.certificate_path|plugin").is_some()
        || p["tls"].get("certificate_public_key_sha256").is_some()
    {
        return None;
    }
    if matches!(
        ty,
        "hysteria" | "hysteria2" | "tuic" | "anytls" | "http" | "naive"
    ) || ty == "vmess"
        && matches!(
            get("tls.enabled|tls|streamSettings.security").as_deref(),
            Some("true" | "tls" | "1")
        )
    {
        if ty == "http"
            && raw == "http"
            && !matches!(get("tls.enabled|tls").as_deref(), Some("true" | "1"))
        {
            return None;
        }
        cfg["tls"] = json!({"enabled":true,"server_name":sni});
        let alpn = p["tls"]["alpn"]
            .as_array()
            .or_else(|| p["alpn"].as_array())
            .map(|a| {
                a.iter()
                    .filter_map(V::as_str)
                    .map(String::from)
                    .collect::<Vec<_>>()
            })
            .or_else(|| {
                get("tls.alpn|alpn").map(|s| s.split(',').map(|v| v.trim().to_string()).collect())
            });
        if let Some(a) = alpn {
            if !a.is_empty() {
                cfg["tls"]["alpn"] = json!(a)
            }
        }
    }
    let label = match ty {
        "hysteria" | "hysteria2" => {
            for (key, fields) in [
                ("up_mbps", "up_mbps|upmbps|up"),
                ("down_mbps", "down_mbps|downmbps|down"),
            ] {
                if let Some(s) = get(fields) {
                    let rate = s.split_whitespace().next()?.parse::<u32>().ok()?;
                    if rate > 0 {
                        cfg[key] = json!(rate)
                    }
                }
            }
            if ty == "hysteria" {
                if cfg["up_mbps"].is_null() {
                    cfg["up_mbps"] = json!(10)
                }
                if cfg["down_mbps"].is_null() {
                    cfg["down_mbps"] = json!(50)
                }
                if get("protocol-type").is_some_and(|v| v != "udp") {
                    return None;
                }
                if let Some(secret) = get("auth_str|auth-str|password") {
                    cfg["auth_str"] = json!(secret)
                } else if let Some(encoded) = get("auth") {
                    STANDARD.decode(&encoded).ok()?;
                    cfg["auth"] = json!(encoded)
                }
                if let Some(s) = get("obfs") {
                    cfg["obfs"] = json!(s)
                }
                "Hysteria"
            } else {
                cfg["password"] = json!(password
                    .or_else(|| get("auth|settings.auth|streamSettings.hysteriaSettings.auth"))?);
                if let Some(ob) = get("obfs.type|obfs") {
                    if !matches!(ob.as_str(), "salamander" | "gecko") {
                        return None;
                    }
                    cfg["obfs"] = json!({"type":ob,"password":get("obfs.password|obfs-password|obfsPassword|obfs_password")?});
                }
                "Hysteria 2"
            }
        }
        "tuic" => {
            cfg["uuid"] = json!(get("uuid|id")?);
            cfg["password"] = json!(password?);
            if let Some(cc)=get("congestion_control|congestion-controller|congestion-controller-type|congestion-control"){
                if !matches!(cc.as_str(),"cubic"|"bbr"|"new_reno"){return None}
                cfg["congestion_control"]=json!(cc);
            }
            if let Some(mode) = get("udp_relay_mode|udp-relay-mode") {
                if !matches!(mode.as_str(), "native" | "quic") {
                    return None;
                }
                cfg["udp_relay_mode"] = json!(mode);
            }
            "TUIC v5"
        }
        "anytls" => {
            cfg["password"] = json!(password?);
            "AnyTLS"
        }
        "shadowsocks" => {
            cfg["method"] = json!(get("method|cipher")?);
            cfg["password"] = json!(password?);
            "Shadowsocks"
        }
        "vmess" => {
            cfg["uuid"] = json!(get("uuid|id")?);
            let cipher = get("scy|security|cipher").unwrap_or_else(|| "auto".into());
            if !matches!(
                cipher.as_str(),
                "auto" | "aes-128-gcm" | "chacha20-poly1305"
            ) {
                return None;
            }
            cfg["security"] = json!(cipher);
            cfg["alter_id"] = json!(get("aid|alterId|alter_id")
                .unwrap_or_else(|| "0".into())
                .parse::<u16>()
                .ok()?);
            match get("transport.type|net|streamSettings.network|network")
                .as_deref()
                .unwrap_or("tcp")
            {
                "ws" => {
                    cfg["transport"] = json!({"type":"ws","path":get("transport.path|path|ws-opts.path|streamSettings.wsSettings.path").unwrap_or_else(||"/".into())});
                    if let Some(host)=get("transport.headers.Host|ws-opts.headers.Host|streamSettings.wsSettings.headers.Host|host"){cfg["transport"]["headers"]=json!({"Host":host})}
                }
                "grpc" => {
                    cfg["transport"] = json!({"type":"grpc","service_name":get("transport.service_name|grpc-opts.grpc-service-name|streamSettings.grpcSettings.serviceName|serviceName|path").unwrap_or_default()})
                }
                "tcp" | "raw" => {}
                _ => return None,
            }
            "VMess"
        }
        "snell" => {
            let version = get("version")
                .unwrap_or_else(|| "4".into())
                .parse::<u8>()
                .ok()?;
            if ![4, 6].contains(&version) {
                return None;
            }
            cfg["version"] = json!(version);
            let psk = get("psk|password")?;
            if version == 6 && !(12..=255).contains(&psk.len()) {
                return None;
            }
            cfg["psk"] = json!(psk);
            if let Some(k) = get("userkey") {
                cfg["userkey"] = json!(k)
            }
            "Snell"
        }
        "naive" | "http" => {
            cfg["username"] = json!(username?);
            cfg["password"] = json!(password?);
            if ty == "naive" {
                cfg["quic"] = json!(raw == "naive+quic" || get("quic").as_deref() == Some("true"));
                "NaiveProxy"
            } else {
                "HTTPS Proxy"
            }
        }
        "ssh" => {
            let key =
                get("host_key|host-key").or_else(|| p["host_key"][0].as_str().map(String::from))?;
            if !key.starts_with("ssh-") && !key.starts_with("ecdsa-") {
                return None;
            }
            cfg["user"] = json!(username?);
            cfg["password"] = json!(password?);
            cfg["host_key"] = json!([key]);
            "SSH"
        }
        "openconnect" => {
            let flavor = get("flavor").unwrap_or_else(|| "anyconnect".into());
            if !matches!(
                flavor.as_str(),
                "anyconnect" | "gp" | "fortinet" | "f5" | "pulse" | "nc"
            ) {
                return None;
            }
            let name = if host.contains(':') {
                format!("[{host}]")
            } else {
                host.into()
            };
            cfg = json!({"type":ty,"system":false,"server":format!("https://{name}:{port}"),"username":username?,"password":password?,"flavor":flavor});
            if let Some(group) = get("auth_group") {
                cfg["auth_group"] = json!(group);
            }
            "OpenConnect"
        }
        "openvpn-client" => {
            let fp = get("tls.peer_fingerprint|peer-fingerprint|peer_fingerprint")
                .or_else(|| p["tls"]["peer_fingerprint"][0].as_str().map(String::from))?
                .replace(':', "")
                .to_lowercase();
            if fp.len() != 64 || !fp.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            let net = get("network|proto").unwrap_or_else(|| "udp".into());
            if !matches!(net.as_str(), "udp" | "tcp") {
                return None;
            }
            cfg = json!({"type":ty,"system":false,"mode":"tls","servers":[{"server":host,"server_port":port}],"network":net,
                "username":username?,"password":password?,"tls":{"peer_fingerprint":[fp],"remote_certificate_tls":"server","version_min":"1.2"}});
            "OpenVPN"
        }
        _ => return None,
    };
    let name = get("name|ps|remarks|tag")
        .or_else(|| title.map(String::from))
        .unwrap_or_else(|| format!("{label} · {host}"));
    let node = Node {
        name,
        node_type: if matches!(ty, "openvpn-client" | "openconnect") {
            NodeType::Endpoint
        } else {
            NodeType::Outbound
        },
        protocol: label.into(),
        config: cfg,
        address: host.into(),
        port,
        ping: None,
    };
    crate::generator::supported_node(&node).then_some(node)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{generator, parser, runner, types::AppSettings};
    const SAMPLES: &str = r#"hysteria2://user:p%40ss%2Bword@test.example:443,2000-3000/?sni=edge.example&obfs=salamander&obfs-password=demo&insecure=1#India%20Mumbai
hy2://pass@[2001:db8::1]:443#Delhi
hysteria://test.example:8443?auth=pass&upmbps=60&downmbps=100&peer=edge.example#Legacy
tuic://00000000-0000-4000-8000-000000000001:pass@test.example:8443?congestion_control=bbr&alpn=h3
anytls://pass@test.example:443#AnyTLS
vmess://eyJwcyI6IkFtc3RlcmRhbSIsImFkZCI6InRlc3QuZXhhbXBsZSIsInBvcnQiOjQ0MywiaWQiOiIwMDAwMDAwMC0wMDAwLTQwMDAtODAwMC0wMDAwMDAwMDAwMDEiLCJuZXQiOiJ3cyIsInRscyI6InRscyIsInBhdGgiOiIvZGF0YSIsImhvc3QiOiJ0ZXN0LmV4YW1wbGUiLCJzY3kiOiJhdXRvIn0=
ss://YWVzLTEyOC1nY206cGFzcw@test.example:1234/#Shadowsocks
snell://example-secret-key@test.example:8443?version=6
naive+https://demo:pass@test.example:443
https-proxy://demo:pass@test.example:443
openconnect://demo:pass@test.example:443?flavor=anyconnect
openvpn://demo:pass@test.example:1194?peer-fingerprint=aabbccddaabbccddaabbccddaabbccddaabbccddaabbccddaabbccddaabbccdd
ssh://demo:pass@test.example:22?host_key=ssh-ed25519%20AAAAC3NzaC1lZDI1NTE5AAAAIIpjfzYdrWk87JRj0zCu2VJqTN6HuIlNqpYMJyFu5474"#;
    #[test]
    fn subscription_formats_and_limits() {
        let rows = parser::fetch_and_parse_subscription(&STANDARD.encode(SAMPLES), "")
            .unwrap()
            .nodes;
        assert_eq!(rows.len(), 13);
        let hy = &rows[0];
        assert_eq!(hy.name, "India Mumbai");
        assert_eq!(hy.config["password"], "user:p@ss+word");
        assert_eq!(hy.config["server_ports"][1], "2000:3000");
        assert_eq!(hy.config["obfs"]["password"], "demo");
        assert!(hy.config["tls"].get("insecure").is_none());
        for bad in [
            "hy2://a@host:0",
            "hy2://a@host:500-12",
            "ss://none:a@host:123",
            "hy2://test@example.org?obfs=salamander",
            "tuic://a@host",
            "ssh://u:p@host",
            "openvpn://u:p@host",
        ] {
            assert!(link(bad).is_none());
        }
        let json = r#"{"outbounds":[{"type":"direct"},{"type":"hysteria2","server":"example.org","server_port":443,"password":"test","detour":"direct","tls":{"insecure":true}},{"type":"anytls","password":"demo","server":"test.example","server_port":443}]}"#;
        let nodes = parser::parse_remnawave_json(json);
        assert_eq!(nodes.len(), 2);
        assert!(nodes[0].config.get("detour").is_none());
        assert!(nodes[0].config["tls"].get("insecure").is_none());
        let yaml="proxies:\n  - {name: Mumbai, type: hysteria2, server: example.org, port: 443, password: secret, obfs: salamander, obfs-password: demo}";
        assert_eq!(
            parser::fetch_and_parse_subscription(yaml, "")
                .unwrap()
                .nodes[0]
                .name,
            "Mumbai"
        );
    }
    #[test]
    fn core_accepts_every_protocol() {
        let mut cfg = serde_json::json!({"outbounds":[],"endpoints":[]});
        for (i, line) in SAMPLES.lines().enumerate() {
            let n = link(line).unwrap_or_else(|| panic!("invalid sample {i}"));
            let mut c = generator::routed(&AppSettings::default(), &n).unwrap();
            let key = if n.node_type == NodeType::Endpoint {
                "endpoints"
            } else {
                "outbounds"
            };
            let mut item = c[key][0].take();
            item["tag"] = json!(format!("n-{i}"));
            cfg[key].as_array_mut().unwrap().push(item);
        }
        if let Ok(dir) = std::env::var("EROID_TEST_PROTOCOL_OUTPUT") {
            std::fs::write(
                std::path::PathBuf::from(dir).join("pc.json"),
                cfg.to_string(),
            )
            .unwrap();
        }
        runner::check(&cfg).unwrap();
    }
}
