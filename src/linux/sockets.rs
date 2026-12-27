//! INET_DIAG over a local netlink socket. No packet capture, DNS, shell or daemon.
//! See linux/{netlink,inet_diag,sock_diag,tcp}.h for the on-wire structures.
use super::{ProcessKey, Rates};

use std::net::SocketAddr;
mod diag;
mod netlink;
mod procfs;
mod reader;
pub(super) use reader::Reader;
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
        // Linux TCP state numbers, with zero used locally for unconnected UDP.
        const LABELS: [&str; 14] = [
            "UNCONN",
            "ESTABLISHED",
            "SYN_SENT",
            "SYN_RECV",
            "FIN_WAIT1",
            "FIN_WAIT2",
            "TIME_WAIT",
            "CLOSE",
            "CLOSE_WAIT",
            "LAST_ACK",
            "LISTEN",
            "CLOSING",
            "NEW_SYN_RECV",
            "BOUND",
        ];
        LABELS
            .get(usize::from(self.0))
            .copied()
            .unwrap_or("UNKNOWN")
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
}
#[cfg(test)]
mod tests;
