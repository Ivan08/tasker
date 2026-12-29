use super::*;
use tasker::lang::{english, tr};

fn option(op: ExtraOp) -> Cmd {
    Cmd::Window(WindowOp::Extra(op))
}

impl App {
    pub(super) fn settings_panel(&mut self, c: &mut Canvas, r: Rect, body: Rect) {
        let t = c.t;
        let labels = [
            tr("Тема"),
            tr("Цветовая схема"),
            tr("Язык"),
            tr("Интервал обновления"),
        ];
        for (i, label) in labels.iter().enumerate() {
            let row = body.with_y(body.y + i as i32 * 64, 56);
            c.strong(row.with_x(row.x, 165), label, 13, t.label);
            let choices = rect(row.x + 172, row.y + 8, row.w - 172, 40);
            match i {
                0 => self.themes(c, choices),
                1 => self.palettes(c, choices),
                2 => self.languages(c, choices),
                _ => self.intervals(c, choices),
            }
            if i < 3 {
                c.fill(body.with_y(row.bottom() + 3, 1), t.rule);
            }
        }
        c.fill(r.with_y(r.bottom() - 65, 1), t.border);
        self.button(
            c,
            rect(r.right() - 120, r.bottom() - 49, 120, 34),
            Control::new(tr("Готово"), Cmd::Dialog(DialogOp::Cancel)).active(true),
        );
    }
    fn themes(&mut self, c: &mut Canvas, r: Rect) {
        for (i, (light, name, icon)) in [
            (false, tr("Тёмная"), Icon::Moon),
            (true, tr("Светлая"), Icon::Sun),
        ]
        .into_iter()
        .enumerate()
        {
            let b = cell(r, i, 2);
            let active = self.light == light;
            let cmd = if active {
                Cmd::Nothing
            } else {
                Cmd::Window(WindowOp::Light)
            };
            self.button(c, b, Control::new(name, cmd).active(active));
            c.icon(
                icon,
                rect(b.x + 13, b.mid() - 8, 16, 16),
                if active { c.t.accent } else { c.t.muted },
            );
        }
    }
    fn palettes(&mut self, c: &mut Canvas, r: Rect) {
        for (i, name) in ["Синий", "Мята", "Сирень", "Янтарь"]
            .into_iter()
            .enumerate()
        {
            let b = cell(r, i, 4);
            let color = Theme::new(self.light).palette(i).accent;
            let active = self.views.prefs.palette == i;
            let hot = self.hit(b, option(ExtraOp::Palette(i)), tr(name));
            let bg = if active {
                c.t.active
            } else if hot {
                c.t.hover
            } else {
                c.t.raised
            };
            c.panel(b, 7, bg, if active { color } else { c.t.border });
            c.dot(b.x + 14, b.mid(), 6., color);
            c.center(b.with_x(b.x + 21, b.w - 23), tr(name), 12, c.t.text);
        }
    }
    fn languages(&mut self, c: &mut Canvas, r: Rect) {
        for (i, name) in ["Русский", "English"].into_iter().enumerate() {
            self.button(
                c,
                cell(r, i, 2),
                Control::new(name, option(ExtraOp::Language(i == 1))).active(english() == (i == 1)),
            );
        }
    }
    fn intervals(&mut self, c: &mut Canvas, r: Rect) {
        for (i, ms) in INTERVALS.into_iter().enumerate() {
            self.button(
                c,
                cell(r, i, 4),
                Control::new(&layout::interval(ms), Cmd::Control(ControlOp::Interval(ms)))
                    .active(self.interval == ms),
            );
        }
    }
}
fn cell(r: Rect, i: usize, n: i32) -> Rect {
    let step = (r.w + 6) / n;
    rect(r.x + step * i as i32, r.y, step - 6, r.h)
}
