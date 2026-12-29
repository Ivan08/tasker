use super::*;

impl App {
    pub(super) fn edge(&self) -> Option<u8> {
        if self.maximized || self.dialog.is_some() || self.menu.is_some() {
            return None;
        }
        let (x, y) = self.input.pointer;
        let (w, h) = (self.size.w, self.size.h);
        if x < 0 || y < 0 {
            return None;
        }
        resize_edge(x, y, w, h)
    }
    pub fn cursor(&self) -> Cursor {
        if let Some(edge) = self.edge() {
            return Cursor::Resize(edge);
        }
        match self
            .input
            .hover
            .and_then(|i| self.hits.get(i))
            .map(|h| &h.cmd)
        {
            Some(Cmd::Control(ControlOp::Search)) => Cursor::Text,
            None
            | Some(
                Cmd::Window(WindowOp::Drag)
                | Cmd::Nothing
                | Cmd::Task(TaskOp::Row(_))
                | Cmd::Socket(SocketOp::Connection(_))
                | Cmd::Plot(PlotOp::Chart)
                | Cmd::Scrollbar(_),
            ) => Cursor::Default,
            _ => Cursor::Hand,
        }
    }
    pub fn motion(&mut self, x: i32, y: i32) {
        if self.input.pointer == (x, y) {
            return;
        }
        let old_x = self.input.pointer.0;
        self.input.pointer = (x, y);
        if let Some((sx, sy)) = self.input.title_press
            && (x.abs_diff(sx) >= 4 || y.abs_diff(sy) >= 4)
        {
            self.input.title_press = None;
            self.input.last_click = None;
            self.out.push(WindowCmd::Move);
        }
        self.input.last_move = Instant::now();
        if self.input.tooltip {
            self.dirty = true;
            self.input.tooltip = false;
        }
        self.drag_scrollbar(y);
        let hover = self.hovered();
        if self.input.hover != hover
            || self
                .input
                .hover
                .and_then(|i| self.hits.get(i))
                .is_some_and(|h| {
                    let step = ((self.interval as i32 * h.rect.w) / 180_000).max(1);
                    h.cmd == Cmd::Plot(PlotOp::Chart) && x / step != old_x / step
                })
        {
            if let Some(index) = hover {
                self.hover_menu(index);
            }
            self.input.hover = hover;
            self.dirty = true;
        }
    }
    fn drag_scrollbar(&mut self, y: i32) {
        if let Some((id, y0, start)) = self.input.dragging
            && let Some(&range) = self.ranges.get(&id)
        {
            let (h, _) = self.thumb(id, range);
            let delta = (y - y0) as f64 * range.max as f64 / (range.view - h).max(1) as f64;
            let v = (start + delta.round() as i32).clamp(0, range.max);
            if self.offset(id) != v {
                self.scroll.insert(id, v);
                self.dirty = true;
            }
        }
    }
    pub fn leave(&mut self) {
        self.input.pointer = (-1, -1);
        self.input.hover = None;
        self.input.tooltip = false;
        self.dirty = true;
    }
    pub fn release(&mut self) {
        if self.input.title_press.take().is_some()
            && !self.is_mini()
            && self
                .hovered()
                .is_some_and(|i| self.hits[i].cmd == Cmd::Window(WindowOp::Drag))
        {
            self.out.push(WindowCmd::Maximize);
        }
        self.input.dragging = None;
    }
    pub fn lost_focus(&mut self) {
        self.input.title_press = None;
        self.release();
        self.menu = None;
        self.input.last_click = None;
        self.dirty = true;
    }
    pub fn wheel(&mut self, delta: i32) {
        if delta == 0 {
            return;
        }
        self.input.last_click = None;
        let ids = if self.menu.is_some() {
            &[Scroll::Submenu, Scroll::Popup][..]
        } else if self.dialog.is_some() {
            &[Scroll::Inspect][..]
        } else {
            &[
                Scroll::Details,
                Scroll::Devices,
                Scroll::Performance,
                Scroll::Tasks,
                Scroll::Sockets,
                Scroll::Services,
            ][..]
        };
        for &id in ids {
            let Some(r) = self.ranges.get(&id) else {
                continue;
            };
            if !r.region.contains(self.input.pointer) {
                continue;
            }
            let by = match id {
                Scroll::Tasks | Scroll::Sockets | Scroll::Inspect => 3,
                _ => 1,
            };
            let pos = (self.offset(id) + r.step * delta.clamp(-30, 30) * by).clamp(0, r.max);
            self.scroll.insert(id, pos);
            self.dirty = true;
            self.input.tooltip = false;
            self.input.last_move = Instant::now();
            return;
        }
    }
}

// EWMH directions start at the top left and proceed clockwise.
fn resize_edge(x: i32, y: i32, w: i32, h: i32) -> Option<u8> {
    match (y < 5, y >= h - 5, x < 5, x >= w - 5) {
        (true, _, true, _) => Some(0),
        (true, _, _, true) => Some(2),
        (_, true, _, true) => Some(4),
        (_, true, true, _) => Some(6),
        (true, _, _, _) => Some(1),
        (_, _, _, true) => Some(3),
        (_, true, _, _) => Some(5),
        (_, _, true, _) => Some(7),
        _ => None,
    }
}

impl App {
    pub(super) fn begin_scroll(&mut self, id: Scroll) {
        if let Some(&range) = self.ranges.get(&id) {
            let (h, y) = self.thumb(id, range);
            let mut start = self.offset(id);
            if self.input.pointer.1 < y || self.input.pointer.1 > y + h {
                let fraction = (self.input.pointer.1 - range.region.y - h / 2) as f64
                    / (range.view - h).max(1) as f64;
                start = (fraction * range.max as f64).round() as i32;
                start = start.clamp(0, range.max);
                self.scroll.insert(id, start);
            }
            self.input.dragging = Some((id, self.input.pointer.1, start));
        }
    }
}
