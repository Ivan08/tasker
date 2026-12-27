//! One inventory of /proc/<pid>/fd for sockets and DRM. Track changes
//! cheaply between periodic rescans and validate live socket ownership.
use super::{Connection, Process, ProcessKey, current_uid};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Instant;

type Handle = (ProcessKey, u32);

struct Entry {
    checked: Instant,
    size: u64,
    sockets: Vec<(u64, u32)>,
    drm: Vec<u32>,
    accessible: bool,
}

#[derive(Default)]
pub(super) struct Handles {
    entries: HashMap<ProcessKey, Entry>,
    pub drm: Vec<Handle>,
    observed: HashSet<u64>,
    checked: Option<Instant>,
}

fn socket_inode(target: &Path) -> Option<u64> {
    target
        .to_str()?
        .strip_prefix("socket:[")?
        .strip_suffix(']')?
        .parse()
        .ok()
}

impl Entry {
    fn scan(key: ProcessKey, now: Instant, size: u64) -> Self {
        let mut path = PathBuf::from(format!("/proc/{}/fd", key.pid));
        let mut item = Self {
            size,
            checked: now,
            sockets: Vec::new(),
            drm: Vec::new(),
            accessible: false,
        };
        let Ok(dir) = fs::read_dir(&path) else {
            return item;
        };
        item.accessible = true;
        for e in dir.flatten() {
            let name = e.file_name();
            path.push(&name);
            let target = fs::read_link(&path);
            path.pop();
            let Ok(target) = target else { continue };
            let descriptor = || name.to_str()?.parse::<u32>().ok();
            if target
                .as_os_str()
                .as_encoded_bytes()
                .starts_with(b"/dev/dri/")
            {
                if let Some(fd) = descriptor() {
                    item.drm.push(fd);
                }
            } else if let Some(inode) = socket_inode(&target)
                && let Some(fd) = descriptor()
            {
                item.sockets.push((inode, fd));
            }
        }
        item
    }
}

impl Handles {
    pub fn due(&self, now: Instant) -> bool {
        self.checked
            .is_none_or(|t| now.duration_since(t).as_secs() >= 10)
    }
    pub fn update(
        &mut self,
        now: Instant,
        tasks: &[Process],
        tcp: bool,
        selected: Option<ProcessKey>,
    ) {
        let uid = current_uid();
        let check_size = self
            .checked
            .is_none_or(|t| now.duration_since(t).as_secs() >= if tcp { 2 } else { 5 });
        self.checked = if check_size { Some(now) } else { self.checked };
        self.entries
            .retain(|key, _| tasks.binary_search_by_key(key, |p| p.key).is_ok());
        self.drm.clear();
        for p in tasks {
            if p.identity.kernel || (uid != 0 && p.identity.uid != uid) {
                continue;
            }
            let key = p.key;
            let old = self.entries.get(&key);
            // Recent kernels expose the number of descriptors through st_size.
            // Recheck even stable counts to catch a close/open of the same fd.
            if check_size || old.is_none() || Some(key) == selected {
                let size = fs::metadata(format!("/proc/{}/fd", key.pid)).map_or(0, |m| m.size());
                let due = old.is_none_or(|e| {
                    let seconds = if size == 0 {
                        if tcp { 2 } else { 5 }
                    } else if tcp {
                        5
                    } else {
                        15
                    };
                    size != e.size || now.duration_since(e.checked).as_secs() >= seconds
                });
                if due || Some(key) == selected {
                    self.entries.insert(key, Entry::scan(key, now, size));
                }
            }
            if let Some(item) = self.entries.get(&key) {
                self.drm.extend(item.drm.iter().map(|&fd| (key, fd)));
            }
        }
    }

    pub fn update_one(&mut self, now: Instant, key: ProcessKey, task: Option<&Process>) {
        self.drm.retain(|(owner, _)| owner.pid != key.pid);
        self.entries.remove(&key);
        let uid = current_uid();
        if let Some(p) = task
            && p.key == key
            && !p.identity.kernel
            && (uid == 0 || p.identity.uid == uid)
        {
            let item = Entry::scan(key, now, 0);
            self.drm.extend(item.drm.iter().map(|&fd| (key, fd)));
            self.entries.insert(key, item);
        }
    }

    pub fn inodes(&self, key: ProcessKey) -> Option<Vec<u64>> {
        let entry = self.entries.get(&key)?;
        if !entry.accessible {
            return None;
        }
        let mut ids: Vec<_> = entry.sockets.iter().map(|&(n, _)| n).collect();
        ids.sort_unstable();
        ids.dedup();
        Some(ids)
    }

    pub fn resolve(&mut self, now: Instant, tasks: &mut [Process], list: &mut [Connection]) {
        if list.is_empty() {
            self.observed.clear();
            return;
        }
        let wanted: HashSet<_> = list.iter().map(|c| c.id.inode).filter(|n| *n > 0).collect();
        let uid = current_uid();
        let opened = list.iter().any(|c| {
            (uid == 0 || c.uid == uid) && c.id.inode != 0 && !self.observed.contains(&c.id.inode)
        });
        let discover = opened && tasks.len() >= self.entries.len();
        let mut owners = HashMap::<u64, Vec<ProcessKey>>::new();
        for (&key, entry) in &mut self.entries {
            // A socket may have been replaced between consecutive frames with
            // exactly the same descriptor number and fd count. Recheck owners
            // of disappearing sockets as soon as a new socket appears.
            if discover && entry.checked != now {
                let replaced = entry
                    .sockets
                    .iter()
                    .any(|(ino, _)| self.observed.contains(ino) && !wanted.contains(ino));
                let size = if self.checked == Some(now) {
                    entry.size
                } else {
                    fs::metadata(format!("/proc/{}/fd", key.pid)).map_or(0, |m| m.size())
                };
                if replaced || size != entry.size || (size == 0 && entry.accessible) {
                    *entry = Entry::scan(key, now, size);
                }
            }
            for &(inode, fd) in &entry.sockets {
                if !wanted.contains(&inode) {
                    continue;
                }
                if fs::read_link(format!("/proc/{}/fd/{fd}", key.pid))
                    .ok()
                    .and_then(|path| socket_inode(&path))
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
        self.observed = wanted;
        for c in list {
            if let Some(holders) = owners.get_mut(&c.id.inode) {
                holders.sort_unstable();
                for &key in holders.iter() {
                    let Ok(index) = tasks.binary_search_by_key(&key, |p| p.key) else {
                        continue;
                    };
                    let p = &mut tasks[index];
                    c.owners.push(key);
                    p.sockets += 1;
                    // Never attribute the full traffic of a shared socket to each holder.
                    if holders.len() == 1
                        && let Some(rates) = c.rates
                    {
                        *p.usage.tcp.get_or_insert_default() += rates;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_accept_exact_socket_targets() {
        assert_eq!(socket_inode(Path::new("socket:[1024]")), Some(1024));
        for other in [
            "pipe:[24]",
            "/tmp/socket:[24]",
            "socket:[24] (deleted)",
            "socket:[]",
        ] {
            assert!(socket_inode(Path::new(other)).is_none());
        }
    }
}
