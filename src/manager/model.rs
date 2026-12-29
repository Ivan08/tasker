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
    pub status: String,
    pub detail: String,
    pub actions: &'static [Action],
}
pub struct List {
    pub scope: Scope,
    pub entries: Vec<Entry>,
    pub query: String,
}
pub struct Request {
    pub scope: Scope,
    pub change: Option<(Action, String)>,
    pub query: String,
}
