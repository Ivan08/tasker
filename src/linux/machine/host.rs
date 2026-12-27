use super::{Host, Memory};
use crate::linux::{entries, number, read_trim};
use std::collections::HashSet;

fn processor() -> (String, usize) {
    let info = read_trim("/proc/cpuinfo");
    let mut cpu = String::new();
    let mut physical = HashSet::new();
    for block in info.split("\n\n") {
        let (mut socket, mut core) = ("0", "");
        for (k, v) in block.lines().filter_map(|s| s.split_once(':')) {
            match k.trim() {
                "model name" | "Hardware" if cpu.is_empty() => cpu = v.trim().to_owned(),
                "physical id" => socket = v.trim(),
                "core id" => core = v.trim(),
                _ => {}
            }
        }
        if !core.is_empty() {
            physical.insert((socket, core));
        }
    }

    (cpu, physical.len())
}

pub(super) fn host() -> Host {
    let (cpu, physical) = processor();
    let os = read_trim("/etc/os-release")
        .lines()
        .find_map(|s| s.strip_prefix("PRETTY_NAME="))
        .map(|s| s.trim_matches('"').to_owned())
        .unwrap_or_else(|| "Linux".to_owned());
    let mut model = read_trim("/sys/class/dmi/id/product_name");
    if model.is_empty() {
        model = read_trim("/proc/device-tree/model")
            .trim_end_matches('\0')
            .to_owned();
    }
    let max_mhz = entries("/sys/devices/system/cpu/cpufreq")
        .filter_map(|e| number(e.path().join("cpuinfo_max_freq")))
        .max()
        .unwrap_or_default()
        / 1000;
    Host {
        name: read_trim("/proc/sys/kernel/hostname"),
        kernel: read_trim("/proc/sys/kernel/osrelease"),
        os,
        model,
        cpu,
        physical,
        max_mhz,
        // SAFETY: sysconf takes a POSIX constant, no pointers.
        tick_hz: u64::try_from(unsafe { libc::sysconf(libc::_SC_CLK_TCK) })
            .unwrap_or(100)
            .max(1),
    }
}

pub(super) fn memory(input: &str) -> Memory {
    let mut m = Memory::default();
    let mut has_available = false;
    for line in input.lines() {
        let mut fields = line.split_ascii_whitespace();
        let (Some(k), Some(v)) = (
            fields.next(),
            fields.next().and_then(|n| n.parse::<u64>().ok()),
        ) else {
            continue;
        };
        let v = v.saturating_mul(1024);
        match k {
            "MemTotal:" => m.total = v,
            "MemAvailable:" => {
                m.available = v;
                has_available = true;
            }
            "MemFree:" => m.free = v,

            _ => extra(&mut m, k, v),
        }
    }
    if !has_available {
        m.available = m
            .free
            .saturating_add(m.cache)
            .saturating_add(m.buffers)
            .min(m.total);
    }
    m
}

fn extra(m: &mut Memory, key: &str, v: u64) {
    match key {
        "Cached:" | "SReclaimable:" => m.cache = m.cache.saturating_add(v),
        "Buffers:" => m.buffers = v,
        "Dirty:" => m.dirty = v,
        "SwapTotal:" => m.swap = v,
        "SwapFree:" => m.swap_free = v,
        "Shmem:" => m.shared = v,
        "Slab:" => m.slab = v,
        _ => {}
    }
}
