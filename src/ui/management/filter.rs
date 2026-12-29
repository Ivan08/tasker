use super::*;
use crate::manager::Status;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) enum Filter {
    #[default]
    All,
    Enabled,
    Disabled,
    Active,
    Running,
    Exited,
    Inactive,
    Failed,
    Other,
}
impl Filter {
    fn choices(scope: Scope) -> &'static [Self] {
        use Filter::*;
        match scope {
            Scope::Startup => &[All, Enabled, Disabled],
            _ => &[All, Active, Running, Exited, Inactive, Failed, Other],
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::All => tr("Все состояния"),
            Self::Enabled => tr("Разрешено"),
            Self::Disabled => tr("Отключено"),
            Self::Active => tr("Активные"),
            Self::Running => tr("Работающие"),
            Self::Exited => tr("Завершившие работу"),
            Self::Inactive => tr("Неактивные"),
            Self::Failed => tr("С ошибкой"),
            Self::Other => tr("Прочие состояния"),
        }
    }
    pub(super) fn matches(self, status: &Status) -> bool {
        match status {
            Status::Startup { disabled: true } => matches!(self, Self::All | Self::Disabled),
            Status::Startup { disabled: false } => matches!(self, Self::All | Self::Enabled),
            Status::Service { active, sub } => self.unit(active, sub),
        }
    }
    fn unit(self, active: &str, sub: &str) -> bool {
        match self {
            Self::All => true,
            Self::Active => active == "active",
            Self::Running => (active, sub) == ("active", "running"),
            Self::Exited => (active, sub) == ("active", "exited"),
            Self::Inactive => active == "inactive",
            Self::Failed => active == "failed",
            Self::Other => !matches!(active, "active" | "inactive" | "failed"),
            _ => false,
        }
    }
}
impl App {
    pub(in crate::ui) fn service_filters(&self) -> Vec<Item> {
        let state = &self.views.services;
        let query = state.query.to_lowercase();
        Filter::choices(state.scope)
            .iter()
            .map(|&filter| {
                let count = state.list.as_ref().map(|l| {
                    l.entries
                        .iter()
                        .filter(|e| filter.matches(&e.status) && e.matches(&query))
                        .count()
                });
                let name = filter.label();
                let label = count.map_or_else(|| name.to_owned(), |n| format!("{name}  ·  {n}"));
                Item::new(label, Cmd::Window(WindowOp::Extra(ExtraOp::Filter(filter))))
                    .checked(filter == state.filter)
            })
            .collect()
    }
    pub(super) fn service_tools(&mut self, c: &mut Canvas, r: Rect) {
        let wide = r.w >= 348;
        let width = if wide { 137 } else { 34 };
        let refresh = rect(r.right() - width, r.y, width, r.h);
        let control = Control::new(tr("Обновить · F5"), Cmd::Control(ControlOp::Refresh));
        if wide {
            self.button(c, refresh, control)
        } else {
            self.tool(c, refresh, Icon::Refresh, control)
        }
        let filter = self.views.services.filter;
        let w = (r.w - width - 10).min(190);
        self.dropdown(
            c,
            rect(refresh.x - w - 8, r.y, w, r.h),
            Control::new(
                filter.label(),
                Cmd::Window(WindowOp::Menu(MenuKind::ServiceFilter)),
            )
            .active(filter != Filter::All),
        );
    }
}

#[test]
fn filters_distinguish_startup_and_active_substates() {
    let disabled = Status::Startup { disabled: true };
    assert!(Filter::Disabled.matches(&disabled));
    assert!(!Filter::Enabled.matches(&disabled));
    assert!(Filter::Active.unit("active", "exited"));
    assert!(Filter::Exited.unit("active", "exited"));
    assert!(!Filter::Running.unit("active", "exited"));
    assert!(Filter::Running.unit("active", "running"));
    assert!(Filter::Other.unit("activating", "start"));
    assert!(!Filter::Active.unit("inactive", "dead"));
    assert!(Filter::Failed.unit("failed", "failed"));
}
