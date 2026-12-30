use crate::i18n::tr;
use std::net::TcpListener;
use windows_sys::Win32::NetworkManagement::IpHelper::*;
use windows_sys::Win32::Networking::WinSock::AF_INET;

pub(super) fn available(preferred: u16, avoid: u16) -> Result<u16, String> {
    let mut preferred = preferred;
    for _ in 0..5 {
        let socket = TcpListener::bind(("127.0.0.1", preferred))
            .or_else(|_| TcpListener::bind(("127.0.0.1", 0)))
            .map_err(|_| tr("Нет свободного локального порта"))?;
        let port = socket
            .local_addr()
            .map_err(|_| tr("Ошибка чтения порта"))?
            .port();
        if port != avoid {
            return Ok(port);
        }
        preferred = 0;
    }
    Err(tr("Порты заняты").into())
}

// A successful connect alone could reach a different process after bind(0).
pub(super) fn owned(port: u16, pid: u32) -> bool {
    let mut bytes = 0u32;
    unsafe {
        GetExtendedTcpTable(
            std::ptr::null_mut(),
            &mut bytes,
            0,
            AF_INET as u32,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        );
        if !(4..=16_777_216).contains(&bytes) {
            return false;
        }
        let mut table = vec![0u32; (bytes as usize).div_ceil(4) + 48];
        bytes = (table.len() * 4) as u32;
        if GetExtendedTcpTable(
            table.as_mut_ptr().cast(),
            &mut bytes,
            0,
            AF_INET as u32,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        ) != 0
        {
            return false;
        }
        let count = table[0] as usize;
        if count > (table.len() - 1) * 4 / std::mem::size_of::<MIB_TCPROW_OWNER_PID>() {
            return false;
        }
        let rows =
            std::slice::from_raw_parts(table.as_ptr().add(1).cast::<MIB_TCPROW_OWNER_PID>(), count);
        rows.iter().any(|r| {
            r.dwOwningPid == pid
                && r.dwLocalAddr.to_ne_bytes() == [127, 0, 0, 1]
                && u16::from_be(r.dwLocalPort as u16) == port
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn busy_port_uses_another_loopback_listener() {
        let occupied = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = occupied.local_addr().unwrap().port();
        assert!(owned(port, std::process::id()));
        assert!(!owned(port, 0));
        let next = available(port, 0).unwrap();
        assert_ne!(port, next);
        assert!(TcpListener::bind(("127.0.0.1", next)).is_ok());
    }
}
