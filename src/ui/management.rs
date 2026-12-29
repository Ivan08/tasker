use super::*;
use crate::manager::{Action as Change, Entry, List, Request as Job, Scope};
use tasker::lang::tr;

impl App {
    pub(super) fn manage(&mut self, scope: Scope, query: String) {
        self.submit(
            Work::Manager(Job {
                scope,
                change: None,
                query,
            }),
            scope.label(),
        )
    }
    pub(super) fn manage_action(&mut self, action: Change, id: String) {
        let Some(Dialog::Manager(list)) = &self.dialog else {
            return;
        };
        let scope = list.scope;
        let query = list.query.clone();
        let job = Job {
            scope,
            query,
            change: Some((action, id)),
        };
        if action == Change::Log {
            self.submit(Work::Manager(job), action.label());
        } else {
            self.dialog = Some(Dialog::Change(job));
        }
    }
    pub(super) fn manage_key(&mut self, key: &Key) -> bool {
        let Some(Dialog::Manager(list)) = &mut self.dialog else {
            return false;
        };
        match key.sym {
            kbvm::syms::F5 => {
                let (scope, q) = (list.scope, list.query.clone());
                self.manage(scope, q);
            }
            kbvm::syms::BackSpace => {
                list.query.pop();
            }
            _ => {
                if let Some(ch) = key.ch.filter(|c| !c.is_control() && !key.mods.ctrl) {
                    if list.query.len() < 128 {
                        list.query.push(ch);
                    }
                } else {
                    return false;
                }
            }
        }
        self.scroll.remove(&Scroll::Inspect);
        true
    }
    pub(super) fn manager_panel(&mut self, c: &mut Canvas, r: Rect, list: &List) {
        let t = c.t;
        let query = list.query.to_lowercase();
        self.manager_search(c, r, &query, &list.query);
        let rows: Vec<_> = list
            .entries
            .iter()
            .filter(|e| {
                query.is_empty()
                    || e.name.to_lowercase().contains(&query)
                    || e.id.to_lowercase().contains(&query)
            })
            .collect();
        let area = r.with_y(r.y + 41, r.h - 4);
        let step = 54;
        let start = self.scroll_range(
            Scroll::Inspect,
            area,
            rows.len() as i32 * step + area.h % step,
            step,
        ) / step;
        if rows.is_empty() {
            c.center(area, tr("Нет записей"), 14, t.muted);
        }
        for (i, e) in rows
            .iter()
            .skip(start as usize)
            .take((area.h / step) as usize)
            .enumerate()
        {
            self.manage_row(
                c,
                rect(area.x, area.y + i as i32 * step, area.w - 12, step - 3),
                e,
            )
        }
        self.scrollbar(c, Scroll::Inspect);
    }
    fn manage_row(&mut self, c: &mut Canvas, row: Rect, e: &Entry) {
        let t = c.t;
        c.round(row, 5, t.raised);
        let mut x = row.right() - 6;
        self.hit(row, Cmd::Nothing, &e.detail);
        for &op in e.actions.iter().rev() {
            let w = c.measure(op.label(), 13, true) + 24;
            x -= w + 6;
            self.button(
                c,
                rect(x, row.y + 10, w, 31),
                Control::new(
                    op.label(),
                    Cmd::Window(WindowOp::Extra(ExtraOp::ManageAction(op, e.id.clone()))),
                ),
            );
        }
        let name = rect(row.x + 9, row.y + 3, x - row.x - 17, 23);
        c.strong(name, &e.name, 14, t.text);
        let color = if e.status.starts_with("failed") {
            t.red
        } else {
            t.muted
        };
        c.left(
            name.with_y(row.y + 25, 22),
            &if e.name == e.id {
                e.status.clone()
            } else {
                format!("{} · {}", e.status, e.id)
            },
            12,
            color,
        );
    }
}

impl App {
    fn manager_search(&mut self, c: &mut Canvas, r: Rect, query: &str, value: &str) {
        let t = c.t;
        let hint = if query.is_empty() {
            tr("Начните вводить имя для поиска")
        } else {
            value
        };
        c.left(rect(r.x, r.y, r.w - 160, 32), hint, 14, t.label);
        self.button(
            c,
            rect(r.right() - 140, r.y, 140, 31),
            Control::new(
                tr("Обновить · F5"),
                Cmd::Window(WindowOp::Extra(ExtraOp::Reload)),
            ),
        );
    }
}
