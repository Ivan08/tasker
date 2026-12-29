use super::*;
use tasker::lang::tr;

impl App {
    pub(super) fn gpu_sensors(&mut self, c: &mut Canvas, id: &str, area: Rect) {
        let t = c.t;
        let Some(g) = self.snap.system.gpus.iter().find(|g| g.name == id) else {
            return;
        };
        let mut detail = Vec::new();
        if let Some(link) = &g.pcie {
            detail.push(format!("PCIe  {link}"));
        }
        if let Some(link) = &g.pcie_max {
            detail.push(tasker::local_format!("Макс.  {link}", "Max.  {link}"));
        }
        if let Some(n) = g.vram_reserved
            && n > 0
        {
            detail.push(tasker::local_format!(
                "Резерв VRAM  {}",
                "VRAM reserved  {}",
                bytes(n)
            ));
        }
        if let Some(p) = g.pstate {
            detail.push(tasker::local_format!("Режим  P{p}", "Mode  P{p}"));
        }
        if g.outside_rc6 {
            detail.push(tr("RC6 отражает время вне режима сна. Движки DRM учитывают только доступные процессы.").into());
        }
        let area = if detail.is_empty() {
            area
        } else {
            let info = detail.join("     ·     ");
            let b = area.with_y(area.y - 6, 24);
            c.left(b, &info, 12, t.label);
            self.hit(b, Cmd::Nothing, info);
            area.with_y(area.y + 27, area.h - 27)
        };
        self.sensor_grid(c, &Device::Gpu(id.to_owned()), area);
    }

    pub(super) fn sensor_grid(&mut self, c: &mut Canvas, key: &Device, area: Rect) {
        let t = c.t;
        let n = self.history.sensors.get(key).map_or(0, |lines| lines.len()) as i32;
        if n == 0 {
            c.center(
                area,
                tr("Драйвер пока не передал данные датчиков"),
                14,
                t.muted,
            );
            return;
        }

        let grid = SensorGrid::new(self, area, n);
        let gpu = match key {
            Device::Gpu(id) => self.snap.system.gpus.iter().find(|g| g.name == *id),
            _ => None,
        };
        for (i, (kind, series)) in self.history.sensors[key].iter().enumerate() {
            if let Some(b) = grid.cell(i as i32) {
                let reading =
                    Reading::new(kind, series, gpu, self.snap.system.host.max_mhz as f64, c.t);
                let hit = reading.paint(c, b, self);
                self.hits.push(hit);
            }
        }
        self.scrollbar(c, Scroll::Performance);
    }
}

struct SensorGrid {
    area: Rect,
    n: i32,
    cols: i32,
    height: i32,
    start: i32,
}
impl SensorGrid {
    fn new(app: &mut App, area: Rect, n: i32) -> Self {
        let cols = if n >= 14 && area.w >= 860 {
            4
        } else if n >= 8 && area.w >= 735 {
            3
        } else {
            2.min(n)
        };
        let rows = (n + cols - 1) / cols;
        let height = (area.h / rows).max(107);
        let start = app.scroll_range(
            Scroll::Performance,
            area,
            rows * height + area.h % height,
            height,
        ) / height;
        Self {
            area,
            n,
            cols,
            height,
            start,
        }
    }
    fn cell(&self, i: i32) -> Option<Rect> {
        let Self {
            area,
            n,
            cols,
            height,
            start,
        } = *self;
        let row = i / cols - start;
        let col = i % cols;
        if row < 0 || row >= area.h / height {
            return None;
        }
        let in_row = cols.min(n - (i / cols) * cols);
        let w = (area.w - 5) / in_row;
        Some(rect(
            area.x + col * w,
            area.y + row * height,
            w - 10,
            height - 10,
        ))
    }
}

struct Reading<'a> {
    kind: &'a Sensor,
    series: &'a VecDeque<Point>,
    label: std::borrow::Cow<'a, str>,
    color: Color,
    peak: f64,
    max: f64,
}
impl<'a> Reading<'a> {
    fn new(
        kind: &'a Sensor,
        series: &'a VecDeque<Point>,
        gpu: Option<&linux::Gpu>,
        cpu_limit: f64,
        t: Theme,
    ) -> Self {
        let (limit, color) = style(kind, gpu, cpu_limit, t);
        let peak = top(Some(series));
        let max = if limit > 0. && limit >= peak {
            limit
        } else {
            ceiling(peak)
        };

        let label = match kind {
            Sensor::Activity if gpu.is_some_and(|g| g.outside_rc6) => tr("Вне RC6").into(),
            Sensor::CoreTemp(package, core) => {
                tasker::local_format!("CPU {package} · Ядро {core}", "CPU {package} · Core {core}")
                    .into()
            }
            _ => kind.label().into(),
        };
        Self {
            kind,
            series,
            label,
            color,
            peak,
            max,
        }
    }
    fn paint(&self, c: &mut Canvas, b: Rect, app: &App) -> Hit {
        let (now, t, color) = (app.snap.at, c.t, self.color);
        let hot = b.contains(app.input.pointer);
        c.panel(
            b,
            7,
            if hot {
                t.raised
            } else {
                mix(t.bg, color, 0.035)
            },
            if hot { color } else { t.border },
        );
        self.header(c, b, now);
        let r = rect(b.x + 9, b.y + 33, b.w - 18, b.h - 43);

        let chart = Plot::new(r, now, self.max);
        chart.draw(c, (Some(self.series), color), (None, 0), (3, 6));
        let tip = self.tooltip(app, c, chart, hot);
        Hit {
            rect: b,
            cmd: Cmd::Plot(PlotOp::Chart),
            tip,
        }
    }
    fn header(&self, c: &mut Canvas, b: Rect, now: Instant) {
        let (kind, series, t, color) = (self.kind, self.series, c.t, self.color);
        let value = series
            .back()
            .filter(|p| p.at == now)
            .map_or_else(|| NA.into(), |p| kind.display(p.value));
        let vwidth = c.measure(&value, 13, true) + 7;
        c.left(
            rect(b.x + 12, b.y + 6, b.w - 24 - vwidth, 20),
            &self.label,
            12,
            t.label,
        );
        c.text(
            rect(b.right() - vwidth - 11, b.y + 6, vwidth, 20),
            &value,
            TextStyle::new(13, true, Align::Right),
            color,
        );
    }
    fn tooltip(&self, app: &App, c: &mut Canvas, chart: Plot, hot: bool) -> String {
        let (kind, series, label, peak, color) =
            (self.kind, self.series, &self.label, self.peak, self.color);
        let (now, r) = (chart.now, chart.r);
        if hot
            && let Some((point, x, y)) = chart.nearest(c, Some(series), app.input.pointer.0)
            && (app.input.pointer.0 - x).abs() <= (r.w * app.interval as i32 / 60000).max(8)
        {
            c.marker(r, x, y, color);
            return tasker::local_format!(
                "{label}   ·   −{:.1} с   ·   {}   ·   Пик {}",
                "{label}   ·   −{:.1} s   ·   {}   ·   Peak {}",
                now.saturating_duration_since(point.at).as_secs_f64(),
                kind.display(point.value),
                kind.display(peak)
            );
        }

        tasker::local_format!(
            "{label}   ·   Пик {}",
            "{label}   ·   Peak {}",
            kind.display(peak)
        )
    }
}
fn style(kind: &Sensor, gpu: Option<&linux::Gpu>, cpu_limit: f64, t: Theme) -> (f64, Color) {
    match kind {
        Sensor::PackageTemp
        | Sensor::CoreTemp(..)
        | Sensor::Temperature
        | Sensor::MemoryTemp
        | Sensor::Hotspot => (100., t.orange),
        Sensor::Watts => (gpu.and_then(|g| g.power_cap).unwrap_or(0.), t.green),
        Sensor::CpuClock => (cpu_limit, t.blue),
        Sensor::Voltage => (0., t.green),
        Sensor::VideoMemory => (
            gpu.and_then(|g| g.vram).unwrap_or_default() as f64,
            t.violet,
        ),
        Sensor::CoreClock | Sensor::MemoryClock | Sensor::Fan => (0., t.blue),
        Sensor::Activity | Sensor::Bandwidth => (100., t.pink),
        Sensor::Engine(_) => (100., t.blue),
    }
}
