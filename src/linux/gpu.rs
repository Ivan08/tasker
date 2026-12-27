//! Cheap counters are sampled for the overview. Per-client accounting is
//! enabled only when the corresponding columns or GPU page are visible.
use super::{Process, entries, number, nvidia, read_trim};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::Instant;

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

#[derive(Default)]
pub(super) struct Reader {
    cards: Vec<Card>,
    discovered: Option<Instant>,
}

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

fn base_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn pci_description(vendor: &str, device: &str) -> Option<String> {
    // Optional local text database. Some minimal distributions omit it.
    let f = [
        "/usr/share/hwdata/pci.ids",
        "/usr/share/misc/pci.ids",
        "/usr/share/pci.ids",
    ]
    .iter()
    .find_map(|path| fs::File::open(path).ok())?;
    let mut line = String::new();
    let mut buf = BufReader::new(f);
    let mut matched = false;
    loop {
        line.clear();
        if buf.read_line(&mut line).ok()? == 0 {
            return None;
        }
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        if !line.starts_with('\t') {
            if matched {
                return None;
            }
            matched = line.split_ascii_whitespace().next() == Some(vendor);
        } else if matched
            && !line.starts_with("\t\t")
            && let Some(model) = line[1..].strip_prefix(device)
        {
            return Some(model.trim().to_owned());
        }
    }
}

impl Reader {
    fn discover(&mut self) {
        let mut found = Vec::new();
        for e in entries("/sys/class/drm") {
            let name = base_name(&e.path());
            if !name
                .strip_prefix("card")
                .is_some_and(|s| s.parse::<u32>().is_ok())
            {
                continue;
            }
            if let Ok(base) = e.path().join("device").canonicalize() {
                found.push((name, base));
            }
        }
        // Compute-only NVIDIA devices may exist without a DRM node.
        for e in entries("/proc/driver/nvidia/gpus") {
            let pci = base_name(&e.path());
            if found.iter().any(|(_, p)| p.ends_with(&pci)) {
                continue;
            }
            let base = Path::new("/sys/bus/pci/devices").join(&pci);
            if let Ok(p) = base.canonicalize() {
                found.push((format!("GPU {pci}"), p));
            }
        }
        found.sort();
        let mut old = std::mem::take(&mut self.cards);
        for (name, base) in found {
            let driver = fs::read_link(base.join("driver"))
                .map(|p| base_name(&p))
                .unwrap_or_default();
            if let Some(i) = old
                .iter()
                .position(|c| c.base == base && c.info.name == name && c.info.driver == driver)
            {
                self.cards.push(old.swap_remove(i));
                continue;
            }
            let pci = base_name(&base);
            let mut info = Gpu {
                name,
                pci,
                driver,
                model: read_trim(base.join("product_name")),
                ..Default::default()
            };
            let mut minor = None;
            if info.driver == "nvidia" {
                let path = Path::new("/proc/driver/nvidia/gpus").join(&info.pci);
                for line in read_trim(path.join("information")).lines() {
                    if let Some(v) = line.strip_prefix("Model:") {
                        info.model = v.trim().to_owned();
                    }
                    if let Some(v) = line.strip_prefix("Device Minor:") {
                        minor = v.trim().parse().ok();
                    }
                }
                info.version = read_trim("/sys/module/nvidia/version");
            }
            if info.model.is_empty() {
                let id = read_trim(base.join("device"));
                let vendor = read_trim(base.join("vendor"));
                let description = vendor
                    .strip_prefix("0x")
                    .zip(id.strip_prefix("0x"))
                    .and_then(|(v, d)| pci_description(v, d))
                    .unwrap_or(id);
                info.model = format!("{} {}", info.vendor(), description)
                    .trim()
                    .to_owned();
            }
            let hwmon = entries(base.join("hwmon")).next().map(|e| e.path());
            self.cards.push(Card {
                base,
                info,
                hwmon,
                minor,
                nv: None,
                retry: None,
                last_link: None,
                rc6: None,
            });
        }
    }

    pub fn read(&mut self, now: Instant, detail: bool) -> Vec<Gpu> {
        if self
            .discovered
            .is_none_or(|t| now.saturating_duration_since(t).as_secs() >= 10)
        {
            self.discover();
            self.discovered = Some(now);
        }
        self.cards.iter_mut().map(|c| c.read(now, detail)).collect()
    }
}

fn link(base: &Path, prefix: &str) -> Option<String> {
    let width = number(base.join(format!("{prefix}_link_width")))?;
    let value = read_trim(base.join(format!("{prefix}_link_speed")));
    let speed = value.split_ascii_whitespace().next()?.parse::<f32>().ok()?;
    (width > 0 && width <= 64 && speed > 0.).then(|| format!("{speed} GT/s ×{width}"))
}

impl Card {
    fn read(&mut self, now: Instant, detail: bool) -> Gpu {
        let mut g = self.info.clone();
        let base = &self.base;
        g.sleeping = matches!(
            read_trim(base.join("power/runtime_status")).as_str(),
            "suspended" | "suspending"
        );
        if g.sleeping {
            self.rc6 = None;
            self.nv = None;
            self.last_link = None;
            g.pcie = None;
            g.pcie_max = None;
            return g;
        }
        if detail && !matches!(g.driver.as_str(), "i915" | "simpledrm") {
            if self
                .last_link
                .is_none_or(|t| now.saturating_duration_since(t).as_secs() >= 4)
            {
                self.info.pcie = link(base, "current");
                self.info.pcie_max = link(base, "max");
                self.last_link = Some(now);
            }
            g.pcie.clone_from(&self.info.pcie);
            g.pcie_max.clone_from(&self.info.pcie_max);
        }
        if let Some(minor) = self.minor {
            if self.nv.is_none()
                && self
                    .retry
                    .is_none_or(|t| now.saturating_duration_since(t).as_secs() >= 30)
            {
                self.nv = nvidia::Monitor::new(&g, minor);
                self.retry = self.nv.is_none().then_some(now);
            }
            if let Some(nv) = &self.nv {
                nv.sample(&mut g, detail);
                return g;
            }
        }
        g.busy = number(base.join("gpu_busy_percent"))
            .filter(|v| *v <= 100)
            .map(|v| v as f64);
        g.mem_busy = number(base.join("mem_busy_percent"))
            .filter(|v| *v <= 100)
            .map(|v| v as f64);
        if matches!(g.driver.as_str(), "i915" | "xe") {
            let drm = Path::new("/sys/class/drm").join(&g.name);
            g.mhz = number(drm.join("gt/gt0/rps_act_freq_mhz"))
                .or_else(|| number(drm.join("gt_act_freq_mhz")))
                .or_else(|| number(base.join("tile0/gt0/freq0/act_freq")));
            // Time outside deep idle is an upper bound, not engine utilisation.
            if g.busy.is_none()
                && let Some(ms) = number(drm.join("gt/gt0/rc6_residency_ms"))
            {
                g.outside_rc6 = true;
                if let Some((at, old)) = self.rc6.replace((now, ms))
                    && ms >= old
                    && now > at
                {
                    g.busy = Some(
                        (100. - (ms - old) as f64 / now.duration_since(at).as_secs_f64() / 10.)
                            .clamp(0., 100.),
                    );
                }
            }
        }
        g.vram = number(base.join("mem_info_vram_total"));
        g.vram_used = number(base.join("mem_info_vram_used"));
        if let Some(hw) = &self.hwmon {
            let get = |key: &str| number(hw.join(key));
            g.temp = get("temp1_input")
                .map(|v| v as f64 / 1000.)
                .filter(|v| *v > 0. && *v < 200.);
            g.watts = get("power1_average")
                .or_else(|| get("power1_input"))
                .map(|p| p as f64 / 1e6);
            g.power_cap = get("power1_cap").map(|v| v as f64 / 1e6);
            g.fan_rpm = get("fan1_input");
            if g.mhz.is_none() {
                g.mhz = get("freq1_input").map(|v| v / 1_000_000);
            }
            g.memory_mhz = get("freq2_input").map(|v| v / 1_000_000);
            if read_trim(hw.join("temp2_label")).eq_ignore_ascii_case("junction") {
                g.hotspot = get("temp2_input")
                    .map(|v| v as f64 / 1000.)
                    .filter(|v| *v > 0. && *v < 200.);
            }
            if read_trim(hw.join("in0_label")).eq_ignore_ascii_case("vddgfx") {
                g.voltage = get("in0_input")
                    .map(|n| n as f64 / 1000.)
                    .filter(|n| *n > 0. && *n < 5.);
            }
            if read_trim(hw.join("temp3_label")).eq_ignore_ascii_case("mem") {
                g.memory_temp = get("temp3_input")
                    .map(|v| v as f64 / 1000.)
                    .filter(|v| *v > 0. && *v < 200.);
            }
        }
        g
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn amdgpu_sysfs_and_suspension() {
        // A private miniature sysfs with no dependency on the host's hardware.
        let base = std::env::temp_dir().join(format!(
            "tasker-gpu-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&base).unwrap();
        struct Temp(PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _dir = Temp(base.clone());
        fs::create_dir(base.join("power")).unwrap();
        fs::create_dir(base.join("hwmon")).unwrap();
        let write = |name: &str, value: &str| fs::write(base.join(name), value).unwrap();
        for (name, value) in [
            ("gpu_busy_percent", "84\n"),
            ("mem_busy_percent", "51"),
            ("mem_info_vram_total", "8589934592"),
            ("mem_info_vram_used", "2147483648"),
            ("current_link_width", "8"),
            ("current_link_speed", "16.0 GT/s PCIe\n"),
            ("hwmon/temp1_input", "68250"),
            ("hwmon/temp2_label", "junction"),
            ("hwmon/temp2_input", "82300"),
            ("hwmon/temp3_label", "mem"),
            ("hwmon/temp3_input", "70000"),
            ("hwmon/power1_average", "121000000"),
            ("hwmon/power1_cap", "250000000"),
            ("hwmon/freq1_input", "2100000000"),
            ("hwmon/fan1_input", "1870"),
            ("hwmon/in0_label", "vddgfx"),
            ("hwmon/in0_input", "930"),
        ] {
            write(name, value);
        }
        let mut card = Card {
            info: Gpu {
                name: "card0".into(),
                driver: "amdgpu".into(),
                ..Default::default()
            },
            hwmon: Some(base.join("hwmon")),
            base: base.clone(),
            minor: None,
            nv: None,
            retry: None,
            last_link: None,
            rc6: None,
        };
        let g = card.read(Instant::now(), true);
        assert_eq!(g.vendor(), "AMD");
        assert_eq!(
            (g.busy, g.mem_busy, g.memory_percent()),
            (Some(84.), Some(51.), Some(25.))
        );
        assert_eq!((g.watts, g.power_cap), (Some(121.), Some(250.)));
        assert_eq!(
            (g.temp, g.hotspot, g.memory_temp),
            (Some(68.25), Some(82.3), Some(70.))
        );
        assert_eq!(g.voltage, Some(0.93));
        assert_eq!(g.fan_rpm, Some(1870));
        assert_eq!(g.mhz, Some(2100));
        assert_eq!(g.pcie.as_deref(), Some("16 GT/s ×8"));
        write("gpu_busy_percent", "101");
        write("hwmon/temp1_input", "-1");
        write("hwmon/temp2_label", "external");
        let g = card.read(Instant::now(), false);
        assert!(g.busy.is_none() && g.temp.is_none() && g.hotspot.is_none());
        write("power/runtime_status", "suspended");
        let g = card.read(Instant::now(), true);
        assert!(g.sleeping && g.pcie.is_none() && g.mem_busy.is_none() && g.watts.is_none());
    }

    #[test]
    fn clients_keep_busiest_engine_and_sum_memory_across_devices() {
        let mut tasks = [Process::default(), Process::default()];
        tasks[0].key.pid = 12;
        tasks[1].key.pid = 20;
        let card = |busy, memory| Gpu {
            clients: [(
                20,
                GpuUsage {
                    busy: Some(busy),
                    memory: Some(memory),
                },
            )]
            .into(),
            ..Default::default()
        };
        assign(&[card(60., 100), card(34., 150)], &mut tasks);
        assert_eq!(tasks[1].usage.gpu, Some(60.));
        assert_eq!(tasks[1].usage.gpu_memory, Some(250));
        assert_eq!(tasks[0].usage.gpu, None);
    }
}
