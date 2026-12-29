use super::*;
use tasker::lang::tr;

impl App {
    pub(in crate::ui) fn connections(&mut self, c: &mut Canvas, r: Rect) {
        let t = c.t;
        c.panel(r, 10, t.surface, t.border);
        let bar = r.with_y(r.y + 1, 46);
        self.socket_bar(c, bar);
        let body = r.inset(1, 0);
        let head = body.with_y(bar.bottom(), HEADER);

        let (cols, extra) = self.socket_columns(head);
        self.socket_head(c, head, &cols, extra);
        let bottom = rect(body.x, body.bottom() - 51, body.w, 50);
        let rows = body.with_y(head.bottom() + 1, bottom.y - head.bottom() - 1);
        self.socket_list(c, rows, &cols);
        self.socket_footer(c, bottom);
    }
    fn socket_bar(&mut self, c: &mut Canvas, bar: Rect) {
        let t = c.t;
        section(c, bar, tr("Подключения"), self.net.matched);
        let mut x = bar.x + 226;
        for (label, count, color) in [
            (tr("Слушают"), self.net.listens, t.blue),
            (tr("Установлены"), self.net.established, t.green),
            ("UDP", self.net.udp, t.violet),
        ] {
            let name = format!("{label}  {count}");
            let w = c.measure(&name, 12, false);
            if x + w < bar.right() - 110 {
                c.dot(x, bar.mid(), 3., color);
                c.left(rect(x + 10, bar.y, w + 3, bar.h), &name, 12, t.label);
                x += w + 33;
            }
        }
        self.tool(
            c,
            rect(bar.right() - 46, bar.mid() - 15, 32, 30),
            Icon::Refresh,
            Control::new(tr("Обновить · F5"), Cmd::Control(ControlOp::Refresh)),
        );
    }
    fn socket_columns(&self, head: Rect) -> (Vec<(SocketColumn, Rect)>, bool) {
        let list = self.net.columns();
        let other_width: i32 = list
            .iter()
            .copied()
            .filter(|&col| col != SocketColumn::Path)
            .map(SocketColumn::width)
            .sum();
        columns(
            head,
            &list,
            |col| {
                if col == SocketColumn::Path {
                    (head.w - 10 - other_width).clamp(170, col.width())
                } else {
                    col.width()
                }
            },
            self.views.first_column[1],
        )
    }
    fn socket_head(
        &mut self,
        c: &mut Canvas,
        head: Rect,
        cols: &[(SocketColumn, Rect)],
        extra: bool,
    ) {
        let t = c.t;
        c.fill(head, t.raised);
        for &(col, cell) in cols {
            if self.hit(
                cell,
                Cmd::Socket(SocketOp::SortSocket(col)),
                tasker::local_format!("{} · сортировать", "{} · sort", col.label()),
            ) {
                c.fill(cell, t.hover);
            }

            Header {
                label: col.label(),
                right: col.right(),
                descending: (col == self.net.by).then_some(self.net.descending),
            }
            .draw(c, cell);
        }
        if extra {
            self.shift_controls(c, head);
        }
        c.fill(rect(head.x, head.bottom(), head.w, 1), t.border);
    }
    fn socket_footer(&mut self, c: &mut Canvas, bottom: Rect) {
        let t = c.t;
        c.fill(rect(bottom.x, bottom.y, bottom.w, 1), t.border);
        if let Some(conn) = self.net.selected(&self.snap) {
            let mut info = format!("{}    →    {}", conn.id.local, conn.id.remote);
            if let Some(us) = conn.rtt_us {
                info += &tasker::local_format!(
                    "    ·    RTT {:.1} мс",
                    "    ·    RTT {:.1} ms",
                    us as f64 / 1000.
                );
            }
            if conn.owners.len() > 1 {
                info += &tasker::local_format!(
                    "    ·    Владельцев {}",
                    "    ·    Owners {}",
                    conn.owners.len()
                );
            }
            let owner = conn.owners.first().copied();
            let disconnect = conn.can_disconnect();

            let x = self.socket_actions(c, bottom, owner, disconnect);
            c.left(
                rect(bottom.x + 14, bottom.y, x - bottom.x - 26, bottom.h),
                &info,
                13,
                t.label,
            );
        } else {
            c.left(
                bottom.inset(15, 0),
                tr("Двойной щелчок открывает процесс. Примеры поиска    port:443  |  pid:1234"),
                12,
                t.muted,
            );
        }
    }

    fn socket_actions(
        &mut self,
        c: &mut Canvas,
        bottom: Rect,
        owner: Option<ProcessKey>,
        disconnect: bool,
    ) -> i32 {
        let mut x = bottom.right() - 12;
        if disconnect {
            x -= 114;
            self.danger(
                c,
                rect(x, bottom.mid() - 15, 114, 30),
                tr("Разъединить"),
                Cmd::Dialog(DialogOp::Disconnect),
            );
            x -= 8;
        }
        if let Some(key) = owner {
            x -= 116;
            self.button(
                c,
                rect(x, bottom.mid() - 15, 116, 30),
                Control::new(tr("К процессу"), Cmd::Dialog(DialogOp::JumpProcess(key))),
            );
        }
        x -= 43;
        self.tool(
            c,
            rect(x, bottom.mid() - 15, 34, 30),
            Icon::Copy,
            Control::new(
                tr("Скопировать строку"),
                Cmd::Control(ControlOp::Copy(CopyKind::Rows)),
            ),
        );
        x
    }
}
