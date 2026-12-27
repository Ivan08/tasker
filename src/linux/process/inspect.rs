use super::{ProcessKey, stat, validate};
use crate::linux::{entries, read_trim};
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Read};
use std::path::Path;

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

    let status = status(&base);
    let threads = threads(&base);
    let files = files(&base);
    let modules = modules(&base);
    validate(key)?;
    Ok(Inspect {
        command,
        cwd,
        status,
        threads,
        files,
        modules,
    })
}

fn status(base: &Path) -> Vec<String> {
    read_trim(base.join("status"))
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
        .collect()
}

fn threads(base: &Path) -> Vec<String> {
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

    threads.into_iter().map(|row| row.1).collect()
}

fn files(base: &Path) -> Vec<String> {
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

    files.into_iter().map(|row| row.1).collect()
}

fn modules(base: &Path) -> Vec<String> {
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

    modules.into_iter().collect()
}
