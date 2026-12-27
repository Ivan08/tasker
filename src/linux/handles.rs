//! One inventory of /proc/<pid>/fd for sockets and DRM. Track changes
//! cheaply between periodic rescans and validate live socket ownership.
use super::{Connection, Process, ProcessKey, current_uid};
use std::collections::{HashMap, HashSet};
use std::time::Instant;
mod directory;
mod entry;
use entry::{Entry, SocketCheck};
type Handle = (ProcessKey, u32);

#[derive(Default)]
pub(super) struct Handles {
    entries: HashMap<ProcessKey, Entry>,
    pub drm: Vec<Handle>,
    observed: HashSet<u64>,
    checked: Option<Instant>,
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

            let active = Some(key) == selected;
            let item = self
                .entries
                .entry(key)
                .and_modify(|e| {
                    if active || check_size {
                        e.refresh(now, key, tcp, active);
                    }
                })
                .or_insert_with(|| Entry::initial(key, now));
            self.drm.extend(item.drm.iter().map(|&fd| (key, fd)));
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
        self.entries.get(&key)?.inodes()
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

        let check = SocketCheck {
            now,
            counted: self.checked == Some(now),
            previous: &self.observed,
            wanted: &wanted,
        };
        for (&key, entry) in &mut self.entries {
            if discover {
                entry.recheck(key, &check);
            }
            entry.owners(key, &wanted, &mut owners);
        }
        self.observed = wanted;
        assign_owners(tasks, list, owners);
    }
}

fn assign_owners(
    tasks: &mut [Process],
    list: &mut [Connection],
    mut owners: HashMap<u64, Vec<ProcessKey>>,
) {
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
