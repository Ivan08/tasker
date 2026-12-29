use super::*;
use crate::lang::tr;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum ProtoFilter {
    #[default]
    All,
    Tcp,
    Tcp4,
    Tcp6,
    Udp,
    Udp4,
    Udp6,
}
impl ProtoFilter {
    pub const ALL: [Self; 7] = [
        Self::All,
        Self::Tcp,
        Self::Tcp4,
        Self::Tcp6,
        Self::Udp,
        Self::Udp4,
        Self::Udp6,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::All => tr("Все протоколы"),
            Self::Tcp => "TCP",
            Self::Tcp4 => "TCP · IPv4",
            Self::Tcp6 => "TCP · IPv6",
            Self::Udp => "UDP",
            Self::Udp4 => "UDP · IPv4",
            Self::Udp6 => "UDP · IPv6",
        }
    }
    pub(super) fn matches(self, c: &Connection) -> bool {
        use Protocol::*;
        let addr = (c.id.protocol, c.id.local.is_ipv4());
        match self {
            Self::All => true,
            Self::Tcp => addr.0 == Tcp,
            Self::Udp => addr.0 == Udp,
            Self::Tcp4 => addr == (Tcp, true),
            Self::Tcp6 => addr == (Tcp, false),
            Self::Udp4 => addr == (Udp, true),
            Self::Udp6 => addr == (Udp, false),
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum StateFilter {
    #[default]
    All,
    Listen,
    Connected,
    Waiting,
    Unconnected,
}
impl StateFilter {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Listen,
        Self::Connected,
        Self::Waiting,
        Self::Unconnected,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::All => tr("Все состояния"),
            Self::Listen => tr("Слушают"),
            Self::Connected => tr("Соединены"),
            Self::Waiting => tr("Переходные"),
            Self::Unconnected => tr("Без связи · UDP"),
        }
    }
    pub(super) fn matches(self, c: &Connection) -> bool {
        match self {
            Self::All => true,
            Self::Listen => c.state == SocketState::LISTEN,
            Self::Connected => c.state == SocketState::ESTABLISHED,
            Self::Waiting => !matches!(c.state.0, 0 | 1 | 10),
            Self::Unconnected => c.state == SocketState::UNCONNECTED,
        }
    }
}

pub(super) fn socket_matches(c: &Connection, s: &Snapshot, terms: &[String]) -> bool {
    terms.is_empty()
        || terms.iter().any(|q| {
            if let Some(value) = q.strip_prefix("pid:") {
                return value
                    .parse::<u32>()
                    .is_ok_and(|pid| c.owners.iter().any(|p| p.pid == pid));
            }
            if let Some(value) = q.strip_prefix("port:") {
                return value
                    .parse::<u16>()
                    .is_ok_and(|port| c.id.local.port() == port || c.id.remote.port() == port);
            }
            if let Ok(n) = q.parse::<u32>() {
                return u32::from(c.id.local.port()) == n
                    || u32::from(c.id.remote.port()) == n
                    || c.owners.iter().any(|p| p.pid == n);
            }
            c.owners.iter().any(|key| {
                s.process(*key)
                    .is_some_and(|p| task_matches(p, std::slice::from_ref(q)))
            }) || c.id.local.to_string().contains(q)
                || c.id.remote.to_string().contains(q)
                || c.id.protocol_name().to_ascii_lowercase().contains(q)
                || c.state.label().to_ascii_lowercase().contains(q)
        })
}
