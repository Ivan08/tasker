use super::*;

mod context;
mod dialog;
mod menu;
mod shade;

use shade::shadow;

const SUBMENU_WIDTH: i32 = 247;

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
            self.draw_menu(c, &menu);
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
    fn draw_menu(&mut self, c: &mut Canvas, menu: &Menu) {
        let mut area = menu.root.area(self.size, menu.x, menu.y);
        // Keep both panels visible even in a minimum-width window.
        if !opens_left(area)
            && area.right() + SUBMENU_WIDTH + 9 > self.size.w
            && menu
                .root
                .items
                .iter()
                .any(|item| matches!(item.cmd, Cmd::Window(WindowOp::Menu(_))))
        {
            area.x = SUBMENU_WIDTH + 9;
        }
        self.popup(c, &menu.root, area, Scroll::Popup);
        if let (Some(child), Some(index)) = (&menu.child, menu.root.focus) {
            let x = if opens_left(area) {
                area.x - child.width
            } else {
                area.right()
            };
            let above = menu.root.items[..index]
                .iter()
                .map(Item::height)
                .sum::<i32>();
            let y = area.y + above - self.offset(Scroll::Popup);
            self.popup(c, child, child.area(self.size, x, y), Scroll::Submenu);
        }
    }

    fn popup(&mut self, c: &mut Canvas, menu: &Popup, area: Rect, id: Scroll) {
        let t = c.t;
        self.hit(area, Cmd::Nothing, "");
        c.motion.protect(c.physical(area.inset(-10, -10)));
        shadow(c, area);
        let b = area.inset(6, 6);
        let offset = self.scroll_range(id, b, menu.height(), 32);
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
            if hot {
                c.round(row, 5, t.hover);
            }
            paint_item(c, row, item, opens_left(area));
        }
        self.scrollbar(c, id);
    }
}

impl Popup {
    fn height(&self) -> i32 {
        self.items.iter().map(Item::height).sum()
    }

    fn area(&self, size: Rect, x: i32, y: i32) -> Rect {
        let height = (self.height() + 12).min(size.h - 22);
        let x = x.clamp(9, size.w - self.width - 9);
        let y = y.clamp(9, size.h - height - 9);
        rect(x, y, self.width, height)
    }
}

fn opens_left(area: Rect) -> bool {
    area.x >= 9 + SUBMENU_WIDTH
}

fn paint_item(c: &mut Canvas, row: Rect, item: &Item, left: bool) {
    let t = c.t;
    let color = if item.danger {
        t.red
    } else if item.selected {
        t.accent
    } else {
        t.text
    };
    let nested = matches!(item.cmd, Cmd::Window(WindowOp::Menu(_)));
    let (leading, trailing) = (row.x + 8, row.right() - 24);
    let (icon_x, arrow_x) = if nested && left {
        (trailing, leading)
    } else {
        (leading, trailing)
    };
    if let Some(icon) = item.icon.or(item.selected.then_some(Icon::Check)) {
        c.icon(icon, rect(icon_x, row.mid() - 8, 16, 16), color);
    }
    c.left(
        rect(
            row.x + 33,
            row.y,
            row.w - if nested { 62 } else { 47 },
            row.h,
        ),
        &item.label,
        13,
        color,
    );
    if nested {
        c.icon(
            if left { Icon::Left } else { Icon::Right },
            rect(arrow_x + 1, row.mid() - 7, 14, 14),
            t.muted,
        );
    }
}
