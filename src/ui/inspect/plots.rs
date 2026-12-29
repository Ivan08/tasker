use super::metrics::Metric;
use super::*;
use crate::ui::charts::{Plot, ceiling, top};
use std::collections::VecDeque;
use tasker::lang::tr;

struct Card {
    metric: Metric,
    color: Color,
    head: Rect,
    graph: Rect,
    right: i32,
    hot: bool,
    compact: bool,
}

impl App {
    pub(super) fn process_charts(
        &mut self,
        c: &mut Canvas,
        area: Rect,
        now: Instant,
        usage: Resources,
    ) {
        let gap = if area.h >= 390 { 12 } else { 8 };
        let width = (area.w - gap) / 2;
        for (i, m) in metrics(usage).into_iter().enumerate() {
            let i = i as i32;
            let y = area.y + i / 2 * (area.h + gap) / 3;
            let bottom = area.y + (i / 2 + 1) * (area.h + gap) / 3 - gap;
            let b = rect(area.x + i % 2 * (width + gap), y, width, bottom - y);

            let card = Card::draw_frame(c, b, m, b.contains(self.input.pointer));
            let tip = card.plot(self, c, now);
            self.hits.push(Hit {
                rect: b,
                cmd: Cmd::Plot(PlotOp::Chart),
                tip,
            });
        }
    }
}

impl Card {
    fn draw_frame(c: &mut Canvas, b: Rect, m: Metric, hot: bool) -> Self {
        let t = c.t;
        let (icon, color) = m.style(t);
        let compact = b.h < 113;
        let pad = if compact { 8 } else { 12 };
        c.panel(
            b,
            8,
            mix(t.surface, color, 0.025),
            if hot { color } else { t.border },
        );
        let head = b.inset(pad, 0).with_y(
            b.y + if compact { 1 } else { 4 },
            if compact { 27 } else { 32 },
        );
        c.icon(icon, rect(head.x, head.mid() - 8, 16, 16), color);
        c.strong(head.with_x(head.x + 24, 114), m.name, 13, t.text);

        let right = Self::readout(c, head, m, compact);
        let graph = rect(
            head.x,
            head.bottom() + 1,
            head.w,
            b.bottom() - head.bottom() - pad - 1,
        );
        Self {
            metric: m,
            color,
            head,
            graph,
            right,
            hot,
            compact,
        }
    }

    fn readout(c: &mut Canvas, head: Rect, m: Metric, compact: bool) -> i32 {
        let t = c.t;
        let (_, color) = m.style(t);
        let mut right = head.right();
        if let Some((down, up)) = m.directions() {
            for (arrow, text, col) in [(Icon::ArrowUp, up, t.blue), (Icon::ArrowDown, down, color)]
            {
                let w = c.measure(&text, 12, true) + 3;
                c.text(
                    head.with_x(right - w, w),
                    &text,
                    TextStyle::new(12, true, Align::Right),
                    t.text,
                );
                c.icon(arrow, rect(right - w - 17, head.mid() - 7, 14, 14), col);
                right -= w + 27;
            }
        } else {
            let size = if compact { 14 } else { 16 };
            let text = m.text();
            c.text(
                head.with_x(head.cx(), head.w / 2),
                &text,
                TextStyle::new(size, true, Align::Right),
                if m.value.is_some() { color } else { t.muted },
            );
            right -= c.measure(&text, size, true) + 10;
        }
        right
    }

    fn plot(&self, app: &App, c: &mut Canvas, now: Instant) -> String {
        let (m, graph, t) = (self.metric, self.graph, c.t);
        let one = app.history.line(m.series);
        let two = m.second().and_then(|series| app.history.line(series));
        let mut tip = m.tip();
        if one.is_none() && two.is_none() {
            c.center(graph, tr("Нет данных"), 12, t.muted);
        } else {
            let peak = top(one).max(top(two));
            let max = match m.series {
                Series::TaskCpu | Series::TaskGpu => ceiling(peak * 1.05).clamp(1., 100.),
                Series::TaskRead | Series::TaskRx => ceiling(peak.max(1024.)),
                _ => (peak * 1.12).max(1.),
            };
            let scale = tasker::local_format!("до {}", "up to {}", m.format(max));
            self.scale(c, &scale);
            let plot = Plot::new(graph, now, max);
            plot.draw(
                c,
                (one, self.color),
                (two, t.blue),
                (if self.compact { 2 } else { 3 }, 6),
            );
            if self.hot {
                if let Some(sample) = self.hover(app, c, plot, (one, two)) {
                    tip = sample;
                }
                tip.push_str(&tasker::local_format!(
                    "   ·   Шкала {scale}",
                    "   ·   Scale {scale}"
                ));
            }
        }
        tip
    }

    fn scale(&self, c: &mut Canvas, scale: &str) {
        let (head, right, m, t) = (self.head, self.right, self.metric, c.t);
        let x = head.x + 35 + c.measure(m.name, 13, true);
        if right - x > c.measure(scale, 11, false) + 6 {
            c.left(head.with_x(x, right - x), scale, 11, t.muted);
        }
    }
    fn hover(
        &self,
        app: &App,
        c: &mut Canvas,
        plot: Plot,
        (one, two): (Samples<'_>, Samples<'_>),
    ) -> Option<String> {
        let (m, graph, color, now) = (self.metric, self.graph, self.color, plot.now);
        if graph.contains(app.input.pointer)
            && let Some((p, x, y)) = plot.nearest(c, one, app.input.pointer.0)
            && (x - app.input.pointer.0).abs() <= (graph.w * app.interval as i32 / 60000).max(8)
        {
            let second = two
                .and_then(|s| s.iter().find(|q| q.at == p.at))
                .map(|q| q.value);
            let sample = Metric {
                value: Some(p.value),
                other: second,
                ..m
            };
            c.marker(graph, x, y, color);
            Some(tasker::local_format!(
                "{}   ·   −{:.1} с   ·   {}",
                "{}   ·   −{:.1} s   ·   {}",
                m.name,
                now.saturating_duration_since(p.at).as_secs_f64(),
                sample.text()
            ))
        } else {
            None
        }
    }
}
type Samples<'a> = Option<&'a VecDeque<Point>>;
