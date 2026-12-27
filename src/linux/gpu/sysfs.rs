use super::{Card, Gpu, nvidia, sensors};
use crate::linux::{number, read_trim};
use std::path::Path;
use std::time::Instant;

fn link(base: &Path, prefix: &str) -> Option<String> {
    let width = number(base.join(format!("{prefix}_link_width")))?;
    let value = read_trim(base.join(format!("{prefix}_link_speed")));
    let speed = value.split_ascii_whitespace().next()?.parse::<f32>().ok()?;
    (width > 0 && width <= 64 && speed > 0.).then(|| format!("{speed} GT/s ×{width}"))
}

impl Card {
    pub(super) fn read(&mut self, now: Instant, detail: bool) -> Gpu {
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
            self.link(now, &mut g);
        }
        if let Some(nv) = self.monitor(now) {
            nv.sample(&mut g, detail);
            return g;
        }
        g.busy = percent(&self.base, "gpu_busy_percent");
        g.mem_busy = percent(&self.base, "mem_busy_percent");
        if matches!(g.driver.as_str(), "i915" | "xe") {
            self.intel(now, &mut g);
        }
        g.vram = number(self.base.join("mem_info_vram_total"));
        g.vram_used = number(self.base.join("mem_info_vram_used"));
        if let Some(hw) = &self.hwmon {
            sensors::read(&mut g, hw);
        }
        g
    }

    fn link(&mut self, now: Instant, g: &mut Gpu) {
        if self
            .last_link
            .is_none_or(|t| now.saturating_duration_since(t).as_secs() >= 4)
        {
            self.info.pcie = link(&self.base, "current");
            self.info.pcie_max = link(&self.base, "max");
            self.last_link = Some(now);
        }
        g.pcie.clone_from(&self.info.pcie);
        g.pcie_max.clone_from(&self.info.pcie_max);
    }

    fn monitor(&mut self, now: Instant) -> Option<&nvidia::Monitor> {
        let minor = self.minor?;
        if self.nv.is_none()
            && self
                .retry
                .is_none_or(|t| now.saturating_duration_since(t).as_secs() >= 30)
        {
            self.nv = nvidia::Monitor::new(&self.info, minor);
            self.retry = self.nv.is_none().then_some(now);
        }

        self.nv.as_ref()
    }

    fn intel(&mut self, now: Instant, g: &mut Gpu) {
        let drm = Path::new("/sys/class/drm").join(&g.name);
        g.mhz = number(drm.join("gt/gt0/rps_act_freq_mhz"))
            .or_else(|| number(drm.join("gt_act_freq_mhz")))
            .or_else(|| number(self.base.join("tile0/gt0/freq0/act_freq")));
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
}

fn percent(base: &Path, name: &str) -> Option<f64> {
    number(base.join(name))
        .filter(|n| *n <= 100)
        .map(|n| n as f64)
}
