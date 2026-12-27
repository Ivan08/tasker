//! Operations that may block on a device, procfs or a large thread group.
//! Jobs are serialized with sampling to keep both memory and I/O bounded.
use std::io;
use tasker::linux::{self, Connection, Inspect, ProcessKey, actions::Action};
use tasker::view::{NA, bytes};

pub enum Work {
    Inspect(ProcessKey),
    Smart(String),
    Apply(Action, Vec<ProcessKey>),
    Disconnect(Connection),
}

pub enum Outcome {
    Inspect(io::Result<Box<Inspect>>),
    Report(String, Vec<String>),
    Notice(String, bool),
}

impl Work {
    pub fn run(self) -> Outcome {
        match self {
            Self::Inspect(key) => Outcome::Inspect(linux::inspect(key).map(Box::new)),
            Self::Smart(disk) => read_smart(&disk),
            Self::Disconnect(c) => match c.disconnect() {
                Ok(()) => Outcome::Notice("TCP-соединение закрыто".into(), false),
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied => Outcome::Notice(
                    "Недостаточно прав для сброса TCP · требуется CAP_NET_ADMIN".into(),
                    true,
                ),
                Err(e) => Outcome::Notice(format!("Не удалось закрыть соединение · {e}"), true),
            },
            Self::Apply(action, keys) => {
                let mut ok = 0;
                let mut error = None;
                for &key in &keys {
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
                    Outcome::Notice(format!("Выполнено {ok} из {} · {reason}", keys.len()), true)
                } else {
                    Outcome::Notice(format!("{} · обработано {ok}", action.label()), false)
                }
            }
        }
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
                    "Linux ограничил доступ к журналу SMART контроллера NVMe.".into(),
                    "Обычные показатели диска доступны на вкладке «Производительность».".into(),
                    "Tasker не запрашивает повышение прав.".into(),
                ],
            );
        }
        Err(e) => return Outcome::Notice(format!("Не удалось прочитать SMART · {e}"), true),
    };
    let size = |n| {
        u64::try_from(n)
            .map(bytes)
            .unwrap_or_else(|_| format!("{n} Б"))
    };
    let t = smart
        .temperature
        .map_or_else(|| NA.to_owned(), |v| format!("{v} °C"));
    let flags = match smart.warnings {
        0 => "Нет".to_owned(),
        bits => format!("0x{bits:02x}"),
    };
    Outcome::Report(
        title,
        vec![
            format!("Критические предупреждения    {flags}"),
            format!("Температура    {t}"),
            format!("Доступный резерв    {}%", smart.spare),
            format!("Порог резерва    {}%", smart.threshold),
            format!("Израсходовано ресурса    {}%", smart.used),
            format!("Прочитано    {}", size(smart.bytes_read)),
            format!("Записано    {}", size(smart.bytes_written)),
            format!("Включений    {}", smart.power_cycles),
            format!("Наработка    {} ч", smart.hours),
            format!("Аварийных выключений    {}", smart.unsafe_shutdowns),
            format!("Ошибок целостности данных    {}", smart.media_errors),
            format!("Записей в журнале ошибок    {}", smart.errors),
        ],
    )
}
