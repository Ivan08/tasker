use crate::linux::{Device, Page, ProcessKey, Resources, Snapshot};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::time::{Duration, Instant};

pub const WINDOW: Duration = Duration::from_secs(60);
// Timestamps precede the /proc and driver reads. Keep enough history for
// the longest interval, a short delivery delay and one predecessor.
pub const DISPLAY_RESERVE: Duration = Duration::from_millis(100);
const RETAIN: Duration = Duration::from_secs(65).saturating_add(DISPLAY_RESERVE);

/// Curves use monotonic sampling times, including manual refreshes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Series {
    Cpu,
    Kernel,
    Core(u32),
    CoreKernel(u32),
    Memory,
    Swap,
    Disk,
    Network,
    TaskCpu,
    TaskRam,
    TaskRead,
    TaskWrite,
    TaskRx,
    TaskTx,
    TaskGpu,
    TaskVram,
}
const TASK_SERIES: [Series; 8] = [
    Series::TaskCpu,
    Series::TaskRam,
    Series::TaskRead,
    Series::TaskWrite,
    Series::TaskRx,
    Series::TaskTx,
    Series::TaskGpu,
    Series::TaskVram,
];
#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub at: Instant,
    pub value: f64,
    pub break_before: bool,
}

// A small pre-roll for selection, using only values the process table
// has already measured. Never start a global TCP dump for this cache.
struct TaskRecord {
    key: ProcessKey,
    values: [f32; 8],
}
fn values(usage: Resources) -> [f64; 8] {
    [
        usage.cpu,
        usage.rss as f64,
        usage.io.map_or(f64::NAN, |r| r.input),
        usage.io.map_or(f64::NAN, |r| r.output),
        usage.tcp.map_or(f64::NAN, |r| r.input),
        usage.tcp.map_or(f64::NAN, |r| r.output),
        usage.gpu.unwrap_or(f64::NAN),
        usage.gpu_memory.map_or(f64::NAN, |v| v as f64),
    ]
}

#[derive(Default)]
struct Recent {
    frames: VecDeque<(Instant, Box<[TaskRecord]>)>,
    records: usize,
}
impl Recent {
    fn record(&mut self, snap: &Snapshot) {
        const LIMIT: usize = (768 * 1024) / size_of::<TaskRecord>();
        let at = snap.at;
        if snap.page == Page::Processes
            && !snap.processes.is_empty()
            && snap.processes.len() <= LIMIT
            && self
                .frames
                .back()
                .is_none_or(|(t, _)| at.saturating_duration_since(*t) >= Duration::from_millis(330))
        {
            let frame: Box<[_]> = snap
                .processes
                .iter()
                .filter(|p| !p.identity.kernel)
                .map(|p| TaskRecord {
                    key: p.key,
                    values: values(p.usage).map(|v| v as f32),
                })
                .collect();
            self.records += frame.len();
            self.frames.push_back((at, frame));
        }
        while self.records > LIMIT
            || self
                .frames
                .front()
                .is_some_and(|(t, _)| at.saturating_duration_since(*t) > RETAIN)
        {
            if let Some((_, frame)) = self.frames.pop_front() {
                self.records -= frame.len()
            }
        }
    }
}
#[derive(Default)]
pub struct History {
    recent: Recent,
    pub lines: HashMap<Series, VecDeque<Point>>,
    pub devices: HashMap<Device, VecDeque<Point>>,
    pub sensors: HashMap<Device, BTreeMap<Sensor, VecDeque<Point>>>,
    pub tracks: HashMap<Device, [VecDeque<Point>; 2]>,
    pub selected: Device,
    pub process: Option<ProcessKey>,
    pub latest: Option<Instant>,
}

fn push(line: &mut VecDeque<Point>, at: Instant, value: f64) {
    if !value.is_finite() {
        return;
    }
    // Interpolate across a short missed reading, without inserting fake zeros.
    // Keep discontinuities for long pauses. Normal intervals are 0.5 to 5 s.
    let mut break_before = false;
    if let Some(last) = line.back() {
        if at < last.at {
            return;
        }
        let age = at.saturating_duration_since(last.at);
        if age < Duration::from_millis(100) {
            break_before = last.break_before;
            line.pop_back();
        } else {
            break_before = age > Duration::from_secs(6);
        }
    }
    line.push_back(Point {
        at,
        value,
        break_before,
    });
    trim(line, at);
}
fn trim(line: &mut VecDeque<Point>, at: Instant) {
    while line
        .get(1)
        .or_else(|| line.front())
        .is_some_and(|p| at.saturating_duration_since(p.at) > RETAIN)
        || line
            .front()
            .is_some_and(|p| at.saturating_duration_since(p.at) > RETAIN + Duration::from_secs(6))
        || line.len() > 660
    {
        line.pop_front();
    }
}

impl History {
    pub fn line(&self, series: Series) -> Option<&VecDeque<Point>> {
        self.lines.get(&series)
    }
    pub fn set_process(&mut self, key: Option<ProcessKey>) {
        if self.process != key {
            self.process = key;
            for series in TASK_SERIES {
                self.lines.remove(&series);
            }
            if let Some(key) = key {
                for (at, frame) in &self.recent.frames {
                    if let Ok(i) = frame.binary_search_by_key(&key, |p| p.key) {
                        for (series, value) in TASK_SERIES.into_iter().zip(frame[i].values) {
                            if value.is_finite() {
                                push(self.lines.entry(series).or_default(), *at, value as f64)
                            }
                        }
                    }
                }
            }
        }
    }
    pub fn record_process(&mut self, snap: &Snapshot) {
        let Some(p) = self.process.and_then(|key| snap.process(key)) else {
            return;
        };
        for (series, value) in TASK_SERIES.into_iter().zip(values(p.usage)) {
            if value.is_finite() {
                push(self.lines.entry(series).or_default(), snap.at, value)
            }
        }
    }
    pub fn set_device(&mut self, selected: Device) {
        self.selected = selected;
    }
    pub fn record(&mut self, snap: &Snapshot) {
        use Series::*;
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
        let sample = |line: &mut VecDeque<Point>, value| push(line, at, value);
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
        let mut line = |key, v| sample(self.lines.entry(key).or_default(), v);
        let mut device = |key, v| sample(self.devices.entry(key).or_default(), v);
        line(Memory, s.memory.used() as f64);
        device(Device::Memory, s.memory.used() as f64);
        line(
            Swap,
            s.memory.swap.saturating_sub(s.memory.swap_free) as f64,
        );
        self.sensors.retain(|_, metrics| {
            metrics.retain(|_, samples| {
                trim(samples, at);
                !samples.is_empty()
            });
            !metrics.is_empty()
        });
        let cpu = self.sensors.entry(Device::Cpu).or_default();
        if s.cpu.mhz > 0. {
            sample(cpu.entry(Sensor::CpuClock).or_default(), s.cpu.mhz);
        }
        if let Some(t) = s.cpu_temp {
            sample(cpu.entry(Sensor::PackageTemp).or_default(), t);
        }
        if let Some(w) = s.cpu_power {
            sample(cpu.entry(Sensor::Watts).or_default(), w);
        }
        for &(package, core, t) in &s.core_temps {
            sample(cpu.entry(Sensor::CoreTemp(package, core)).or_default(), t);
        }
        for g in &s.gpus {
            if let Some(v) = g.activity() {
                device(Device::Gpu(g.name.clone()), v);
            }
            let metrics = self.sensors.entry(Device::Gpu(g.name.clone())).or_default();
            let mut add = |id, value: Option<f64>| {
                if let Some(v) = value {
                    sample(metrics.entry(id).or_default(), v);
                }
            };
            add(Sensor::Activity, g.busy);
            add(Sensor::Bandwidth, g.mem_busy);
            add(Sensor::VideoMemory, g.vram_used.map(|n| n as f64));
            add(Sensor::Temperature, g.temp);
            add(Sensor::MemoryTemp, g.memory_temp);
            add(Sensor::Hotspot, g.hotspot);
            add(Sensor::Voltage, g.voltage);
            add(Sensor::Watts, g.watts);
            add(Sensor::CoreClock, g.mhz.map(|v| v as f64));
            add(Sensor::MemoryClock, g.memory_mhz.map(|v| v as f64));
            add(Sensor::Fan, g.fan_rpm.map(|v| v as f64));
            for (name, value) in &g.engines {
                add(Sensor::Engine(name.clone()), Some(*value));
            }
            if let Some(pct) = g.memory_percent() {
                let pair = self.tracks.entry(Device::Gpu(g.name.clone())).or_default();
                sample(&mut pair[1], pct);
            } else if let Some(peak) = g.drm_peak() {
                let pair = self.tracks.entry(Device::Gpu(g.name.clone())).or_default();
                sample(&mut pair[0], peak);
            }
        }
        for b in &s.batteries {
            device(Device::Battery(b.name.clone()), b.percent as f64);
        }
        if previous.is_none() {
            return;
        }
        line(Cpu, s.cpu.usage);
        device(Device::Cpu, s.cpu.usage);
        line(Kernel, s.cpu.kernel);
        for c in &s.cores {
            line(Core(c.id), c.usage);
            line(CoreKernel(c.id), c.kernel);
        }
        line(Disk, s.disk_rates().total());
        line(Network, s.net_rates().total());
        for d in &s.disks {
            let key = Device::Disk(d.name.clone());
            let pair = self.tracks.entry(key.clone()).or_default();
            sample(&mut pair[0], d.rates.input);
            sample(&mut pair[1], d.rates.output);
            device(key, d.rates.total());
        }
        for n in &s.net {
            let key = Device::Network(n.name.clone());
            let pair = self.tracks.entry(key.clone()).or_default();
            sample(&mut pair[0], n.rates.input);
            sample(&mut pair[1], n.rates.output);
            device(key, n.rates.total());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tolerate_short_misses_but_keep_long_pauses() {
        let mut line = VecDeque::new();
        let start = Instant::now();
        let at = |n| start + Duration::from_millis(n);
        push(&mut line, start, 30.);
        push(&mut line, at(5000), 40.);
        push(&mut line, at(7000), 50.);
        push(&mut line, at(7010), 51.);
        push(&mut line, at(20000), 65.);
        assert_eq!(line.len(), 4);
        assert!(!line[1].break_before);
        assert!(!line[2].break_before && line[3].break_before);
    }
    #[test]
    fn nvidia_vram_survives_without_drm_and_video_load_is_visible() {
        use crate::linux::{Gpu, Page, System};
        let mut hist = History::default();
        let key = Device::Gpu("card2".into());
        let mut snap = Snapshot {
            at: Instant::now(),
            page: Page::Performance,
            processes: vec![],
            connections: vec![],
            warning: None,
            system: System {
                gpus: vec![Gpu {
                    name: "card2".into(),
                    driver: "nvidia".into(),
                    vram: Some(1000),
                    busy: Some(0.),
                    engines: vec![("nvenc".into(), 5.)],
                    ..Default::default()
                }],
                ..Default::default()
            },
        };
        for i in 0..=60 {
            snap.system.gpus[0].vram_used = Some(i);
            hist.record(&snap);
            snap.at += Duration::from_secs(1);
        }
        let pair = &hist.tracks[&key];
        assert!(pair[0].is_empty());
        assert_eq!(pair[1].len(), 61);
        assert_eq!(pair[1][60].value, 6.);
        assert_eq!(hist.devices[&key][60].value, 5.);
        assert_eq!(hist.sensors[&key][&Sensor::Activity][60].value, 0.);
    }
    #[test]
    fn bounded_time_not_frame_count() {
        let start = Instant::now();
        let mut line = VecDeque::new();
        for n in 0..500 {
            push(&mut line, start + Duration::from_millis(n * 500), n as f64);
        }
        assert_eq!(line.len(), 132);
        assert_eq!(line.back().unwrap().value, 499.);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sensor {
    PackageTemp,
    CpuClock,
    Activity,
    Bandwidth,
    VideoMemory,
    Temperature,
    MemoryTemp,
    Hotspot,
    Voltage,
    Watts,
    CoreClock,
    MemoryClock,
    Fan,
    Engine(String),
    CoreTemp(u32, u32),
}
impl Sensor {
    pub fn label(&self) -> &str {
        match self {
            Self::PackageTemp => "Температура CPU",
            Self::CpuClock => "Средняя частота",
            Self::CoreTemp(..) => "Ядро",
            Self::Activity => "Загрузка GPU",
            Self::Bandwidth => "Контроллер памяти",
            Self::VideoMemory => "Видеопамять",
            Self::Temperature => "Температура GPU",
            Self::MemoryTemp => "Температура памяти",
            Self::Hotspot => "Горячая точка",
            Self::Voltage => "Напряжение GPU",
            Self::Watts => "Мощность",
            Self::CoreClock => "Частота GPU",
            Self::MemoryClock => "Частота памяти",
            Self::Fan => "Вентилятор",
            Self::Engine(name) => match name.as_str() {
                "render" | "rcs" | "gfx" => "Рендер",
                "copy" | "bcs" | "dma" => "Копирование",
                "video" | "vcs" => "Видео",
                "video-enhance" | "vecs" => "Обработка видео",
                "compute" | "ccs" => "Вычисления",
                "enc" | "nvenc" => "Кодирование видео",
                "dec" | "nvdec" => "Декодирование видео",
                "nvjpg" | "jpeg" => "Декодирование JPEG",
                "nvofa" => "Оптический поток",
                _ => name,
            },
        }
    }
    pub fn display(&self, v: f64) -> String {
        match self {
            Self::Voltage => format!("{v:.3} В"),
            Self::PackageTemp
            | Self::CoreTemp(..)
            | Self::Temperature
            | Self::MemoryTemp
            | Self::Hotspot => super::temp(Some(v)),
            Self::Watts => super::watts(Some(v)),
            Self::VideoMemory => super::bytes(v as u64),
            Self::CpuClock | Self::CoreClock | Self::MemoryClock => format!("{v:.0} МГц"),
            Self::Fan => format!("{v:.0} об/мин"),
            _ => super::percent(v),
        }
    }
}
