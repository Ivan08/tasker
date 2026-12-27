use super::{CoreKind, DiskInfo, Topology};
use crate::linux::{entries, number, read_trim};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

// PMU CPU lists identify the actual logical CPUs of a hybrid x86 part.
// Do not infer the type from MHz, CPU numbering, or SMT availability.
pub(super) fn core_ranges(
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
    pub(super) fn discover() -> Self {
        let mut t = Self::default();
        for (dir, kind) in [
            ("cpu_core", CoreKind::Performance),
            ("cpu_atom", CoreKind::Efficiency),
        ] {
            let ids = read_trim(format!("/sys/bus/event_source/devices/{dir}/cpus"));
            t.core_kinds.extend(core_ranges(&ids, kind));
        }

        let disk_temps = t.sensors();
        t.power();
        t.disks(&disk_temps);
        t.addresses = addresses();
        t
    }

    fn sensors(&mut self) -> HashMap<PathBuf, PathBuf> {
        let mut disk_temps = HashMap::new();
        for hw in entries("/sys/class/hwmon") {
            let path = hw.path();
            match read_trim(path.join("name")).as_str() {
                "coretemp" | "k10temp" | "zenpower" | "cpu_thermal" | "cpu_thermal_zone" => {
                    self.cpu_temp.push(path.join("temp1_input"));
                }
                "nvme" | "drivetemp" => {
                    if let Ok(dev) = path.join("device").canonicalize() {
                        disk_temps.insert(dev, path.join("temp1_input"));
                    }
                }
                _ => {}
            }
        }
        if self.cpu_temp.is_empty() {
            for zone in entries("/sys/class/thermal") {
                let kind = read_trim(zone.path().join("type"));
                if kind.to_lowercase().contains("cpu") || kind == "x86_pkg_temp" {
                    self.cpu_temp.push(zone.path().join("temp"));
                }
            }
        }
        disk_temps
    }

    fn power(&mut self) {
        for item in entries("/sys/class/powercap") {
            if item
                .file_name()
                .to_string_lossy()
                .starts_with("intel-rapl:")
                && read_trim(item.path().join("name")).starts_with("package-")
            {
                self.rapl.push(item.path());
            }
        }
        for item in entries("/sys/class/power_supply") {
            if read_trim(item.path().join("type")) == "Battery" {
                self.battery.push(item.path());
            }
        }
        self.battery.sort();
    }

    fn disks(&mut self, disk_temps: &HashMap<PathBuf, PathBuf>) {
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

            let kind = disk_kind(&name, &path);
            let physical = entries(path.join("slaves")).next().is_none();
            let sensor = path
                .join("device")
                .canonicalize()
                .ok()
                .and_then(|dev| dev.ancestors().find_map(|key| disk_temps.get(key).cloned()));
            self.disks.insert(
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
    }
}
fn disk_kind(name: &str, path: &Path) -> &'static str {
    if name.starts_with("nvme") {
        "NVMe"
    } else if name.starts_with("dm-") {
        "DM"
    } else if name.starts_with("md") {
        "RAID"
    } else if number(path.join("queue/rotational")) == Some(1) {
        "HDD"
    } else {
        "SSD"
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
