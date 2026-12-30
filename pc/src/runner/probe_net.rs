use super::probe::Probe;
use crate::i18n::tr;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::time::{Duration, Instant};
const WAIT: Duration = Duration::from_secs(4);
const DNS: [u8; 6] = [1, 1, 1, 1, 0, 53];

fn valid(answer: &[u8], query: &[u8]) -> bool {
    answer.len() >= query.len() + 12
        && answer[..2] == query[..2]
        && answer[2] & 0x80 != 0
        && answer[3] & 15 == 0
        && answer[4..6] == [0, 1]
        && answer[6..8] != [0, 0]
        && answer[12..query.len()] == query[12..]
}
fn dns(probe: &Probe, udp: bool) -> Option<()> {
    let mut control =
        TcpStream::connect_timeout(&([127, 0, 0, 1], probe.port).into(), WAIT).ok()?;
    control.set_read_timeout(Some(WAIT)).ok()?;
    control.set_write_timeout(Some(WAIT)).ok()?;
    let mut ack = [0; 2];
    control.write_all(&[5, 1, 2]).ok()?;
    control.read_exact(&mut ack).ok()?;
    if ack != [5, 2] {
        return None;
    }
    let mut login = b"\x01\x05eroid".to_vec();
    login.push(probe.password.len() as u8);
    login.extend(probe.password.as_bytes());
    control.write_all(&login).ok()?;
    control.read_exact(&mut ack).ok()?;
    if ack != [1, 0] {
        return None;
    }
    let mut cmd = [5, if udp { 3 } else { 1 }, 0, 1, 0, 0, 0, 0, 0, 0];
    if !udp {
        cmd[4..].copy_from_slice(&DNS);
    }
    control.write_all(&cmd).ok()?;
    let mut reply = [0; 10];
    control.read_exact(&mut reply).ok()?;
    if reply[..4] != [5, 0, 0, 1] {
        return None;
    }
    let mut q = b"\0\0\x01\0\0\x01\0\0\0\0\0\0\x07example\x03com\0\0\x01\0\x01".to_vec();
    use ring::rand::{SecureRandom, SystemRandom};
    SystemRandom::new().fill(&mut q[..2]).ok()?;
    let mut buf = [0; 4096];
    if udp {
        if reply[4..8] != [127, 0, 0, 1] && reply[4..8] != [0; 4] {
            return None;
        }
        let peer = SocketAddr::from(([127, 0, 0, 1], u16::from_be_bytes([reply[8], reply[9]])));
        let socket = UdpSocket::bind(("127.0.0.1", 0)).ok()?;
        socket.set_read_timeout(Some(WAIT)).ok()?;
        socket.connect(peer).ok()?;
        let mut frame = vec![0, 0, 0, 1];
        frame.extend(DNS);
        frame.extend(&q);
        socket.send(&frame).ok()?;
        let n = socket.recv(&mut buf).ok()?;
        (n > 10 && buf[..10] == frame[..10] && valid(&buf[10..n], &q)).then_some(())
    } else {
        control.write_all(&(q.len() as u16).to_be_bytes()).ok()?;
        control.write_all(&q).ok()?;
        control.read_exact(&mut ack).ok()?;
        let msg = buf.get_mut(..u16::from_be_bytes(ack) as usize)?;
        control.read_exact(msg).ok()?;
        valid(msg, &q).then_some(())
    }
}
pub fn diagnose(probe: &Probe) -> String {
    let timed = |udp| {
        let now = Instant::now();
        dns(probe, udp).map(|_| now.elapsed().as_millis().max(1) as i64)
    };
    let tcp = timed(false);
    let udp = timed(true);
    let tls = probe.latency();
    let result = |v: Option<i64>| {
        v.map_or_else(
            || tr("нет ответа").to_string(),
            |ms| crate::i18n::message("{0} мс", &[format!("{}", ms)]),
        )
    };
    format!(
        "TCP · {}\nUDP · {}\nDNS · {}\nTLS / HTTPS · {}",
        result(tcp),
        result(udp),
        if tcp.is_some() || udp.is_some() {
            tr("получен ответ")
        } else {
            tr("не подтверждён")
        },
        result(tls)
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn validates_protocol_and_question() {
        let q = b"\x16\x12\x01\0\0\x01\0\0\0\0\0\0\x07example\x03com\0\0\x01\0\x01";
        let mut answer = q.to_vec();
        answer[2] = 0x81;
        answer[7] = 1;
        assert!(!super::valid(&answer, q));
        answer.extend([0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 192, 0, 2, 1]);
        assert!(super::valid(&answer, q));
        answer[0] ^= 1;
        assert!(!super::valid(&answer, q));
        assert!(!super::valid(&answer[..10], q));
    }
}
