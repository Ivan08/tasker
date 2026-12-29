use super::*;

struct Layout {
    area: Rect,
    cols: i32,
    height: i32,
    compact: bool,
    color: Color,
}
impl Layout {
    fn new(r: Rect, stats: &mut Stats, show_cores: bool, color: Color) -> Self {
        let compact = r.h < 515;
        let stats_cols = if r.w < 615 || (!compact && r.w < 695) {
            3
        } else {
            4
        };
        if compact && show_cores {
            stats.truncate(stats_cols as usize);
        }
        let stats_rows = (stats.len() as i32 + stats_cols - 1) / stats_cols;
        let row_height = if compact {
            53.min((r.h - 159) / stats_rows.max(1)).max(39)
        } else if r.h > 620 {
            76
        } else {
            65
        };
        let stats_area = r.with_y(
            r.bottom() - row_height * stats_rows,
            row_height * stats_rows,
        );
        Self {
            area: stats_area,
            cols: stats_cols,
            height: row_height,
            compact,
            color,
        }
    }
    fn chart(&self, r: Rect, title: Rect) -> Rect {
        let (stats_area, compact) = (self.area, self.compact);
        let plot_top = title.bottom() + if compact { 12 } else { 32 };
        rect(
            r.x,
            plot_top,
            r.w,
            (stats_area.y - plot_top - if compact { 42 } else { 63 }).max(65),
        )
    }
    fn paint(&self, app: &mut App, c: &mut Canvas, stats: &Stats) {
        let Self {
            area: stats_area,
            cols: stats_cols,
            height: row_height,
            ..
        } = *self;
        let t = c.t;
        c.fill(
            rect(stats_area.x, stats_area.y - 4, stats_area.w, 1),
            t.border,
        );
        for (i, (label, value)) in stats.iter().enumerate() {
            let col = i as i32 % stats_cols;
            let row = i as i32 / stats_cols;
            let cell = rect(
                stats_area.x + col * stats_area.w / stats_cols,
                stats_area.y + row * row_height,
                stats_area.w / stats_cols - 12,
                row_height,
            );
            let hot = app.hit(cell, Cmd::Nothing, format!("{label} · {value}"));
            if hot {
                c.round(cell.inset(0, 3), 5, t.raised);
            }
            self.draw_value(c, cell, (label, value), row);
        }
    }
    fn draw_value(&self, c: &mut Canvas, cell: Rect, (label, value): (&str, &str), row: i32) {
        let compact = self.compact;
        let t = c.t;
        let label_box = cell.with_y(cell.mid() - 21, 17);
        c.left(label_box, label, 12, t.muted);
        let sz = if compact {
            16
        } else if row == 0 {
            21
        } else {
            17
        };
        let sz = if c.measure(value, sz, true) > cell.w {
            13
        } else {
            sz
        };
        c.strong(
            cell.with_y(cell.mid() - 2, 24),
            value,
            sz,
            if row == 0 && cell.x == self.area.x {
                self.color
            } else {
                t.text
            },
        );
    }
}

impl App {
    pub(super) fn device_panel(&mut self, c: &mut Canvas, r: Rect, info: &Info) {
        let key = self.history.selected.clone();
        let title = self.panel_title(c, r, info);
        let body = r.with_y(title.bottom() + 12, r.bottom() - title.bottom() - 12);
        if key == Device::Cpu && self.views.cpu_view == CpuView::Sensors {
            return self.sensor_grid(c, &key, body);
        }
        if let Device::Gpu(id) = &key {
            match self.views.gpu_view {
                GpuView::Sensors => return self.gpu_sensors(c, id, body),
                GpuView::Processes => return self.gpu_processes(c, id, body),
                GpuView::Overview => {}
            }
        }
        let show_cores = key == Device::Cpu && self.views.cpu_view == CpuView::Cores;
        let mut stats = Source::lookup(&key, &self.snap.system)
            .map(Source::stats)
            .unwrap_or_default();
        let layout = Layout::new(r, &mut stats, show_cores, info.color);
        let chart = layout.chart(r, title);
        if show_cores {
            self.core_chart(c, chart);
        } else {
            self.big_chart(c, info, chart, layout.compact);
        }
        layout.paint(self, c, &stats);
    }
    fn panel_title(&mut self, c: &mut Canvas, r: Rect, info: &Info) -> Rect {
        let t = c.t;
        let title = rect(r.x, r.y, r.w, 40);
        let w = (c.measure(&info.title, 23, true) + 48).min(r.w * 2 / 3);
        c.icon(info.icon, rect(r.x, title.mid() - 12, 24, 24), info.color);
        c.strong(rect(r.x + 33, r.y, w - 33, 40), &info.title, 23, t.text);
        c.right(rect(r.x + w, r.y, r.w - w, 40), &info.model, 14, t.label);
        self.hit(
            title,
            Cmd::Window(WindowOp::Menu(MenuKind::Device)),
            tasker::local_format!("{} · Выбрать устройство", "{} · Select device", info.model),
        );
        title
    }
}
