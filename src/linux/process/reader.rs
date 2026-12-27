use super::{
    Process, ProcessKey,
    sample::{Buffers, Last, Scan},
};
use crate::linux::{current_uid, read_trim};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;
use std::{fs, io};

pub(in crate::linux) struct Reader {
    users: HashMap<u32, Arc<str>>,
    previous: HashMap<u32, Last>,
    fd_limit: usize,
    time: Option<Instant>,
    page: u64,
}

impl Default for Reader {
    fn default() -> Self {
        let users = read_trim("/etc/passwd")
            .lines()
            .filter_map(|line| {
                let mut fields = line.split(':');
                let name = fields.next()?;
                Some((fields.nth(1)?.parse().ok()?, Arc::from(name)))
            })
            .collect();
        Self {
            users,
            previous: HashMap::new(),
            // Leave ample space for the display, probes and other files, even
            // under a small per-process descriptor limit.
            // SAFETY: sysconf takes a POSIX constant, no pointers.
            fd_limit: usize::try_from(unsafe { libc::sysconf(libc::_SC_OPEN_MAX) })
                .unwrap_or(0)
                .saturating_sub(96)
                .min(960),
            time: None,
            // SAFETY: sysconf takes a POSIX constant, no pointers.
            page: u64::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).unwrap_or(4096),
        }
    }
}

impl Reader {
    pub fn reset(&mut self) {
        self.previous.clear();
        self.time = None;
    }
    pub fn read(
        &mut self,
        now: Instant,
        elapsed_ticks: u64,
        detailed_io: bool,
        only: Option<ProcessKey>,
    ) -> io::Result<Vec<Process>> {
        let dt = self
            .time
            .map_or(0., |t| now.duration_since(t).as_secs_f64());
        let count = only.map_or(self.previous.len(), |_| 1);
        let mut tasks = Vec::with_capacity(count);
        let mut next = HashMap::with_capacity(count);

        let mut scan = Scan {
            now,
            elapsed_ticks,
            detailed_io,
            only,
            dt,
            page: self.page,
            users: &self.users,
            budget: self.fd_limit,
            uid: current_uid(),
        };
        let mut buffers = Buffers::default();
        for (pid, entry) in pids(only)? {
            if let Some((task, last)) =
                scan.read(pid, entry, self.previous.remove(&pid), &mut buffers)
            {
                tasks.push(task);
                next.insert(pid, last);
            }
        }
        self.previous = next;
        self.time = Some(now);
        tasks.sort_unstable_by_key(|p| p.key.pid);
        Ok(tasks)
    }
}

impl Default for Buffers {
    fn default() -> Self {
        Self {
            data: [0; 2048],
            counters: [0; 512],
        }
    }
}

fn pids(only: Option<ProcessKey>) -> io::Result<impl Iterator<Item = (u32, Option<fs::DirEntry>)>> {
    // A minimized process card needs just its PID. Do not iterate /proc
    // or keep hundreds of descriptors open solely for the hidden table.
    let proc = only.is_none().then(|| fs::read_dir("/proc")).transpose()?;
    let pids = proc.into_iter().flatten().flatten().filter_map(|entry| {
        let pid = entry.file_name().to_str()?.parse::<u32>().ok()?;
        Some((pid, Some(entry)))
    });

    Ok(pids.chain(only.map(|key| (key.pid, None))))
}
