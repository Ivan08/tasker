//! INET_DIAG over a local netlink socket. No packet capture, DNS, shell or daemon.
//! See linux/{netlink,inet_diag,sock_diag,tcp}.h for the on-wire structures.
use super::{ProcessKey, Rates};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::Instant;
use std::{fs, io};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum Protocol {
    Tcp,
    Udp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SocketId {
    pub protocol: Protocol,
    pub local: SocketAddr,
    pub remote: SocketAddr,
    pub inode: u64,
    pub interface: u32,
    cookie: Option<[u8; 8]>,
}

impl SocketId {
    pub fn protocol_name(self) -> &'static str {
        match (self.protocol, self.local.is_ipv4()) {
            (Protocol::Tcp, true) => "TCP",
            (Protocol::Tcp, false) => "TCPv6",
            (Protocol::Udp, true) => "UDP",
            (Protocol::Udp, false) => "UDPv6",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub struct SocketState(pub u8);
impl SocketState {
    pub const ESTABLISHED: Self = Self(1);
    pub const LISTEN: Self = Self(10);
    pub const UNCONNECTED: Self = Self(0);
    pub fn label(self) -> &'static str {
        match self.0 {
            0 => "UNCONN",
            1 => "ESTABLISHED",
            2 => "SYN_SENT",
            3 => "SYN_RECV",
            4 => "FIN_WAIT1",
            5 => "FIN_WAIT2",
            6 => "TIME_WAIT",
            7 => "CLOSE",
            8 => "CLOSE_WAIT",
            9 => "LAST_ACK",
            10 => "LISTEN",
            11 => "CLOSING",
            12 => "NEW_SYN_RECV",
            13 => "BOUND",
            _ => "UNKNOWN",
        }
    }
    fn new(protocol: Protocol, raw: u8) -> Self {
        if protocol == Protocol::Udp && raw == 7 {
            Self::UNCONNECTED
        } else {
            Self(raw)
        }
    }
}

#[derive(Clone, Debug)]
pub struct Connection {
    pub id: SocketId,
    pub uid: u32,
    pub owners: Vec<ProcessKey>,
    pub state: SocketState,
    pub queues: [u32; 2],
    pub bytes: Option<[u64; 2]>,
    pub rates: Option<Rates>,
    pub rtt_us: Option<u32>,
}

impl Connection {
    pub fn can_disconnect(&self) -> bool {
        self.id.protocol == Protocol::Tcp
            && self.state == SocketState::ESTABLISHED
            && self.id.cookie.is_some_and(|c| c != [0xff; 8])
            && self.id.inode != 0
    }

    /// The kernel validates CAP_NET_ADMIN and the exact socket cookie. Never
    /// close a socket by port alone or substitute a signal to its owner.
    pub fn disconnect(&self) -> io::Result<()> {
        if !self.can_disconnect() {
            return Err(io::Error::other(
                "Нужен открытый TCP-сокет с идентификатором ядра",
            ));
        }
        let req = exact_request(self.id, true);
        exchange(&diag_socket()?, &req, |_| {})
    }
}

const TCPDIAG_GETSOCK: u16 = 18;
const BY_FAMILY: u16 = 20;
const DESTROY: u16 = 21;

fn request(family: i32, protocol: Protocol, destroy: bool) -> [u8; 72] {
    // nlmsghdr (16), inet_diag_req_v2 (8), inet_diag_sockid (48).
    let mut req = [0; 72];
    req[0..4].copy_from_slice(&72u32.to_ne_bytes());
    req[4..6].copy_from_slice(&if destroy { DESTROY } else { BY_FAMILY }.to_ne_bytes());
    let flags: u16 = if destroy { 1 | 4 } else { 1 | 0x300 }; // REQUEST and ACK or DUMP
    req[6..8].copy_from_slice(&flags.to_ne_bytes());
    req[8..12].copy_from_slice(&1u32.to_ne_bytes());
    req[16] = family as u8;
    req[17] = match protocol {
        Protocol::Tcp => libc::IPPROTO_TCP,
        Protocol::Udp => libc::IPPROTO_UDP,
    } as u8;
    if protocol == Protocol::Tcp && !destroy {
        req[18] = 2;
    } // INET_DIAG_INFO
    req[20..24].fill(0xff);
    req
}

fn exact_request(id: SocketId, destroy: bool) -> [u8; 72] {
    let family = if id.local.is_ipv4() {
        libc::AF_INET
    } else {
        libc::AF_INET6
    };
    let mut req = request(family, Protocol::Tcp, destroy);
    req[24..26].copy_from_slice(&id.local.port().to_be_bytes());
    req[26..28].copy_from_slice(&id.remote.port().to_be_bytes());
    for (off, addr) in [(28, id.local.ip()), (44, id.remote.ip())] {
        match addr {
            IpAddr::V4(ip) => req[off..off + 4].copy_from_slice(&ip.octets()),
            IpAddr::V6(ip) => req[off..off + 16].copy_from_slice(&ip.octets()),
        }
    }
    req[60..64].copy_from_slice(&id.interface.to_ne_bytes());
    req[64..72].copy_from_slice(&id.cookie.unwrap_or([0xff; 8]));
    if !destroy {
        req[6..8].copy_from_slice(&1u16.to_ne_bytes()); // REQUEST, one exact socket
    }
    req
}

fn diag_socket() -> io::Result<OwnedFd> {
    // SAFETY: socket returns a new file descriptor and setsockopt takes a
    // properly sized timeval that stays alive for the call.
    unsafe {
        let fd = libc::socket(libc::AF_NETLINK, libc::SOCK_RAW | libc::SOCK_CLOEXEC, 4);
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let fd = OwnedFd::from_raw_fd(fd);
        let timeout = libc::timeval {
            tv_sec: 0,
            tv_usec: 250_000,
        };
        let rc = libc::setsockopt(
            fd.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_RCVTIMEO,
            (&raw const timeout).cast(),
            size_of_val(&timeout) as _,
        );
        if rc < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(fd)
    }
}

fn u16_ne(b: &[u8]) -> u16 {
    u16::from_ne_bytes(b[..2].try_into().unwrap())
}
fn u32_ne(b: &[u8]) -> u32 {
    u32::from_ne_bytes(b[..4].try_into().unwrap())
}
fn u64_ne(b: &[u8]) -> u64 {
    u64::from_ne_bytes(b[..8].try_into().unwrap())
}
fn align(n: usize) -> usize {
    (n + 3) & !3
}

fn exchange(fd: &OwnedFd, req: &[u8], mut row: impl FnMut(&[u8])) -> io::Result<()> {
    // SAFETY: request points at exactly req.len() initialized bytes. Netlink
    // connects unaddressed sends to the kernel (port ID 0).
    let sent = unsafe { libc::send(fd.as_raw_fd(), req.as_ptr().cast(), req.len(), 0) };
    if sent < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut data = [0u8; 65536];
    loop {
        // SAFETY: the receive buffer is writable, MSG_TRUNC lets us reject
        // datagrams larger than the provided storage.
        let n = unsafe {
            libc::recv(
                fd.as_raw_fd(),
                data.as_mut_ptr().cast(),
                data.len(),
                libc::MSG_TRUNC,
            )
        };
        if n < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(e);
        }
        if n < 16 || n as usize > data.len() {
            return Err(io::Error::other("Неполный ответ INET_DIAG"));
        }
        let mut buf = &data[..n as usize];
        while buf.len() >= 16 {
            let len = u32_ne(buf) as usize;
            if len < 16 || len > buf.len() || u16_ne(&buf[6..]) & 0x10 != 0 {
                return Err(io::Error::other("Список сокетов изменился"));
            }
            let payload = &buf[16..len];
            match u16_ne(&buf[4..]) {
                2 | 3 => {
                    // NLMSG_ERROR (including ACK) or NLMSG_DONE
                    if payload.len() >= 4 {
                        let code = u32_ne(payload) as i32;
                        if code < 0 {
                            return Err(io::Error::from_raw_os_error(code.saturating_neg()));
                        }
                    }
                    return Ok(());
                }
                TCPDIAG_GETSOCK | BY_FAMILY => {
                    row(payload);
                    if u16_ne(&req[6..]) == 1 {
                        return Ok(());
                    }
                }
                _ => {}
            }
            buf = buf.get(align(len)..).unwrap_or_default();
        }
    }
}

fn parse_diag(data: &[u8], protocol: Protocol) -> Option<Connection> {
    if data.len() < 72 {
        return None;
    }
    let address = |addr, port| -> Option<SocketAddr> {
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
    };
    let id = SocketId {
        protocol,
        local: address(8, 4)?,
        remote: address(24, 6)?,
        inode: u32_ne(&data[68..]) as u64,
        interface: u32_ne(&data[40..]),
        cookie: Some(data[44..52].try_into().ok()?),
    };
    let state = SocketState::new(protocol, data[1]);
    let mut bytes = None;
    let mut rtt_us = None;
    let mut attrs = &data[72..];
    while attrs.len() >= 4 {
        let len = u16_ne(attrs) as usize;
        if len < 4 || len > attrs.len() {
            break;
        }
        if protocol == Protocol::Tcp && u16_ne(&attrs[2..]) == 2 && state != SocketState::LISTEN {
            let info = &attrs[4..len];
            if info.len() >= 72 {
                rtt_us = Some(u32_ne(&info[68..])).filter(|v| *v > 0);
            }
            // tcp_info has grown over time. Do not assume the latest size.
            if info.len() >= 136 {
                let sent = if info.len() >= 208 {
                    u64_ne(&info[200..])
                } else {
                    u64_ne(&info[120..])
                };
                bytes = Some([u64_ne(&info[128..]), sent]);
            }
        }
        attrs = attrs.get(align(len)..).unwrap_or_default();
    }
    Some(Connection {
        id,
        uid: u32_ne(&data[64..]),
        owners: vec![],
        state,
        queues: [u32_ne(&data[56..]), u32_ne(&data[60..])],
        bytes,
        rates: None,
        rtt_us,
    })
}

fn diag(all: bool) -> io::Result<Vec<Connection>> {
    // Both families share one TCP hash table. Linux supports an AF_UNSPEC
    // dump via inet_diag_req. Fall back to the family-specific ABI on kernels
    // without that compatibility handler, using a fresh netlink socket.
    diag_dump(all, true, false).or_else(|_| diag_dump(all, false, false))
}

fn diag_dump(all: bool, dual: bool, listeners: bool) -> io::Result<Vec<Connection>> {
    let fd = diag_socket()?;
    let mut list = Vec::new();
    for proto in [Protocol::Tcp, Protocol::Udp] {
        if !all && proto == Protocol::Udp {
            continue;
        }
        if proto == Protocol::Tcp && dual {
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
            exchange(&fd, &req, |row| {
                if let Some(c) = parse_diag(row, proto)
                    && (all || c.bytes.is_some())
                {
                    list.push(c);
                }
            })?;
            continue;
        }
        for family in [libc::AF_INET, libc::AF_INET6] {
            let result = exchange(&fd, &request(family, proto, false), |row| {
                if let Some(c) = parse_diag(row, proto)
                    && (all || c.bytes.is_some())
                {
                    list.push(c);
                }
            });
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

fn proc_addr(text: &str) -> Option<SocketAddr> {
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

fn proc_row(line: &str, protocol: Protocol) -> Option<Connection> {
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

fn proc_sockets() -> io::Result<Vec<Connection>> {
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
        return Err(io::Error::other("/proc/net недоступен"));
    }
    Ok(list)
}

// TCP dumps walk the whole established hash table, even when only a
// handful of sockets exist. If neither active nor passive opens changed,
// refresh existing socket cookies directly. Always enumerate listeners and
// UDP again. Fall back to a complete dump on uncertainty and periodically.
fn opens(text: &str) -> Option<(u64, u64)> {
    let mut rows = text.lines().filter_map(|line| line.strip_prefix("Tcp:"));
    let names = rows.next()?.split_ascii_whitespace();
    let data = rows.next()?.split_ascii_whitespace();
    let (mut active, mut passive) = (None, None);
    for (name, value) in names.zip(data) {
        match name {
            "ActiveOpens" => active = value.parse().ok(),
            "PassiveOpens" => passive = value.parse().ok(),
            _ => {}
        }
    }
    Some((active?, passive?))
}

struct TcpSet {
    at: Instant,
    opens: (u64, u64),
    all: bool,
    ids: Vec<SocketId>,
}

fn exact_rows(ids: impl Iterator<Item = SocketId>) -> io::Result<Vec<Connection>> {
    let fd = diag_socket()?;
    let mut rows = Vec::new();
    for id in ids {
        let req = exact_request(id, false);
        let mut found = None;
        exchange(&fd, &req, |row| {
            found = parse_diag(row, Protocol::Tcp).filter(|c| c.id == id)
        })?;
        let Some(c) = found else {
            return Err(io::Error::other("Сокет изменился"));
        };
        rows.push(c);
    }
    Ok(rows)
}

#[derive(Default)]
pub(super) struct Reader {
    counters: HashMap<SocketId, [u64; 2]>,
    last: Option<Instant>,
    target: Option<(ProcessKey, Vec<u64>, Instant)>,
    tcp: Option<TcpSet>,
}

impl Reader {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn read(&mut self, now: Instant, all: bool) -> io::Result<Vec<Connection>> {
        self.target = None;
        let count = fs::read_to_string("/proc/net/snmp")
            .ok()
            .and_then(|s| opens(&s));
        if let Some(set) = &self.tcp
            && set.all == all
            && Some(set.opens) == count
            && now.duration_since(set.at).as_secs() < 8
            && let Ok(mut rows) = exact_rows(set.ids.iter().copied())
            && let Ok(mut other) = if all {
                diag_dump(true, true, true)
            } else {
                Ok(Vec::new())
            }
        {
            rows.append(&mut other);
            return Ok(self.rates(now, rows));
        }
        self.tcp = None;
        let list = match diag(all) {
            Ok(items) => {
                if let Some(opens) = count
                    && items.len() < 256
                {
                    let ids = items
                        .iter()
                        .filter(|c| {
                            c.id.protocol == Protocol::Tcp && c.state != SocketState::LISTEN
                        })
                        .map(|c| c.id)
                        .collect();
                    self.tcp = Some(TcpSet {
                        at: now,
                        opens,
                        all,
                        ids,
                    });
                }
                items
            }
            Err(_) if all => proc_sockets()?,
            Err(e) => return Err(e),
        };
        Ok(self.rates(now, list))
    }

    /// One PID normally keeps the same handful of sockets. Resolve the
    /// cookies once, then ask INET_DIAG only about these connections.
    pub fn selected(
        &mut self,
        now: Instant,
        key: ProcessKey,
        inodes: Vec<u64>,
    ) -> io::Result<Vec<Connection>> {
        self.tcp = None;
        if inodes.is_empty() {
            self.clear();
            return Ok(Vec::new());
        }
        if self.target.as_ref().is_some_and(|(owner, ids, at)| {
            *owner == key && ids == &inodes && now.duration_since(*at).as_secs() < 8
        }) && self.counters.len() < 128
            && let Ok(rows) = exact_rows(self.counters.keys().copied())
        {
            return Ok(self.rates(now, rows));
        }
        let mut rows = diag(false)?;
        rows.retain(|c| inodes.binary_search(&c.id.inode).is_ok());
        self.target = Some((key, inodes, now));
        Ok(self.rates(now, rows))
    }
    fn rates(&mut self, now: Instant, mut list: Vec<Connection>) -> Vec<Connection> {
        let dt = self
            .last
            .map_or(0., |t| now.duration_since(t).as_secs_f64());
        let mut next = HashMap::with_capacity(list.len());
        for c in &mut list {
            if let Some(bytes) = c.bytes {
                c.rates = self
                    .counters
                    .get(&c.id)
                    .map(|&old| Rates::between(bytes, old, dt));
                next.insert(c.id, bytes);
            }
        }
        self.counters = next;
        self.last = Some(now);
        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(target_endian = "little")]
    fn opens_parser_handles_unknown_fields_and_missing_records() {
        assert_eq!(
            opens("Tcp: Foo PassiveOpens ActiveOpens\nTcp: 1 4 5"),
            Some((5, 4))
        );
        assert_eq!(opens("Tcp: Foo ActiveOpens\nTcp: 1 4"), None);
        assert_eq!(opens(""), None);
    }
    #[test]
    #[cfg(target_endian = "little")]
    fn kernel_addresses_and_unconnected_udp() {
        let c = proc_row(
            "1: 0100007F:1F90 00000000:0000 07 00000001:00000002 00:0 00 1000 0 124 1",
            Protocol::Udp,
        )
        .unwrap();
        assert_eq!(c.id.local, "127.0.0.1:8080".parse().unwrap());
        assert_eq!(c.id.inode, 124);
        assert_eq!(c.queues, [2, 1]);
        assert_eq!(c.state, SocketState::UNCONNECTED);
        assert_eq!(
            proc_addr("00000000000000000000000001000000:01BB").unwrap(),
            "[::1]:443".parse().unwrap()
        );
        assert_eq!(
            proc_addr("0000000000000000FFFF00000100007F:0000").unwrap(),
            "[::ffff:127.0.0.1]:0".parse().unwrap()
        );
        assert!(c.disconnect().is_err());
    }
    #[test]
    fn short_bad_data_and_counter_lengths() {
        assert!(proc_addr("✈11111:0101").is_none());
        assert!(parse_diag(&[0; 71], Protocol::Tcp).is_none());
        let mut row = [0u8; 284];
        row[0] = libc::AF_INET as u8;
        row[1] = 1;
        row[4..6].copy_from_slice(&8080u16.to_be_bytes());
        row[8..12].copy_from_slice(&[127, 0, 0, 1]);
        row[72..74].copy_from_slice(&212u16.to_ne_bytes());
        row[74..76].copy_from_slice(&2u16.to_ne_bytes());
        row[204..212].copy_from_slice(&567u64.to_ne_bytes());
        row[276..284].copy_from_slice(&123u64.to_ne_bytes());
        let conn = parse_diag(&row, Protocol::Tcp).unwrap();
        assert_eq!(conn.id.local, "127.0.0.1:8080".parse().unwrap());
        assert_eq!(conn.bytes, Some([567, 123]));
        assert!(
            parse_diag(&row[..139], Protocol::Tcp)
                .unwrap()
                .bytes
                .is_none()
        );
    }
}
