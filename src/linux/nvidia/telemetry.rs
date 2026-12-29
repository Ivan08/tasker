use super::{
    Gpu, Layout,
    region::{Region, wide},
};

impl Region<'_> {
    pub fn read_into(&self, l: Layout, g: &mut Gpu, detail: bool) {
        self.memory(l, g);
        self.engines(l, g);
        self.sensors(l, g);
        if detail && let Some(offset) = l.clients {
            self.clients(offset, g);
        }
    }

    fn memory(&self, l: Layout, g: &mut Gpu) {
        let memory = if l.pma == 0 {
            self.legacy_memory()
        } else {
            self.block::<4>(l.pma)
                .map(|[a, b, c, d]| (wide(a, b), wide(c, d)))
        };
        if let Some((available, free)) = memory
            && available > 0
            && free <= available
            && available <= g.vram.unwrap_or(1 << 44)
        {
            g.vram_used = Some(available - free);
            g.vram_reserved = g.vram.map(|total| total - available);
            g.vram.get_or_insert(available);
        }
    }
    fn engines(&self, l: Layout, g: &mut Gpu) {
        if let Some([a, b, c, d]) = self.block(l.clock) {
            (g.mhz, g.memory_mhz) = if l.series >= 590 {
                (mhz(a, Some(b)), mhz(c, Some(d)))
            } else {
                (mhz(a, None), mhz(b, None))
            };
        }
        if l.series == 550 {
            if let Some([x]) = self.block(l.perf) {
                g.busy = percentage(x & 255);
                g.mem_busy = percentage(x >> 8 & 255);
            }
        } else if let Some(values) = self.block::<10>(l.perf) {
            g.busy = percentage(values[0]);
            g.mem_busy = percentage(values[1]);
            for (name, engine) in ["nvenc", "nvdec", "nvjpg", "nvofa"]
                .into_iter()
                .zip(values[2..].as_chunks::<2>().0)
            {
                if engine[1] > 0
                    && let Some(v) = percentage(engine[0])
                {
                    g.engines.push((name.into(), v));
                }
            }
        }
    }
    fn sensors(&self, l: Layout, g: &mut Gpu) {
        if let Some([state]) = self.block(l.state)
            && state.is_power_of_two()
            && state.trailing_zeros() <= 15
        {
            g.pstate = Some(state.trailing_zeros());
        }
        g.power_cap = self.block::<2>(l.state + 16).and_then(|a| watts(a[1]));
        g.temp = self.block::<1>(l.state + 32).and_then(|[x]| temp(x));
        if l.series >= 570 {
            g.memory_temp = self.block::<1>(l.state + 48).and_then(|[x]| temp(x));
        }
        g.watts = self
            .block::<1>(l.power)
            .and_then(|[p]| watts(p))
            .or_else(|| self.block::<1>(l.power + 24).and_then(|[p]| watts(p)));
        if let Some(offset) = l.fan
            && let Some(values) = self.block::<16>(offset)
        {
            g.fan_rpm = values
                .into_iter()
                .filter(|x| *x > 0 && *x < 100_000)
                .max()
                .map(u64::from);
        }
    }
}
fn temp(raw: u32) -> Option<f64> {
    let value = f64::from(raw as i32) / 256.;
    (value > 0. && value < 200.).then_some(value)
}
pub(super) fn watts(raw: u32) -> Option<f64> {
    (raw > 0 && raw < 10_000_000).then_some(f64::from(raw) / 1000.)
}
fn percentage(raw: u32) -> Option<f64> {
    (raw <= 100).then_some(f64::from(raw))
}
pub(super) fn mhz(target: u32, khz: Option<u32>) -> Option<u64> {
    let n = khz
        .filter(|v| *v > 0 && *v < 100_000_000)
        .map(|v| v / 1000)
        .unwrap_or(target);
    (n > 0 && n < 100_000).then_some(u64::from(n))
}
