use super::{Card, Gpu};
use crate::linux::{entries, read_trim};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::Instant;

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

fn devices() -> Vec<(String, PathBuf)> {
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

    found
}

#[derive(Default)]
pub(in crate::linux) struct Reader {
    cards: Vec<Card>,
    discovered: Option<Instant>,
}

impl Reader {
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
    fn discover(&mut self) {
        let mut old = std::mem::take(&mut self.cards);
        for (name, base) in devices() {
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

            self.cards.push(Card::new(name, base, driver));
        }
    }
}

impl Card {
    fn new(name: String, base: PathBuf, driver: String) -> Self {
        let pci = base_name(&base);
        let mut info = Gpu {
            name,
            pci,
            driver,
            model: read_trim(base.join("product_name")),
            ..Default::default()
        };

        let minor = nvidia_info(&mut info);
        if info.model.is_empty() {
            info.model = model(&base, info.vendor());
        }
        let hwmon = entries(base.join("hwmon")).next().map(|e| e.path());
        Self {
            base,
            info,
            hwmon,
            minor,
            nv: None,
            retry: None,
            last_link: None,
            rc6: None,
        }
    }
}

fn nvidia_info(info: &mut Gpu) -> Option<u32> {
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

    minor
}

fn model(base: &Path, brand: &str) -> String {
    let id = read_trim(base.join("device"));
    let vendor = read_trim(base.join("vendor"));
    let description = vendor
        .strip_prefix("0x")
        .zip(id.strip_prefix("0x"))
        .and_then(|(v, d)| pci_description(v, d))
        .unwrap_or(id);

    format!("{brand} {description}").trim().to_owned()
}
