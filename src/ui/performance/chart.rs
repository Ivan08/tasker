use super::*;
use tasker::lang::tr;

pub(super) struct DeviceChart<'a> {
    info: &'a Info,
    one: LineRef<'a>,
    two: LineRef<'a>,
    secondary: Color,
    now: Instant,
    pub max: f64,
}

impl<'a> DeviceChart<'a> {
    pub fn new(app: &'a App, key: &Device, info: &'a Info, t: Theme) -> Self {
        let (one, two) = app.chart_series(key);
        let max = if info.maximum > 0. {
            info.maximum
        } else {
            ceiling(top(one).max(top(two)).max(1024.))
        };
        let secondary = if *key == Device::Cpu {
            t.violet
        } else {
            t.blue
        };
        Self {
            info,
            one,
            two,
            secondary,
            now: app.snap.at,
            max,
        }
    }
    pub fn draw(&self, c: &mut Canvas, r: Rect, grid: (i32, i32)) -> Plot {
        let plot = Plot::new(r, self.now, self.max);
        plot.draw(
            c,
            (self.one, self.info.color),
            (self.two, self.secondary),
            grid,
        );
        plot
    }
    pub fn empty(&self) -> bool {
        self.one.is_none() && self.two.is_none()
    }
    fn stale(&self) -> bool {
        let Self { one, two, now, .. } = *self;
        [one, two].into_iter().flatten().all(|l| {
            l.back()
                .is_none_or(|p| now.saturating_duration_since(p.at) > WINDOW)
        })
    }
    fn entries(&self) -> [(&'static str, LineRef<'a>, Color); 2] {
        [
            (self.info.primary, self.one, self.info.color),
            (self.info.secondary, self.two, self.secondary),
        ]
    }
    fn label(&self, point: Option<&Point>) -> String {
        match point {
            Some(p) if p.at == self.now => self.info.unit.display(p.value),
            _ => NA.into(),
        }
    }
    pub fn short_legend(&self, c: &mut Canvas, legend: Rect) {
        let t = c.t;
        let mut x = legend.x;
        for (name, line, col) in self.entries() {
            if name.is_empty() || line.is_none() {
                continue;
            }
            let name = short_name(name);
            let value = self.label(line.and_then(|l| l.back()));
            let label = format!("{name}  {value}");
            c.round(rect(x, legend.mid() - 1, 12, 3), 1, col);
            c.left(
                legend.with_x(x + 18, legend.right() - x - 18),
                &label,
                12,
                t.label,
            );
            x += 35 + c.measure(&label, 12, false);
        }
    }
    fn legend(&self, c: &mut Canvas, legend: Rect) {
        let t = c.t;
        let seconds = SECONDS;
        let mut x = legend.x;
        for (name, line, col) in self.entries() {
            if let Some(p) = line.and_then(|l| l.back()) {
                let value = self.label(Some(p));
                let text = format!("{name}   {value}");
                let w = c.measure(&text, 13, false);
                c.round(rect(x, legend.mid() - 1, 16, 3), 1, col);
                c.left(legend.with_x(x + 23, w + 2), &text, 13, t.label);
                x += w + 49;
            }
        }
        c.right(
            legend.with_x(x, (legend.right() - x).max(0)),
            &tasker::local_format!("Последние {seconds:.0} с", "Last {seconds:.0} s"),
            12,
            t.muted,
        );
    }
    fn hover(&self, app: &App, c: &mut Canvas, plot: Plot) {
        let Self {
            now,
            one,
            two,
            info,
            secondary,
            ..
        } = *self;
        let r = plot.r;
        let t = c.t;
        if let Some((p, x, y)) = plot.nearest(c, one.or(two), app.input.pointer.0)
            && (app.input.pointer.0 - x).abs() <= (r.w * app.interval as i32 / 60000).max(10)
        {
            let diff = now.saturating_duration_since(p.at).as_secs_f64();
            let text = tasker::local_format!(
                "−{diff:.1} с     {}",
                "−{diff:.1} s     {}",
                info.unit.display(p.value)
            );
            let w = c.measure(&text, 13, true) + 22;
            c.marker(r, x, y, if one.is_some() { info.color } else { secondary });
            let bx = if x + w + 16 > r.right() {
                x - w - 10
            } else {
                x + 10
            };
            let b = rect(bx, (y - 37).clamp(r.y + 2, r.bottom() - 34), w, 30);
            c.motion.protect(c.physical(b));
            c.panel(b, 6, t.raised, t.border);
            c.center(b, &text, 13, t.text);
        }
    }
}

fn short_name(name: &str) -> &str {
    match name {
        "Самый загруженный движок" | "Busiest engine" => tr("Макс."),
        "Вне энергосбережения RC6" | "Outside RC6 power saving" => tr("Вне RC6"),
        "Макс. по DRM" | "DRM max" => "DRM",
        "Занято VRAM" | "VRAM used" => "VRAM",
        other => other,
    }
}

impl App {
    pub(super) fn big_chart(&mut self, c: &mut Canvas, info: &Info, r: Rect, compact: bool) {
        let t = c.t;
        let hit = self.hit(r, Cmd::Plot(PlotOp::Chart), "");

        let key = &self.history.selected;
        let chart = DeviceChart::new(self, key, info, t);
        if !compact {
            let top = rect(r.x, r.y - 27, r.w, 20);
            c.left(top, info.primary, 13, t.muted);
            c.right(top, &info.unit.display(chart.max), 12, t.muted);
        }
        let bg = mix(t.surface, info.color, 0.023);
        c.fill(r, bg);

        let grid = (
            if r.h > 180 { 5 } else { 3 },
            if r.w > 650 { 10 } else { 6 },
        );
        let plot = chart.draw(c, r, grid);
        if chart.stale() {
            c.center(r, self.waiting_for_device(key), 13, t.muted);
        }
        let legend = r.with_y(r.bottom() + if compact { 6 } else { 12 }, 21);

        chart.legend(c, legend);
        if hit {
            chart.hover(self, c, plot);
        }
    }
}
