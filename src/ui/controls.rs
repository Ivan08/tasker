use super::*;

pub(super) struct Control<'a> {
    label: &'a str,
    cmd: Cmd,
    active: bool,
}

impl<'a> Control<'a> {
    pub fn new(label: &'a str, cmd: Cmd) -> Self {
        Self {
            label,
            cmd,
            active: false,
        }
    }

    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }
}
impl App {
    pub(super) fn tool(&mut self, c: &mut Canvas, r: Rect, icon: Icon, control: Control<'_>) {
        let Control {
            cmd: action,
            label: tip,
            active,
        } = control;
        let t = c.t;
        let hot = self.hit(r, action, tip);
        if active || hot {
            c.round(r, 6, if active { t.active } else { t.hover });
        }
        let sz = if r.h >= 30 { 18 } else { 16 };
        c.icon(
            icon,
            rect(r.cx() - sz / 2, r.mid() - sz / 2, sz, sz),
            if active {
                t.accent
            } else if hot {
                t.text
            } else {
                t.label
            },
        );
    }
    pub(super) fn button(&mut self, c: &mut Canvas, r: Rect, control: Control<'_>) {
        let Control { cmd, label, active } = control;
        let t = c.t;
        let hot = self.hit(r, cmd, "");
        c.panel(
            r,
            6,
            if active {
                t.active
            } else if hot {
                t.hover
            } else {
                t.raised
            },
            if active {
                mix(t.accent, t.active, 0.65)
            } else {
                t.border
            },
        );
        c.center(
            r.inset(6, 0),
            label,
            13,
            if active { t.accent } else { t.text },
        );
    }
    pub(super) fn dropdown(&mut self, c: &mut Canvas, r: Rect, control: Control<'_>) {
        let Control { cmd, label, active } = control;
        let t = c.t;
        let hot = self.hit(r, cmd, "");
        c.panel(
            r,
            7,
            if active {
                t.active
            } else if hot {
                t.hover
            } else {
                t.surface
            },
            t.border,
        );
        c.left(
            rect(r.x + 10, r.y, r.w - 32, r.h),
            label,
            13,
            if active { t.accent } else { t.label },
        );
        c.icon(
            Icon::Down,
            rect(r.right() - 23, r.mid() - 7, 14, 14),
            t.muted,
        );
    }
}
