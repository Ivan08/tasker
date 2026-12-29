use super::*;
use tasker::lang::tr;

impl App {
    pub(super) fn treemap(&mut self, c: &mut Canvas, area: Rect) {
        let mut items: Vec<_> = self
            .tasks
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                (
                    i,
                    if self.tasks.map_cpu {
                        r.usage.cpu
                    } else {
                        r.usage.rss as f64
                    },
                )
            })
            .filter(|(_, v)| *v > 0.)
            .collect();
        if items.is_empty() {
            empty(
                c,
                area,
                tr("Пока нет данных"),
                tr("Дождитесь следующего обновления или измените поиск"),
            );
            return;
        }
        items.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut tiles = Vec::new();
        split_map(&items, area, &mut tiles);
        for (i, r) in tiles {
            if r.w >= 5 && r.h >= 5 {
                self.map_tile(c, i, r.inset(1, 1));
            }
        }
    }
    fn map_tile(&mut self, c: &mut Canvas, i: usize, r: Rect) {
        let t = c.t;
        let palette = [t.blue, t.violet, t.orange, t.green, t.pink, t.accent];
        let row = &self.tasks.rows[i];
        let p = &self.snap.processes[row.index];
        let value = if self.tasks.map_cpu {
            percent(row.usage.cpu)
        } else {
            bytes(row.usage.rss)
        };
        let name = &p.identity.name;
        let selected = row.indices().all(|index| {
            self.tasks
                .selected
                .contains(&self.snap.processes[index].key)
        });
        let color = palette[row.index % palette.len()];
        let hover = r.contains(self.input.pointer);
        let bg = mix(t.surface, color, if hover { 0.40 } else { 0.23 });

        paint_tile(c, r, (name, &value), (bg, color, selected));
        self.hit(r, Cmd::Task(TaskOp::Row(i)), format!("{name} · {value}"));
    }
}

fn paint_tile(
    c: &mut Canvas,
    r: Rect,
    (name, value): (&str, &str),
    (bg, color, selected): (Color, Color, bool),
) {
    let t = c.t;
    c.panel(
        r,
        5,
        bg,
        if selected {
            t.text
        } else {
            mix(bg, color, 0.38)
        },
    );
    if r.w > 48 && r.h >= 24 {
        c.strong(rect(r.x + 8, r.y + 5, r.w - 16, 18), name, 13, t.text);
    }
    if r.w > 64 && r.h > 45 {
        c.left(rect(r.x + 8, r.y + 24, r.w - 16, 17), value, 12, t.label);
    }
}
fn split_map(items: &[(usize, f64)], area: Rect, tiles: &mut Vec<(usize, Rect)>) {
    if area.w <= 0 || area.h <= 0 || items.is_empty() {
        return;
    }
    if items.len() == 1 {
        tiles.push((items[0].0, area));
        return;
    }
    let total: f64 = items.iter().map(|(_, v)| v).sum();
    let mut pos = 1;
    let mut sum = items[0].1;
    while pos < items.len() - 1 && sum + items[pos].1 * 0.5 < total / 2. {
        sum += items[pos].1;
        pos += 1;
    }
    let (a, b) = if area.w >= area.h {
        let size = (area.w as f64 * sum / total).round() as i32;
        (
            area.with_x(area.x, size),
            area.with_x(area.x + size, area.w - size),
        )
    } else {
        let size = (area.h as f64 * sum / total).round() as i32;
        (
            area.with_y(area.y, size),
            area.with_y(area.y + size, area.h - size),
        )
    };
    split_map(&items[..pos], a, tiles);
    split_map(&items[pos..], b, tiles);
}
