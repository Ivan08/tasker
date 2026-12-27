use super::{ProcessKey, directory::Directory};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::time::Instant;

pub(super) struct Entry {
    checked: Instant,
    size: u64,
    sockets: Vec<(u64, u32)>,
    pub drm: Vec<u32>,
    accessible: bool,
}

fn socket_inode(target: &[u8]) -> Option<u64> {
    let number = target.strip_prefix(b"socket:[")?.strip_suffix(b"]")?;
    std::str::from_utf8(number).ok()?.parse().ok()
}

impl Entry {
    pub fn scan(key: ProcessKey, now: Instant, size: u64) -> Self {
        let mut item = Self {
            size,
            checked: now,
            sockets: Vec::new(),
            drm: Vec::new(),
            accessible: false,
        };
        let Some(mut dir) = Directory::open(key.pid) else {
            return item;
        };
        item.accessible = true;
        dir.visit(|name, target| {
            let descriptor = || name.to_str().ok()?.parse::<u32>().ok();
            if target.starts_with(b"/dev/dri/") {
                if let Some(fd) = descriptor() {
                    item.drm.push(fd);
                }
            } else if let Some(inode) = socket_inode(target)
                && let Some(fd) = descriptor()
            {
                item.sockets.push((inode, fd));
            }
        });
        item
    }

    pub fn refresh(&mut self, now: Instant, key: ProcessKey, tcp: bool, selected: bool) {
        let size = fd_count(key);
        // Even stable counts can hide a close/open of the same fd.
        let seconds = match (size == 0, tcp) {
            (true, true) => 2,
            (false, false) => 15,
            _ => 5,
        };
        if selected || size != self.size || now.duration_since(self.checked).as_secs() >= seconds {
            *self = Self::scan(key, now, size);
        }
    }

    pub fn initial(key: ProcessKey, now: Instant) -> Self {
        Self::scan(key, now, fd_count(key))
    }

    pub fn inodes(&self) -> Option<Vec<u64>> {
        if !self.accessible {
            return None;
        }
        let mut ids: Vec<_> = self.sockets.iter().map(|&(n, _)| n).collect();
        ids.sort_unstable();
        ids.dedup();
        Some(ids)
    }

    pub fn recheck(&mut self, key: ProcessKey, check: &SocketCheck<'_>) {
        if self.checked == check.now {
            return;
        }
        // Recheck disappearing sockets immediately, even when the size is stable.
        let replaced = self
            .sockets
            .iter()
            .any(|(ino, _)| check.previous.contains(ino) && !check.wanted.contains(ino));
        let size = if check.counted {
            self.size
        } else {
            fd_count(key)
        };
        if replaced || size != self.size || (size == 0 && self.accessible) {
            *self = Self::scan(key, check.now, size);
        }
    }

    pub fn owners(
        &self,
        key: ProcessKey,
        wanted: &HashSet<u64>,
        owners: &mut HashMap<u64, Vec<ProcessKey>>,
    ) {
        for &(inode, fd) in &self.sockets {
            if !wanted.contains(&inode) {
                continue;
            }
            if fs::read_link(format!("/proc/{}/fd/{fd}", key.pid))
                .ok()
                .and_then(|path| socket_inode(path.as_os_str().as_encoded_bytes()))
                != Some(inode)
            {
                continue;
            }
            let holders = owners.entry(inode).or_default();
            if holders.last() != Some(&key) {
                holders.push(key);
            }
        }
    }
}

pub(super) struct SocketCheck<'a> {
    pub now: Instant,
    pub counted: bool,
    pub previous: &'a HashSet<u64>,
    pub wanted: &'a HashSet<u64>,
}

fn fd_count(key: ProcessKey) -> u64 {
    fs::metadata(format!("/proc/{}/fd", key.pid)).map_or(0, |m| m.size())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_accept_exact_socket_targets() {
        assert_eq!(socket_inode(b"socket:[1024]"), Some(1024));
        assert_eq!(
            socket_inode(b"socket:[18446744073709551615]"),
            Some(u64::MAX)
        );
        assert_eq!(socket_inode(b"socket:[\xff]"), None);
        for other in [
            "pipe:[24]",
            "/tmp/socket:[24]",
            "socket:[24] (deleted)",
            "socket:[]",
        ] {
            assert!(socket_inode(other.as_bytes()).is_none());
        }
    }

    #[test]
    fn duplicated_and_closed_sockets_are_revalidated() {
        use std::{net::UdpSocket, os::fd::AsRawFd};
        let key = ProcessKey {
            pid: std::process::id(),
            start: 0,
        };
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let alias = udp.try_clone().unwrap();
        let fd = udp.as_raw_fd();
        let inode = fs::metadata(format!("/proc/self/fd/{fd}")).unwrap().ino();
        let entry = Entry::initial(key, Instant::now());
        assert!(entry.sockets.contains(&(inode, fd as u32)));
        assert!(entry.sockets.contains(&(inode, alias.as_raw_fd() as u32)));
        let wanted = HashSet::from([inode]);
        let owners = || {
            let mut rows = HashMap::new();
            entry.owners(key, &wanted, &mut rows);
            rows.remove(&inode).unwrap_or_default()
        };
        assert_eq!(owners(), [key]);
        drop(udp);
        assert_eq!(owners(), [key]);
        drop(alias);
        assert!(owners().is_empty());
        assert!(Directory::open(u32::MAX).is_none());
    }
}
