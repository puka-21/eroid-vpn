use crate::types::Node;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

pub fn udp_only(node: &Node) -> bool {
    matches!(
        node.config["type"].as_str(),
        Some("hysteria" | "hysteria2" | "tuic" | "wireguard")
    ) || node.config["quic"] == true
        || (node.config["type"] == "openvpn-client" && node.config["network"] != "tcp")
}
pub fn test_node_latency(address: &str, port: u16, timeout: Duration) -> Option<i64> {
    let target = (address, port);
    let addrs: Vec<SocketAddr> = target.to_socket_addrs().ok()?.collect();
    if addrs.is_empty() {
        return None;
    }

    let start = Instant::now();
    let sock = TcpStream::connect_timeout(&addrs[0], timeout).ok()?;
    drop(sock);
    let elapsed = start.elapsed().as_millis() as i64;
    Some(elapsed.max(1))
}

pub fn test_all_nodes(nodes: Vec<Node>, sender: Sender<(usize, Option<i64>)>) {
    // Combined subscriptions can contain thousands of entries. Keep worker
    // count independent of the total number of servers and stop on refresh.
    let workers = nodes.len().min(24);
    let queue = std::sync::Mutex::new(nodes.into_iter().enumerate());
    thread::spawn(move || {
        thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    let Some((idx, node)) = queue.lock().unwrap().next() else {
                        break;
                    };
                    let lat = if udp_only(&node) {
                        None
                    } else {
                        test_node_latency(&node.address, node.port, Duration::from_millis(2000))
                    };
                    if sender.send((idx, lat)).is_err() {
                        break;
                    }
                });
            }
        });
    });
}
