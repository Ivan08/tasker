use super::*;
use linux::Rates;
use tasker::lang::tr;

#[derive(Clone, Copy)]
pub(super) struct Metric {
    pub(super) name: &'static str,
    pub(super) series: Series,
    pub(super) value: Option<f64>,
    pub(super) other: Option<f64>,
}

pub(super) fn metrics(u: Resources) -> [Metric; 6] {
    use Series::*;
    let single = |name, series, value| Metric {
        name,
        series,
        value,
        other: None,
    };
    let pair = |name, series, rates: Option<Rates>| Metric {
        name,
        series,
        value: rates.map(|r| r.input),
        other: rates.map(|r| r.output),
    };
    [
        single("CPU", TaskCpu, Some(u.cpu)),
        single(tr("Память"), TaskRam, Some(u.rss as f64)),
        pair(tr("Диск"), TaskRead, u.io),
        pair(tr("Сеть TCP"), TaskRx, u.tcp),
        single("GPU", TaskGpu, u.gpu),
        single(tr("Память GPU"), TaskVram, u.gpu_memory.map(|n| n as f64)),
    ]
}

impl Metric {
    pub(super) fn style(self, t: Theme) -> (Icon, Color) {
        match self.series {
            Series::TaskCpu => (Icon::Cpu, t.blue),
            Series::TaskRam => (Icon::Memory, t.violet),
            Series::TaskRead => (Icon::Disk, t.orange),
            Series::TaskRx => (Icon::Network, t.green),
            Series::TaskGpu => (Icon::Gpu, t.pink),
            _ => (Icon::Memory, t.pink),
        }
    }
    pub(super) fn second(self) -> Option<Series> {
        match self.series {
            Series::TaskRead => Some(Series::TaskWrite),
            Series::TaskRx => Some(Series::TaskTx),
            _ => None,
        }
    }
    pub(super) fn format(self, v: f64) -> String {
        match self.series {
            Series::TaskCpu | Series::TaskGpu => percent(v),
            Series::TaskRead | Series::TaskRx => speed(v),
            _ => bytes(v as u64),
        }
    }
    pub(super) fn directions(self) -> Option<(String, String)> {
        Some((speed(self.value?), speed(self.other?)))
    }
    pub(super) fn text(self) -> String {
        if let Some((down, up)) = self.directions() {
            format!("↓ {down}   ↑ {up}")
        } else {
            self.value
                .map_or_else(|| NA.to_string(), |v| self.format(v))
        }
    }
    pub(super) fn tip(self) -> String {
        match self.series {
            Series::TaskCpu => tr("Доля общей мощности CPU").into(),
            Series::TaskRam => tr("Резидентная память (RSS)").into(),
            Series::TaskGpu => tr("Наиболее загруженный движок GPU процесса").into(),
            Series::TaskVram => tr("Видеопамять и память встроенных GPU").into(),
            Series::TaskRead => self.directions().map_or_else(
                || tr("Нет доступных счётчиков диска").into(),
                |(a, b)| tasker::local_format!("Чтение {a} · Запись {b}", "Read {a} · Write {b}"),
            ),
            _ => self.directions().map_or_else(
                || tr("Нет доступных счётчиков TCP").into(),
                |(a, b)| tasker::local_format!("Приём {a} · Отдача {b}", "Received {a} · Sent {b}"),
            ),
        }
    }
}
