use super::*;
use tasker::lang::tr;

impl App {
    pub(super) fn titlebar(&mut self, c: &mut Canvas, r: Rect, pad: i32) {
        let t = c.t;
        self.hit(r, Cmd::Window(WindowOp::Drag), "");
        c.icon(Icon::Mark, rect(pad + 3, r.mid() - 14, 28, 28), 0);
        c.strong(rect(pad + 41, 0, 106, 54), "Tasker", 19, t.text);
        let x = self.window_buttons(c, r);
        let x = self.app_tools(c, x);
        let x = self.interval_menu(c, x);
        let w = (r.w * 35 / 100).min(470).min(x - 177);
        let search = rect((r.cx() - w / 2).min(x - w - 16).max(134), 10, w, 35);
        self.search_box(c, search);
    }

    fn window_buttons(&mut self, c: &mut Canvas, r: Rect) -> i32 {
        let t = c.t;
        let mut x = r.right() - 6;
        for (cmd, icon, tip) in [
            (Cmd::Window(WindowOp::Close), Icon::Close, tr("Закрыть")),
            (
                Cmd::Window(WindowOp::Maximize),
                if self.maximized {
                    Icon::Restore
                } else {
                    Icon::Maximize
                },
                tr("Развернуть или восстановить"),
            ),
            (
                Cmd::Window(WindowOp::Minimize),
                Icon::Minimize,
                tr("Свернуть"),
            ),
        ] {
            x -= 38;
            let area = rect(x, 7, 38, 38);
            let close = cmd == Cmd::Window(WindowOp::Close);
            let hot = self.hit(area, cmd, tip);
            if hot {
                c.round(area, 6, if close { 0xcf394e } else { t.hover });
            }
            c.icon(
                icon,
                rect(area.cx() - 8, area.mid() - 8, 16, 16),
                if close && hot { 0xffffff } else { t.label },
            );
        }
        x -= 10;
        c.fill(rect(x, r.mid() - 10, 1, 20), t.border);
        x
    }
    fn app_tools(&mut self, c: &mut Canvas, mut x: i32) -> i32 {
        x -= 45;
        self.tool(
            c,
            rect(x, 10, 34, 34),
            Icon::More,
            Control::new(
                tr("Вид и горячие клавиши"),
                Cmd::Window(WindowOp::Menu(MenuKind::Options)),
            ),
        );
        x -= 36;
        self.tool(
            c,
            rect(x, 10, 34, 34),
            Icon::Settings,
            Control::new(
                tr("Настройки"),
                Cmd::Window(WindowOp::Extra(ExtraOp::Settings)),
            ),
        );
        x -= 44;
        let toggle = rect(x, 10, 34, 34);
        self.tool(
            c,
            toggle,
            if self.paused { Icon::Play } else { Icon::Pause },
            Control::new(
                if self.paused {
                    tr("Продолжить обновление · Пробел")
                } else {
                    tr("Пауза · Пробел")
                },
                Cmd::Control(ControlOp::Pause),
            )
            .active(self.paused),
        );
        x
    }
    fn interval_menu(&mut self, c: &mut Canvas, mut x: i32) -> i32 {
        let t = c.t;
        let w = if self.paused { 92 } else { 82 };
        x -= w;
        let live = rect(x, 10, w, 34);
        let hot = self.hit(
            live,
            Cmd::Window(WindowOp::Menu(MenuKind::Interval)),
            tr("Интервал обновления"),
        );
        if hot {
            c.round(live, 6, t.hover);
        }
        c.dot(
            live.x + 12,
            live.mid(),
            3.4,
            if self.paused { t.orange } else { t.green },
        );
        let text = if self.paused {
            tr("Пауза").into()
        } else {
            interval(self.interval)
        };
        c.center(rect(live.x + 18, 10, w - 38, 34), &text, 13, t.label);
        c.icon(
            Icon::Down,
            rect(live.right() - 21, live.mid() - 7, 14, 14),
            t.muted,
        );
        x
    }
    fn search_box(&mut self, c: &mut Canvas, r: Rect) {
        let t = c.t;
        self.hit(r, Cmd::Control(ControlOp::Search), tr("Поиск · Ctrl+F"));
        let filtered = !self.query().is_empty();
        c.panel(
            r,
            8,
            t.surface,
            if self.searching || filtered {
                t.accent
            } else if r.contains(self.input.pointer) {
                t.subtle
            } else {
                t.border
            },
        );
        c.icon(
            if filtered { Icon::Filter } else { Icon::Search },
            rect(r.x + 11, r.mid() - 9, 18, 18),
            if self.searching || filtered {
                t.accent
            } else {
                t.muted
            },
        );
        let text = self.search_hint(c, r);
        self.paint_query(c, text);
    }
    fn search_hint(&mut self, c: &mut Canvas, r: Rect) -> Rect {
        let t = c.t;
        let hint = match self.page {
            Page::Processes => tr("Поиск по имени, PID, пути или владельцу"),
            Page::Connections => tr("Порт, IP-адрес, PID или процесс"),
            Page::Performance => tr("Поиск устройств"),
            Page::Services => tr("Поиск по имени"),
        };
        let empty = self.query().is_empty();
        let badge = empty && !self.searching && r.w > 330;
        let text = rect(r.x + 37, r.y, r.w - if badge { 104 } else { 71 }, r.h);
        if empty {
            c.left(text, hint, 13, t.muted);
            if badge {
                let b = rect(r.right() - 59, r.mid() - 10, 50, 21);
                c.panel(b, 5, t.raised, t.border);
                c.center(b, "Ctrl F", 11, t.muted);
            }
        } else {
            self.tool(
                c,
                rect(r.right() - 30, r.mid() - 13, 26, 26),
                Icon::Close,
                Control::new(tr("Очистить · Esc"), Cmd::Control(ControlOp::Clear)),
            );
        }
        text
    }
    fn paint_query(&mut self, c: &mut Canvas, text: Rect) {
        let t = c.t;
        let query = self.query();
        let caret = query.floor_char_boundary(self.caret.min(query.len()));
        let mut start = caret;
        let mut advance = 0.;
        for (i, ch) in query[..caret].char_indices().rev() {
            let w = c.advance(ch, 13);
            if advance + w + 4. > text.w as f32 {
                break;
            }
            advance += w;
            start = i;
        }
        let caret_x = advance.round() as i32;
        if self.searching && self.search_all && !query.is_empty() {
            let width = c.measure(&query[start..], 13, false);
            c.fill(
                rect(text.x - 1, text.mid() - 10, width.min(text.w) + 2, 21),
                t.active,
            );
        }
        c.left(text, &query[start..], 13, t.text);
        if self.searching && !self.search_all {
            c.fill(rect(text.x + caret_x, text.mid() - 8, 1, 17), t.accent);
        }
        self.search_start = start;
    }
}
