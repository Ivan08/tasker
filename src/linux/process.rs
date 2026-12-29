use super::Rates;
use crate::lang::tr;
use std::io;
use std::sync::Arc;
use std::{fs, str};
mod inspect;
mod reader;
mod sample;
pub use inspect::{Inspect, inspect};
pub(super) use reader::Reader;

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
            b'R' => tr("Работает"),
            b'S' => tr("Сон"),
            b'D' => tr("Ждёт I/O"),
            b'Z' => tr("Зомби"),
            b'I' => tr("Простой"),
            b'X' | b'x' => tr("Завершён"),
            b'P' => tr("Пауза"),
            _ => self.stop_label(),
        }
    }
    fn stop_label(self) -> &'static str {
        match self.0 {
            b'T' => tr("Остановлен"),
            b't' => tr("Отладка"),
            _ => tr("Прочее"),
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

impl Stat<'_> {
    fn key(&self, pid: u32) -> ProcessKey {
        ProcessKey {
            pid,
            start: self.start,
        }
    }
    fn task(
        &self,
        key: ProcessKey,
        identity: Arc<Identity>,
        usage: Resources,
        io: Option<[u64; 2]>,
    ) -> Process {
        Process {
            key,
            parent: self.parent,
            identity,
            state: self.state,
            nice: self.nice,
            threads: self.threads,
            virtual_size: self.virtual_size,
            ticks: self.ticks,
            usage,
            io_bytes: io,
            sockets: 0,
        }
    }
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

pub(super) fn validate(key: ProcessKey) -> io::Result<()> {
    let data = fs::read(format!("/proc/{}/stat", key.pid))?;
    if stat(&data).is_some_and(|s| s.start == key.start) {
        Ok(())
    } else {
        Err(io::Error::other(tr("PID уже принадлежит другому процессу")))
    }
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
