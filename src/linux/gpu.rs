//! Cheap counters are sampled for the overview. Per-client accounting is
//! enabled only when the corresponding columns or GPU page are visible.
use super::{Process, nvidia};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

mod discover;
mod sensors;
mod sysfs;
#[cfg(test)]
mod tests;

#[derive(Default, Debug, Clone, Copy)]
pub struct GpuUsage {
    pub busy: Option<f64>,
    /// Owned device allocations, or shared system memory for integrated GPUs.
    pub memory: Option<u64>,
}

#[derive(Default, Debug, Clone)]
pub struct Gpu {
    pub name: String,
    pub pci: String,
    pub model: String,
    pub driver: String,
    pub version: String,
    pub sleeping: bool,
    pub outside_rc6: bool,
    pub busy: Option<f64>,
    pub mem_busy: Option<f64>,
    pub vram: Option<u64>,
    pub vram_used: Option<u64>,
    pub vram_reserved: Option<u64>,
    pub temp: Option<f64>,
    pub memory_temp: Option<f64>,
    pub mhz: Option<u64>,
    pub memory_mhz: Option<u64>,
    pub watts: Option<f64>,
    pub power_cap: Option<f64>,
    pub fan_rpm: Option<u64>,
    pub pstate: Option<u32>,
    pub pcie: Option<String>,
    pub pcie_max: Option<String>,
    pub voltage: Option<f64>,
    pub hotspot: Option<f64>,
    pub engines: Vec<(String, f64)>,
    pub clients: BTreeMap<u32, GpuUsage>,
}

impl Gpu {
    /// Dedicated NVIDIA engines can be active while graphics/compute is idle.
    /// Use the busiest engine for the overview, keeping the individual counters.
    pub fn activity(&self) -> Option<f64> {
        if self.driver == "nvidia" {
            self.busy
                .into_iter()
                .chain(self.engines.iter().map(|(_, v)| *v))
                .reduce(f64::max)
        } else {
            self.busy
        }
    }

    pub fn memory_percent(&self) -> Option<f64> {
        Some(100. * self.vram_used? as f64 / self.vram.filter(|n| *n > 0)? as f64)
    }
    /// Highest engine load among the DRM clients visible to this user.
    /// This is distinct from device-wide time outside the RC6 sleep state.
    pub fn drm_peak(&self) -> Option<f64> {
        (self.driver != "nvidia")
            .then(|| self.engines.iter().map(|(_, v)| *v).reduce(f64::max))
            .flatten()
    }
    pub fn vendor(&self) -> &str {
        match self.driver.as_str() {
            "nvidia" | "nouveau" => "NVIDIA",
            "amdgpu" | "radeon" => "AMD",
            "xe" | "i915" => "Intel",
            _ => &self.driver,
        }
    }
}

pub(super) fn assign(gpus: &[Gpu], processes: &mut [Process]) {
    for gpu in gpus {
        for (&pid, info) in &gpu.clients {
            if let Ok(i) = processes.binary_search_by_key(&pid, |p| p.key.pid) {
                let usage = &mut processes[i].usage;
                if let Some(b) = info.busy {
                    usage.gpu = Some(b.max(usage.gpu.unwrap_or_default()));
                }
                if let Some(n) = info.memory {
                    usage.gpu_memory = Some(usage.gpu_memory.unwrap_or_default().saturating_add(n));
                }
            }
        }
    }
}

pub(super) use discover::Reader;

struct Card {
    base: PathBuf,
    info: Gpu,
    hwmon: Option<PathBuf>,
    rc6: Option<(Instant, u64)>,
    nv: Option<nvidia::Monitor>,
    minor: Option<u32>,
    retry: Option<Instant>,
    last_link: Option<Instant>,
}
