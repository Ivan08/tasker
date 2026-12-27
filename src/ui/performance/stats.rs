use super::*;

// Only the detailed panel formats hardware counters and network addresses.
// The overview and sidebar request just the name, label, units and scale.
impl Source<'_> {
    pub fn stats(self) -> Stats {
        match self {
            Self::Cpu(s) => cpu(s),
            Self::Memory(m) => memory(m),
            Self::Disk(d) => disk(d),
            Self::Network(n) => network(n),
            Self::Gpu(g) => gpu_stats::readings(g),
            Self::Battery(b) => battery(b),
        }
    }
}
fn cpu(s: &System) -> Stats {
    let host = &s.host;
    vec![
        ("Загрузка", percent(s.cpu.usage)),
        ("Средняя частота", frequency(s.cpu.mhz)),
        ("Температура", temp(s.cpu_temp)),
        ("Мощность", watts(s.cpu_power)),
        (
            "Физические ядра",
            if host.physical > 0 {
                host.physical.to_string()
            } else {
                NA.into()
            },
        ),
        ("Логические CPU", s.cores.len().to_string()),
        ("Макс. частота", frequency(host.max_mhz as f64)),
        ("Время ядра", percent(s.cpu.kernel)),
        ("Процессы", compact_count(s.processes as u64)),
        ("Потоки", compact_count(s.threads)),
        (
            "Средняя нагрузка",
            format!("{:.2}  {:.2}  {:.2}", s.load[0], s.load[1], s.load[2]),
        ),
        ("Время работы", uptime(s.uptime)),
    ]
}

fn memory(m: &linux::Memory) -> Stats {
    vec![
        ("Занято", bytes(m.used())),
        ("Доступно", bytes(m.available)),
        ("Свободно", bytes(m.free)),
        ("Кэш", bytes(m.cache)),
        ("Буферы", bytes(m.buffers)),
        ("Общая память", bytes(m.shared)),
        ("Память slab", bytes(m.slab)),
        ("Ожидает записи", bytes(m.dirty)),
        ("Всего RAM", bytes(m.total)),
        ("Загрузка", percent(m.percent())),
        ("Подкачка", bytes(m.swap.saturating_sub(m.swap_free))),
        ("Всего swap", bytes(m.swap)),
    ]
}

fn disk(d: &linux::Disk) -> Stats {
    vec![
        ("Чтение", speed(d.rates.input)),
        ("Запись", speed(d.rates.output)),
        ("Активное время", percent(d.busy)),
        ("Температура", temp(d.temp)),
        ("Чтений в секунду", format!("{:.0}", d.iops.input)),
        ("Записей в секунду", format!("{:.0}", d.iops.output)),
        ("Очередь", d.queue.to_string()),
        ("Задержка", format!("{:.2} мс", d.latency_ms)),
        ("Прочитано", bytes(d.bytes[0])),
        ("Записано", bytes(d.bytes[1])),
        ("Тип", d.kind.into()),
        ("Объём", bytes(d.capacity)),
    ]
}

fn addresses(n: &linux::Nic, v6: bool) -> String {
    let joined = n
        .addresses
        .iter()
        .filter(|v| v.contains(':') == v6)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    if joined.is_empty() { NA.into() } else { joined }
}

fn network(n: &linux::Nic) -> Stats {
    vec![
        ("Приём", speed(n.rates.input)),
        ("Отдача", speed(n.rates.output)),
        ("Получено", bytes(n.bytes[0])),
        ("Отправлено", bytes(n.bytes[1])),
        ("Входящие пакеты", compact_count(n.packets[0])),
        ("Исходящие пакеты", compact_count(n.packets[1])),
        (
            "Ошибки RX / TX",
            format!("{} / {}", n.errors[0], n.errors[1]),
        ),
        (
            "Потери RX / TX",
            format!("{} / {}", n.dropped[0], n.dropped[1]),
        ),
        (
            "Скорость линии",
            n.speed.map_or_else(|| NA.into(), |v| format!("{v} Мбит/с")),
        ),
        ("MAC", or_na(&n.mac)),
        ("IPv4", addresses(n, false)),
        ("IPv6", addresses(n, true)),
    ]
}
fn battery(b: &linux::Battery) -> Stats {
    let energy = |v: Option<f64>| v.map_or_else(|| NA.into(), |n| format!("{n:.1} Вт·ч"));
    vec![
        ("Заряд", format!("{}%", b.percent)),
        ("Состояние", battery_state(&b.status).to_owned()),
        ("Мощность", watts(b.watts)),
        ("Здоровье", b.health.map_or_else(|| NA.into(), percent)),
        ("Энергия", energy(b.wh)),
        ("Полная ёмкость", energy(b.full_wh)),
        (
            "Циклы",
            b.cycles.map_or_else(|| NA.into(), |v| v.to_string()),
        ),
        ("Обновление", "10 с".into()),
    ]
}
