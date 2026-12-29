use super::*;
use tasker::lang::tr;

impl App {
    pub(super) fn socket_list(
        &mut self,
        c: &mut Canvas,
        rows: Rect,
        cols: &[(SocketColumn, Rect)],
    ) {
        let visible = self.visible_rows(Scroll::Sockets, rows, self.net.rows.len());
        if self.net.rows.is_empty() {
            empty(
                c,
                rows,
                tr("Нет подходящих подключений"),
                tr("Проверьте фильтры, порт или имя процесса"),
            );
        }
        for (offset, i) in visible.enumerate() {
            let r = rows.with_y(rows.y + offset as i32 * ROW, ROW);
            self.socket_row(c, r, cols, i);
        }
        self.scrollbar(c, Scroll::Sockets);
    }
    fn socket_row(&mut self, c: &mut Canvas, r: Rect, cols: &[(SocketColumn, Rect)], i: usize) {
        let row = &self.net.rows[i];
        let conn = &self.snap.connections[row.index];
        let selected = if row.group.is_some() {
            row.group == self.net.focused_group
        } else {
            Some(conn.id) == self.net.selected
        };
        let hot = r.contains(self.input.pointer);

        let pinned = self.net.pinned.contains(&conn.id);
        let bg = RowStyle {
            selected,
            hover: hot,
            pinned,
        }
        .paint(c, r);
        let line = SocketLine {
            row,
            conn,
            snap: &self.snap,
            bg,
            i,
            hot,
        };
        line.paint(c, r, cols, &mut self.hits);
    }
}

struct SocketLine<'a> {
    row: &'a SocketRow,
    conn: &'a Connection,
    snap: &'a Snapshot,
    bg: Color,
    i: usize,
    hot: bool,
}

impl SocketLine<'_> {
    fn paint(&self, c: &mut Canvas, r: Rect, cols: &[(SocketColumn, Rect)], hits: &mut Vec<Hit>) {
        let Self { row, conn, i, .. } = *self;
        let cmd = if row.group.is_some() {
            Cmd::Socket(SocketOp::SocketGroup(i))
        } else {
            Cmd::Socket(SocketOp::Connection(i))
        };
        let tip = self.tip();
        hits.push(Hit {
            rect: r,
            cmd: cmd.clone(),
            tip,
        });
        for &(col, slot) in cols {
            let cell = slot.with_y(r.y, ROW);
            if col == SocketColumn::Process {
                self.name(c, cell);
            } else if let Some(s) = self.value(col) {
                draw_value(c, cell, (col, &s), conn.state);
                if col == SocketColumn::Path && s != NA {
                    hits.push(Hit {
                        rect: cell,
                        cmd: cmd.clone(),
                        tip: s,
                    });
                }
            }
        }
        c.fill(
            rect(r.x + 10, r.bottom() - 1, r.w - 20, 1),
            mix(c.t.rule, self.bg, 0.3),
        );
    }

    fn tip(&self) -> String {
        let Self { row, conn, hot, .. } = *self;
        if hot && row.group.is_none() {
            format!(
                "{}   →   {}   ·   UID {}",
                conn.id.local, conn.id.remote, conn.uid
            )
        } else {
            String::new()
        }
    }
    fn name(&self, c: &mut Canvas, cell: Rect) {
        let row = self.row;
        if let Some(p) = owner(self.conn, self.snap) {
            NameCell {
                process: p,
                expanded: row.group.is_some().then_some(row.expanded),
                depth: row.child as usize,
                count: row.count,
                owner_group: false,
            }
            .draw(c, cell, self.bg);
        } else {
            self.unknown_owner(c, cell);
        }
    }
    fn unknown_owner(&self, c: &mut Canvas, cell: Rect) {
        let (row, t) = (self.row, c.t);
        if row.group.is_some() {
            c.icon(
                if row.expanded {
                    Icon::Down
                } else {
                    Icon::Right
                },
                rect(cell.x + 5, cell.mid() - 7, 14, 14),
                t.muted,
            );
        }
        let x = cell.x
            + if row.group.is_some() || row.child {
                27
            } else {
                11
            };
        c.icon(Icon::Gear, rect(x, cell.mid() - 9, 18, 18), t.muted);
        let name = socket_cell(self.conn, SocketColumn::Process, self.snap);
        c.left(
            rect(x + 26, cell.y, cell.w - 66, cell.h),
            &name,
            13,
            t.muted,
        );
        if row.count > 1 {
            badge(c, cell.with_x(cell.right() - 46, 40), row.count);
        }
    }
    fn value(&self, col: SocketColumn) -> Option<String> {
        if self.row.group.is_none() {
            return Some(socket_cell(self.conn, col, self.snap));
        }
        if col != SocketColumn::Path {
            return None;
        }
        // Group rows display the path of the primary owner only.
        Some(
            owner(self.conn, self.snap)
                .map(|p| p.identity.path.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(NA)
                .to_owned(),
        )
    }
}

fn draw_value(c: &mut Canvas, cell: Rect, (col, s): (SocketColumn, &str), status: SocketState) {
    let t = c.t;
    if col == SocketColumn::State {
        state(c, cell, s, state_color(status, t));
        return;
    }
    let color = if s == NA || s == "0" {
        t.subtle
    } else if col == SocketColumn::Pid {
        t.muted
    } else {
        t.text
    };
    c.text(
        cell.inset(9, 0),
        s,
        TextStyle::new(
            13,
            matches!(col, SocketColumn::Port | SocketColumn::PeerPort),
            if col.right() {
                Align::Right
            } else {
                Align::Left
            },
        ),
        color,
    );
}
fn state_color(status: SocketState, t: Theme) -> Color {
    match status {
        SocketState::LISTEN => t.blue,
        SocketState::ESTABLISHED => t.green,
        SocketState::UNCONNECTED => t.violet,
        SocketState(6) => t.muted,
        _ => t.orange,
    }
}
