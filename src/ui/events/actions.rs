use super::*;
use tasker::lang::tr;
use tasker::linux::actions::{affinity, subtree};

impl App {
    fn selected_keys(&self) -> Vec<ProcessKey> {
        self.snap
            .processes
            .iter()
            .filter(|p| self.tasks.selected.contains(&p.key))
            .map(|p| p.key)
            .collect()
    }

    pub(super) fn set_affinity(&mut self) {
        let keys = self.selected_keys();
        if let Some(&key) = keys.first() {
            match affinity(key) {
                Ok(cpus) => {
                    self.dialog = Some(Dialog::Affinity {
                        keys,
                        selected: cpus.into_iter().collect(),
                    })
                }
                Err(e) => self.notice(e.to_string(), true),
            }
        }
    }

    pub(super) fn ask_action(&mut self, req: Request) {
        let Some((action, keys)) = self.action_targets(req) else {
            return;
        };
        if keys.is_empty() {
            self.notice(tr("Выберите процесс"), true);
            return;
        }
        if keys
            .iter()
            .any(|k| k.pid <= 1 || k.pid == std::process::id())
        {
            self.notice(tr("Снимите выделение с Tasker и PID 1"), true);
            return;
        }
        let title = if req == Request::Tree {
            tr("Завершить дерево процессов").into()
        } else {
            action.label().to_owned()
        };
        let targets = self.target_names(&keys);
        let note = action_note(&action);
        let description = tasker::local_format!(
            "Выбрано {} — {targets}\n{note}",
            "Selected {} — {targets}\n{note}",
            keys.len()
        );
        self.dialog = Some(Dialog::Action {
            action,
            keys,
            title,
            description,
        });
    }

    fn action_targets(&self, req: Request) -> Option<(Action, Vec<ProcessKey>)> {
        let mut keys = self.selected_keys();
        let action = match req {
            Request::Terminate => Action::Terminate,
            Request::Kill => Action::Kill,
            Request::Stop => Action::Suspend,
            Request::Continue => Action::Resume,
            Request::Nice(n) => Action::Nice(n),
            Request::Tree => {
                if keys.len() != 1 {
                    return None;
                }
                keys = subtree(&self.snap.processes, keys[0]);
                Action::Terminate
            }
        };
        Some((action, keys))
    }
    pub(super) fn confirm(&mut self) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        let (action, keys) = match dialog {
            Dialog::Action { action, keys, .. } => (action, keys),
            Dialog::Affinity { keys, selected } => {
                if selected.is_empty() {
                    self.dialog = Some(Dialog::Affinity { keys, selected });
                    self.notice(tr("Выберите хотя бы одно ядро"), true);
                    return;
                }
                (Action::Affinity(selected.into_iter().collect()), keys)
            }
            Dialog::Change(job) => {
                let title = job.scope.label();
                self.submit(Work::Manager(job), title);
                return;
            }
            Dialog::Disconnect(conn) => {
                self.submit(Work::Disconnect(conn), tr("Закрытие соединения…"));
                return;
            }
            _ => return,
        };
        self.submit(Work::Apply(action, keys), tr("Выполнение команды…"));
    }
}

fn action_note(action: &Action) -> String {
    match action {
        Action::Nice(n) => tasker::local_format!(
            "Новое значение nice {n}. Для повышения приоритета могут потребоваться дополнительные права.",
            "New nice value {n}. Raising priority may require additional permissions."
        ),
        Action::Kill => {
            tr("SIGKILL немедленно завершит процесс. Несохранённые данные будут потеряны.").into()
        }
        Action::Terminate => {
            tr("Будет отправлен SIGTERM. Несохранённые данные могут быть потеряны.").into()
        }
        Action::Suspend => tr("SIGSTOP приостановит выполнение до команды «Продолжить».").into(),
        Action::Resume => tr("SIGCONT возобновит выполнение остановленных процессов.").into(),
        _ => String::new(),
    }
}

impl App {
    fn target_names(&self, keys: &[ProcessKey]) -> String {
        let mut targets = keys
            .iter()
            .take(3)
            .filter_map(|&k| self.snap.process(k))
            .map(|p| format!("{} ({})", p.identity.name, p.key.pid))
            .collect::<Vec<_>>()
            .join(", ");
        if keys.len() > 3 {
            targets += &tasker::local_format!(" и ещё {}", " and {} more", keys.len() - 3);
        }
        targets
    }
}
