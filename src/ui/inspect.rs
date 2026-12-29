//! A process has one sampling target. Its compact readout and its full
//! inspector use the same measurements, independently of visible columns.
use tasker::lang::tr;
mod metrics;
mod plots;
mod readout;

use super::*;
use linux::Resources;
use metrics::metrics;
use std::borrow::Cow;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ProcessTab {
    Load,
    General,
    Threads,
    Files,
    Modules,
}

impl ProcessTab {
    const ALL: [Self; 5] = [
        Self::Load,
        Self::General,
        Self::Threads,
        Self::Files,
        Self::Modules,
    ];

    pub(super) fn adjacent(self, forward: bool) -> Self {
        let n = Self::ALL.len();
        Self::ALL[(self as usize + if forward { 1 } else { n - 1 }) % n]
    }

    fn label(self, data: Option<&Inspect>) -> Cow<'static, str> {
        let name = match self {
            Self::Load => tr("Нагрузка"),
            Self::General => tr("Общие"),
            Self::Threads => tr("Потоки"),
            Self::Files => tr("Файлы"),
            Self::Modules => tr("Модули"),
        };
        let count = data.and_then(|d| match self {
            Self::Threads => Some(d.threads.len()),
            Self::Files => Some(d.files.len()),
            Self::Modules => Some(d.modules.len()),
            _ => None,
        });
        match count {
            Some(n) => format!("{name} · {n}").into(),
            None => name.into(),
        }
    }

    fn lines(self, data: &Inspect) -> Cow<'_, [String]> {
        match self {
            Self::Load => (&[][..]).into(),
            Self::Threads => data.threads.as_slice().into(),
            Self::Files => data.files.as_slice().into(),
            Self::Modules => data.modules.as_slice().into(),
            Self::General => {
                let mut lines = vec![
                    tasker::local_format!("Команда   {}", "Command   {}", data.command),
                    tasker::local_format!("Каталог   {}", "Directory   {}", data.cwd),
                ];
                lines.extend(data.status.iter().cloned());
                lines.into()
            }
        }
    }
}

pub(super) struct Inspection {
    pub key: ProcessKey,
    pub title: String,
    pub tab: ProcessTab,
    pub data: Option<Box<Inspect>>,
    pub loading: Option<u64>,
    // Keep the last reading and the time axis fixed if the process exits.
    at: Instant,
    usage: Resources,
}

impl Inspection {
    pub(super) fn record(&mut self, snap: &Snapshot) {
        if let Some(p) = snap.process(self.key) {
            self.usage = p.usage;
            self.at = snap.at;
        }
    }

    pub(super) fn copy_text(&self) -> String {
        if self.tab != ProcessTab::Load {
            return self
                .data
                .as_deref()
                .map_or_else(String::new, |data| self.tab.lines(data).join("\n"));
        }
        let mut lines = vec![self.title.clone()];
        for metric in metrics(self.usage) {
            lines.push(format!("{}    {}", metric.name, metric.text()));
        }
        lines.join("\n")
    }
}

impl App {
    pub(super) fn open_inspect(&mut self) {
        let Some(p) = self.single_key().and_then(|k| self.snap.process(k)) else {
            return;
        };
        let key = p.key;
        self.dialog = Some(Dialog::Inspect(Inspection {
            key,
            title: format!("{}   ·   PID {}", p.identity.name, key.pid),
            tab: ProcessTab::Load,
            data: None,
            loading: None,
            at: self.snap.at,
            usage: p.usage,
        }));
        self.history.set_process(Some(key));
        self.history.record_process(&self.snap);
        self.scroll.remove(&Scroll::Inspect);
        self.input.last_click = None;
        self.dirty = true;
    }

    pub(super) fn inspect_tab(&mut self, tab: ProcessTab, refresh: bool) {
        let Some(Dialog::Inspect(d)) = &mut self.dialog else {
            return;
        };
        d.tab = tab;
        self.scroll.remove(&Scroll::Inspect);
        if tab == ProcessTab::Load {
            self.refresh |= refresh;
            return;
        }
        // Opening the live tab never needs a full fd, task or maps scan.
        // All four snapshot tabs share a single background read.
        let key = d.key;
        if d.loading.is_none()
            && (refresh || d.data.is_none())
            && self.snap.process(key).is_some()
            && let Some(id) = self.enqueue(Work::Inspect(key))
            && let Some(Dialog::Inspect(d)) = &mut self.dialog
        {
            d.loading = Some(id);
        }
    }

    pub(super) fn inspect_body(&mut self, c: &mut Canvas, body: Rect, d: &Inspection) {
        let t = c.t;
        self.inspect_tabs(c, body, d);
        let content = body.with_y(body.y + 45, body.h - 45);
        let footer = rect(body.x, body.bottom() + 11, body.w - 264, 33);
        let live = self.snap.process(d.key).is_some();
        if d.tab == ProcessTab::Load {
            if live && !self.paused {
                // Background charts were painted without motion, before
                // the modal tint. Only these six plots should now scroll.
                c.motion.start(Some(d.at), self.interval);
            }
            self.process_charts(c, content, d.at, d.usage);
            self.live_status(c, footer, live);
        } else {
            if let Some(data) = d.data.as_deref() {
                self.inspect_list(c, content, &d.tab.lines(data), d.tab == ProcessTab::General);
            } else {
                let text = if !live {
                    tr("Процесс завершён")
                } else if d.loading.is_some() {
                    tr("Чтение данных процесса…")
                } else {
                    tr("Данные недоступны. Нажмите F5 для повторной попытки")
                };
                c.center(content, text, 14, t.muted);
            }
            let status = if !live {
                tr("Процесс завершён")
            } else if d.loading.is_some() {
                tr("Обновление данных…")
            } else {
                tr("Снимок процесса   ·   Обновить F5")
            };
            c.left(footer, status, 12, t.muted);
        }
    }

    fn inspect_tabs(&mut self, c: &mut Canvas, body: Rect, d: &Inspection) {
        let n = ProcessTab::ALL.len() as i32;
        for (i, tab) in ProcessTab::ALL.into_iter().enumerate() {
            let left = body.x + i as i32 * (body.w + 6) / n;
            let right = body.x + (i as i32 + 1) * (body.w + 6) / n - 6;
            self.button(
                c,
                rect(left, body.y, right - left, 33),
                Control::new(
                    &tab.label(d.data.as_deref()),
                    Cmd::Dialog(DialogOp::InspectTab(tab)),
                )
                .active(tab == d.tab),
            );
        }
    }

    fn live_status(&mut self, c: &mut Canvas, footer: Rect, live: bool) {
        let t = c.t;
        let (status, color) = self.process_status(t, live);
        let mut x = footer.x;
        if live {
            let (icon, hint) = if self.paused {
                (Icon::Play, tr("Продолжить мониторинг · Пробел"))
            } else {
                (Icon::Pause, tr("Приостановить мониторинг · Пробел"))
            };
            self.tool(
                c,
                rect(x, footer.y, 32, 32),
                icon,
                Control::new(hint, Cmd::Control(ControlOp::Pause)),
            );
            x += 41;
        }
        c.dot(x + 4, footer.mid(), 3., color);
        c.left(
            footer.with_x(x + 16, footer.right() - x - 16),
            &status,
            12,
            t.muted,
        );
    }
    fn process_status(&self, t: Theme, live: bool) -> (String, Color) {
        if !live {
            (tr("Процесс завершён   ·   Последние 60 с").into(), t.muted)
        } else if self.paused {
            (tr("Пауза   ·   Последние 60 с").into(), t.orange)
        } else {
            (
                tasker::local_format!(
                    "Последние 60 с   ·   Интервал {}",
                    "Last 60 s   ·   Interval {}",
                    layout::interval(self.interval)
                ),
                t.green,
            )
        }
    }

    fn inspect_list(&mut self, c: &mut Canvas, list: Rect, data: &[String], general: bool) {
        let t = c.t;
        let lines = inspect_lines(c, list, data, general);
        let step = 26;
        let start = self.scroll_range(
            Scroll::Inspect,
            list,
            lines.len() as i32 * step + list.h % step,
            step,
        ) / step;
        if lines.is_empty() {
            c.center(list, tr("Нет данных или недостаточно прав"), 14, t.muted);
        }
        for (i, text) in lines
            .iter()
            .skip(start as usize)
            .take((list.h / step) as usize)
            .enumerate()
        {
            let b = list.with_y(list.y + i as i32 * step, step);
            if (start + i as i32) % 2 == 0 {
                c.round(b, 4, t.raised);
            }
            c.left(b.inset(9, 0), text, 13, t.label);
            self.hit(b, Cmd::Nothing, *text);
        }
        self.scrollbar(c, Scroll::Inspect);
    }
}
fn inspect_lines<'a>(
    c: &mut Canvas,
    list: Rect,
    data: &'a [String],
    general: bool,
) -> Vec<&'a str> {
    let mut lines = Vec::new();
    for s in data.iter() {
        let mut start = 0;
        let mut width = 0;
        let line_width = if general { list.w - 32 } else { i32::MAX };
        if general {
            for (i, ch) in s.char_indices() {
                let advance = c.measure(&s[i..i + ch.len_utf8()], 13, false);
                if width + advance > line_width {
                    lines.push(&s[start..i]);
                    start = i;
                    width = 0;
                }
                width += advance;
            }
        }
        lines.push(&s[start..]);
    }
    lines
}
