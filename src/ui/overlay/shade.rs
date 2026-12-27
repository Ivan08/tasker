use super::*;

// Do not blend the whole backdrop and three shadow layers underneath the
// opaque panel on every live update. Leave its rounded corners uncovered.
pub(super) fn tint_around(c: &mut Canvas, r: Rect, panel: Rect, (color, alpha): (Color, u8)) {
    let center = panel.inset(10, 10);
    if center.w <= 0 || center.h <= 0 {
        c.tint(r, color, alpha);
        return;
    }
    c.tint(r.with_y(r.y, center.y - r.y), color, alpha);
    c.tint(
        r.with_y(center.bottom(), r.bottom() - center.bottom()),
        color,
        alpha,
    );
    let mid = r.with_y(center.y, center.h);
    c.tint(mid.with_x(r.x, center.x - r.x), color, alpha);
    c.tint(
        mid.with_x(center.right(), r.right() - center.right()),
        color,
        alpha,
    );
}

pub(super) fn shadow(c: &mut Canvas, area: Rect) {
    for v in [8, 5, 3] {
        let r = area.inset(-v, -v);
        tint_around(c, r.with_y(r.y + 3, r.h), area, (0x06080e, 18));
    }
    c.panel(area, 10, c.t.surface, c.t.border);
}
