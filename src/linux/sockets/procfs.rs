use super::{Connection, Protocol, SocketId, SocketState};
use crate::lang::tr;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::{fs, io};
pub(super) fn proc_addr(text: &str) -> Option<SocketAddr> {
    let (hex, port) = text.split_once(':')?;
    if !hex.is_ascii() || !matches!(hex.len(), 8 | 32) {
        return None;
    }
    let mut octets = [0; 16];
    for start in (0..hex.len()).step_by(8) {
        let word = u32::from_str_radix(&hex[start..start + 8], 16).ok()?;
        octets[start / 2..start / 2 + 4].copy_from_slice(&word.to_ne_bytes());
    }
    let ip = if hex.len() == 8 {
        IpAddr::V4(Ipv4Addr::new(octets[0], octets[1], octets[2], octets[3]))
    } else {
        IpAddr::V6(Ipv6Addr::from(octets))
    };
    Some(SocketAddr::new(ip, u16::from_str_radix(port, 16).ok()?))
}

pub(super) fn proc_row(line: &str, protocol: Protocol) -> Option<Connection> {
    let mut f = line.split_ascii_whitespace();
    let local = proc_addr(f.nth(1)?)?;
    let remote = proc_addr(f.next()?)?;
    let state = SocketState::new(protocol, u8::from_str_radix(f.next()?, 16).ok()?);
    let (tx, rx) = f.next()?.split_once(':')?;
    let queues = [
        u32::from_str_radix(rx, 16).ok()?,
        u32::from_str_radix(tx, 16).ok()?,
    ];
    let uid = f.nth(2)?.parse().ok()?;
    let inode = f.nth(1)?.parse().ok()?;
    let id = SocketId {
        protocol,
        local,
        remote,
        inode,
        cookie: None,
        interface: 0,
    };
    Some(Connection {
        id,
        uid,
        owners: vec![],
        state,
        queues,
        bytes: None,
        rates: None,
        rtt_us: None,
    })
}

pub(super) fn proc_sockets() -> io::Result<Vec<Connection>> {
    let mut list = Vec::new();
    let mut available = false;
    for (name, protocol) in [
        ("tcp", Protocol::Tcp),
        ("tcp6", Protocol::Tcp),
        ("udp", Protocol::Udp),
        ("udp6", Protocol::Udp),
    ] {
        if let Ok(data) = fs::read_to_string(format!("/proc/net/{name}")) {
            available = true;
            list.extend(
                data.lines()
                    .skip(1)
                    .filter_map(|line| proc_row(line, protocol)),
            );
        }
    }
    if !available {
        return Err(io::Error::other(tr("/proc/net недоступен")));
    }
    Ok(list)
}
