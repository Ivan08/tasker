use super::*;
use tasker::lang::tr;

struct Overview {
    n: i32,
    cols: i32,
    step: i32,
    start: i32,
    right: i32,
}
impl Overview {
    fn new(app: &mut App, r: Rect, n: i32) -> Self {
        // Prefer complete rows, with room for a title, current readings and a legend.
        let max_cols = (r.w / 304).clamp(1, 6).min(n);
        let cols = (1..=max_cols)
            .min_by_key(|&cols| {
                let rows = (n + cols - 1) / cols;
                let (w, h) = (r.w / cols, r.h / rows);
                (w - h * 2).abs() + (cols * rows - n) * 28 + (157 - h).max(0) * 12
            })
            .unwrap_or(1);
        let rows = (n + cols - 1) / cols;
        let visible_rows = rows.min(((r.h + 10) / 155).max(1));
        let step = (r.h + 10) / visible_rows;
        let start = app.scroll_range(
            Scroll::Performance,
            r,
            rows * step + (r.h + 10) % step - 10,
            step,
        ) / step;
        let right = if rows * step > r.h + 10 { 9 } else { 0 };
        Self {
            n,
            cols,
            step,
            start,
            right,
        }
    }
    fn cell(&self, r: Rect, i: i32) -> Option<Rect> {
        let Self {
            n,
            cols,
            step,
            start,
            right,
        } = *self;
        let row = i / cols - start;
        if row < 0 || (row + 1) * step > r.h + 10 {
            return None;
        }
        let count = (n - i / cols * cols).min(cols);
        let col = i % cols;
        let w = r.w - right + 10;
        let x = col * w / count;
        Some(rect(
            r.x + x,
            r.y + row * step,
            (col + 1) * w / count - x - 10,
            step - 10,
        ))
    }
}

impl App {
    pub(super) fn chart_overview(&mut self, c: &mut Canvas, r: Rect, devices: &[(Device, Info)]) {
        let grid = Overview::new(self, r, devices.len() as i32);
        for (i, (key, info)) in devices.iter().enumerate() {
            if let Some(b) = grid.cell(r, i as i32) {
                self.overview_card(c, b, key, info);
            }
        }
        self.scrollbar(c, Scroll::Performance);
    }
    fn overview_card(&mut self, c: &mut Canvas, b: Rect, key: &Device, info: &Info) {
        let t = c.t;
        let hot = self.hit(b, Cmd::Plot(PlotOp::Device(key.clone())), &info.model);

        let header = card_header(c, b, info, hot);
        let chart = DeviceChart::new(self, key, info, t);
        let graph = rect(header.x, b.y + 58, header.w, b.h - 90);
        let cap = info.unit.display(chart.max);
        let cap_width = c.measure(&cap, 12, false) + 12;
        let sub = header.with_y(header.bottom(), 20);
        c.left(
            sub.with_x(sub.x, sub.w - cap_width),
            &info.value,
            13,
            t.label,
        );
        c.right(sub, &cap, 12, t.muted);
        c.fill(graph, mix(t.bg, info.color, 0.038));
        chart.draw(c, graph, (3, 6));
        if chart.empty() {
            c.center(graph, tr("Нет показаний"), 12, t.muted);
        }
        let legend = header.with_y(graph.bottom() + 5, 20);
        chart.short_legend(c, legend);
    }
}
fn card_header(c: &mut Canvas, b: Rect, info: &Info, hot: bool) -> Rect {
    let t = c.t;
    c.panel(
        b,
        10,
        if hot { t.raised } else { t.surface },
        if hot { info.color } else { t.border },
    );
    let header = b.inset(13, 0).with_y(b.y + 9, 23);
    c.icon(
        info.icon,
        rect(header.x, header.mid() - 9, 18, 18),
        info.color,
    );
    c.strong(
        header.with_x(header.x + 25, header.w - 43),
        &info.title,
        15,
        t.text,
    );
    c.icon(
        Icon::Right,
        rect(header.right() - 16, header.mid() - 7, 14, 14),
        if hot { info.color } else { t.muted },
    );
    header
}
