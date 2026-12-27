use super::*;

mod context;
mod dialog;
mod menu;
mod shade;

use shade::shadow;

impl App {
    pub(super) fn overlays(&mut self, c: &mut Canvas) {
        if let Some(dialog) = self.dialog.take() {
            self.hits.clear();
            self.hit(self.size, Cmd::Dialog(DialogOp::Cancel), "");
            self.draw_dialog(c, &dialog);
            self.dialog = Some(dialog);
        }
        if let Some(menu) = self.menu.take() {
            self.hits.clear();
            self.hit(self.size, Cmd::Dialog(DialogOp::Cancel), "");
            self.popup(c, &menu);
            self.menu = Some(menu);
        }
        self.notification(c);
    }
    fn notification(&self, c: &mut Canvas) {
        if let Some(notice) = &self.notice {
            let w = (c.measure(&notice.text, 13, true) + 42).min(c.size.w - 30);
            let area = rect(c.size.cx() - w / 2, c.size.bottom() - 90, w, 40);
            let col = if notice.error { c.t.red } else { c.t.green };
            c.motion.protect(c.physical(area));
            c.panel(area, 9, c.t.raised, mix(c.t.border, col, 0.6));
            c.dot(area.x + 15, area.mid(), 3., col);
            c.strong(
                rect(area.x + 26, area.y, area.w - 34, area.h),
                &notice.text,
                13,
                c.t.text,
            );
        } else if self.input.tooltip
            && let Some(h) = self.hovered().and_then(|idx| self.hits.get(idx))
            && !h.tip.is_empty()
        {
            let width = (c.measure(&h.tip, 12, false) + 20)
                .min(c.size.w - 16)
                .min(790);
            let x = (self.input.pointer.0 + 12).clamp(7, c.size.w - width - 7);
            let y = if self.input.pointer.1 + 60 < c.size.h {
                self.input.pointer.1 + 22
            } else {
                self.input.pointer.1 - 37
            };
            let area = rect(x, y, width, 29);
            c.motion.protect(c.physical(area));
            c.panel(area, 6, c.t.raised, c.t.subtle);
            c.left(area.inset(10, 0), &h.tip, 12, c.t.text);
        }
    }
    fn popup(&mut self, c: &mut Canvas, menu: &Menu) {
        let t = c.t;
        let h = menu.items.iter().map(Item::height).sum::<i32>();
        let height = (h + 12).min(self.size.h - 22);
        let x = menu.x.clamp(9, self.size.w - menu.width - 9);
        let y = menu.y.clamp(9, self.size.h - height - 9);
        let area = rect(x, y, menu.width, height);
        self.hit(area, Cmd::Nothing, "");
        c.motion.protect(c.physical(area.inset(-10, -10)));
        shadow(c, area);
        let b = area.inset(6, 6);
        let offset = self.scroll_range(Scroll::Popup, b, h, 32);
        let mut top = b.y - offset;
        for (i, item) in menu.items.iter().enumerate() {
            let row = b.with_y(top, item.height());
            top += row.h;
            if row.y < b.y || row.bottom() > b.bottom() {
                continue;
            }
            if item.label.is_empty() {
                c.fill(rect(row.x + 4, row.mid(), row.w - 8, 1), t.border);
                continue;
            }
            let hot = self.hit(row, item.cmd.clone(), "") || menu.focus == Some(i);
            paint_item(c, row, item, hot);
        }
        self.scrollbar(c, Scroll::Popup);
    }
}

fn paint_item(c: &mut Canvas, row: Rect, item: &Item, hot: bool) {
    let t = c.t;
    let color = if item.danger {
        t.red
    } else if item.selected {
        t.accent
    } else {
        t.text
    };
    if hot {
        c.round(row, 5, t.hover);
    }
    if let Some(icon) = item.icon.or(item.selected.then_some(Icon::Check)) {
        c.icon(icon, rect(row.x + 8, row.mid() - 8, 16, 16), color);
    }
    c.left(
        rect(row.x + 33, row.y, row.w - 47, row.h),
        &item.label,
        13,
        color,
    );
    if matches!(item.cmd, Cmd::Window(WindowOp::Menu(_))) {
        c.icon(
            Icon::Right,
            rect(row.right() - 22, row.mid() - 7, 14, 14),
            t.muted,
        );
    }
}
