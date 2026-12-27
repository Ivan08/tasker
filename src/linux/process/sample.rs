use super::{Identity, Process, ProcessKey, Rates, Resources, Stat, io_bytes, stat};
use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

pub(super) struct Last {
    start: u64,
    stat_file: Option<fs::File>,
    io_file: Option<fs::File>,
    id: Arc<Identity>,
    ticks: u64,
    io: Option<[u64; 2]>,
    checked: Instant,
    at: Instant,
    system_ticks: u64,
}

pub(super) struct Scan<'a> {
    pub now: Instant,
    pub ticks: u64,
    pub detailed_io: bool,
    pub only: Option<ProcessKey>,
    pub page: u64,
    pub users: &'a HashMap<u32, Arc<str>>,
    pub budget: usize,
    pub uid: u32,
}

pub(super) struct Buffers {
    pub data: [u8; 2048],
    pub counters: [u8; 512],
}
// A procfs descriptor is bound to the task lifetime. pread(0) fetches
// a fresh record. If the task vanished, reopen by PID and recheck starttime.
fn record<'a>(
    file: &mut Option<fs::File>,
    path: impl FnOnce() -> std::path::PathBuf,
    buf: &'a mut [u8],
) -> Option<&'a [u8]> {
    if let Some(fd) = file
        && let Ok(n) = fd.read_at(buf, 0)
        && n != 0
    {
        return Some(&buf[..n]);
    }
    *file = None;
    let fd = fs::File::open(path()).ok()?;
    let n = fd.read_at(buf, 0).ok()?;
    *file = Some(fd);
    Some(&buf[..n])
}

impl Scan<'_> {
    pub fn read(
        &mut self,
        pid: u32,
        entry: Option<fs::DirEntry>,
        mut prev: Option<Last>,
        buffers: &mut Buffers,
    ) -> Option<(Process, Last)> {
        let path = || {
            entry
                .as_ref()
                .map_or_else(|| PathBuf::from(format!("/proc/{pid}")), fs::DirEntry::path)
        };
        let mut stat_file = prev.as_mut().and_then(|p| p.stat_file.take());
        let s = stat(record(
            &mut stat_file,
            || path().join("stat"),
            &mut buffers.data,
        )?)?;
        let key = s.key(pid);
        if self.only.is_some_and(|expected| key != expected) {
            return None;
        }
        let mut prev = prev.filter(|p| p.start == s.start);
        let mut io_file = prev.as_mut().and_then(|p| p.io_file.take());
        let last = prev.as_ref();
        let (identity, checked) = self.identity(&s, last, path);
        let io = if self.detailed_io && !s.kernel && (self.uid == 0 || identity.uid == self.uid) {
            record(&mut io_file, || path().join("io"), &mut buffers.counters).and_then(io_bytes)
        } else {
            None
        };
        if io.is_none() {
            io_file = None;
        }
        let usage = self.usage(&s, last, io);
        limit_descriptors(&mut self.budget, [&mut stat_file, &mut io_file]);
        let task = s.task(key, identity, usage, io);
        let next = Last::from_task(&task, checked, self, [stat_file, io_file]);
        Some((task, next))
    }
}

fn limit_descriptors(budget: &mut usize, files: [&mut Option<fs::File>; 2]) {
    for fd in files {
        if *budget == 0 {
            *fd = None;
        } else if fd.is_some() {
            *budget -= 1;
        }
    }
}

impl Scan<'_> {
    fn identity(
        &self,
        s: &Stat<'_>,
        last: Option<&Last>,
        path: impl Fn() -> PathBuf,
    ) -> (Arc<Identity>, Instant) {
        let name = String::from_utf8_lossy(s.name);
        if let Some(prev) = last
            && prev.id.name == name
            && self.now.duration_since(prev.checked).as_secs() < 15
        {
            (prev.id.clone(), prev.checked)
        } else {
            let uid = fs::metadata(path()).map(|m| m.uid()).unwrap_or(u32::MAX);
            let user = self
                .users
                .get(&uid)
                .cloned()
                .unwrap_or_else(|| uid.to_string().into());
            let exe = if s.kernel {
                String::new()
            } else {
                fs::read_link(path().join("exe"))
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default()
            };
            (
                Arc::new(Identity {
                    name: name.into_owned(),
                    path: exe,
                    uid,
                    user,
                    kernel: s.kernel,
                }),
                self.now,
            )
        }
    }

    fn usage(&self, s: &Stat<'_>, last: Option<&Last>, io: Option<[u64; 2]>) -> Resources {
        let mut usage = Resources {
            rss: s.pages.saturating_mul(self.page),
            ..Resources::default()
        };
        let Some(last) = last else { return usage };
        // A focused sample advances just one PID. A background row's
        // numerator and denominator must still span the same interval.
        let elapsed = self.ticks.saturating_sub(last.system_ticks);
        if elapsed > 0 {
            usage.cpu =
                (s.ticks.saturating_sub(last.ticks) as f64 * 100. / elapsed as f64).min(100.);
        }
        if let Some((cur, prev)) = io.zip(last.io) {
            let dt = self.now.duration_since(last.at).as_secs_f64();
            usage.io = Some(Rates::between(cur, prev, dt));
        }
        usage
    }
}

impl Last {
    pub fn release(&mut self) {
        self.stat_file = None;
        self.io_file = None;
    }

    fn from_task(
        task: &Process,
        checked: Instant,
        scan: &Scan<'_>,
        [stat_file, io_file]: [Option<fs::File>; 2],
    ) -> Self {
        Self {
            start: task.key.start,
            stat_file,
            io_file,
            id: task.identity.clone(),
            ticks: task.ticks,
            io: task.io_bytes,
            checked,
            at: scan.now,
            system_ticks: scan.ticks,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn rates_span_each_tasks_own_sampling_window() {
        let mut scan = Scan {
            now: Instant::now(),
            ticks: 2000,
            detailed_io: true,
            only: None,
            page: 4096,
            users: &HashMap::new(),
            budget: 0,
            uid: 0,
        };
        let task = Process {
            ticks: 120,
            io_bytes: Some([10, 0]),
            ..Process::default()
        };
        let row = Last::from_task(&task, scan.now, &scan, [None, None]);
        scan.now += Duration::from_secs(3);
        scan.ticks += 1500;
        let focused = Last::from_task(&task, scan.now, &scan, [None, None]);
        scan.now += Duration::from_secs(1);
        scan.ticks += 500;
        let current = stat(b"1 (p) S 9 2 3 4 5 0 0 0 0 0 120 40 0 0 20 0 5 0 3 150 1").unwrap();
        let whole = scan.usage(&current, Some(&row), Some([410, 200]));
        let recent = scan.usage(&current, Some(&focused), Some([410, 200]));
        assert_eq!(whole.cpu, 2.);
        assert_eq!(recent.cpu, 8.);
        assert_eq!(whole.io.unwrap().input, 100.);
        assert_eq!(recent.io.unwrap().output, 200.);
    }
}
