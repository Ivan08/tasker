//! Operations that may block on a device, procfs or a large thread group.
//! Jobs are serialized with sampling to keep both memory and I/O bounded.
use std::io;
use tasker::lang::tr;
use tasker::linux::{self, Connection, Inspect, ProcessKey, actions::Action};
use tasker::view::{NA, bytes};

pub enum Work {
    Manager(crate::manager::Request),
    Inspect(ProcessKey),
    Smart(String),
    Apply(Action, Vec<ProcessKey>),
    Disconnect(Connection),
}

pub enum Outcome {
    Manager(crate::manager::List),
    Inspect(io::Result<Box<Inspect>>),
    Report(String, Vec<String>),
    Notice(String, bool),
}

impl Work {
    pub fn run(self) -> Outcome {
        match self {
            Self::Manager(job) => job.run(),
            Self::Inspect(key) => Outcome::Inspect(linux::inspect(key).map(Box::new)),
            Self::Smart(disk) => read_smart(&disk),
            Self::Disconnect(c) => match c.disconnect() {
                Ok(()) => Outcome::Notice(tr("TCP-соединение закрыто").into(), false),
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied => Outcome::Notice(
                    tr("Недостаточно прав для сброса TCP · требуется CAP_NET_ADMIN").into(),
                    true,
                ),
                Err(e) => Outcome::Notice(
                    tasker::local_format!(
                        "Не удалось закрыть соединение · {e}",
                        "Could not close connection · {e}"
                    ),
                    true,
                ),
            },

            Self::Apply(action, keys) => apply(&action, &keys),
        }
    }
}

fn apply(action: &Action, keys: &[ProcessKey]) -> Outcome {
    let mut ok = 0;
    let mut error = None;
    for &key in keys {
        match action.apply(key) {
            Ok(()) => ok += 1,
            Err(e) => {
                if error.is_none() {
                    error = Some(format!("PID {} · {e}", key.pid));
                }
            }
        }
    }
    if let Some(reason) = error {
        Outcome::Notice(
            tasker::local_format!(
                "Выполнено {ok} из {} · {reason}",
                "Completed {ok} of {} · {reason}",
                keys.len()
            ),
            true,
        )
    } else {
        Outcome::Notice(
            tasker::local_format!(
                "{} · обработано {ok}",
                "{} · processed {ok}",
                action.label()
            ),
            false,
        )
    }
}

fn read_smart(disk: &str) -> Outcome {
    let title = format!("SMART   ·   {disk}");
    let smart = match linux::read_smart(disk) {
        Ok(data) => data,
        Err(e)
            if e.kind() == io::ErrorKind::PermissionDenied
                || e.raw_os_error() == Some(libc::EACCES) =>
        {
            return Outcome::Report(
                title,
                vec![
                    tr("Linux ограничил доступ к журналу SMART контроллера NVMe.").into(),
                    tr("Обычные показатели диска доступны на вкладке «Производительность».").into(),
                    tr("Tasker не запрашивает повышение прав.").into(),
                ],
            );
        }
        Err(e) => {
            return Outcome::Notice(
                tasker::local_format!(
                    "Не удалось прочитать SMART · {e}",
                    "Could not read SMART · {e}"
                ),
                true,
            );
        }
    };

    report(title, smart)
}

fn report(title: String, smart: linux::Smart) -> Outcome {
    let size = |n| {
        u64::try_from(n)
            .map(bytes)
            .unwrap_or_else(|_| tasker::local_format!("{n} Б", "{n} B"))
    };
    let t = smart
        .temperature
        .map_or_else(|| NA.to_owned(), |v| format!("{v} °C"));
    let flags = match smart.warnings {
        0 => tr("Нет").to_owned(),
        bits => format!("0x{bits:02x}"),
    };
    Outcome::Report(
        title,
        vec![
            format!("{}    {flags}", tr("Критические предупреждения")),
            format!("{}    {t}", tr("Температура")),
            format!("{}    {}%", tr("Доступный резерв"), smart.spare),
            format!("{}    {}%", tr("Порог резерва"), smart.threshold),
            format!("{}    {}%", tr("Израсходовано ресурса"), smart.used),
            format!("{}    {}", tr("Прочитано"), size(smart.bytes_read)),
            format!("{}    {}", tr("Записано"), size(smart.bytes_written)),
            format!("{}    {}", tr("Включений"), smart.power_cycles),
            tasker::local_format!("Наработка    {} ч", "Power on    {} h", smart.hours),
            format!(
                "{}    {}",
                tr("Аварийных выключений"),
                smart.unsafe_shutdowns
            ),
            format!(
                "{}    {}",
                tr("Ошибок целостности данных"),
                smart.media_errors
            ),
            format!("{}    {}", tr("Записей в журнале ошибок"), smart.errors),
        ],
    )
}
