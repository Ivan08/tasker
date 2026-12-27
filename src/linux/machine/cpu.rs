use super::sensors::temperature;
use super::{Cpu, Reader, System, Ticks};
use crate::linux::{entries, number, read_trim};
use std::collections::HashMap;
use std::path::PathBuf;
impl Ticks {
    pub(super) fn parse(line: &str) -> Option<(Option<u32>, Self)> {
        let mut words = line.split_ascii_whitespace();
        let name = words.next()?.strip_prefix("cpu")?;
        let id = if name.is_empty() {
            None
        } else {
            Some(name.parse().ok()?)
        };
        let mut fields = [0; 8];
        for (slot, word) in fields.iter_mut().zip(words) {
            *slot = word.parse().ok()?;
        }
        Some((id, Self(fields)))
    }
    pub(super) fn delta(self, previous: Option<Self>) -> (Cpu, u64) {
        let last = previous.unwrap_or(self);
        let d: [u64; 8] = std::array::from_fn(|i| self.0[i].saturating_sub(last.0[i]));
        let total: u64 = d.iter().sum();
        let unit = 100.0 / total.max(1) as f64;
        let usage = (total - d[3] - d[4]) as f64 * unit;
        let kernel = (d[2] + d[5] + d[6]) as f64 * unit;
        (
            Cpu {
                usage,
                kernel,
                ..Cpu::default()
            },
            total,
        )
    }
}

/// Keep the physical package/core IDs from coretemp. On hybrid CPUs these
/// IDs may be sparse and cannot be inferred from /proc/stat logical numbers.
pub(super) fn core_sensors() -> Vec<(u32, u32, PathBuf)> {
    let mut sensors = Vec::new();
    for hw in entries("/sys/class/hwmon") {
        let path = hw.path();
        if read_trim(path.join("name")) != "coretemp" {
            continue;
        }
        let package = read_trim(path.join("temp1_label"))
            .strip_prefix("Package id ")
            .and_then(|id| id.parse().ok())
            .unwrap_or_default();
        for entry in entries(&path) {
            let name = entry.file_name();
            let Some(sensor) = name
                .to_str()
                .and_then(|s| s.strip_suffix("_label"))
                .filter(|s| s.starts_with("temp"))
            else {
                continue;
            };
            if let Some(core) = read_trim(entry.path())
                .strip_prefix("Core ")
                .and_then(|id| id.parse().ok())
            {
                sensors.push((package, core, path.join(format!("{sensor}_input"))));
            }
        }
    }
    sensors
}

impl Reader {
    pub(super) fn cpu(&mut self, s: &mut System, stat: &str) -> u64 {
        let mut ticks = 0;
        let mut next = HashMap::with_capacity(self.ticks.len());
        for line in stat.lines().take_while(|line| line.starts_with("cpu")) {
            let Some((id, counters)) = Ticks::parse(line) else {
                continue;
            };
            let (mut cpu, elapsed) = counters.delta(self.ticks.get(&id).copied());
            next.insert(id, counters);
            if let Some(id) = id {
                cpu.id = id;
                cpu.kind = self
                    .topology
                    .core_kinds
                    .iter()
                    .find(|(ids, _)| ids.contains(&id))
                    .map(|&(_, kind)| kind)
                    .unwrap_or_default();
                cpu.mhz = number(format!(
                    "/sys/devices/system/cpu/cpu{id}/cpufreq/scaling_cur_freq"
                ))
                .unwrap_or_default() as f64
                    / 1000.;
                s.cores.push(cpu);
            } else {
                s.cpu = cpu;
                ticks = elapsed;
            }
        }
        self.ticks = next;
        s.cpu.mhz = s.cores.iter().map(|cpu| cpu.mhz).sum::<f64>()
            / s.cores.iter().filter(|cpu| cpu.mhz > 0.).count().max(1) as f64;

        ticks
    }

    pub(super) fn temperatures(&self, s: &mut System) {
        s.cpu_temp = self
            .topology
            .cpu_temp
            .iter()
            .filter_map(temperature)
            .reduce(f64::max);
        s.core_temps = self
            .core_sensors
            .iter()
            .filter_map(|(package, core, path)| Some((*package, *core, temperature(path)?)))
            .collect();
    }
}
