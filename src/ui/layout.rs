use super::*;
use tasker::lang::tr;

mod navigation;
mod titlebar;
pub(super) fn interval(ms: u64) -> String {
    if ms == 500 {
        tr("0,5 с").into()
    } else {
        tasker::local_format!("{} с", "{} s", ms / 1000)
    }
}

impl App {
    pub(super) fn render(&mut self, c: &mut Canvas) {
        let t = c.t;
        let r = c.size;
        let pad = if r.w < 980 { 10 } else { 16 };
        // Most of the window will be covered by opaque panels. Clear only
        // chrome, margins and gaps instead of writing every pixel twice.
        if self.page == Page::Performance && self.views.all_charts {
            c.fill(r, t.bg);
        } else {
            c.fill(r.with_y(0, 120), t.bg);
            c.fill(r.with_y(r.bottom() - 49, 49), t.bg);
            c.fill(r.with_x(0, pad + 12), t.bg);
            c.fill(r.with_x(r.right() - pad - 12, pad + 12), t.bg);
        }
        let chrome = rect(0, 0, r.w, 55);
        self.titlebar(c, chrome, pad);
        let nav = rect(pad, 55, r.w - 2 * pad, 46);
        self.navigation(c, nav);
        let area = rect(
            pad,
            nav.bottom() + 6,
            r.w - pad * 2,
            r.h - nav.bottom() - 6 - 35,
        );
        self.page_body(c, area);
        self.status(c, rect(pad, r.h - 34, r.w - 2 * pad, 34));
        if !self.maximized {
            window_border(c, r);
        }
    }

    fn page_body(&mut self, c: &mut Canvas, area: Rect) {
        let t = c.t;
        if self.page != Page::Services && (!self.ready || self.snap.page != self.page) {
            c.panel(area, 10, t.surface, t.border);
            c.center(area, tr("Чтение системных данных…"), 15, t.muted);
        } else {
            match self.page {
                Page::Processes => self.process_body(c, area),
                Page::Performance => self.performance(c, area),
                Page::Connections => self.connections(c, area),
                Page::Services => self.services_page(c, area),
            }
        }
    }
    fn process_body(&mut self, c: &mut Canvas, mut area: Rect) {
        let t = c.t;
        if self.views.overview && area.h >= 438 {
            let h = if area.h >= 600 { 135 } else { 111 };
            c.fill(area.with_y(area.y + h - 12, 36), t.bg);
            self.summary(c, area.with_y(area.y, h));
            area.y += h + 12;
            area.h -= h + 12;
        }
        self.processes(c, area);
    }
    fn status(&mut self, c: &mut Canvas, r: Rect) {
        let t = c.t;
        let s = &self.snap.system;
        let x = r.x + 4;
        let text = if let Some(w) = &self.snap.warning {
            w.clone()
        } else {
            tasker::local_format!(
                "Процессов  {}     ·     Потоков  {}     ·     Время работы  {}",
                "Processes  {}     ·     Threads  {}     ·     Uptime  {}",
                compact_count(s.processes as u64),
                compact_count(s.threads),
                uptime(s.uptime)
            )
        };
        let end = if r.w > 850 {
            r.right() - 290
        } else {
            r.right() - 150
        };
        c.left(
            rect(x, r.y, end - x, r.h),
            &text,
            12,
            if self.snap.warning.is_some() {
                t.orange
            } else {
                t.muted
            },
        );

        self.identity_status(c, r);
    }
    fn identity_status(&self, c: &mut Canvas, r: Rect) {
        let t = c.t;
        let user = if linux::current_uid() == 0 {
            "root"
        } else {
            tr("Пользователь")
        };
        let x = r.right() - 122;
        c.icon(Icon::User, rect(x, r.mid() - 7, 15, 15), t.muted);
        c.left(rect(x + 21, r.y, 102, r.h), user, 12, t.muted);
        if r.w > 850 {
            let state = if self.paused {
                tr("Пауза")
            } else if self.frozen {
                tr("Порядок фиксирован")
            } else {
                tr("Обновляется")
            };
            let width = c.measure(state, 12, false);
            c.right(rect(x - 168, r.y, 141, r.h), state, 12, t.muted);
            c.dot(
                x - width - 37,
                r.mid(),
                3.,
                if self.paused || self.frozen {
                    t.orange
                } else {
                    t.green
                },
            );
            c.fill(rect(x - 13, r.mid() - 7, 1, 14), t.border);
        }
    }
}

fn window_border(c: &mut Canvas, r: Rect) {
    let t = c.t;
    for edge in [
        rect(0, 0, r.w, 1),
        rect(0, 0, 1, r.h),
        rect(0, r.bottom() - 1, r.w, 1),
        rect(r.right() - 1, 0, 1, r.h),
    ] {
        c.fill(edge, t.border);
    }
}
