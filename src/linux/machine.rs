use super::{Gpu, Rates};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

mod cpu;
mod devices;
mod host;
mod reader;
mod sensors;
mod topology;

#[cfg(test)]
mod tests;

#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub enum Device {
    #[default]
    Cpu,
    Memory,
    Disk(String),
    Network(String),
    Gpu(String),
    Battery(String),
}

#[derive(Default)]
pub struct Host {
    pub name: String,
    pub os: String,
    pub kernel: String,
    pub model: String,
    pub cpu: String,
    pub physical: usize,
    pub max_mhz: u64,
    pub tick_hz: u64,
}

#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
pub enum CoreKind {
    #[default]
    Unknown,
    Performance,
    Efficiency,
}

impl CoreKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "",
            Self::Performance => "P",
            Self::Efficiency => "E",
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct Cpu {
    pub kind: CoreKind,
    pub usage: f64,
    pub kernel: f64,
    pub id: u32,
    pub mhz: f64,
}

#[derive(Debug, Default)]
pub struct Memory {
    pub total: u64,
    pub available: u64,
    pub free: u64,
    pub cache: u64,
    pub buffers: u64,
    pub dirty: u64,
    pub swap: u64,
    pub swap_free: u64,
    pub shared: u64,
    pub slab: u64,
}
impl Memory {
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.available)
    }
    pub fn percent(&self) -> f64 {
        self.used() as f64 * 100.0 / self.total.max(1) as f64
    }
}

#[derive(Default)]
pub struct Disk {
    pub name: String,
    pub model: String,
    pub capacity: u64,
    pub kind: &'static str,
    pub rates: Rates,
    pub busy: f64,
    pub bytes: [u64; 2],
    pub iops: Rates,
    pub temp: Option<f64>,
    pub queue: u64,
    pub latency_ms: f64,
    pub physical: bool,
}

#[derive(Default)]
pub struct Nic {
    pub name: String,
    pub rates: Rates,
    pub bytes: [u64; 2],
    pub packets: [u64; 2],
    pub errors: [u64; 2],
    pub dropped: [u64; 2],
    pub speed: Option<u64>,
    pub up: bool,
    pub wireless: bool,
    pub mac: String,
    pub addresses: Vec<String>,
    pub physical: bool,
}

#[derive(Clone)]
pub struct Battery {
    pub name: String,
    pub model: String,
    pub status: String,
    pub percent: u64,
    pub cycles: Option<u64>,
    pub watts: Option<f64>,
    pub health: Option<f64>,
    pub wh: Option<f64>,
    pub full_wh: Option<f64>,
}

#[derive(Default)]
pub struct System {
    pub host: Arc<Host>,
    pub uptime: u64,
    pub load: [f64; 3],
    pub processes: usize,
    pub threads: u64,
    pub cpu: Cpu,
    pub cores: Vec<Cpu>,
    pub cpu_temp: Option<f64>,
    pub core_temps: Vec<(u32, u32, f64)>,
    pub cpu_power: Option<f64>,
    pub memory: Memory,
    pub disks: Vec<Disk>,
    pub net: Vec<Nic>,
    pub gpus: Vec<Gpu>,
    pub batteries: Vec<Battery>,
}

impl System {
    pub fn disk_rates(&self) -> Rates {
        let physical = self.disks.iter().any(|d| d.physical);
        let mut r = Rates::default();
        for d in self.disks.iter().filter(|d| !physical || d.physical) {
            r += d.rates;
        }
        r
    }
    pub fn net_rates(&self) -> Rates {
        let physical = self.net.iter().any(|n| n.physical && n.up);
        let mut r = Rates::default();
        for n in self
            .net
            .iter()
            .filter(|n| n.name != "lo" && (!physical || n.physical))
        {
            r += n.rates;
        }
        r
    }
    pub fn devices(&self) -> Vec<Device> {
        let mut out = vec![Device::Cpu, Device::Memory];
        out.extend(self.gpus.iter().map(|d| Device::Gpu(d.name.clone())));
        out.extend(self.disks.iter().map(|d| Device::Disk(d.name.clone())));
        out.extend(
            self.net
                .iter()
                .filter(|n| n.name != "lo" && (n.physical || n.up))
                .map(|n| Device::Network(n.name.clone())),
        );
        out.extend(
            self.batteries
                .iter()
                .map(|d| Device::Battery(d.name.clone())),
        );
        out.extend(
            self.net
                .iter()
                .filter(|n| n.name == "lo" || (!n.physical && !n.up))
                .map(|n| Device::Network(n.name.clone())),
        );
        out
    }
}

// user/nice include guest/guest_nice, so only account for the first 8 fields.
#[derive(Default, Debug, Clone, Copy)]
struct Ticks([u64; 8]);

#[derive(Default)]
struct Topology {
    disks: HashMap<String, DiskInfo>,
    interfaces: HashMap<String, InterfaceInfo>,
    cpu_temp: Vec<PathBuf>,
    core_kinds: Vec<(std::ops::RangeInclusive<u32>, CoreKind)>,
    battery: Vec<PathBuf>,
    rapl: Vec<PathBuf>,
    addresses: HashMap<String, Vec<String>>,
}

#[derive(Default)]
struct InterfaceInfo {
    mac: String,
    wireless: bool,
    physical: bool,
    speed: Option<u64>,
    up: bool,
}

#[derive(PartialEq, Eq)]
struct DiskInfo {
    model: String,
    capacity: u64,
    kind: &'static str,
    physical: bool,
    sensor: Option<PathBuf>,
}

#[derive(Default)]
pub(super) struct Reader {
    host: Option<Arc<Host>>,
    last: Option<Instant>,
    topology: Topology,
    discovered: Option<Instant>,
    ticks: HashMap<Option<u32>, Ticks>,
    disk: HashMap<String, [u64; 11]>,
    network: HashMap<String, [u64; 2]>,
    energy: HashMap<PathBuf, u64>,
    slow_at: Option<Instant>,
    battery_due: bool,
    temperatures_due: bool,
    batteries: Vec<Battery>,
    disk_temps: HashMap<String, f64>,
    core_sensors: Vec<(u32, u32, PathBuf)>,
}
