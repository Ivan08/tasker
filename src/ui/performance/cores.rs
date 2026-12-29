use super::*;
use tasker::lang::tr;

impl App {
    pub(super) fn core_chart(&mut self, c: &mut Canvas, r: Rect) {
        let cores = &self.snap.system.cores;
        let hybrid = cores.iter().any(|c| c.kind == CoreKind::Performance)
            && cores.iter().any(|c| c.kind == CoreKind::Efficiency);
        if !hybrid {
            self.views.core_filter = CoreKind::Unknown;
        }
        let filter = self.views.core_filter;
        let visible = |c: &&linux::Cpu| filter == CoreKind::Unknown || c.kind == filter;
        let n = cores.iter().filter(visible).count().max(1) as i32;

        let cols = core_columns(n, r);
        let rows = (n + cols - 1) / cols;
        let cell_h = (r.h / rows).max(42);
        let start = self.scroll_range(Scroll::Performance, r, rows * cell_h + r.h % cell_h, cell_h)
            / cell_h;
        for (idx, cpu) in self.snap.system.cores.iter().filter(visible).enumerate() {
            let col = idx as i32 % cols;
            let row = idx as i32 / cols - start;
            let b = rect(
                r.x + col * (r.w + 7) / cols,
                r.y + row * cell_h,
                (r.w + 7) / cols - 7,
                cell_h - 6,
            );
            if row < 0 || b.bottom() > r.bottom() + 2 {
                continue;
            }

            let hit = self.paint_core(c, b, cpu, hybrid);
            self.hits.push(hit);
        }
        self.scrollbar(c, Scroll::Performance);
        self.core_legend(c, r, hybrid);
    }

    fn paint_core(&self, c: &mut Canvas, b: Rect, cpu: &linux::Cpu, hybrid: bool) -> Hit {
        let t = c.t;
        let hot = b.contains(self.input.pointer);
        let color = if hybrid && cpu.kind == CoreKind::Efficiency {
            t.green
        } else {
            t.blue
        };
        c.panel(
            b,
            5,
            if hot {
                t.raised
            } else {
                mix(t.bg, color, 0.04)
            },
            if hot { color } else { t.border },
        );

        let plot = Plot::new(b.inset(3, 3).with_y(b.y + 21, b.h - 24), self.snap.at, 100.);
        let kernel = if self.views.kernel {
            self.history.line(Series::CoreKernel(cpu.id))
        } else {
            None
        };
        plot.draw(
            c,
            (self.history.line(Series::Core(cpu.id)), color),
            (kernel, t.violet),
            (0, 0),
        );
        let tip = core_label(c, b, cpu, hybrid);
        Hit {
            rect: b,
            cmd: Cmd::Plot(PlotOp::Chart),
            tip,
        }
    }
    fn core_legend(&mut self, c: &mut Canvas, r: Rect, hybrid: bool) {
        let t = c.t;
        let legend = r.with_y(r.bottom() + 6, 20);
        let mut x = legend.x;
        if hybrid {
            x = self.core_filters(c, legend);
        } else {
            c.dot(x + 5, legend.mid(), 3., t.blue);
            c.left(legend.with_x(x + 15, 105), tr("Загрузка"), 12, t.label);
            x += 96;
        }
        if self.views.kernel {
            c.dot(x + 6, legend.mid(), 3., t.violet);
            c.left(legend.with_x(x + 16, 110), tr("Время ядра"), 12, t.label);
            x += 105;
        }
        let legend = legend.with_x(x, (legend.right() - x).max(0));
        c.right(legend, tr("Масштаб  0–100%"), 12, t.muted);
    }

    fn core_filters(&mut self, c: &mut Canvas, legend: Rect) -> i32 {
        let t = c.t;
        let filter = self.views.core_filter;
        let mut x = legend.x;
        for (kind, color, label) in [
            (CoreKind::Performance, t.blue, tr("P · Производительные")),
            (CoreKind::Efficiency, t.green, tr("E · Эффективные")),
        ] {
            let w = c.measure(label, 12, false) + 32;
            let b = legend.with_x(x, w - 5);
            let tip = if filter == kind {
                tr("Показать все ядра").into()
            } else {
                tasker::local_format!("Только {}-ядра", "{} cores only", kind.label())
            };
            let hot = self.hit(b, Cmd::Plot(PlotOp::CoreFilter(kind)), tip);
            if filter == kind || hot {
                c.round(b, 5, if hot { t.hover } else { t.active });
            }
            c.dot(x + 8, legend.mid(), 3., color);
            c.left(b.with_x(x + 17, w - 22), label, 12, t.label);
            x += w;
        }
        x
    }
}

fn core_columns(n: i32, r: Rect) -> i32 {
    let cols =
        (((n as f64 * r.w as f64 / (r.h as f64 * 2.35)).sqrt().round() as i32).max(1)).min(n);
    (cols - 1..=cols + 1)
        .filter(|v| *v > 0 && *v <= n && n % v == 0)
        .min_by_key(|v| (v - cols).abs())
        .unwrap_or(cols)
}
fn core_label(c: &mut Canvas, b: Rect, cpu: &linux::Cpu, hybrid: bool) -> String {
    let t = c.t;
    let head = b.inset(7, 0).with_y(b.y + 4, 16);
    let name = if hybrid && cpu.kind != CoreKind::Unknown {
        format!("CPU {} · {}", cpu.id, cpu.kind.label())
    } else {
        format!("CPU {}", cpu.id)
    };
    let short = if hybrid && head.w < 112 {
        format!("{} {}", cpu.kind.label(), cpu.id)
    } else {
        name.clone()
    };
    c.strong(head, &short, 11, t.label);
    if head.w > c.measure(&short, 11, true) + 46 {
        c.right(head, &percent(cpu.usage), 11, t.text);
    }
    tasker::local_format!(
        "{}    {}    {}    Ядро {}",
        "{}    {}    {}    Core {}",
        name,
        percent(cpu.usage),
        frequency(cpu.mhz),
        percent(cpu.kernel)
    )
}
