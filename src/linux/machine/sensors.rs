use super::{Battery, Reader, System};
use crate::linux::{number, read_trim};
use std::path::Path;

pub(super) fn temperature(path: impl AsRef<Path>) -> Option<f64> {
    let t = number(path)? as f64 / 1000.0;
    (t > 0. && t < 200.).then_some(t)
}

fn basename(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

pub(super) fn battery(path: &Path) -> Option<Battery> {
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

impl Reader {
    pub(super) fn power(&mut self, s: &mut System, dt: f64) {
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
    }
}
