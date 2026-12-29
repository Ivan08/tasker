use super::{Connection, Protocol, SocketId, SocketState, netlink::*};
use crate::lang::tr;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

fn address(data: &[u8], addr: usize, port: usize) -> Option<SocketAddr> {
    let ip = match i32::from(data[0]) {
        libc::AF_INET => IpAddr::V4(Ipv4Addr::from(
            <[u8; 4]>::try_from(&data[addr..addr + 4]).ok()?,
        )),
        libc::AF_INET6 => IpAddr::V6(Ipv6Addr::from(
            <[u8; 16]>::try_from(&data[addr..addr + 16]).ok()?,
        )),
        _ => return None,
    };
    Some(SocketAddr::new(
        ip,
        u16::from_be_bytes([data[port], data[port + 1]]),
    ))
}

pub(super) fn parse_diag(data: &[u8], protocol: Protocol) -> Option<Connection> {
    if data.len() < 72 {
        return None;
    }
    let id = SocketId {
        protocol,
        local: address(data, 8, 4)?,
        remote: address(data, 24, 6)?,
        inode: u32_ne(&data[68..]) as u64,
        interface: u32_ne(&data[40..]),
        cookie: Some(data[44..52].try_into().ok()?),
    };
    let state = SocketState::new(protocol, data[1]);

    let mut connection = Connection {
        id,
        uid: u32_ne(&data[64..]),
        owners: vec![],
        state,
        queues: [u32_ne(&data[56..]), u32_ne(&data[60..])],
        bytes: None,
        rates: None,
        rtt_us: None,
    };
    if protocol == Protocol::Tcp && state != SocketState::LISTEN {
        tcp_info(&mut connection, &data[72..]);
    }
    Some(connection)
}

fn tcp_info(row: &mut Connection, mut attrs: &[u8]) {
    while attrs.len() >= 4 {
        let len = u16_ne(attrs) as usize;
        if len < 4 || len > attrs.len() {
            break;
        }
        if u16_ne(&attrs[2..]) == 2 {
            let info = &attrs[4..len];
            if info.len() >= 72 {
                row.rtt_us = Some(u32_ne(&info[68..])).filter(|v| *v > 0);
            }
            // tcp_info has grown over time. Do not assume the latest size.
            if info.len() >= 136 {
                let sent = if info.len() >= 208 {
                    u64_ne(&info[200..])
                } else {
                    u64_ne(&info[120..])
                };
                row.bytes = Some([u64_ne(&info[128..]), sent]);
            }
        }
        attrs = attrs.get(align(len)..).unwrap_or_default();
    }
}

fn tcp_request(listeners: bool) -> [u8; 76] {
    let mut req = [0u8; 76]; // nlmsghdr + inet_diag_req (linux/inet_diag.h)
    req[0..4].copy_from_slice(&76u32.to_ne_bytes());
    req[4..6].copy_from_slice(&TCPDIAG_GETSOCK.to_ne_bytes());
    req[6..8].copy_from_slice(&0x301u16.to_ne_bytes()); // REQUEST | DUMP
    req[8..12].copy_from_slice(&1u32.to_ne_bytes());
    req[19] = 2; // INET_DIAG_INFO
    let states = if listeners {
        1u32 << SocketState::LISTEN.0
    } else {
        u32::MAX
    };
    req[68..72].copy_from_slice(&states.to_ne_bytes());

    req
}
pub(super) fn diag(all: bool) -> io::Result<Vec<Connection>> {
    // Both families share one TCP hash table. Linux supports an AF_UNSPEC
    // dump via inet_diag_req. Fall back to the family-specific ABI on kernels
    // without that compatibility handler, using a fresh netlink socket.
    diag_dump(all, true, false).or_else(|_| diag_dump(all, false, false))
}

pub(super) fn diag_dump(all: bool, dual: bool, listeners: bool) -> io::Result<Vec<Connection>> {
    let fd = diag_socket()?;
    let mut list = Vec::new();
    for proto in [Protocol::Tcp, Protocol::Udp] {
        if !all && proto == Protocol::Udp {
            continue;
        }

        let mut receive = |row: &[u8]| {
            if let Some(c) = parse_diag(row, proto)
                && (all || c.bytes.is_some())
            {
                list.push(c);
            }
        };
        if proto == Protocol::Tcp && dual {
            exchange(&fd, &tcp_request(listeners), receive)?;
            continue;
        }
        for family in [libc::AF_INET, libc::AF_INET6] {
            let result = exchange(&fd, &request(family, proto, false), &mut receive);
            match result {
                Err(e)
                    if family == libc::AF_INET6
                        && matches!(e.raw_os_error(), Some(libc::EAFNOSUPPORT | libc::ENOENT)) => {}
                _ => result?,
            }
        }
    }
    Ok(list)
}

pub(super) fn exact_rows(ids: impl Iterator<Item = SocketId>) -> io::Result<Vec<Connection>> {
    let fd = diag_socket()?;
    let mut rows = Vec::new();
    for id in ids {
        let req = exact_request(id, false);
        let mut found = None;
        exchange(&fd, &req, |row| {
            found = parse_diag(row, Protocol::Tcp).filter(|c| c.id == id)
        })?;
        let Some(c) = found else {
            return Err(io::Error::other(tr("Сокет изменился")));
        };
        rows.push(c);
    }
    Ok(rows)
}
