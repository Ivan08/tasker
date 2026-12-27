use super::*;
use crate::linux::{Rates, System};

impl History {
    pub fn record(&mut self, snap: &Snapshot) {
        let s = &snap.system;
        let at = snap.at;
        if self.latest.is_some_and(|last| at < last) {
            return;
        }
        let previous = self.latest.replace(at);
        self.recent.record(snap);
        if snap.page == Page::Processes {
            self.record_process(snap);
        }

        self.expire(snap);
        self.series(Series::Memory, at, s.memory.used() as f64);
        self.device(Device::Memory, at, s.memory.used() as f64);
        self.series(
            Series::Swap,
            at,
            s.memory.swap.saturating_sub(s.memory.swap_free) as f64,
        );
        self.cpu_sensors(s, at);
        for g in &s.gpus {
            self.gpu_sensors(g, at);
        }
        for b in &s.batteries {
            self.device(Device::Battery(b.name.clone()), at, b.percent as f64);
        }
        if previous.is_some() {
            self.deltas(s, at);
        }
    }

    fn expire(&mut self, snap: &Snapshot) {
        let at = snap.at;
        // The inspector keeps the final minute after exit. The process
        // key includes its start time, so PID reuse cannot append to it.
        let ended = snap.page == Page::Processes
            && self.process.is_some_and(|key| snap.process(key).is_none());
        self.lines.retain(|series, l| {
            if ended && TASK_SERIES.contains(series) {
                return true;
            }
            trim(l, at);
            !l.is_empty()
        });
        self.devices.retain(|_, l| {
            trim(l, at);
            !l.is_empty()
        });
        self.tracks.retain(|_, pair| {
            trim(&mut pair[0], at);
            trim(&mut pair[1], at);
            // GPU memory uses only slot 1, DRM activity uses only slot 0.
            pair.iter().any(|line| !line.is_empty())
        });
        self.sensors.retain(|_, metrics| {
            metrics.retain(|_, samples| {
                trim(samples, at);
                !samples.is_empty()
            });
            !metrics.is_empty()
        });
    }

    fn series(&mut self, key: Series, at: Instant, value: f64) {
        push(self.lines.entry(key).or_default(), at, value);
    }

    fn deltas(&mut self, s: &System, at: Instant) {
        use Series::*;
        self.series(Cpu, at, s.cpu.usage);
        self.device(Device::Cpu, at, s.cpu.usage);
        self.series(Kernel, at, s.cpu.kernel);
        for c in &s.cores {
            self.series(Core(c.id), at, c.usage);
            self.series(CoreKernel(c.id), at, c.kernel);
        }
        self.series(Disk, at, s.disk_rates().total());
        self.series(Network, at, s.net_rates().total());
        for d in &s.disks {
            self.rates(Device::Disk(d.name.clone()), at, d.rates);
        }
        for n in &s.net {
            self.rates(Device::Network(n.name.clone()), at, n.rates);
        }
    }

    fn rates(&mut self, key: Device, at: Instant, rates: Rates) {
        let pair = self.tracks.entry(key.clone()).or_default();
        push(&mut pair[0], at, rates.input);
        push(&mut pair[1], at, rates.output);
        self.device(key, at, rates.total());
    }
}
