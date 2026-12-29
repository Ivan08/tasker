use super::*;
use crate::lang::tr;
use crate::linux::{Gpu, System};
use crate::view::{bytes, percent, temp, watts};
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
            Self::Engine(name) => engine_label(name),
            Self::CoreTemp(..) => tr("Ядро"),
            _ => LABELS
                .iter()
                .find(|(kind, _)| kind == self)
                .map_or(tr("Датчик"), |(_, (ru, en))| {
                    crate::lang::select(ru, en)
                }),
        }
    }
    pub fn display(&self, v: f64) -> String {
        match self {
            Self::Voltage => crate::local_format!("{v:.3} В", "{v:.3} V"),
            Self::PackageTemp
            | Self::CoreTemp(..)
            | Self::Temperature
            | Self::MemoryTemp
            | Self::Hotspot => temp(Some(v)),
            Self::Watts => watts(Some(v)),
            Self::VideoMemory => bytes(v as u64),
            Self::CpuClock | Self::CoreClock | Self::MemoryClock => {
                crate::local_format!("{v:.0} МГц", "{v:.0} MHz")
            }
            Self::Fan => crate::local_format!("{v:.0} об/мин", "{v:.0} rpm"),
            _ => percent(v),
        }
    }
}

const LABELS: &[(Sensor, (&str, &str))] = &[
    (Sensor::PackageTemp, ("Температура CPU", "CPU temperature")),
    (Sensor::CpuClock, ("Средняя частота", "Average clock")),
    (Sensor::Activity, ("Загрузка GPU", "GPU load")),
    (
        Sensor::Bandwidth,
        ("Контроллер памяти", "Memory controller"),
    ),
    (Sensor::VideoMemory, ("Видеопамять", "Video memory")),
    (Sensor::Temperature, ("Температура GPU", "GPU temperature")),
    (
        Sensor::MemoryTemp,
        ("Температура памяти", "Memory temperature"),
    ),
    (Sensor::Hotspot, ("Горячая точка", "Hotspot")),
    (Sensor::Voltage, ("Напряжение GPU", "GPU voltage")),
    (Sensor::Watts, ("Мощность", "Power")),
    (Sensor::CoreClock, ("Частота GPU", "GPU clock")),
    (Sensor::MemoryClock, ("Частота памяти", "Memory clock")),
    (Sensor::Fan, ("Вентилятор", "Fan")),
];

fn engine_label(name: &str) -> &str {
    match name {
        "render" | "rcs" | "gfx" => tr("Рендер"),
        "copy" | "bcs" | "dma" => tr("Копирование"),
        "video" | "vcs" => tr("Видео"),
        "video-enhance" | "vecs" => tr("Обработка видео"),
        "compute" | "ccs" => tr("Вычисления"),
        _ => codec_label(name),
    }
}
fn codec_label(name: &str) -> &str {
    match name {
        "enc" | "nvenc" => tr("Кодирование видео"),
        "dec" | "nvdec" => tr("Декодирование видео"),
        "nvjpg" | "jpeg" => tr("Декодирование JPEG"),
        "nvofa" => tr("Оптический поток"),
        _ => name,
    }
}

impl History {
    pub(super) fn cpu_sensors(&mut self, s: &System, at: Instant) {
        let sample = |line: &mut VecDeque<Point>, value| push(line, at, value);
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
    }

    pub(super) fn gpu_sensors(&mut self, g: &Gpu, at: Instant) {
        let sample = |line: &mut VecDeque<Point>, value| push(line, at, value);
        if let Some(v) = g.activity() {
            self.device(Device::Gpu(g.name.clone()), at, v);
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
}
