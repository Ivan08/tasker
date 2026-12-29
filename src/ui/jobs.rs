use super::*;
use tasker::lang::tr;

impl App {
    pub(super) fn enqueue(&mut self, work: Work) -> Option<u64> {
        if self.pending.is_some() {
            self.notice(tr("Дождитесь выполнения предыдущей команды"), true);
            return None;
        }
        self.serial = self.serial.wrapping_add(1);
        self.pending = Some((self.serial, work));
        Some(self.serial)
    }
    pub(super) fn submit(&mut self, work: Work, title: &str) {
        let Some(id) = self.enqueue(work) else { return };
        self.dialog = Some(Dialog::Waiting {
            id,
            title: title.to_owned(),
        });
        self.dirty = true;
    }
    pub fn completed(&mut self, id: u64, outcome: Outcome) {
        if self.views.services.loading == Some(id) {
            self.service_reply(outcome);
            self.dirty = true;
            return;
        }
        let active = matches!(self.dialog,Some(Dialog::Waiting{id:token,..}) if token==id);
        if active {
            self.dialog = None;
            self.scroll.remove(&Scroll::Inspect);
        }
        match outcome {
            Outcome::Inspect(result) => {
                self.finish_inspection(id, result);
            }
            Outcome::Manager(list) if active => self.show_services(list),
            Outcome::Report(title, lines) if active => {
                self.dialog = Some(Dialog::Report { title, lines })
            }
            Outcome::Notice(message, error) => {
                self.notice(message, error);
                self.refresh = true;
            }
            _ => {}
        }
        self.dirty = true;
    }
    pub(super) fn notice(&mut self, text: impl Into<String>, error: bool) {
        self.notice = Some(Notice {
            text: text.into(),
            error,
            expires: Instant::now() + Duration::from_secs(if error { 6 } else { 3 }),
        });
        self.dirty = true;
    }
}

impl App {
    fn finish_inspection(&mut self, id: u64, result: std::io::Result<Box<Inspect>>) {
        // A slow /proc read may finish after Esc or after the user
        // has opened another process, including one with the same PID.
        if let Some(Dialog::Inspect(dialog)) = &mut self.dialog
            && dialog.loading == Some(id)
        {
            dialog.loading = None;
            match result {
                Ok(data) => {
                    dialog.data = Some(data);
                    self.scroll.remove(&Scroll::Inspect);
                }
                Err(e) => self.notice(
                    tasker::local_format!(
                        "Не удалось прочитать данные процесса · {e}",
                        "Could not read process data · {e}"
                    ),
                    true,
                ),
            }
        }
    }
}
