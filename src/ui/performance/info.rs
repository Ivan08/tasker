use super::*;
use tasker::lang::tr;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Unit {
    Percent,
    Bytes,
    Speed,
}
impl Unit {
    pub(super) fn display(self, v: f64) -> String {
        match self {
            Self::Percent => percent(v),
            Self::Bytes => bytes(v as u64),
            Self::Speed => speed(v),
        }
    }
}

pub(super) struct Info {
    pub(super) title: String,
    pub(super) model: String,
    pub(super) value: String,
    pub(super) color: Color,
    pub(super) icon: Icon,
    pub(super) primary: &'static str,
    pub(super) secondary: &'static str,
    pub(super) unit: Unit,
    pub(super) maximum: f64,
}

impl Source<'_> {
    pub fn info(self, t: Theme) -> Info {
        match self {
            Self::Cpu(s) => cpu(s, t),
            Self::Memory(m) => memory(m, t),
            Self::Disk(d) => disk(d, t),
            Self::Network(n) => network(n, t),
            Self::Gpu(g) => gpu(g, t),
            Self::Battery(b) => battery(b, t),
        }
    }
}

fn cpu(s: &System, t: Theme) -> Info {
    let host = &s.host;
    Info {
        title: tr("Процессор").into(),
        model: if host.cpu.is_empty() {
            std::env::consts::ARCH.into()
        } else {
            host.cpu.clone()
        },
        value: format!("{}   ·   {}", percent(s.cpu.usage), frequency(s.cpu.mhz)),
        color: t.blue,
        icon: Icon::Cpu,
        primary: tr("Загрузка"),
        secondary: tr("Время ядра"),
        unit: Unit::Percent,
        maximum: 100.,
    }
}

fn memory(m: &linux::Memory, t: Theme) -> Info {
    Info {
        title: tr("Память").into(),
        model: tasker::local_format!("{} оперативной памяти", "{} RAM", bytes(m.total)),
        value: format!("{}   ·   {}", percent(m.percent()), bytes(m.used())),
        color: t.violet,
        icon: Icon::Memory,
        primary: tr("Используется"),
        secondary: tr("Подкачка"),
        unit: Unit::Bytes,
        maximum: m.total.max(m.swap) as f64,
    }
}

fn disk(d: &linux::Disk, t: Theme) -> Info {
    Info {
        title: tasker::local_format!("Диск   {}", "Disk   {}", d.name),
        model: if d.model.is_empty() {
            format!("/dev/{}", d.name)
        } else {
            d.model.clone()
        },
        value: format!("{}   ·   {}", percent(d.busy), speed(d.rates.total())),
        color: t.orange,
        icon: Icon::Disk,
        primary: tr("Чтение"),
        secondary: tr("Запись"),
        unit: Unit::Speed,
        maximum: 0.,
    }
}

fn network(n: &linux::Nic, t: Theme) -> Info {
    let id = &n.name;
    let label = if n.wireless {
        "Wi-Fi"
    } else if n.physical {
        "Ethernet"
    } else if id == "lo" {
        "Loopback"
    } else {
        tr("Интерфейс")
    };
    let model = if n.up {
        tr("Подключён")
    } else {
        tr("Нет соединения")
    };
    Info {
        title: format!("{label}   {id}"),
        model: model.into(),
        value: format!("↓ {}   ↑ {}", speed(n.rates.input), speed(n.rates.output)),
        color: t.green,
        icon: Icon::Network,
        primary: tr("Приём"),
        secondary: tr("Отдача"),
        unit: Unit::Speed,
        maximum: 0.,
    }
}

fn gpu(g: &linux::Gpu, t: Theme) -> Info {
    let id = &g.name;
    let main = if g.outside_rc6 {
        tr("Вне энергосбережения RC6")
    } else if g.driver == "nvidia" && !g.engines.is_empty() {
        tr("Самый загруженный движок")
    } else {
        tr("Загрузка GPU")
    };
    Info {
        title: format!("GPU   {}   ·   {id}", g.vendor()),
        model: g.model.clone(),
        value: g.status_line(),
        color: t.pink,
        icon: Icon::Gpu,
        primary: main,
        secondary: if g.vram.is_some() {
            tr("Занято VRAM")
        } else {
            tr("Макс. по DRM")
        },
        unit: Unit::Percent,
        maximum: 100.,
    }
}

fn battery(b: &linux::Battery, t: Theme) -> Info {
    let id = &b.name;
    Info {
        title: tasker::local_format!("Батарея   {id}", "Battery   {id}"),
        model: b.model.clone(),
        value: format!("{}%   ·   {}", b.percent, battery_state(&b.status)),
        color: t.green,
        icon: Icon::Power,
        primary: tr("Заряд"),
        secondary: "",
        unit: Unit::Percent,
        maximum: 100.,
    }
}
