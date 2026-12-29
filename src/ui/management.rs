mod filter;
use super::*;
use crate::manager::{Action as Change, Entry, List, Request as Job, Scope};
pub(super) use filter::Filter;
use tasker::lang::tr;

const SCOPES: [Scope; 3] = [Scope::Startup, Scope::System, Scope::User];
pub(super) struct Services {
    pub scope: Scope,
    pub query: String,
    pub filter: Filter,
    pub reload: bool,
    pub loading: Option<u64>,
    list: Option<List>,
    error: Option<String>,
}
impl Default for Services {
    fn default() -> Self {
        Self {
            scope: Scope::Startup,
            query: String::new(),
            filter: Filter::All,
            reload: true,
            loading: None,
            list: None,
            error: None,
        }
    }
}
impl App {
    pub(super) fn adjacent_scope(&mut self, forward: bool) {
        let index = SCOPES
            .iter()
            .position(|&s| s == self.views.services.scope)
            .unwrap_or_default();
        self.switch_scope(
            SCOPES[(index + if forward { 1 } else { SCOPES.len() - 1 }) % SCOPES.len()],
        );
    }
    pub(super) fn switch_scope(&mut self, scope: Scope) {
        if self.views.services.scope != scope {
            self.views.services = Services {
                scope,
                ..Services::default()
            };
            self.scroll.remove(&Scroll::Services);
            self.caret = 0;
            self.searching = false;
            self.search_all = false;
        }
    }
    pub(super) fn load_services(&mut self) {
        if self.page != Page::Services || !self.views.services.reload || self.pending.is_some() {
            return;
        }
        let scope = self.views.services.scope;
        self.views.services.loading = self.enqueue(Work::Manager(Job {
            scope,
            change: None,
        }));
        self.views.services.reload = false;
        self.views.services.error = None;
        self.dirty = true;
    }
    pub(super) fn service_reply(&mut self, outcome: Outcome) {
        self.views.services.loading = None;
        match outcome {
            Outcome::Manager(list) => self.show_services(list),
            Outcome::Report(_, lines) => self.views.services.error = Some(lines.join(" ")),
            _ => {}
        }
    }
    pub(super) fn show_services(&mut self, list: List) {
        if list.scope == self.views.services.scope {
            self.views.services.list = Some(list);
            self.views.services.error = None;
        }
    }
    pub(super) fn manage_action(&mut self, action: Change, id: String) {
        let Some(list) = &self.views.services.list else {
            return;
        };
        if !list
            .entries
            .iter()
            .any(|e| e.id == id && e.actions.contains(&action))
        {
            return;
        }
        let job = Job {
            scope: list.scope,
            change: Some((action, id)),
        };
        if action == Change::Log {
            self.submit(Work::Manager(job), action.label())
        } else {
            self.dialog = Some(Dialog::Change(job))
        }
    }
    pub(super) fn services_page(&mut self, c: &mut Canvas, r: Rect) {
        let t = c.t;
        c.panel(r, 10, t.surface, t.border);
        let inner = r.inset(14, 12);
        self.scope_tabs(c, inner.with_y(inner.y, 34));
        c.fill(inner.with_y(inner.y + 45, 1), t.rule);
        let area = inner.with_y(inner.y + 56, inner.h - 56);
        if let Some(error) = &self.views.services.error {
            c.wrap(area, error, 14, t.red);
        } else if let Some(list) = self.views.services.list.take() {
            self.manager_panel(c, area, &list);
            self.views.services.list = Some(list);
        } else {
            c.center(area, tr("Чтение системных данных…"), 14, t.muted);
        }
    }
    fn scope_tabs(&mut self, c: &mut Canvas, r: Rect) {
        let mut x = r.x;
        for scope in SCOPES {
            let width = c.measure(scope.label(), 13, true) + 24;
            self.button(
                c,
                rect(x, r.y, width, r.h),
                Control::new(
                    scope.label(),
                    Cmd::Window(WindowOp::Extra(ExtraOp::Manage(scope))),
                )
                .active(self.views.services.scope == scope),
            );
            x += width + 7;
        }
        self.service_tools(c, r.with_x(x, r.right() - x));
    }
    fn manager_panel(&mut self, c: &mut Canvas, area: Rect, list: &List) {
        let t = c.t;
        let query = self.views.services.query.to_lowercase();
        let rows: Vec<_> = list
            .entries
            .iter()
            .filter(|e| self.views.services.filter.matches(&e.status) && e.matches(&query))
            .collect();

        let step = if area.w >= 940 { 54 } else { 68 };
        let start = self.scroll_range(
            Scroll::Services,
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
        self.scrollbar(c, Scroll::Services);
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
                rect(x, row.mid() - 15, w, 31),
                Control::new(
                    op.label(),
                    Cmd::Window(WindowOp::Extra(ExtraOp::ManageAction(op, e.id.clone()))),
                ),
            );
        }
        let content = rect(row.x + 9, row.y + 3, x - row.x - 17, row.h - 6);
        self.service_details(c, content, e);
    }
    fn service_details(&mut self, c: &mut Canvas, content: Rect, e: &Entry) {
        let t = c.t;
        let (info, program) = if content.h > 50 {
            (content, content.with_y(content.y + 40, 19))
        } else {
            let width = (content.w * 45 / 100).min(410);
            (
                content.with_x(content.x, width - 8),
                rect(content.x + width, content.y, content.w - width, content.h),
            )
        };
        c.strong(info.with_y(info.y, 22), &e.name, 14, t.text);
        let mut status = e.status.label();
        if e.name != e.id {
            status.push_str(" · ");
            status.push_str(&e.id);
        }
        let color = if Filter::Failed.matches(&e.status) {
            t.red
        } else {
            t.muted
        };
        c.left(info.with_y(info.y + 21, 20), &status, 12, color);
        self.executable(c, program, &e.executable);
    }
    fn executable(&mut self, c: &mut Canvas, r: Rect, path: &str) {
        if path.is_empty() {
            c.left(r, NA, 12, c.t.muted);
            return;
        }
        let hot = self.hit(
            r,
            Cmd::Window(WindowOp::Extra(ExtraOp::CopyExecutable(path.to_owned()))),
            format!("{} · {path}", tr("Скопировать путь")),
        );
        let color = if hot { c.t.accent } else { c.t.label };
        c.icon(Icon::Copy, rect(r.x, r.mid() - 7, 14, 14), color);
        c.left(r.with_x(r.x + 20, r.w - 20), path, 12, color);
    }
}
