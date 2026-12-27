use super::Gpu;
use super::{Rates, entries, number, rate, read_trim};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;
use std::{fs, io, sync::Arc};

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

fn host() -> Host {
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
        physical: physical.len(),
        max_mhz,
        // SAFETY: sysconf takes a POSIX constant, no pointers.
        tick_hz: u64::try_from(unsafe { libc::sysconf(libc::_SC_CLK_TCK) })
            .unwrap_or(100)
            .max(1),
    }
}

fn memory(input: &str) -> Memory {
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
    if !has_available {
        m.available = m
            .free
            .saturating_add(m.cache)
            .saturating_add(m.buffers)
            .min(m.total);
    }
    m
}

// user/nice include guest/guest_nice, so only account for the first 8 fields.
#[derive(Default, Debug, Clone, Copy)]
struct Ticks([u64; 8]);

impl Ticks {
    fn parse(line: &str) -> Option<(Option<u32>, Self)> {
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
    fn delta(self, previous: Option<Self>) -> (Cpu, u64) {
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

impl InterfaceInfo {
    fn read(path: &Path, up: bool) -> Self {
        Self {
            mac: read_trim(path.join("address")),
            wireless: path.join("wireless").is_dir(),
            physical: path.join("device").exists(),
            speed: number(path.join("speed")).filter(|v| *v > 0 && *v < u32::MAX as u64),
            up,
        }
    }
}

#[derive(PartialEq, Eq)]
struct DiskInfo {
    model: String,
    capacity: u64,
    kind: &'static str,
    physical: bool,
    sensor: Option<PathBuf>,
}

fn temperature(path: impl AsRef<Path>) -> Option<f64> {
    let t = number(path)? as f64 / 1000.0;
    (t > 0. && t < 200.).then_some(t)
}

// PMU CPU lists identify the actual logical CPUs of a hybrid x86 part.
// Do not infer the type from MHz, CPU numbering, or SMT availability.
fn core_ranges(
    text: &str,
    kind: CoreKind,
) -> impl Iterator<Item = (std::ops::RangeInclusive<u32>, CoreKind)> {
    text.trim().split(',').filter_map(move |s| {
        let (a, b) = s.split_once('-').unwrap_or((s, s));
        let (a, b) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
        (a <= b).then_some((a..=b, kind))
    })
}

impl Topology {
    fn discover() -> Self {
        let mut t = Self::default();
        for (dir, kind) in [
            ("cpu_core", CoreKind::Performance),
            ("cpu_atom", CoreKind::Efficiency),
        ] {
            let ids = read_trim(format!("/sys/bus/event_source/devices/{dir}/cpus"));
            t.core_kinds.extend(core_ranges(&ids, kind));
        }
        let mut disk_temps = HashMap::new();
        for hw in entries("/sys/class/hwmon") {
            let path = hw.path();
            match read_trim(path.join("name")).as_str() {
                "coretemp" | "k10temp" | "zenpower" | "cpu_thermal" | "cpu_thermal_zone" => {
                    t.cpu_temp.push(path.join("temp1_input"));
                }
                "nvme" | "drivetemp" => {
                    if let Ok(dev) = path.join("device").canonicalize() {
                        disk_temps.insert(dev, path.join("temp1_input"));
                    }
                }
                _ => {}
            }
        }
        if t.cpu_temp.is_empty() {
            for zone in entries("/sys/class/thermal") {
                if read_trim(zone.path().join("type"))
                    .to_lowercase()
                    .contains("cpu")
                    || read_trim(zone.path().join("type")) == "x86_pkg_temp"
                {
                    t.cpu_temp.push(zone.path().join("temp"));
                }
            }
        }
        for item in entries("/sys/class/powercap") {
            if item
                .file_name()
                .to_string_lossy()
                .starts_with("intel-rapl:")
                && read_trim(item.path().join("name")).starts_with("package-")
            {
                t.rapl.push(item.path());
            }
        }
        for dev in entries("/sys/block") {
            let name = dev.file_name().to_string_lossy().into_owned();
            let path = dev.path();
            if ["loop", "ram", "zram", "fd", "sr"]
                .iter()
                .any(|p| name.starts_with(p))
            {
                continue;
            }
            let capacity = number(path.join("size")).unwrap_or(0).saturating_mul(512);
            if capacity == 0 {
                continue;
            }
            let mut model = read_trim(path.join("device/model"));
            if model.is_empty() {
                model = read_trim(path.join("dm/name"));
            }
            let kind = if name.starts_with("nvme") {
                "NVMe"
            } else if name.starts_with("dm-") {
                "DM"
            } else if name.starts_with("md") {
                "RAID"
            } else if number(path.join("queue/rotational")) == Some(1) {
                "HDD"
            } else {
                "SSD"
            };
            let physical = entries(path.join("slaves")).next().is_none();
            let sensor = path
                .join("device")
                .canonicalize()
                .ok()
                .and_then(|dev| dev.ancestors().find_map(|key| disk_temps.get(key).cloned()));
            t.disks.insert(
                name,
                DiskInfo {
                    model,
                    capacity,
                    kind,
                    physical,
                    sensor,
                },
            );
        }
        for item in entries("/sys/class/power_supply") {
            if read_trim(item.path().join("type")) == "Battery" {
                t.battery.push(item.path());
            }
        }
        t.battery.sort();
        t.addresses = addresses();
        t
    }
}

// getifaddrs is supplied by the statically linked Rust musl target and uses
// NETLINK_ROUTE. Nothing is executed and no resolver queries are performed.
fn addresses() -> HashMap<String, Vec<String>> {
    let mut result = HashMap::<String, Vec<String>>::new();
    let mut first = std::ptr::null_mut();
    // SAFETY: getifaddrs initializes a linked list until freeifaddrs, each
    // sockaddr is cast only after checking its address family.
    unsafe {
        if libc::getifaddrs(&mut first) != 0 {
            return result;
        }
        let mut node = first;
        while let Some(item) = node.as_ref() {
            node = item.ifa_next;
            if item.ifa_name.is_null() || item.ifa_addr.is_null() {
                continue;
            }
            let name = std::ffi::CStr::from_ptr(item.ifa_name).to_string_lossy();
            let addr = match (*item.ifa_addr).sa_family as i32 {
                libc::AF_INET => {
                    let ip = (*item.ifa_addr.cast::<libc::sockaddr_in>()).sin_addr.s_addr;
                    std::net::Ipv4Addr::from(ip.to_ne_bytes()).to_string()
                }
                libc::AF_INET6 => {
                    let ip = (*item.ifa_addr.cast::<libc::sockaddr_in6>())
                        .sin6_addr
                        .s6_addr;
                    std::net::Ipv6Addr::from(ip).to_string()
                }
                _ => continue,
            };
            result.entry(name.into_owned()).or_default().push(addr);
        }
        libc::freeifaddrs(first);
    }
    result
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

/// Keep the physical package/core IDs from coretemp. On hybrid CPUs these
/// IDs may be sparse and cannot be inferred from /proc/stat logical numbers.
fn core_sensors() -> Vec<(u32, u32, PathBuf)> {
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
    // A sysfs read can block for hundreds of milliseconds on an embedded
    // controller. In the GUI, refresh existing caches between samples.
    pub fn refresh_slow_sensors(&mut self) {
        if std::mem::take(&mut self.battery_due) {
            self.batteries = self
                .topology
                .battery
                .iter()
                .filter_map(|path| battery(path))
                .collect();
        }
        if std::mem::take(&mut self.temperatures_due) {
            self.disk_temps = self
                .topology
                .disks
                .iter()
                .filter_map(|(name, info)| {
                    let t = info.sensor.as_ref().and_then(temperature)?;
                    Some((name.clone(), t))
                })
                .collect();
        }
    }

    pub fn read(
        &mut self,
        now: Instant,
        sensors: bool,
        defer_slow: bool,
    ) -> io::Result<(System, u64)> {
        let dt = self
            .last
            .map_or(0.0, |old| now.duration_since(old).as_secs_f64());
        let stat = fs::read_to_string("/proc/stat")?;
        let memory = memory(&fs::read_to_string("/proc/meminfo")?);
        let mut immediate = !defer_slow;
        if self
            .discovered
            .is_none_or(|old| now.duration_since(old).as_secs() >= 10)
        {
            let topology = Topology::discover();
            // The first sample and a hotplug should expose the current devices
            // immediately. Never assign cached values to a replacement.
            immediate |= self.discovered.is_none() || topology.battery != self.topology.battery;
            if topology.disks != self.topology.disks {
                self.slow_at = None;
                self.disk_temps.clear();
            }
            self.topology = topology;
            self.core_sensors = core_sensors();
            self.battery_due = true;
            self.discovered = Some(now);
        }
        // Disk temperatures can wake a device. Only poll on the relevant page.
        if sensors
            && self
                .slow_at
                .is_none_or(|old| now.duration_since(old).as_secs() >= 10)
        {
            immediate |= self.slow_at.is_none();
            self.temperatures_due = true;
            self.slow_at = Some(now);
        }
        if immediate {
            self.refresh_slow_sensors();
        }
        let mut s = System {
            host: self.host.get_or_insert_with(|| Arc::new(host())).clone(),
            uptime: read_trim("/proc/uptime")
                .split('.')
                .next()
                .and_then(|word| word.parse().ok())
                .unwrap_or_default(),
            memory,
            ..System::default()
        };
        let load = read_trim("/proc/loadavg");
        let mut words = load.split_ascii_whitespace();
        for (slot, word) in s.load.iter_mut().zip(&mut words) {
            *slot = word.parse().unwrap_or_default();
        }
        s.threads = words
            .next()
            .and_then(|s| s.split_once('/'))
            .and_then(|(_, total)| total.parse().ok())
            .unwrap_or_default();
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
        for path in &self.topology.rapl {
            let Some(uj) = number(path.join("energy_uj")) else {
                continue;
            };
            if let Some(old) = self.energy.insert(path.clone(), uj)
                && dt > 0.
            {
                let delta = if old > uj {
                    number(path.join("max_energy_range_uj"))
                        .unwrap_or(old)
                        .saturating_sub(old)
                        + uj
                } else {
                    uj - old
                };
                *s.cpu_power.get_or_insert(0.) += delta as f64 / dt / 1e6;
            }
        }
        let diskstats = read_trim("/proc/diskstats");
        s.disks = self.disks(&diskstats, dt);
        let net = read_trim("/proc/net/dev");
        s.net = self.network(&net, dt);
        s.batteries = self.batteries.clone();
        self.last = Some(now);
        Ok((s, ticks))
    }

    fn disks(&mut self, stats: &str, dt: f64) -> Vec<Disk> {
        let mut out = Vec::new();
        let mut next = HashMap::new();
        for line in stats.lines() {
            let mut fields = line.split_ascii_whitespace();
            let Some(name) = fields.nth(2) else { continue };
            let Some(info) = self.topology.disks.get(name) else {
                continue;
            };
            let Some(v) = parse_counters::<11>(fields) else {
                continue;
            };
            let old = self.disk.get(name).unwrap_or(&v);
            let sectors = Rates::between([v[2], v[6]], [old[2], old[6]], dt);
            let rates = Rates {
                input: sectors.input * 512.,
                output: sectors.output * 512.,
            };
            let iops = Rates::between([v[0], v[4]], [old[0], old[4]], dt);
            let latency_ms = if iops.total() > 0. {
                (rate(v[3], old[3], dt) + rate(v[7], old[7], dt)) / iops.total()
            } else {
                0.
            };
            out.push(Disk {
                name: name.into(),
                model: info.model.clone(),
                capacity: info.capacity,
                kind: info.kind,
                rates,
                iops,
                latency_ms,
                temp: self.disk_temps.get(name).copied(),
                busy: (rate(v[9], old[9], dt) / 10.).min(100.),
                bytes: [v[2].saturating_mul(512), v[6].saturating_mul(512)],
                queue: v[8],
                physical: info.physical,
            });
            next.insert(name.to_owned(), v);
        }
        self.disk = next;
        out.sort_unstable_by(|a, b| b.physical.cmp(&a.physical).then(a.name.cmp(&b.name)));
        out
    }

    fn network(&mut self, stats: &str, dt: f64) -> Vec<Nic> {
        let mut out = Vec::new();
        let mut next = HashMap::new();
        for line in stats.lines() {
            let Some((name, data)) = line.rsplit_once(':') else {
                continue;
            };
            let name = name.trim();
            let Some(v) = parse_counters::<16>(data.split_ascii_whitespace()) else {
                continue;
            };
            let base = Path::new("/sys/class/net").join(name);
            let up = number(base.join("carrier")) == Some(1);
            // Refresh link metadata with the topology and on carrier changes.
            // Byte/packet counters and the link state remain live on every tick.
            let info = self
                .topology
                .interfaces
                .entry(name.into())
                .or_insert_with(|| InterfaceInfo::read(&base, up));
            if up != info.up {
                *info = InterfaceInfo::read(&base, up);
            }
            let bytes = [v[0], v[8]];
            let rates = Rates::between(bytes, *self.network.get(name).unwrap_or(&bytes), dt);
            out.push(Nic {
                name: name.into(),
                rates,
                bytes,
                packets: [v[1], v[9]],
                errors: [v[2], v[10]],
                dropped: [v[3], v[11]],
                speed: info.speed,
                up,
                wireless: info.wireless,
                mac: info.mac.clone(),
                physical: info.physical,
                addresses: self
                    .topology
                    .addresses
                    .get(name)
                    .cloned()
                    .unwrap_or_default(),
            });
            next.insert(name.to_owned(), bytes);
        }
        self.network = next;
        out.sort_unstable_by(|a, b| {
            b.up.cmp(&a.up)
                .then(b.physical.cmp(&a.physical))
                .then(a.name.cmp(&b.name))
        });
        out
    }
}

fn parse_counters<'a, const N: usize>(
    mut fields: impl Iterator<Item = &'a str>,
) -> Option<[u64; N]> {
    let mut result = [0; N];
    for slot in &mut result {
        *slot = fields.next()?.parse().ok()?;
    }
    Some(result)
}

fn basename(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn battery(path: &Path) -> Option<Battery> {
    let get = |field: &str| number(path.join(field)).map(|n| n as f64 / 1e6);
    let volts = get("voltage_now");
    let design = get("voltage_min_design").or(volts);
    let energy = |key: &str| {
        get(&format!("energy_{key}")).or_else(|| Some(get(&format!("charge_{key}"))? * design?))
    };
    let full_wh = energy("full");
    let health = full_wh
        .zip(energy("full_design"))
        .filter(|(_, des)| *des > 0.)
        .map(|(full, des)| full / des * 100.);
    let watts = get("power_now").or_else(|| Some(get("current_now")? * volts?));
    Some(Battery {
        name: basename(path),
        model: format!(
            "{} {}",
            read_trim(path.join("manufacturer")),
            read_trim(path.join("model_name"))
        )
        .trim()
        .to_owned(),
        status: read_trim(path.join("status")),
        percent: number(path.join("capacity"))?.min(100),
        cycles: number(path.join("cycle_count")),
        watts,
        health,
        full_wh,
        wh: energy("now"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn live_sensor_cache_refreshes_after_delivery_and_only_when_due() {
        let start = Instant::now();
        // Empty fixture topology, with a reading left in the previous cache.
        let mut reader = Reader {
            discovered: Some(start),
            slow_at: Some(start - std::time::Duration::from_secs(10)),
            disk_temps: HashMap::from([("disk".into(), 42.)]),
            ..Reader::default()
        };
        reader.read(start, true, true).unwrap();
        assert_eq!(reader.disk_temps.get("disk"), Some(&42.));
        assert!(reader.temperatures_due);
        reader.refresh_slow_sensors();
        assert!(!reader.temperatures_due && reader.disk_temps.is_empty());
        reader
            .read(start + std::time::Duration::from_secs(1), true, true)
            .unwrap();
        assert!(!reader.temperatures_due);

        // A synchronous caller still gets the new cache in the same sample.
        reader.disk_temps.insert("disk".into(), 42.);
        reader.slow_at = Some(start - std::time::Duration::from_secs(10));
        reader
            .read(start + std::time::Duration::from_secs(2), true, false)
            .unwrap();
        assert!(reader.disk_temps.is_empty() && !reader.temperatures_due);
    }

    #[test]
    fn hybrid_cpu_ranges_preserve_sparse_ids() {
        let ranges: Vec<_> = core_ranges("0-3,6,9-10,15-11,x,99\n", CoreKind::Efficiency)
            .map(|(r, kind)| {
                assert_eq!(kind, CoreKind::Efficiency);
                r
            })
            .collect();
        assert_eq!(ranges, [0..=3, 6..=6, 9..=10, 99..=99]);
        assert_eq!(core_ranges("", CoreKind::Performance).count(), 0);
    }
    #[test]
    fn cpu_excludes_guest_and_counts_idle_iowait() {
        let (id, ticks) = Ticks::parse("cpu12 20 2 12 50 10 1 4 1 15 1").unwrap();
        assert_eq!(id, Some(12));
        let (cpu, total) = ticks.delta(Some(Ticks::default()));
        assert_eq!(total, 100);
        assert_eq!(cpu.usage, 40.);
        assert_eq!(cpu.kernel, 17.);
        assert_eq!(ticks.delta(None).0.usage, 0.);
    }
    #[test]
    fn mem_available_is_not_free() {
        let data = memory(
            "MemTotal: 1000 kB\nMemFree: 50 kB\nMemAvailable: 600 kB\nCached: 400 kB\nSReclaimable: 20 kB",
        );
        assert_eq!(data.used(), 400 * 1024);
        assert_eq!(data.percent(), 40.);
        assert_eq!(data.cache, 420 * 1024);
        assert_eq!(
            memory("MemTotal: 1000 kB\nMemFree: 20 kB\nBuffers: 80 kB").used(),
            900 * 1024
        );
    }
    #[test]
    fn disk_uses_sectors_and_ignores_partitions() {
        let mut reader = Reader::default();
        reader.topology.disks.insert(
            "sda".into(),
            DiskInfo {
                model: String::new(),
                capacity: 0,
                kind: "HDD",
                physical: true,
                sensor: None,
            },
        );
        let old = reader.disks("8 0 sda 10 0 40 3 10 0 80 10 0 100 0", 2.);
        assert_eq!(old[0].rates.input, 0.);
        let disks = reader.disks(
            "8 0 sda 14 0 50 8 12 0 100 11 2 600 0\n8 1 sda1 14 0 50 8 12 0 100 11 2 600 0",
            2.,
        );
        assert_eq!(disks.len(), 1);
        assert_eq!(disks[0].rates.output, 5120.);
        assert_eq!(disks[0].busy, 25.);
        assert_eq!(disks[0].latency_ms, 1.);
    }
    #[test]
    fn rates_reset_and_net_excludes_loopback_and_vpn() {
        let mut r = Reader::default();
        r.network("eth9: 100 0 0 0 0 0 0 0 150 1 0 0 0 0 0 0", 1.);
        let mut net = r.network("eth9: 20 0 0 0 0 0 0 0 250 1 0 0 0 0 0 0", 2.);
        net[0].physical = true;
        net[0].up = true;
        net.push(Nic {
            name: "tun0".into(),
            rates: Rates {
                input: 300.,
                output: 200.,
            },
            ..Nic::default()
        });
        let system = System {
            net,
            ..System::default()
        };
        assert_eq!(system.net_rates().total(), 50.);
    }
}
