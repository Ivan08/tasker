//! Operations only run on explicit requests for a captured process identity.
use super::{Process, ProcessKey, entries, process::validate};
use std::collections::{HashMap, HashSet};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

#[derive(Clone, Debug)]
pub enum Action {
    Terminate,
    Kill,
    Suspend,
    Resume,
    Nice(i32),
    Affinity(Vec<u32>),
}

impl Action {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Terminate => "Завершить",
            Self::Kill => "Завершить принудительно",
            Self::Suspend => "Приостановить",
            Self::Resume => "Продолжить",
            Self::Nice(_) => "Изменить приоритет",
            Self::Affinity(_) => "Назначить ядра",
        }
    }

    pub fn apply(&self, key: ProcessKey) -> io::Result<()> {
        if key.pid <= 1 || key.pid == std::process::id() || key.pid > i32::MAX as u32 {
            return Err(io::Error::other("Действие недоступно для этого процесса"));
        }
        // Open first and then validate the start time. A PID reused afterwards
        // cannot redirect pidfd_send_signal. No PID-only kill fallback.
        let fd = pidfd(key)?;
        match self {
            Self::Nice(value) => {
                if !(-20..=19).contains(value) {
                    return Err(io::Error::other("Допустимый nice от −20 до 19"));
                }
                each_thread(key, |tid| {
                    // SAFETY: Linux setpriority accepts a TID and a validated nice value.
                    check(unsafe { libc::setpriority(libc::PRIO_PROCESS, tid, *value) })
                })
            }
            Self::Affinity(cpus) => {
                if cpus.is_empty() || cpus.iter().any(|&v| v >= libc::CPU_SETSIZE as u32) {
                    return Err(io::Error::other("Выберите доступные ядра"));
                }
                // SAFETY: zero is a valid empty cpu_set_t, indices were checked above.
                let mut mask: libc::cpu_set_t = unsafe { std::mem::zeroed() };
                for &cpu in cpus {
                    unsafe { libc::CPU_SET(cpu as usize, &mut mask) };
                }
                each_thread(key, |tid| {
                    // SAFETY: mask is initialized and lives through the syscall.
                    check(unsafe { libc::sched_setaffinity(tid as i32, size_of_val(&mask), &mask) })
                })
            }
            other => {
                let signal = match other {
                    Self::Terminate => libc::SIGTERM,
                    Self::Kill => libc::SIGKILL,
                    Self::Suspend => libc::SIGSTOP,
                    Self::Resume => libc::SIGCONT,
                    _ => unreachable!(),
                };
                // SAFETY: fd is an open pidfd, info is null, flags are zero.
                let rc = unsafe {
                    libc::syscall(
                        libc::SYS_pidfd_send_signal,
                        fd.as_raw_fd(),
                        signal,
                        std::ptr::null::<libc::siginfo_t>(),
                        0,
                    )
                };
                check(rc as i32)
            }
        }
    }
}

fn check(result: i32) -> io::Result<()> {
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn pidfd(key: ProcessKey) -> io::Result<OwnedFd> {
    // SAFETY: pidfd_open returns a new file descriptor or -1 on failure.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, key.pid, 0) };
    check(fd as i32)?;
    // SAFETY: ownership of the new descriptor has not been transferred.
    let fd = unsafe { OwnedFd::from_raw_fd(fd as i32) };
    validate(key)?;
    Ok(fd)
}

fn each_thread(key: ProcessKey, mut set: impl FnMut(u32) -> io::Result<()>) -> io::Result<()> {
    // nice and affinity are per-thread on Linux. The kernel API only accepts
    // numeric TIDs here, so check both process lifetime and current membership.
    let base = format!("/proc/{}/task", key.pid);
    let mut count = 0;
    for entry in entries(&base) {
        let Some(tid) = entry
            .file_name()
            .to_str()
            .and_then(|v| v.parse::<u32>().ok())
        else {
            continue;
        };
        validate(key)?;
        if !entry.path().exists() {
            continue;
        }
        match set(tid) {
            Err(e) if e.raw_os_error() == Some(libc::ESRCH) => continue,
            result => result?,
        }
        count += 1;
    }
    if count == 0 {
        return Err(io::Error::other("Потоки недоступны"));
    }
    Ok(())
}

pub fn affinity(key: ProcessKey) -> io::Result<Vec<u32>> {
    validate(key)?;
    // SAFETY: the CPU set is correctly sized and initialized, CPU_ISSET
    // accesses only indices below CPU_SETSIZE.
    unsafe {
        let mut mask: libc::cpu_set_t = std::mem::zeroed();
        check(libc::sched_getaffinity(
            key.pid as i32,
            size_of_val(&mask),
            &mut mask,
        ))?;
        Ok((0..libc::CPU_SETSIZE as u32)
            .filter(|&cpu| libc::CPU_ISSET(cpu as usize, &mask))
            .collect())
    }
}

/// Return a stable child-first list, using only the captured snapshot.
pub fn subtree(tasks: &[Process], root: ProcessKey) -> Vec<ProcessKey> {
    let mut by_parent = HashMap::<u32, Vec<ProcessKey>>::new();
    if !tasks.iter().any(|p| p.key == root) {
        return Vec::new();
    }
    for p in tasks {
        by_parent.entry(p.parent).or_default().push(p.key);
    }
    let mut todo = vec![root];
    let mut seen = HashSet::new();
    let mut out = vec![];
    while let Some(k) = todo.pop() {
        if !seen.insert(k) {
            continue;
        }
        out.push(k);
        if let Some(keys) = by_parent.get(&k.pid) {
            todo.extend(keys.iter().copied().filter(|child| child.start >= k.start));
        }
    }
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protected_and_invalid_targets() {
        for pid in [0, 1, std::process::id(), u32::MAX] {
            assert!(Action::Resume.apply(ProcessKey { pid, start: 0 }).is_err());
        }
    }
    #[test]
    fn descendants_first_and_cycle_safe() {
        let p = |pid, parent, start| Process {
            key: ProcessKey { pid, start },
            parent,
            ..Default::default()
        };
        let tasks = [p(2, 4, 0), p(3, 2, 0), p(4, 3, 0), p(5, 1, 0)];
        let tree = subtree(&tasks, tasks[0].key);
        assert_eq!(tree.iter().map(|k| k.pid).collect::<Vec<_>>(), [4, 3, 2]);
        assert!(subtree(&tasks, ProcessKey { pid: 2, start: 5 }).is_empty());
    }
}
