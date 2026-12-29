use super::*;
use tasker::lang::tr;

impl App {
    pub(super) fn copy(&mut self, kind: CopyKind) {
        let text = match kind {
            CopyKind::Inspect => match &self.dialog {
                Some(Dialog::Inspect(dialog)) => dialog.copy_text(),
                Some(Dialog::Report { lines, .. }) => lines.join("\n"),
                Some(Dialog::Info(InfoPage::About)) => about::copy_text(),
                _ => String::new(),
            },

            CopyKind::System => self.system_text(),
            _ if self.page == Page::Connections => {
                let Some(connection) = self.net.selected(&self.snap) else {
                    return;
                };
                self.socket_text(kind, connection)
            }
            _ => self.task_text(kind),
        };
        if text.is_empty() {
            self.notice(tr("Нет доступных данных"), true);
        } else {
            self.out.push(WindowCmd::Copy(text));
            self.notice(tr("Скопировано в буфер обмена"), false);
        }
    }
    pub fn clipboard_failed(&mut self) {
        self.notice(tr("Буфер обмена недоступен"), true);
    }

    fn system_text(&self) -> String {
        use std::fmt::Write as _;
        let s = &self.snap.system;
        let mut summary = format!(
            "{} · {}\nLinux {}\n{}\n{}\n{} RAM",
            s.host.name,
            s.host.os,
            s.host.kernel,
            s.host.model,
            s.host.cpu,
            bytes(s.memory.total)
        );
        for g in &s.gpus {
            let driver = format!("{} {}", g.driver, g.version);
            let _ = write!(summary, "\nGPU {} · {} · {}", g.model, driver.trim(), g.pci);
            if let Some(size) = g.vram {
                let _ = write!(summary, " · {} VRAM", bytes(size));
            }
        }
        summary
    }

    fn socket_text(&self, kind: CopyKind, c: &Connection) -> String {
        match kind {
            CopyKind::Local => c.id.local.to_string(),
            CopyKind::Remote => c.id.remote.to_string(),
            CopyKind::Pid => socket_cell(c, SocketColumn::Pid, &self.snap),
            CopyKind::Path => socket_cell(c, SocketColumn::Path, &self.snap),
            _ => self
                .net
                .columns()
                .into_iter()
                .map(|col| socket_cell(c, col, &self.snap))
                .collect::<Vec<_>>()
                .join("\t"),
        }
    }

    fn task_text(&self, kind: CopyKind) -> String {
        let tasks = &self.snap.processes;
        tasks
            .iter()
            .enumerate()
            .filter(|(_, p)| self.tasks.selected.contains(&p.key))
            .map(|(i, p)| match kind {
                CopyKind::Name => p.identity.name.clone(),
                CopyKind::Pid => p.key.pid.to_string(),
                CopyKind::Path => p.identity.path.clone(),
                _ => {
                    let row = TaskRow {
                        index: i,
                        pinned: false,
                        group: None,
                        members: vec![],
                        depth: 0,
                        expanded: false,
                        usage: p.usage,
                        threads: p.threads,
                        virtual_size: p.virtual_size,
                    };
                    self.tasks
                        .columns
                        .iter()
                        .map(|&col| row.cell(col, tasks))
                        .collect::<Vec<_>>()
                        .join("\t")
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}
