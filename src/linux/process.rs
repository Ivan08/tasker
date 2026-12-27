use super::{Rates, entries, read_trim};
use std::collections::{BTreeSet, HashMap};
use std::io::{self, Read};
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use std::{fs, str};

/// A PID alone can refer to an unrelated task between two screen updates.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct ProcessKey {
    pub pid: u32,
    pub start: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Identity {
    pub name: String,
    pub path: String,
    pub uid: u32,
    pub user: Arc<str>,
    pub kernel: bool,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct Resources {
    /// Share of the capacity of the whole computer, just like /proc/stat.
    pub cpu: f64,
    pub rss: u64,
    pub io: Option<Rates>,
    pub tcp: Option<Rates>,
    pub gpu: Option<f64>,
    pub gpu_memory: Option<u64>,
}

impl std::ops::AddAssign for Resources {
    fn add_assign(&mut self, rhs: Self) {
        self.cpu += rhs.cpu;
        self.rss = self.rss.saturating_add(rhs.rss);
        if let Some(io) = rhs.io {
            *self.io.get_or_insert_default() += io;
        }
        if let Some(gpu) = rhs.gpu {
            self.gpu = Some((self.gpu.unwrap_or(0.) + gpu).min(100.));
        }
        if let Some(v) = rhs.gpu_memory {
            self.gpu_memory = Some(self.gpu_memory.unwrap_or(0).saturating_add(v));
        }
        if let Some(tcp) = rhs.tcp {
            *self.tcp.get_or_insert_default() += tcp;
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State(pub u8);
impl State {
    pub fn label(self) -> &'static str {
        match self.0 {
            b'R' => "Работает",
            b'S' => "Сон",
            b'D' => "Ждёт I/O",
            b'Z' => "Зомби",
            b'T' => "Остановлен",
            b't' => "Отладка",
            b'I' => "Простой",
            b'X' | b'x' => "Завершён",
            b'P' => "Пауза",
            _ => "Прочее",
        }
    }
    pub fn stopped(self) -> bool {
        matches!(self.0, b'T' | b't')
    }
}

#[derive(Clone, Debug, Default)]
pub struct Process {
    pub key: ProcessKey,
    pub parent: u32,
    pub identity: Arc<Identity>,
    pub state: State,
    pub nice: i32,
    pub threads: u32,
    pub virtual_size: u64,
    pub ticks: u64,
    pub usage: Resources,
    pub io_bytes: Option<[u64; 2]>,
    pub sockets: u32,
}

#[derive(Debug)]
struct Stat<'a> {
    name: &'a [u8],
    state: State,
    parent: u32,
    kernel: bool,
    ticks: u64,
    nice: i32,
    threads: u32,
    start: u64,
    virtual_size: u64,
    pages: u64,
}

fn stat(data: &[u8]) -> Option<Stat<'_>> {
    // comm can contain whitespace, parentheses, newlines and invalid UTF-8.
    let begin = data.iter().position(|&b| b == b'(')? + 1;
    let end = data.iter().rposition(|&b| b == b')')?;
    let name = data.get(begin..end)?;
    let mut f = str::from_utf8(data.get(end + 1..)?)
        .ok()?
        .split_ascii_whitespace();
    let state = State(*f.next()?.as_bytes().first()?); // 3
    let parent = f.next()?.parse().ok()?; // 4
    let flags = f.nth(4)?.parse::<u64>().ok()?; // 9
    let utime = f.nth(4)?.parse::<u64>().ok()?; // 14
    let stime = f.next()?.parse::<u64>().ok()?;
    let nice = f.nth(3)?.parse().ok()?; // 19
    let threads = f.next()?.parse().ok()?;
    let start = f.nth(1)?.parse().ok()?; // 22
    let virtual_size = f.next()?.parse().ok()?;
    let pages = f.next()?.parse::<i64>().ok()?.max(0) as u64;
    Some(Stat {
        name,
        state,
        parent,
        kernel: flags & 0x0020_0000 != 0,
        ticks: utime.saturating_add(stime),
        nice,
        threads,
        start,
        virtual_size,
        pages,
    })
}

fn io_bytes(bytes: &[u8]) -> Option<[u64; 2]> {
    let mut lines = str::from_utf8(bytes).ok()?.lines();
    let read = lines
        .find_map(|s| s.strip_prefix("read_bytes: "))?
        .parse()
        .ok()?;
    let write = lines
        .find_map(|s| s.strip_prefix("write_bytes: "))?
        .parse()
        .ok()?;
    Some([read, write])
}

struct Last {
    start: u64,
    stat_file: Option<fs::File>,
    io_file: Option<fs::File>,
    id: Arc<Identity>,
    ticks: u64,
    io: Option<[u64; 2]>,
    checked: Instant,
}

pub(super) struct Reader {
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
        let count = if only.is_some() {
            1
        } else {
            self.previous.len()
        };
        let mut tasks = Vec::with_capacity(count);
        let mut next = HashMap::with_capacity(count);
        let mut data = [0; 2048];
        let mut counters = [0; 512];
        let mut budget = self.fd_limit;
        let uid = super::current_uid();
        // A minimized process card needs just its PID. Do not iterate /proc
        // or keep hundreds of descriptors open solely for the hidden table.
        let proc = only.is_none().then(|| fs::read_dir("/proc")).transpose()?;
        let pids = proc.into_iter().flatten().flatten().filter_map(|entry| {
            let pid = entry.file_name().to_str()?.parse::<u32>().ok()?;
            Some((pid, Some(entry)))
        });
        for (pid, entry) in pids.chain(only.map(|key| (key.pid, None))) {
            let path = || {
                entry.as_ref().map_or_else(
                    || std::path::PathBuf::from(format!("/proc/{pid}")),
                    fs::DirEntry::path,
                )
            };
            let mut prev = self.previous.remove(&pid);
            let mut stat_file = prev.as_mut().and_then(|p| p.stat_file.take());
            let Some(s) = record(&mut stat_file, || path().join("stat"), &mut data).and_then(stat)
            else {
                continue;
            };
            let key = ProcessKey {
                pid,
                start: s.start,
            };
            if only.is_some_and(|expected| key != expected) {
                continue;
            }
            let mut io_file = prev
                .as_mut()
                .filter(|p| p.start == s.start)
                .and_then(|p| p.io_file.take());
            let last = prev.as_ref().filter(|p| p.start == s.start);
            let name = String::from_utf8_lossy(s.name);
            let (identity, checked) = if let Some(prev) = last
                && prev.id.name == name
                && now.duration_since(prev.checked).as_secs() < 15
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
                    now,
                )
            };
            let io = if detailed_io && !s.kernel && (uid == 0 || identity.uid == uid) {
                record(&mut io_file, || path().join("io"), &mut counters).and_then(io_bytes)
            } else {
                None
            };
            let cpu = match last {
                Some(prev) if elapsed_ticks > 0 => {
                    (s.ticks.saturating_sub(prev.ticks) as f64 * 100. / elapsed_ticks as f64)
                        .min(100.)
                }
                _ => 0.,
            };
            let usage = Resources {
                cpu,
                rss: s.pages.saturating_mul(self.page),
                io: io
                    .zip(last.and_then(|p| p.io))
                    .map(|(cur, prev)| Rates::between(cur, prev, dt)),
                tcp: None,
                gpu: None,
                gpu_memory: None,
            };
            if !detailed_io || io.is_none() {
                io_file = None;
            }
            for fd in [&mut stat_file, &mut io_file] {
                if budget == 0 {
                    *fd = None;
                } else if fd.is_some() {
                    budget -= 1;
                }
            }
            next.insert(
                pid,
                Last {
                    start: s.start,
                    stat_file,
                    io_file,
                    id: identity.clone(),
                    ticks: s.ticks,
                    io,
                    checked,
                },
            );
            tasks.push(Process {
                key,
                parent: s.parent,
                identity,
                state: s.state,
                nice: s.nice,
                threads: s.threads,
                virtual_size: s.virtual_size,
                ticks: s.ticks,
                usage,
                io_bytes: io,
                sockets: 0,
            });
        }
        self.previous = next;
        self.time = Some(now);
        tasks.sort_unstable_by_key(|p| p.key.pid);
        Ok(tasks)
    }
}

pub(super) fn validate(key: ProcessKey) -> io::Result<()> {
    let data = fs::read(format!("/proc/{}/stat", key.pid))?;
    if stat(&data).is_some_and(|s| s.start == key.start) {
        Ok(())
    } else {
        Err(io::Error::other("PID уже принадлежит другому процессу"))
    }
}

pub struct Inspect {
    pub command: String,
    pub cwd: String,
    pub threads: Vec<String>,
    pub files: Vec<String>,
    pub modules: Vec<String>,
    pub status: Vec<String>,
}

fn read_limited(path: &Path, limit: u64) -> String {
    let mut data = Vec::new();
    if let Ok(file) = fs::File::open(path) {
        let _ = file.take(limit).read_to_end(&mut data);
    }
    String::from_utf8_lossy(&data).into_owned()
}

pub fn inspect(key: ProcessKey) -> io::Result<Inspect> {
    validate(key)?;
    let base = std::path::PathBuf::from(format!("/proc/{}", key.pid));
    let command = read_limited(&base.join("cmdline"), 32768)
        .replace('\0', " ")
        .trim()
        .to_owned();
    let cwd = fs::read_link(base.join("cwd"))
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let status = read_trim(base.join("status"))
        .lines()
        .filter(|s| {
            [
                "Uid:",
                "Gid:",
                "Cpus_allowed_list:",
                "VmPeak:",
                "VmHWM:",
                "VmSwap:",
                "voluntary_ctxt_switches:",
                "nonvoluntary_ctxt_switches:",
            ]
            .iter()
            .any(|k| s.starts_with(k))
        })
        .map(|s| s.replace('\t', " "))
        .collect();
    let mut threads: Vec<_> = entries(base.join("task"))
        .take(8192)
        .filter_map(|e| {
            let tid: u32 = e.file_name().to_str()?.parse().ok()?;
            let data = fs::read(e.path().join("stat")).ok()?;
            let s = stat(&data)?;
            Some((
                tid,
                format!(
                    "{tid}    {}    {}    nice {}",
                    String::from_utf8_lossy(s.name),
                    s.state.label(),
                    s.nice
                ),
            ))
        })
        .collect();
    threads.sort_unstable_by_key(|row| row.0);
    let mut files: Vec<_> = entries(base.join("fd"))
        .take(8192)
        .filter_map(|e| {
            let fd: u32 = e.file_name().to_str()?.parse().ok()?;
            Some((
                fd,
                format!(
                    "{fd}    {}",
                    fs::read_link(e.path()).ok()?.to_string_lossy()
                ),
            ))
        })
        .collect();
    files.sort_unstable_by_key(|row| row.0);
    let maps = read_limited(&base.join("maps"), 4 * 1024 * 1024);
    let modules: BTreeSet<_> = maps
        .lines()
        .filter(|line| {
            line.split_ascii_whitespace()
                .nth(1)
                .is_some_and(|perms| perms.contains('x'))
        })
        .filter_map(|line| line.find('/').map(|idx| line[idx..].to_owned()))
        .collect();
    validate(key)?;
    Ok(Inspect {
        command,
        cwd,
        status,
        threads: threads.into_iter().map(|row| row.1).collect(),
        files: files.into_iter().map(|row| row.1).collect(),
        modules: modules.into_iter().collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stat_handles_parentheses_and_odd_process_names() {
        let data = b"12 (a ) b (\n\xff) S 9 2 3 4 5 2097152 0 0 0 0 120 25 0 0 20 -4 5 0 123121 234567 123 0";
        let s = stat(data).unwrap();
        assert_eq!(s.name, b"a ) b (\n\xff");
        assert_eq!(
            (
                s.parent,
                s.ticks,
                s.nice,
                s.threads,
                s.start,
                s.virtual_size,
                s.pages
            ),
            (9, 145, -4, 5, 123121, 234567, 123)
        );
        assert!(s.kernel);
        assert!(stat(b"1 (name) S 1").is_none());
    }
    #[test]
    fn uses_actual_disk_bytes() {
        assert_eq!(io_bytes(b"rchar: 500\nwchar: 99\nread_bytes: 4096\nwrite_bytes: 8192\ncancelled_write_bytes: 200\n"),Some([4096,8192]));
    }
    #[test]
    fn inspect_self_and_reject_other_generation() {
        let data = fs::read("/proc/self/stat").unwrap();
        let mut key = ProcessKey {
            pid: std::process::id(),
            start: stat(&data).unwrap().start,
        };
        assert!(!inspect(key).unwrap().threads.is_empty());
        key.start += 1;
        assert!(inspect(key).is_err());
    }
}
