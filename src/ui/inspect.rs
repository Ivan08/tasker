//! A process has one sampling target. Its compact readout and its full
//! inspector use the same measurements, independently of visible columns.
use super::charts::{Plot, SECONDS, ceiling, top};
use super::*;
use linux::{Rates, Resources};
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
            Self::Load => "Нагрузка",
            Self::General => "Общие",
            Self::Threads => "Потоки",
            Self::Files => "Файлы",
            Self::Modules => "Модули",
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
                    format!("Команда   {}", data.command),
                    format!("Каталог   {}", data.cwd),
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
            let status = if !live {
                "Процесс завершён   ·   Последние 60 с".to_owned()
            } else if self.paused {
                "Пауза   ·   Последние 60 с".to_owned()
            } else {
                format!(
                    "Последние 60 с   ·   Интервал {}",
                    super::layout::interval(self.interval)
                )
            };
            let mut x = footer.x;
            if live {
                let (icon, hint) = if self.paused {
                    (Icon::Play, "Продолжить мониторинг · Пробел")
                } else {
                    (Icon::Pause, "Приостановить мониторинг · Пробел")
                };
                self.tool(
                    c,
                    rect(x, footer.y, 32, 32),
                    icon,
                    Control::new(hint, Cmd::Control(ControlOp::Pause)),
                );
                x += 41;
            }
            c.dot(
                x + 4,
                footer.mid(),
                3.,
                if !live {
                    t.muted
                } else if self.paused {
                    t.orange
                } else {
                    t.green
                },
            );
            c.left(
                footer.with_x(x + 16, footer.right() - x - 16),
                &status,
                12,
                t.muted,
            );
        } else {
            if let Some(data) = d.data.as_deref() {
                self.inspect_list(c, content, &d.tab.lines(data), d.tab == ProcessTab::General);
            } else {
                let text = if !live {
                    "Процесс завершён"
                } else if d.loading.is_some() {
                    "Чтение данных процесса…"
                } else {
                    "Данные недоступны. Нажмите F5 для повторной попытки"
                };
                c.center(content, text, 14, t.muted);
            }
            let status = if !live {
                "Процесс завершён"
            } else if d.loading.is_some() {
                "Обновление данных…"
            } else {
                "Снимок процесса   ·   Обновить F5"
            };
            c.left(footer, status, 12, t.muted);
        }
    }

    fn inspect_list(&mut self, c: &mut Canvas, list: Rect, data: &[String], general: bool) {
        let t = c.t;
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
        let step = 26;
        let start = self.scroll_range(
            Scroll::Inspect,
            list,
            lines.len() as i32 * step + list.h % step,
            step,
        ) / step;
        if lines.is_empty() {
            c.center(list, "Нет данных или недостаточно прав", 14, t.muted);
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

    pub(super) fn process_numbers(
        &mut self,
        c: &mut Canvas,
        area: Rect,
        key: ProcessKey,
        usage: Resources,
    ) {
        let t = c.t;
        let items = metrics(usage);
        let step = area.h / items.len() as i32;
        for (i, m) in items.into_iter().enumerate() {
            let r = area.with_y(area.y + i as i32 * step, step);
            let (icon, color) = m.style(t);
            let link = m.series == Series::TaskRx;
            let cmd = if link {
                Cmd::Socket(SocketOp::JumpSockets(key))
            } else {
                Cmd::Nothing
            };
            let tip = if link {
                format!("{}   ·   Открыть подключения", m.tip())
            } else {
                m.tip()
            };
            if self.hit(r, cmd, tip) && link {
                c.round(r.inset(-4, 0), 4, t.hover);
            }
            c.icon(icon, rect(r.x, r.mid() - 8, 16, 16), color);
            let name_w = c.measure(m.name, 12, false) + 4;
            c.left(
                r.with_x(r.x + 23, name_w),
                m.name,
                12,
                if link { t.accent } else { t.label },
            );
            let value = r.with_x(r.x + 23 + name_w, r.w - 23 - name_w);
            let s = m.text();
            let size = if c.measure(&s, 13, true) > value.w {
                11
            } else {
                13
            };
            c.text(
                value,
                &s,
                TextStyle::new(size, true, Align::Right),
                if m.value.is_some() { t.text } else { t.muted },
            );
        }
    }

    fn process_charts(&mut self, c: &mut Canvas, area: Rect, now: Instant, usage: Resources) {
        let t = c.t;
        let gap = if area.h >= 390 { 12 } else { 8 };
        let width = (area.w - gap) / 2;
        for (i, m) in metrics(usage).into_iter().enumerate() {
            let i = i as i32;
            let y = area.y + i / 2 * (area.h + gap) / 3;
            let bottom = area.y + (i / 2 + 1) * (area.h + gap) / 3 - gap;
            let b = rect(area.x + i % 2 * (width + gap), y, width, bottom - y);
            let (icon, color) = m.style(t);
            let hot = b.contains(self.input.pointer);
            let compact = b.h < 113;
            let pad = if compact { 8 } else { 12 };
            c.panel(
                b,
                8,
                mix(t.surface, color, 0.025),
                if hot { color } else { t.border },
            );
            let head = b.inset(pad, 0).with_y(
                y + if compact { 1 } else { 4 },
                if compact { 27 } else { 32 },
            );
            c.icon(icon, rect(head.x, head.mid() - 8, 16, 16), color);
            c.strong(head.with_x(head.x + 24, 114), m.name, 13, t.text);
            let mut right = head.right();
            if let Some((down, up)) = m.directions() {
                for (arrow, text, col) in
                    [(Icon::ArrowUp, up, t.blue), (Icon::ArrowDown, down, color)]
                {
                    let w = c.measure(&text, 12, true) + 3;
                    c.text(
                        head.with_x(right - w, w),
                        &text,
                        TextStyle::new(12, true, Align::Right),
                        t.text,
                    );
                    c.icon(arrow, rect(right - w - 17, head.mid() - 7, 14, 14), col);
                    right -= w + 27;
                }
            } else {
                let size = if compact { 14 } else { 16 };
                let text = m.text();
                c.text(
                    head.with_x(head.cx(), head.w / 2),
                    &text,
                    TextStyle::new(size, true, Align::Right),
                    if m.value.is_some() { color } else { t.muted },
                );
                right -= c.measure(&text, size, true) + 10;
            }
            let graph = rect(
                head.x,
                head.bottom() + 1,
                head.w,
                b.bottom() - head.bottom() - pad - 1,
            );
            let one = self.history.line(m.series);
            let two = m.second().and_then(|series| self.history.line(series));
            let mut tip = m.tip();
            if one.is_none() && two.is_none() {
                c.center(graph, "Нет данных", 12, t.muted);
            } else {
                let peak = top(one).max(top(two));
                let max = match m.series {
                    Series::TaskCpu | Series::TaskGpu => ceiling(peak * 1.05).clamp(1., 100.),
                    Series::TaskRead | Series::TaskRx => ceiling(peak.max(1024.)),
                    _ => (peak * 1.12).max(1.),
                };
                let scale = format!("до {}", m.format(max));
                let x = head.x + 35 + c.measure(m.name, 13, true);
                if right - x > c.measure(&scale, 11, false) + 6 {
                    c.left(head.with_x(x, right - x), &scale, 11, t.muted);
                }
                let plot = Plot {
                    r: graph,
                    now,
                    seconds: SECONDS,
                    max,
                };
                plot.draw(
                    c,
                    (one, color),
                    (two, t.blue),
                    (if compact { 2 } else { 3 }, 6),
                );
                if hot {
                    if graph.contains(self.input.pointer)
                        && let Some((p, x, y)) = plot.nearest(c, one, self.input.pointer.0)
                        && (x - self.input.pointer.0).abs()
                            <= (graph.w * self.interval as i32 / 60000).max(8)
                    {
                        let second = two
                            .and_then(|s| s.iter().find(|q| q.at == p.at))
                            .map(|q| q.value);
                        let sample = Metric {
                            value: Some(p.value),
                            other: second,
                            ..m
                        };
                        c.marker(graph, x, y, color);
                        tip = format!(
                            "{}   ·   −{:.1} с   ·   {}",
                            m.name,
                            now.saturating_duration_since(p.at).as_secs_f64(),
                            sample.text()
                        );
                    }
                    tip.push_str(&format!("   ·   Шкала {scale}"));
                }
            }
            self.hits.push(Hit {
                rect: b,
                cmd: Cmd::Plot(PlotOp::Chart),
                tip,
            });
        }
    }
}

#[derive(Clone, Copy)]
struct Metric {
    name: &'static str,
    series: Series,
    value: Option<f64>,
    other: Option<f64>,
}

fn metrics(u: Resources) -> [Metric; 6] {
    use Series::*;
    let single = |name, series, value| Metric {
        name,
        series,
        value,
        other: None,
    };
    let pair = |name, series, rates: Option<Rates>| Metric {
        name,
        series,
        value: rates.map(|r| r.input),
        other: rates.map(|r| r.output),
    };
    [
        single("CPU", TaskCpu, Some(u.cpu)),
        single("Память", TaskRam, Some(u.rss as f64)),
        pair("Диск", TaskRead, u.io),
        pair("Сеть TCP", TaskRx, u.tcp),
        single("GPU", TaskGpu, u.gpu),
        single("Память GPU", TaskVram, u.gpu_memory.map(|n| n as f64)),
    ]
}

impl Metric {
    fn style(self, t: Theme) -> (Icon, Color) {
        match self.series {
            Series::TaskCpu => (Icon::Cpu, t.blue),
            Series::TaskRam => (Icon::Memory, t.violet),
            Series::TaskRead => (Icon::Disk, t.orange),
            Series::TaskRx => (Icon::Network, t.green),
            Series::TaskGpu => (Icon::Gpu, t.pink),
            _ => (Icon::Memory, t.pink),
        }
    }
    fn second(self) -> Option<Series> {
        match self.series {
            Series::TaskRead => Some(Series::TaskWrite),
            Series::TaskRx => Some(Series::TaskTx),
            _ => None,
        }
    }
    fn format(self, v: f64) -> String {
        match self.series {
            Series::TaskCpu | Series::TaskGpu => percent(v),
            Series::TaskRead | Series::TaskRx => speed(v),
            _ => bytes(v as u64),
        }
    }
    fn directions(self) -> Option<(String, String)> {
        Some((speed(self.value?), speed(self.other?)))
    }
    fn text(self) -> String {
        if let Some((down, up)) = self.directions() {
            format!("↓ {down}   ↑ {up}")
        } else {
            self.value
                .map_or_else(|| NA.to_string(), |v| self.format(v))
        }
    }
    fn tip(self) -> String {
        match self.series {
            Series::TaskCpu => "Доля общей мощности CPU".into(),
            Series::TaskRam => "Резидентная память (RSS)".into(),
            Series::TaskGpu => "Наиболее загруженный движок GPU процесса".into(),
            Series::TaskVram => "Видеопамять и память встроенных GPU".into(),
            Series::TaskRead => self.directions().map_or_else(
                || "Нет доступных счётчиков диска".into(),
                |(a, b)| format!("Чтение {a} · Запись {b}"),
            ),
            _ => self.directions().map_or_else(
                || "Нет доступных счётчиков TCP".into(),
                |(a, b)| format!("Приём {a} · Отдача {b}"),
            ),
        }
    }
}
