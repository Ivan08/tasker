use super::*;
use tasker::lang::tr;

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
        (tr("Загрузка"), percent(s.cpu.usage)),
        (tr("Средняя частота"), frequency(s.cpu.mhz)),
        (tr("Температура"), temp(s.cpu_temp)),
        (tr("Мощность"), watts(s.cpu_power)),
        (
            tr("Физические ядра"),
            if host.physical > 0 {
                host.physical.to_string()
            } else {
                NA.into()
            },
        ),
        (tr("Логические CPU"), s.cores.len().to_string()),
        (tr("Макс. частота"), frequency(host.max_mhz as f64)),
        (tr("Время ядра"), percent(s.cpu.kernel)),
        (tr("Процессы"), compact_count(s.processes as u64)),
        (tr("Потоки"), compact_count(s.threads)),
        (
            tr("Средняя нагрузка"),
            format!("{:.2}  {:.2}  {:.2}", s.load[0], s.load[1], s.load[2]),
        ),
        (tr("Время работы"), uptime(s.uptime)),
    ]
}

fn memory(m: &linux::Memory) -> Stats {
    vec![
        (tr("Занято"), bytes(m.used())),
        (tr("Доступно"), bytes(m.available)),
        (tr("Свободно"), bytes(m.free)),
        (tr("Кэш"), bytes(m.cache)),
        (tr("Буферы"), bytes(m.buffers)),
        (tr("Общая память"), bytes(m.shared)),
        (tr("Память slab"), bytes(m.slab)),
        (tr("Ожидает записи"), bytes(m.dirty)),
        (tr("Всего RAM"), bytes(m.total)),
        (tr("Загрузка"), percent(m.percent())),
        (tr("Подкачка"), bytes(m.swap.saturating_sub(m.swap_free))),
        (tr("Всего swap"), bytes(m.swap)),
    ]
}

fn disk(d: &linux::Disk) -> Stats {
    vec![
        (tr("Чтение"), speed(d.rates.input)),
        (tr("Запись"), speed(d.rates.output)),
        (tr("Активное время"), percent(d.busy)),
        (tr("Температура"), temp(d.temp)),
        (tr("Чтений в секунду"), format!("{:.0}", d.iops.input)),
        (tr("Записей в секунду"), format!("{:.0}", d.iops.output)),
        (tr("Очередь"), d.queue.to_string()),
        (
            tr("Задержка"),
            tasker::local_format!("{:.2} мс", "{:.2} ms", d.latency_ms),
        ),
        (tr("Прочитано"), bytes(d.bytes[0])),
        (tr("Записано"), bytes(d.bytes[1])),
        (tr("Тип"), d.kind.into()),
        (tr("Объём"), bytes(d.capacity)),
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
        (tr("Приём"), speed(n.rates.input)),
        (tr("Отдача"), speed(n.rates.output)),
        (tr("Получено"), bytes(n.bytes[0])),
        (tr("Отправлено"), bytes(n.bytes[1])),
        (tr("Входящие пакеты"), compact_count(n.packets[0])),
        (tr("Исходящие пакеты"), compact_count(n.packets[1])),
        (
            tr("Ошибки RX / TX"),
            format!("{} / {}", n.errors[0], n.errors[1]),
        ),
        (
            tr("Потери RX / TX"),
            format!("{} / {}", n.dropped[0], n.dropped[1]),
        ),
        (
            tr("Скорость линии"),
            n.speed.map_or_else(
                || NA.into(),
                |v| tasker::local_format!("{v} Мбит/с", "{v} Mbps"),
            ),
        ),
        ("MAC", or_na(&n.mac)),
        ("IPv4", addresses(n, false)),
        ("IPv6", addresses(n, true)),
    ]
}
fn battery(b: &linux::Battery) -> Stats {
    let energy = |v: Option<f64>| {
        v.map_or_else(
            || NA.into(),
            |n| tasker::local_format!("{n:.1} Вт·ч", "{n:.1} Wh"),
        )
    };
    vec![
        (tr("Заряд"), format!("{}%", b.percent)),
        (tr("Состояние"), battery_state(&b.status).to_owned()),
        (tr("Мощность"), watts(b.watts)),
        (tr("Здоровье"), b.health.map_or_else(|| NA.into(), percent)),
        (tr("Энергия"), energy(b.wh)),
        (tr("Полная ёмкость"), energy(b.full_wh)),
        (
            tr("Циклы"),
            b.cycles.map_or_else(|| NA.into(), |v| v.to_string()),
        ),
        (tr("Обновление"), tr("10 с").into()),
    ]
}
