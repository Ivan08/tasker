use super::*;
use metrics::Metric;

impl App {
    pub(in crate::ui) fn process_numbers(
        &mut self,
        c: &mut Canvas,
        area: Rect,
        key: ProcessKey,
        usage: Resources,
    ) {
        let items = metrics(usage);
        let step = area.h / items.len() as i32;
        for (i, m) in items.into_iter().enumerate() {
            let r = area.with_y(area.y + i as i32 * step, step);
            self.process_metric(c, r, key, m);
        }
    }
    fn process_metric(&mut self, c: &mut Canvas, r: Rect, key: ProcessKey, m: Metric) {
        let t = c.t;
        let (icon, color) = m.style(t);
        let link = m.series == Series::TaskRx;
        let cmd = if link {
            Cmd::Socket(SocketOp::JumpSockets(key))
        } else {
            Cmd::Nothing
        };
        let tip = if link {
            tasker::local_format!(
                "{}   ·   Открыть подключения",
                "{}   ·   Open connections",
                m.tip()
            )
        } else {
            m.tip()
        };
        if self.hit(r, cmd, tip) && link {
            c.round(r.inset(-4, 0), 4, t.hover);
        }
        c.icon(icon, rect(r.x, r.mid() - 8, 16, 16), color);
        let name_w = c.measure(m.name, 12, false) + 4;
        c.left(
            r.with_x(r.x + 23, name_w),
            m.name,
            12,
            if link { t.accent } else { t.label },
        );
        m.number(c, r.with_x(r.x + 23 + name_w, r.w - 23 - name_w));
    }
}
impl Metric {
    fn number(self, c: &mut Canvas, value: Rect) {
        let t = c.t;
        let s = self.text();
        let size = if c.measure(&s, 13, true) > value.w {
            11
        } else {
            13
        };
        c.text(
            value,
            &s,
            TextStyle::new(size, true, Align::Right),
            if self.value.is_some() {
                t.text
            } else {
                t.muted
            },
        );
    }
}
