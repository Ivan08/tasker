use tasker::lang::tr;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Startup,
    System,
    User,
}
impl Scope {
    pub fn label(self) -> &'static str {
        match self {
            Self::Startup => tr("Автозагрузка"),
            Self::System => tr("Системные службы"),
            Self::User => tr("Службы пользователя"),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Disable,
    Restore,
    Start,
    Stop,
    Restart,
    Log,
}
impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Self::Disable => tr("Отключить"),
            Self::Restore => tr("Вернуть"),
            Self::Start => tr("Запуск"),
            Self::Stop => tr("Стоп"),
            Self::Restart => tr("Перезапуск"),
            Self::Log => tr("Ошибки"),
        }
    }
}
pub struct Entry {
    pub id: String,
    pub name: String,
    pub status: Status,
    pub executable: String,
    pub detail: String,
    pub actions: &'static [Action],
}
pub struct List {
    pub scope: Scope,
    pub entries: Vec<Entry>,
}
pub struct Request {
    pub scope: Scope,
    pub change: Option<(Action, String)>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Status {
    Startup { disabled: bool },
    Service { active: String, sub: String },
}
impl Status {
    pub fn label(&self) -> String {
        match self {
            Self::Startup { disabled: true } => tr("Отключено").into(),
            Self::Startup { disabled: false } => tr("Разрешено").into(),
            Self::Service { active, sub } => format!("{active} · {sub}"),
        }
    }
}
impl Entry {
    pub fn matches(&self, query: &str) -> bool {
        query.is_empty()
            || self.name.to_lowercase().contains(query)
            || self.id.to_lowercase().contains(query)
            || self.executable.to_lowercase().contains(query)
    }
}
