use super::{
    Connection, ProcessKey, Protocol, Rates, SocketId, SocketState,
    diag::{diag, diag_dump, exact_rows},
    procfs::proc_sockets,
};
use std::collections::HashMap;
use std::time::Instant;
use std::{fs, io};

// TCP dumps walk the whole established hash table, even when only a
// handful of sockets exist. If neither active nor passive opens changed,
// refresh existing socket cookies directly. Always enumerate listeners and
// UDP again. Fall back to a complete dump on uncertainty and periodically.
pub(super) fn opens(text: &str) -> Option<(u64, u64)> {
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

impl TcpSet {
    fn from_dump(
        at: Instant,
        all: bool,
        count: Option<(u64, u64)>,
        items: &[Connection],
    ) -> Option<Self> {
        let opens = count?;
        if items.len() >= 256 {
            return None;
        }
        let ids = items
            .iter()
            .filter(|c| c.id.protocol == Protocol::Tcp && c.state != SocketState::LISTEN)
            .map(|c| c.id)
            .collect();

        Some(Self {
            at,
            opens,
            all,
            ids,
        })
    }
}
#[derive(Default)]
pub(in crate::linux) struct Reader {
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
                self.tcp = TcpSet::from_dump(now, all, count, &items);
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
