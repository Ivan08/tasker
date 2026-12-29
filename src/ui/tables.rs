use super::*;
use tasker::lang::tr;
use tasker::linux::{Process, SocketState};

mod connections;
mod details;
mod hardware;
mod processes;
mod sockets;
mod tasks;
mod treemap;

fn columns<T: Copy>(
    r: Rect,
    list: &[T],
    width: impl Fn(T) -> i32,
    first: usize,
) -> (Vec<(T, Rect)>, bool) {
    let extra = if list.iter().copied().map(&width).sum::<i32>() > r.w - 10 {
        42
    } else {
        0
    };
    let mut available = r.w - 10 - extra;
    let min = width(list[0]).min(r.w / 2);
    let mut visible = vec![];
    let skip = if extra > 0 {
        first.min(list.len().saturating_sub(2))
    } else {
        0
    };
    for &col in list.iter().skip(1 + skip) {
        let w = width(col);
        if available - w < min {
            break;
        }
        visible.push((col, w));
        available -= w;
    }
    let mut result = vec![(list[0], r.with_x(r.x, available))];
    let mut x = r.x + available;
    for (col, w) in visible {
        result.push((col, r.with_x(x, w)));
        x += w;
    }
    (result, extra > 0)
}

struct Header<'a> {
    label: &'a str,
    right: bool,
    descending: Option<bool>,
}
impl Header<'_> {
    fn draw(self, c: &mut Canvas, r: Rect) {
        let Self {
            label,
            right,
            descending,
        } = self;
        let active = descending.is_some();
        let t = c.t;
        let col = if active { t.accent } else { t.muted };
        let align = if right { Align::Right } else { Align::Left };
        let x = if right { r.x + 5 } else { r.x + 10 };
        let text = rect(x, r.y, r.right() - x - if active { 22 } else { 8 }, r.h);
        c.text(text, label, TextStyle::new(12, true, align), col);
        if let Some(down) = descending {
            let x = if right {
                r.right() - 19
            } else {
                (text.x + c.measure(label, 12, true) + 4).min(r.right() - 18)
            };
            c.icon(
                if down { Icon::ArrowDown } else { Icon::ArrowUp },
                rect(x, r.mid() - 7, 14, 14),
                col,
            );
        }
    }
}
fn section(c: &mut Canvas, r: Rect, title: &str, count: usize) {
    c.strong(rect(r.x + 15, r.y, 190, r.h), title, 15, c.t.text);
    let w = c.measure(title, 15, true);
    let number = count.to_string();
    let badge = rect(
        r.x + 24 + w,
        r.mid() - 10,
        c.measure(&number, 12, true) + 16,
        21,
    );
    c.round(badge, 9, c.t.hover);
    c.center(badge, &number, 12, c.t.label);
}
fn empty(c: &mut Canvas, area: Rect, text: &str, sub: &str) {
    c.icon(
        Icon::Search,
        rect(area.cx() - 14, area.mid() - 42, 28, 28),
        c.t.subtle,
    );
    c.center(area.with_y(area.mid() - 7, 23), text, 15, c.t.text);
    c.text(
        area.with_y(area.mid() + 18, 25),
        sub,
        TextStyle::new(13, false, Align::Center),
        c.t.muted,
    );
}
fn badge(c: &mut Canvas, r: Rect, n: usize) {
    let text = n.to_string();
    let w = c.measure(&text, 11, true) + 13;
    let b = rect(r.x, r.mid() - 9, w, 18);
    c.round(b, 8, c.t.active);
    c.center(b, &text, 11, c.t.accent);
}

struct NameCell<'a> {
    process: &'a Process,
    expanded: Option<bool>,
    depth: usize,
    count: usize,
    owner_group: bool,
}

impl NameCell<'_> {
    fn indent(&self, r: Rect) -> i32 {
        (self.depth as i32 * 16).min((r.w - 120).max(0))
    }
    fn draw(&self, c: &mut Canvas, r: Rect, bg: Color) {
        let t = c.t;
        let mut x = r.x + 11 + self.indent(r);
        if let Some(expanded) = self.expanded {
            c.icon(
                if expanded { Icon::Down } else { Icon::Right },
                rect(x - 4, r.mid() - 7, 14, 14),
                t.muted,
            );
            x += 16;
        } else if self.depth > 0 {
            x += 16;
        }
        let icon = rect(x, r.mid() - 10, 20, 20);

        let name = self.label(c, icon, bg);
        x += 29;
        let grouped = self.count > 1 || self.owner_group;
        let w = r.right() - x - 8 - if grouped { 39 } else { 0 };
        c.text(
            rect(x, r.y, w, r.h),
            name,
            TextStyle::new(13, grouped, Align::Left),
            t.text,
        );
        if grouped {
            let text_w = c.measure(name, 13, true).min(w);
            badge(c, r.with_x(x + text_w + 7, 36), self.count);
        }
    }

    fn label(&self, c: &mut Canvas, icon: Rect, bg: Color) -> &str {
        let p = self.process;
        if self.owner_group {
            c.icon(Icon::User, icon, c.t.accent);
            p.identity.user.as_ref()
        } else {
            c.app_icon(&p.identity.name, p.identity.kernel, icon, bg);
            &p.identity.name
        }
    }
}

#[derive(Clone, Copy)]
struct RowStyle {
    selected: bool,
    hover: bool,
    pinned: bool,
}
impl RowStyle {
    fn paint(self, c: &mut Canvas, r: Rect) -> Color {
        let Self {
            selected,
            hover,
            pinned,
        } = self;
        let t = c.t;
        let bg = if selected {
            t.active
        } else if hover {
            t.hover
        } else {
            t.surface
        };
        if bg != t.surface {
            c.fill(r, bg);
        }
        if selected || pinned {
            c.round(
                rect(r.x + 1, r.y + 4, 3, r.h - 8),
                2,
                if pinned { t.orange } else { t.accent },
            );
        }
        bg
    }
}
fn state(c: &mut Canvas, r: Rect, label: &str, color: Color) {
    c.dot(r.x + 13, r.mid(), 3., color);
    c.left(rect(r.x + 24, r.y, r.w - 27, r.h), label, 12, color);
}

impl App {
    fn shift_controls(&mut self, c: &mut Canvas, r: Rect) {
        self.tool(
            c,
            rect(r.right() - 51, r.mid() - 13, 23, 26),
            Icon::Left,
            Control::new(
                tr("Предыдущий столбец"),
                Cmd::Table(TableOp::ShiftColumns(false)),
            ),
        );
        self.tool(
            c,
            rect(r.right() - 27, r.mid() - 13, 23, 26),
            Icon::Right,
            Control::new(
                tr("Следующий столбец"),
                Cmd::Table(TableOp::ShiftColumns(true)),
            ),
        );
    }
    pub(super) fn danger(&mut self, c: &mut Canvas, r: Rect, s: &str, cmd: Cmd) {
        let t = c.t;
        let hot = self.hit(r, cmd, "");
        c.panel(
            r,
            6,
            mix(t.surface, t.red, if hot { 0.25 } else { 0.12 }),
            mix(t.surface, t.red, 0.4),
        );
        c.center(r.inset(5, 0), s, 13, t.red);
    }
}

impl App {
    fn visible_rows(&mut self, id: Scroll, area: Rect, count: usize) -> std::ops::Range<usize> {
        let start = self.scroll_range(id, area, count as i32 * ROW + area.h % ROW, ROW) / ROW;
        let end = (start + area.h / ROW) as usize;
        start as usize..end.min(count)
    }
}
