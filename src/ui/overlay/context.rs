use super::*;
use tasker::lang::tr;

impl App {
    pub(super) fn task_menu(&self) -> Vec<Item> {
        let mut out = Vec::new();
        if let Some(key) = self.single_key() {
            out.extend([
                Item::new(tr("Подробнее    Enter"), Cmd::Dialog(DialogOp::Inspect))
                    .icon(Icon::Info),
                Item::new(tr("Подключения"), Cmd::Socket(SocketOp::JumpSockets(key)))
                    .icon(Icon::Network),
            ]);
        }
        let pinned = self
            .tasks
            .selected
            .iter()
            .all(|k| self.tasks.pinned.contains(k));
        out.push(pin_item(pinned));
        out.push(
            Item::new(
                tr("Скопировать"),
                Cmd::Window(WindowOp::Menu(MenuKind::Copy)),
            )
            .icon(Icon::Copy),
        );
        out.push(Item::sep());
        self.task_actions(&mut out);
        out
    }
    fn task_actions(&self, out: &mut Vec<Item>) {
        out.extend([
            Item::new(
                tr("Изменить приоритет"),
                Cmd::Window(WindowOp::Menu(MenuKind::Priority)),
            )
            .icon(Icon::Activity),
            Item::new(tr("Назначить ядра"), Cmd::Process(ProcessOp::Affinity)).icon(Icon::Cpu),
            Item::new(
                tr("Приостановить"),
                Cmd::Process(ProcessOp::Action(Request::Stop)),
            )
            .icon(Icon::Pause),
            Item::new(
                tr("Продолжить"),
                Cmd::Process(ProcessOp::Action(Request::Continue)),
            )
            .icon(Icon::Play),
            Item::sep(),
            Item::new(
                tr("Завершить    Delete"),
                Cmd::Process(ProcessOp::Action(Request::Terminate)),
            )
            .icon(Icon::Stop)
            .danger(),
        ]);
        self.end_process_actions(out);
    }
    fn end_process_actions(&self, out: &mut Vec<Item>) {
        if self.single_key().is_some() {
            out.push(
                Item::new(
                    tr("Завершить дерево"),
                    Cmd::Process(ProcessOp::Action(Request::Tree)),
                )
                .icon(Icon::Tree)
                .danger(),
            );
        }
        out.push(
            Item::new(
                tr("Завершить принудительно"),
                Cmd::Process(ProcessOp::Action(Request::Kill)),
            )
            .icon(Icon::Close)
            .danger(),
        );
    }
    pub(super) fn priority_menu(&self) -> Vec<Item> {
        let nice = self
            .single_key()
            .and_then(|k| self.snap.process(k))
            .map(|p| p.nice);
        [
            (-15, tr("Очень высокий")),
            (-5, tr("Высокий")),
            (0, tr("Обычный")),
            (5, tr("Пониженный")),
            (10, tr("Низкий")),
            (19, tr("Минимальный")),
        ]
        .into_iter()
        .map(|(n, label)| {
            Item::new(
                format!("{label}    nice {n}"),
                Cmd::Process(ProcessOp::Action(Request::Nice(n))),
            )
            .checked(nice == Some(n))
        })
        .collect()
    }

    pub(super) fn socket_menu(&self) -> Vec<Item> {
        let Some(conn) = self.net.selected(&self.snap) else {
            return Vec::new();
        };
        let mut out: Vec<_> = conn
            .owners
            .iter()
            .map(|&key| {
                Item::new(
                    tasker::local_format!("К процессу   PID {}", "Go to process   PID {}", key.pid),
                    Cmd::Dialog(DialogOp::JumpProcess(key)),
                )
                .icon(Icon::Tasks)
            })
            .collect();
        out.push(pin_item(self.net.pinned.contains(&conn.id)));
        self.socket_copy(&mut out, conn);
        if conn.can_disconnect() {
            out.push(Item::sep());
            out.push(
                Item::new(tr("Разъединить TCP"), Cmd::Dialog(DialogOp::Disconnect))
                    .icon(Icon::Stop)
                    .danger(),
            );
        }
        out
    }
    fn socket_copy(&self, out: &mut Vec<Item>, conn: &Connection) {
        out.extend([
            Item::new(
                tr("Скопировать строку"),
                Cmd::Control(ControlOp::Copy(CopyKind::Rows)),
            )
            .icon(Icon::Copy),
            Item::new(
                tr("Локальный адрес"),
                Cmd::Control(ControlOp::Copy(CopyKind::Local)),
            )
            .icon(Icon::Link),
        ]);
        if conn.owners.iter().any(|&key| {
            self.snap
                .process(key)
                .is_some_and(|p| !p.identity.path.is_empty())
        }) {
            out.push(
                Item::new(
                    tr("Скопировать путь"),
                    Cmd::Control(ControlOp::Copy(CopyKind::Path)),
                )
                .icon(Icon::Folder),
            );
        }
        if conn.id.remote.port() != 0 {
            out.push(
                Item::new(
                    tr("Удалённый адрес"),
                    Cmd::Control(ControlOp::Copy(CopyKind::Remote)),
                )
                .icon(Icon::Link),
            );
        }
    }
}

fn pin_item(pinned: bool) -> Item {
    Item::new(
        if pinned {
            tr("Открепить")
        } else {
            tr("Закрепить вверху")
        },
        Cmd::Table(TableOp::Pin),
    )
    .icon(Icon::Target)
}
