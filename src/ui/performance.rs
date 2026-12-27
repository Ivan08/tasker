use super::charts::{Plot, SECONDS, ceiling, top};
use super::*;
use std::collections::VecDeque;

type LineRef<'a> = Option<&'a VecDeque<Point>>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Unit {
    Percent,
    Bytes,
    Speed,
}
impl Unit {
    fn display(self, v: f64) -> String {
        match self {
            Self::Percent => percent(v),
            Self::Bytes => bytes(v as u64),
            Self::Speed => speed(v),
        }
    }
}

struct Info {
    title: String,
    model: String,
    value: String,
    color: Color,
    icon: Icon,
    primary: &'static str,
    secondary: &'static str,
    unit: Unit,
    maximum: f64,
}

fn or_na(s: &str) -> String {
    if s.is_empty() { NA.into() } else { s.into() }
}
fn device_info(device: &Device, s: &System, t: Theme) -> Option<Info> {
    let v = match device {
        Device::Cpu => {
            let host = &s.host;
            Info {
                title: "Процессор".into(),
                model: if host.cpu.is_empty() {
                    std::env::consts::ARCH.into()
                } else {
                    host.cpu.clone()
                },
                value: format!("{}   ·   {}", percent(s.cpu.usage), frequency(s.cpu.mhz)),
                color: t.blue,
                icon: Icon::Cpu,
                primary: "Загрузка",
                secondary: "Время ядра",
                unit: Unit::Percent,
                maximum: 100.,
            }
        }
        Device::Memory => {
            let m = &s.memory;
            Info {
                title: "Память".into(),
                model: format!("{} оперативной памяти", bytes(m.total)),
                value: format!("{}   ·   {}", percent(m.percent()), bytes(m.used())),
                color: t.violet,
                icon: Icon::Memory,
                primary: "Используется",
                secondary: "Подкачка",
                unit: Unit::Bytes,
                maximum: m.total.max(m.swap) as f64,
            }
        }
        Device::Disk(id) => {
            let d = s.disks.iter().find(|d| d.name == *id)?;
            Info {
                title: format!("Диск   {}", d.name),
                model: if d.model.is_empty() {
                    format!("/dev/{}", id)
                } else {
                    d.model.clone()
                },
                value: format!("{}   ·   {}", percent(d.busy), speed(d.rates.total())),
                color: t.orange,
                icon: Icon::Disk,
                primary: "Чтение",
                secondary: "Запись",
                unit: Unit::Speed,
                maximum: 0.,
            }
        }
        Device::Network(id) => {
            let n = s.net.iter().find(|n| n.name == *id)?;
            let label = if n.wireless {
                "Wi-Fi"
            } else if n.physical {
                "Ethernet"
            } else if id == "lo" {
                "Loopback"
            } else {
                "Интерфейс"
            };
            let model = if n.up {
                "Подключён"
            } else {
                "Нет соединения"
            };
            Info {
                title: format!("{label}   {id}"),
                model: model.into(),
                value: format!("↓ {}   ↑ {}", speed(n.rates.input), speed(n.rates.output)),
                color: t.green,
                icon: Icon::Network,
                primary: "Приём",
                secondary: "Отдача",
                unit: Unit::Speed,
                maximum: 0.,
            }
        }
        Device::Gpu(id) => {
            let g = s.gpus.iter().find(|g| g.name == *id)?;
            let main = if g.outside_rc6 {
                "Вне энергосбережения RC6"
            } else if g.driver == "nvidia" && !g.engines.is_empty() {
                "Самый загруженный движок"
            } else {
                "Загрузка GPU"
            };
            Info {
                title: format!("GPU   {}   ·   {id}", g.vendor()),
                model: g.model.clone(),
                value: g.status_line(),
                color: t.pink,
                icon: Icon::Gpu,
                primary: main,
                secondary: if g.vram.is_some() {
                    "Занято VRAM"
                } else {
                    "Макс. по DRM"
                },
                unit: Unit::Percent,
                maximum: 100.,
            }
        }
        Device::Battery(id) => {
            let b = s.batteries.iter().find(|b| b.name == *id)?;
            Info {
                title: format!("Батарея   {id}"),
                model: b.model.clone(),
                value: format!("{}%   ·   {}", b.percent, battery_state(&b.status)),
                color: t.green,
                icon: Icon::Power,
                primary: "Заряд",
                secondary: "",
                unit: Unit::Percent,
                maximum: 100.,
            }
        }
    };
    Some(v)
}

// Only the detailed panel formats hardware counters and network addresses.
// The overview and sidebar request just the name, label, units and scale.
fn device_stats(device: &Device, s: &System) -> Option<Vec<(&'static str, String)>> {
    Some(match device {
        Device::Cpu => {
            let host = &s.host;
            vec![
                ("Загрузка", percent(s.cpu.usage)),
                ("Средняя частота", frequency(s.cpu.mhz)),
                ("Температура", temp(s.cpu_temp)),
                ("Мощность", watts(s.cpu_power)),
                (
                    "Физические ядра",
                    if host.physical > 0 {
                        host.physical.to_string()
                    } else {
                        NA.into()
                    },
                ),
                ("Логические CPU", s.cores.len().to_string()),
                ("Макс. частота", frequency(host.max_mhz as f64)),
                ("Время ядра", percent(s.cpu.kernel)),
                ("Процессы", compact_count(s.processes as u64)),
                ("Потоки", compact_count(s.threads)),
                (
                    "Средняя нагрузка",
                    format!("{:.2}  {:.2}  {:.2}", s.load[0], s.load[1], s.load[2]),
                ),
                ("Время работы", uptime(s.uptime)),
            ]
        }
        Device::Memory => {
            let m = &s.memory;
            vec![
                ("Занято", bytes(m.used())),
                ("Доступно", bytes(m.available)),
                ("Свободно", bytes(m.free)),
                ("Кэш", bytes(m.cache)),
                ("Буферы", bytes(m.buffers)),
                ("Общая память", bytes(m.shared)),
                ("Память slab", bytes(m.slab)),
                ("Ожидает записи", bytes(m.dirty)),
                ("Всего RAM", bytes(m.total)),
                ("Загрузка", percent(m.percent())),
                ("Подкачка", bytes(m.swap.saturating_sub(m.swap_free))),
                ("Всего swap", bytes(m.swap)),
            ]
        }
        Device::Disk(id) => {
            let d = s.disks.iter().find(|d| d.name == *id)?;
            vec![
                ("Чтение", speed(d.rates.input)),
                ("Запись", speed(d.rates.output)),
                ("Активное время", percent(d.busy)),
                ("Температура", temp(d.temp)),
                ("Чтений в секунду", format!("{:.0}", d.iops.input)),
                ("Записей в секунду", format!("{:.0}", d.iops.output)),
                ("Очередь", d.queue.to_string()),
                ("Задержка", format!("{:.2} мс", d.latency_ms)),
                ("Прочитано", bytes(d.bytes[0])),
                ("Записано", bytes(d.bytes[1])),
                ("Тип", d.kind.into()),
                ("Объём", bytes(d.capacity)),
            ]
        }
        Device::Network(id) => {
            let n = s.net.iter().find(|n| n.name == *id)?;
            vec![
                ("Приём", speed(n.rates.input)),
                ("Отдача", speed(n.rates.output)),
                ("Получено", bytes(n.bytes[0])),
                ("Отправлено", bytes(n.bytes[1])),
                ("Входящие пакеты", compact_count(n.packets[0])),
                ("Исходящие пакеты", compact_count(n.packets[1])),
                (
                    "Ошибки RX / TX",
                    format!("{} / {}", n.errors[0], n.errors[1]),
                ),
                (
                    "Потери RX / TX",
                    format!("{} / {}", n.dropped[0], n.dropped[1]),
                ),
                (
                    "Скорость линии",
                    n.speed.map_or_else(|| NA.into(), |v| format!("{v} Мбит/с")),
                ),
                ("MAC", or_na(&n.mac)),
                (
                    "IPv4",
                    or_na(
                        &n.addresses
                            .iter()
                            .filter(|v| !v.contains(':'))
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", "),
                    ),
                ),
                (
                    "IPv6",
                    or_na(
                        &n.addresses
                            .iter()
                            .filter(|v| v.contains(':'))
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", "),
                    ),
                ),
            ]
        }
        Device::Gpu(id) => {
            let g = s.gpus.iter().find(|g| g.name == *id)?;
            let load = g.activity().map_or_else(
                || {
                    if g.sleeping {
                        "Сон".into()
                    } else {
                        NA.into()
                    }
                },
                percent,
            );
            let mhz = |v: Option<u64>| v.map_or_else(|| NA.into(), |n| format!("{n} МГц"));
            let driver = format!("{} {}", g.driver, g.version).trim().to_owned();
            let mut stats = vec![
                (
                    if g.outside_rc6 {
                        "Вне RC6"
                    } else {
                        "Загрузка"
                    },
                    load,
                ),
                ("Частота GPU", mhz(g.mhz)),
            ];
            if let Some(total) = g.vram {
                stats.extend([
                    ("Занято VRAM", g.vram_used.map_or_else(|| NA.into(), bytes)),
                    ("Объём VRAM", bytes(total)),
                    ("Температура", temp(g.temp)),
                    ("Мощность", watts(g.watts)),
                    ("Частота памяти", mhz(g.memory_mhz)),
                    (
                        "Контроллер памяти",
                        g.mem_busy.map_or_else(|| NA.into(), percent),
                    ),
                    ("Лимит мощности", watts(g.power_cap)),
                    (
                        "Режим",
                        g.pstate.map_or_else(
                            || {
                                if g.sleeping {
                                    "Сон".into()
                                } else {
                                    "Активно".into()
                                }
                            },
                            |p| format!("P{p}"),
                        ),
                    ),
                ]);
            } else {
                let client_mem = g
                    .clients
                    .values()
                    .filter_map(|u| u.memory)
                    .fold(0u64, u64::saturating_add);
                stats.push((
                    "Память клиентов",
                    if client_mem > 0 {
                        bytes(client_mem)
                    } else {
                        NA.into()
                    },
                ));
                stats.push(("Процессы GPU", g.clients.len().to_string()));
                for (name, v) in g.engines.iter().take(4) {
                    let label = match name.as_str() {
                        "render" | "rcs" => "Рендер · DRM",
                        "copy" | "bcs" => "Копирование · DRM",
                        "video" | "vcs" => "Видео · DRM",
                        "video-enhance" | "vecs" => "Обработка · DRM",
                        "compute" | "ccs" => "Вычисления · DRM",
                        _ => "Движок · DRM",
                    };
                    stats.push((label, percent(*v)));
                }
                if g.temp.is_some() {
                    stats.push(("Температура", temp(g.temp)));
                }
                if g.watts.is_some() {
                    stats.push(("Мощность", watts(g.watts)));
                }
            }
            stats.push(("Драйвер", or_na(&driver)));
            stats.push(("Адрес PCI", or_na(&g.pci)));
            stats
        }
        Device::Battery(id) => {
            let b = s.batteries.iter().find(|b| b.name == *id)?;
            let energy = |v: Option<f64>| v.map_or_else(|| NA.into(), |n| format!("{n:.1} Вт·ч"));
            vec![
                ("Заряд", format!("{}%", b.percent)),
                ("Состояние", battery_state(&b.status).to_owned()),
                ("Мощность", watts(b.watts)),
                ("Здоровье", b.health.map_or_else(|| NA.into(), percent)),
                ("Энергия", energy(b.wh)),
                ("Полная ёмкость", energy(b.full_wh)),
                (
                    "Циклы",
                    b.cycles.map_or_else(|| NA.into(), |v| v.to_string()),
                ),
                ("Обновление", "10 с".into()),
            ]
        }
    })
}

impl App {
    pub(super) fn devices(&self) -> Vec<(Device, String)> {
        self.device_list()
            .into_iter()
            .map(|(key, item)| (key, item.title))
            .collect()
    }
    fn device_list(&self) -> Vec<(Device, Info)> {
        let q = self.perf_query.trim().to_lowercase();
        let sys = &self.snap.system;
        sys.devices()
            .into_iter()
            .filter_map(|dev| {
                let item = device_info(&dev, sys, Theme::new(self.light))?;
                let aliases = match &dev {
                    Device::Cpu => "cpu процессор",
                    Device::Memory => "ram память swap",
                    Device::Network(_) => "сеть net network",
                    Device::Disk(_) => "disk ssd hdd",
                    Device::Gpu(_) => "видеокарта gpu",
                    Device::Battery(_) => "battery",
                };
                (q.is_empty()
                    || item.title.to_lowercase().contains(&q)
                    || item.model.to_lowercase().contains(&q)
                    || aliases.contains(&q))
                .then_some((dev, item))
            })
            .collect()
    }
    pub(super) fn performance(&mut self, c: &mut Canvas, r: Rect) {
        let t = c.t;
        let devices = self.device_list();
        if devices.is_empty() {
            c.panel(r, 10, t.surface, t.border);
            c.center(r, "По этому запросу нет устройств", 15, t.muted);
            return;
        }
        if !devices.iter().any(|(key, _)| *key == self.history.selected) {
            self.history.set_device(devices[0].0.clone());
        }
        if self.views.all_charts {
            return self.chart_overview(c, r, &devices);
        }
        let width = (r.w * 22 / 100).clamp(225, 340);
        let mut panel = r;
        if r.w >= 900 {
            let rail = r.with_x(r.x, width);
            c.fill(r.with_x(rail.right() - 12, 38), t.bg);
            c.panel(rail, 10, t.surface, t.border);
            let area = rail.inset(5, 6);
            let row_h = if r.h >= 625 { 79 } else { 68 };
            let count = area.h / row_h;
            let start = self.scroll_range(
                Scroll::Devices,
                area,
                devices.len() as i32 * row_h + area.h % row_h,
                row_h,
            ) / row_h;
            for (idx, (dev, info)) in devices
                .iter()
                .skip(start as usize)
                .take(count as usize)
                .enumerate()
            {
                let b = rect(
                    area.x + 1,
                    area.y + idx as i32 * row_h,
                    area.w - 7,
                    row_h - 3,
                );
                let active = self.history.selected == *dev;
                let hot = self.hit(b, Cmd::Plot(PlotOp::Device(dev.clone())), &info.model);
                if active || hot {
                    c.round(
                        b,
                        8,
                        if active {
                            mix(t.surface, info.color, 0.12)
                        } else {
                            t.hover
                        },
                    );
                }
                if active {
                    c.round(rect(b.x, b.mid() - 15, 3, 30), 2, info.color);
                }
                let w = (b.w / 3).clamp(54, 85);
                let graph = rect(b.right() - w - 10, b.mid() - 19, w, 38);
                let title = rect(b.x + 13, b.mid() - 27, graph.x - b.x - 18, 18);
                c.strong(
                    title,
                    &info.title,
                    13,
                    if active { info.color } else { t.text },
                );
                c.left(title.with_y(b.mid() - 9, 17), &info.model, 12, t.muted);
                c.left(title.with_y(b.mid() + 10, 17), &info.value, 12, t.label);
                let line = self.history.devices.get(dev);
                let top = if info.maximum > 0. {
                    info.maximum
                } else {
                    ceiling(top(line))
                };
                c.round(graph, 4, mix(t.bg, info.color, 0.045));
                Plot::new(graph.inset(2, 2), self.snap.at, top).spark(c, line, info.color);
            }
            self.scrollbar(c, Scroll::Devices);
            panel = rect(r.x + width + 13, r.y, r.w - width - 13, r.h);
        }
        c.panel(panel, 10, t.surface, t.border);
        let area = panel.inset(if r.w > 1020 { 23 } else { 16 }, 14);
        if let Some((_, info)) = devices.iter().find(|(k, _)| *k == self.history.selected) {
            self.device_panel(c, area, info);
        }
    }

    fn chart_series(&self, key: &Device) -> (LineRef<'_>, LineRef<'_>) {
        let s = &self.snap.system;
        match key {
            Device::Cpu => (
                self.history.line(Series::Cpu),
                if self.views.kernel {
                    self.history.line(Series::Kernel)
                } else {
                    None
                },
            ),
            Device::Memory => (
                self.history.line(Series::Memory),
                if s.memory.swap > 0 {
                    self.history.line(Series::Swap)
                } else {
                    None
                },
            ),
            Device::Gpu(id) => {
                let vram = s
                    .gpus
                    .iter()
                    .find(|g| g.name == *id)
                    .is_some_and(|g| g.vram.is_some());
                (
                    self.history.devices.get(key),
                    self.history.tracks.get(key).map(|p| &p[usize::from(vram)]),
                )
            }
            Device::Disk(_) | Device::Network(_) => self
                .history
                .tracks
                .get(key)
                .map_or((None, None), |pair| (Some(&pair[0]), Some(&pair[1]))),
            _ => (self.history.devices.get(key), None),
        }
    }

    fn chart_overview(&mut self, c: &mut Canvas, r: Rect, devices: &[(Device, Info)]) {
        let t = c.t;
        let n = devices.len() as i32;
        // Prefer complete rows, with room for a title, current readings and a legend.
        let max_cols = (r.w / 304).clamp(1, 6).min(n);
        let cols = (1..=max_cols)
            .min_by_key(|&cols| {
                let rows = (n + cols - 1) / cols;
                let (w, h) = (r.w / cols, r.h / rows);
                (w - h * 2).abs() + (cols * rows - n) * 28 + (157 - h).max(0) * 12
            })
            .unwrap_or(1);
        let rows = (n + cols - 1) / cols;
        let visible_rows = rows.min(((r.h + 10) / 155).max(1));
        let step = (r.h + 10) / visible_rows;
        let start = self.scroll_range(
            Scroll::Performance,
            r,
            rows * step + (r.h + 10) % step - 10,
            step,
        ) / step;
        let right = if rows * step > r.h + 10 { 9 } else { 0 };
        for (i, (key, info)) in devices.iter().enumerate() {
            let i = i as i32;
            let row = i / cols - start;
            if row < 0 || (row + 1) * step > r.h + 10 {
                continue;
            }
            let count = (n - i / cols * cols).min(cols);
            let col = i % cols;
            let w = r.w - right + 10;
            let x = col * w / count;
            let b = rect(
                r.x + x,
                r.y + row * step,
                (col + 1) * w / count - x - 10,
                step - 10,
            );
            let hot = self.hit(b, Cmd::Plot(PlotOp::Device(key.clone())), &info.model);
            c.panel(
                b,
                10,
                if hot { t.raised } else { t.surface },
                if hot { info.color } else { t.border },
            );
            let header = b.inset(13, 0).with_y(b.y + 9, 23);
            c.icon(
                info.icon,
                rect(header.x, header.mid() - 9, 18, 18),
                info.color,
            );
            c.strong(
                header.with_x(header.x + 25, header.w - 43),
                &info.title,
                15,
                t.text,
            );
            c.icon(
                Icon::Right,
                rect(header.right() - 16, header.mid() - 7, 14, 14),
                if hot { info.color } else { t.muted },
            );
            let (one, two) = self.chart_series(key);
            let max = if info.maximum > 0. {
                info.maximum
            } else {
                ceiling(top(one).max(top(two)).max(1024.))
            };
            let now = self.snap.at;
            let second = if *key == Device::Cpu {
                t.violet
            } else {
                t.blue
            };
            let graph = rect(header.x, b.y + 58, header.w, b.h - 90);
            let cap = info.unit.display(max);
            let cap_width = c.measure(&cap, 12, false) + 12;
            let sub = header.with_y(header.bottom(), 20);
            c.left(
                sub.with_x(sub.x, sub.w - cap_width),
                &info.value,
                13,
                t.label,
            );
            c.right(sub, &cap, 12, t.muted);
            c.fill(graph, mix(t.bg, info.color, 0.038));
            let plot = Plot {
                r: graph,
                now,
                seconds: SECONDS,
                max,
            };
            plot.draw(c, (one, info.color), (two, second), (3, 6));
            if one.is_none() && two.is_none() {
                c.center(graph, "Нет показаний", 12, t.muted);
            }
            let legend = header.with_y(graph.bottom() + 5, 20);
            let mut x = legend.x;
            for (name, line, col) in [
                (info.primary, one, info.color),
                (info.secondary, two, second),
            ] {
                if name.is_empty() || line.is_none() {
                    continue;
                }
                let name = match name {
                    "Самый загруженный движок" => "Макс.",
                    "Вне энергосбережения RC6" => "Вне RC6",
                    "Макс. по DRM" => "DRM",
                    "Занято VRAM" => "VRAM",
                    other => other,
                };
                let value = line
                    .and_then(|l| l.back())
                    .filter(|p| p.at == now)
                    .map_or_else(|| NA.to_string(), |p| info.unit.display(p.value));
                let label = format!("{name}  {value}");
                c.round(rect(x, legend.mid() - 1, 12, 3), 1, col);
                c.left(
                    legend.with_x(x + 18, legend.right() - x - 18),
                    &label,
                    12,
                    t.label,
                );
                x += 35 + c.measure(&label, 12, false);
            }
        }
        self.scrollbar(c, Scroll::Performance);
    }

    fn device_panel(&mut self, c: &mut Canvas, r: Rect, info: &Info) {
        let t = c.t;
        let key = self.history.selected.clone();
        let title = rect(r.x, r.y, r.w, 40);
        let w = (c.measure(&info.title, 23, true) + 48).min(r.w * 2 / 3);
        c.icon(info.icon, rect(r.x, title.mid() - 12, 24, 24), info.color);
        c.strong(rect(r.x + 33, r.y, w - 33, 40), &info.title, 23, t.text);
        c.right(rect(r.x + w, r.y, r.w - w, 40), &info.model, 14, t.label);
        self.hit(
            title,
            Cmd::Window(WindowOp::Menu(MenuKind::Device)),
            format!("{} · Выбрать устройство", info.model),
        );
        let body = r.with_y(title.bottom() + 12, r.bottom() - title.bottom() - 12);
        if key == Device::Cpu && self.views.cpu_view == CpuView::Sensors {
            return self.sensor_grid(c, &key, body);
        }
        if let Device::Gpu(id) = &key {
            match self.views.gpu_view {
                GpuView::Sensors => return self.gpu_sensors(c, id, body),
                GpuView::Processes => return self.gpu_processes(c, id, body),
                GpuView::Overview => {}
            }
        }
        let compact = r.h < 515;
        let stats_cols = if r.w < 615 || (!compact && r.w < 695) {
            3
        } else {
            4
        };
        let show_cores = key == Device::Cpu && self.views.cpu_view == CpuView::Cores;
        let mut stats = device_stats(&key, &self.snap.system).unwrap_or_default();
        if compact && show_cores {
            stats.truncate(stats_cols as usize);
        }
        let stats_rows = (stats.len() as i32 + stats_cols - 1) / stats_cols;
        let row_height = if compact {
            53.min((r.h - 159) / stats_rows.max(1)).max(39)
        } else if r.h > 620 {
            76
        } else {
            65
        };
        let stats_area = r.with_y(
            r.bottom() - row_height * stats_rows,
            row_height * stats_rows,
        );
        let plot_top = title.bottom() + if compact { 12 } else { 32 };
        let chart = rect(
            r.x,
            plot_top,
            r.w,
            (stats_area.y - plot_top - if compact { 42 } else { 63 }).max(65),
        );
        if show_cores {
            self.core_chart(c, chart);
        } else {
            self.big_chart(c, &key, info, chart, compact);
        }
        c.fill(
            rect(stats_area.x, stats_area.y - 4, stats_area.w, 1),
            t.border,
        );
        for (i, (label, value)) in stats.iter().enumerate() {
            let col = i as i32 % stats_cols;
            let row = i as i32 / stats_cols;
            let cell = rect(
                stats_area.x + col * stats_area.w / stats_cols,
                stats_area.y + row * row_height,
                stats_area.w / stats_cols - 12,
                row_height,
            );
            let hot = self.hit(cell, Cmd::Nothing, format!("{label} · {value}"));
            if hot {
                c.round(cell.inset(0, 3), 5, t.raised);
            }
            let label_box = cell.with_y(cell.mid() - 21, 17);
            c.left(label_box, label, 12, t.muted);
            let sz = if compact {
                16
            } else if row == 0 {
                21
            } else {
                17
            };
            let sz = if c.measure(value, sz, true) > cell.w {
                13
            } else {
                sz
            };
            c.strong(
                cell.with_y(cell.mid() - 2, 24),
                value,
                sz,
                if row == 0 && col == 0 {
                    info.color
                } else {
                    t.text
                },
            );
        }
    }

    fn big_chart(&mut self, c: &mut Canvas, key: &Device, info: &Info, r: Rect, compact: bool) {
        let t = c.t;
        let hit = self.hit(r, Cmd::Plot(PlotOp::Chart), "");
        let s = &self.snap.system;
        let (one, two) = self.chart_series(key);
        let maximum = if info.maximum > 0. {
            info.maximum
        } else {
            ceiling(top(one).max(top(two)).max(1024.))
        };
        let now = self.snap.at;
        let seconds = SECONDS;
        let plot = Plot {
            r,
            now,
            seconds,
            max: maximum,
        };
        let secondary = if *key == Device::Cpu {
            t.violet
        } else {
            t.blue
        };
        if !compact {
            let top = rect(r.x, r.y - 27, r.w, 20);
            c.left(top, info.primary, 13, t.muted);
            c.right(top, &info.unit.display(maximum), 12, t.muted);
        }
        let bg = mix(t.surface, info.color, 0.023);
        c.fill(r, bg);
        plot.draw(
            c,
            (one, info.color),
            (two, secondary),
            (
                if r.h > 180 { 5 } else { 3 },
                if r.w > 650 { 10 } else { 6 },
            ),
        );
        if [one, two].into_iter().flatten().all(|l| {
            l.back()
                .is_none_or(|p| now.saturating_duration_since(p.at) > WINDOW)
        }) {
            let text = match key {
                Device::Gpu(id) if s.gpus.iter().any(|g| g.name == *id && g.sleeping) => {
                    "Видеокарта в режиме сна"
                }
                Device::Gpu(_) => "Показания загрузки пока недоступны",
                _ => "Собираем первые показания…",
            };
            c.center(r, text, 13, t.muted);
        }
        let legend = r.with_y(r.bottom() + if compact { 6 } else { 12 }, 21);
        let mut x = r.x;
        for (name, line, col) in [
            (info.primary, one, info.color),
            (info.secondary, two, secondary),
        ] {
            if let Some(p) = line.and_then(|l| l.back()) {
                let value = if p.at == now {
                    info.unit.display(p.value)
                } else {
                    NA.into()
                };
                let text = format!("{name}   {value}");
                let w = c.measure(&text, 13, false);
                c.round(rect(x, legend.mid() - 1, 16, 3), 1, col);
                c.left(legend.with_x(x + 23, w + 2), &text, 13, t.label);
                x += w + 49;
            }
        }
        c.right(
            legend.with_x(x, (legend.right() - x).max(0)),
            &format!("Последние {seconds:.0} с"),
            12,
            t.muted,
        );
        if hit
            && let Some((p, x, y)) = plot.nearest(c, one.or(two), self.input.pointer.0)
            && (self.input.pointer.0 - x).abs() <= (r.w * self.interval as i32 / 60000).max(10)
        {
            let diff = now.saturating_duration_since(p.at).as_secs_f64();
            let text = format!("−{diff:.1} с     {}", info.unit.display(p.value));
            let w = c.measure(&text, 13, true) + 22;
            c.marker(r, x, y, if one.is_some() { info.color } else { secondary });
            let bx = if x + w + 16 > r.right() {
                x - w - 10
            } else {
                x + 10
            };
            let b = rect(bx, (y - 37).clamp(r.y + 2, r.bottom() - 34), w, 30);
            c.motion.protect(c.physical(b));
            c.panel(b, 6, t.raised, t.border);
            c.center(b, &text, 13, t.text);
        }
    }

    fn core_chart(&mut self, c: &mut Canvas, r: Rect) {
        let t = c.t;
        let cores = &self.snap.system.cores;
        let hybrid = cores.iter().any(|c| c.kind == CoreKind::Performance)
            && cores.iter().any(|c| c.kind == CoreKind::Efficiency);
        if !hybrid {
            self.views.core_filter = CoreKind::Unknown;
        }
        let filter = self.views.core_filter;
        let visible = |c: &&linux::Cpu| filter == CoreKind::Unknown || c.kind == filter;
        let n = cores.iter().filter(visible).count().max(1) as i32;
        let cols =
            (((n as f64 * r.w as f64 / (r.h as f64 * 2.35)).sqrt().round() as i32).max(1)).min(n);
        let cols = (cols - 1..=cols + 1)
            .filter(|v| *v > 0 && *v <= n && n % v == 0)
            .min_by_key(|v| (v - cols).abs())
            .unwrap_or(cols);
        let rows = (n + cols - 1) / cols;
        let cell_h = (r.h / rows).max(42);
        let start = self.scroll_range(Scroll::Performance, r, rows * cell_h + r.h % cell_h, cell_h)
            / cell_h;
        let mut hits = Vec::new();
        for (idx, cpu) in self.snap.system.cores.iter().filter(visible).enumerate() {
            let col = idx as i32 % cols;
            let row = idx as i32 / cols - start;
            let b = rect(
                r.x + col * (r.w + 7) / cols,
                r.y + row * cell_h,
                (r.w + 7) / cols - 7,
                cell_h - 6,
            );
            if row < 0 || b.bottom() > r.bottom() + 2 {
                continue;
            }
            let hot = b.contains(self.input.pointer);
            let color = if hybrid && cpu.kind == CoreKind::Efficiency {
                t.green
            } else {
                t.blue
            };
            c.panel(
                b,
                5,
                if hot {
                    t.raised
                } else {
                    mix(t.bg, color, 0.04)
                },
                if hot { color } else { t.border },
            );
            let plot = Plot {
                r: b.inset(3, 3).with_y(b.y + 21, b.h - 24),
                now: self.snap.at,
                seconds: SECONDS,
                max: 100.,
            };
            let kernel = if self.views.kernel {
                self.history.line(Series::CoreKernel(cpu.id))
            } else {
                None
            };
            plot.draw(
                c,
                (self.history.line(Series::Core(cpu.id)), color),
                (kernel, t.violet),
                (0, 0),
            );
            let head = b.inset(7, 0).with_y(b.y + 4, 16);
            let name = if hybrid && cpu.kind != CoreKind::Unknown {
                format!("CPU {} · {}", cpu.id, cpu.kind.label())
            } else {
                format!("CPU {}", cpu.id)
            };
            let short = if hybrid && head.w < 112 {
                format!("{} {}", cpu.kind.label(), cpu.id)
            } else {
                name.clone()
            };
            c.strong(head, &short, 11, t.label);
            if head.w > c.measure(&short, 11, true) + 46 {
                c.right(head, &percent(cpu.usage), 11, t.text);
            }
            let tip = format!(
                "{}    {}    {}    Ядро {}",
                name,
                percent(cpu.usage),
                frequency(cpu.mhz),
                percent(cpu.kernel)
            );
            hits.push(Hit {
                rect: b,
                cmd: Cmd::Plot(PlotOp::Chart),
                tip,
            });
        }
        self.hits.extend(hits);
        self.scrollbar(c, Scroll::Performance);
        let legend = r.with_y(r.bottom() + 6, 20);
        let mut x = legend.x;
        if hybrid {
            for (kind, color, label) in [
                (CoreKind::Performance, t.blue, "P · Производительные"),
                (CoreKind::Efficiency, t.green, "E · Эффективные"),
            ] {
                let w = c.measure(label, 12, false) + 32;
                let b = legend.with_x(x, w - 5);
                let tip = if filter == kind {
                    "Показать все ядра".into()
                } else {
                    format!("Только {}-ядра", kind.label())
                };
                let hot = self.hit(b, Cmd::Plot(PlotOp::CoreFilter(kind)), tip);
                if filter == kind || hot {
                    c.round(b, 5, if hot { t.hover } else { t.active });
                }
                c.dot(x + 8, legend.mid(), 3., color);
                c.left(b.with_x(x + 17, w - 22), label, 12, t.label);
                x += w;
            }
        } else {
            c.dot(x + 5, legend.mid(), 3., t.blue);
            c.left(legend.with_x(x + 15, 105), "Загрузка", 12, t.label);
            x += 96;
        }
        if self.views.kernel {
            c.dot(x + 6, legend.mid(), 3., t.violet);
            c.left(legend.with_x(x + 16, 110), "Время ядра", 12, t.label);
            x += 105;
        }
        let legend = legend.with_x(x, (legend.right() - x).max(0));
        c.right(legend, "Масштаб  0–100%", 12, t.muted);
    }
}

impl App {
    fn gpu_sensors(&mut self, c: &mut Canvas, id: &str, area: Rect) {
        let t = c.t;
        let Some(g) = self.snap.system.gpus.iter().find(|g| g.name == id) else {
            return;
        };
        let mut detail = Vec::new();
        if let Some(link) = &g.pcie {
            detail.push(format!("PCIe  {link}"));
        }
        if let Some(link) = &g.pcie_max {
            detail.push(format!("Макс.  {link}"));
        }
        if let Some(n) = g.vram_reserved
            && n > 0
        {
            detail.push(format!("Резерв VRAM  {}", bytes(n)));
        }
        if let Some(p) = g.pstate {
            detail.push(format!("Режим  P{p}"));
        }
        if g.outside_rc6 {
            detail.push("RC6 отражает время вне режима сна. Движки DRM учитывают только доступные процессы.".into());
        }
        let area = if detail.is_empty() {
            area
        } else {
            let info = detail.join("     ·     ");
            let b = area.with_y(area.y - 6, 24);
            c.left(b, &info, 12, t.label);
            self.hit(b, Cmd::Nothing, info);
            area.with_y(area.y + 27, area.h - 27)
        };
        self.sensor_grid(c, &Device::Gpu(id.to_owned()), area);
    }

    fn sensor_grid(&mut self, c: &mut Canvas, key: &Device, area: Rect) {
        let t = c.t;
        let n = self.history.sensors.get(key).map_or(0, |lines| lines.len()) as i32;
        if n == 0 {
            c.center(area, "Драйвер пока не передал данные датчиков", 14, t.muted);
            return;
        }
        let cols = if n >= 14 && area.w >= 860 {
            4
        } else if n >= 8 && area.w >= 735 {
            3
        } else {
            2.min(n)
        };
        let rows = (n + cols - 1) / cols;
        let height = (area.h / rows).max(107);
        let start = self.scroll_range(
            Scroll::Performance,
            area,
            rows * height + area.h % height,
            height,
        ) / height;
        let gpu = match key {
            Device::Gpu(id) => self.snap.system.gpus.iter().find(|g| g.name == *id),
            _ => None,
        };
        let now = self.snap.at;
        for (i, (kind, series)) in self.history.sensors[key].iter().enumerate() {
            let row = i as i32 / cols - start;
            let col = i as i32 % cols;
            if row < 0 || row >= area.h / height {
                continue;
            }
            let in_row = cols.min(n - (i as i32 / cols) * cols);
            let w = (area.w - 5) / in_row;
            let b = rect(area.x + col * w, area.y + row * height, w - 10, height - 10);
            let hot = b.contains(self.input.pointer);
            let (limit, color) = match kind {
                Sensor::PackageTemp
                | Sensor::CoreTemp(..)
                | Sensor::Temperature
                | Sensor::MemoryTemp
                | Sensor::Hotspot => (100., t.orange),
                Sensor::Watts => (gpu.and_then(|g| g.power_cap).unwrap_or(0.), t.green),
                Sensor::CpuClock => (self.snap.system.host.max_mhz as f64, t.blue),
                Sensor::Voltage => (0., t.green),
                Sensor::VideoMemory => (
                    gpu.and_then(|g| g.vram).unwrap_or_default() as f64,
                    t.violet,
                ),
                Sensor::CoreClock | Sensor::MemoryClock | Sensor::Fan => (0., t.blue),
                Sensor::Activity | Sensor::Bandwidth => (100., t.pink),
                Sensor::Engine(_) => (100., t.blue),
            };
            let peak = top(Some(series));
            let max = if limit > 0. && limit >= peak {
                limit
            } else {
                ceiling(peak)
            };
            let name;
            let label = match kind {
                Sensor::Activity if gpu.is_some_and(|g| g.outside_rc6) => "Вне RC6",
                Sensor::CoreTemp(package, core) => {
                    name = format!("CPU {package} · Ядро {core}");
                    &name
                }
                _ => kind.label(),
            };
            c.panel(
                b,
                7,
                if hot {
                    t.raised
                } else {
                    mix(t.bg, color, 0.035)
                },
                if hot { color } else { t.border },
            );
            let value = series
                .back()
                .filter(|p| p.at == now)
                .map_or_else(|| NA.into(), |p| kind.display(p.value));
            let vwidth = c.measure(&value, 13, true) + 7;
            c.left(
                rect(b.x + 12, b.y + 6, b.w - 24 - vwidth, 20),
                label,
                12,
                t.label,
            );
            c.text(
                rect(b.right() - vwidth - 11, b.y + 6, vwidth, 20),
                &value,
                TextStyle::new(13, true, Align::Right),
                color,
            );
            let r = rect(b.x + 9, b.y + 33, b.w - 18, b.h - 43);
            let chart = Plot {
                r,
                now,
                seconds: SECONDS,
                max,
            };
            chart.draw(c, (Some(series), color), (None, 0), (3, 6));
            let mut tip = format!("{label}   ·   Пик {}", kind.display(peak));
            if hot
                && let Some((point, x, y)) = chart.nearest(c, Some(series), self.input.pointer.0)
                && (self.input.pointer.0 - x).abs() <= (r.w * self.interval as i32 / 60000).max(8)
            {
                c.marker(r, x, y, color);
                tip = format!(
                    "{label}   ·   −{:.1} с   ·   {}   ·   Пик {}",
                    now.saturating_duration_since(point.at).as_secs_f64(),
                    kind.display(point.value),
                    kind.display(peak)
                );
            }
            self.hits.push(Hit {
                rect: b,
                cmd: Cmd::Plot(PlotOp::Chart),
                tip,
            });
        }
        self.scrollbar(c, Scroll::Performance);
    }

    fn gpu_processes(&mut self, c: &mut Canvas, id: &str, area: Rect) {
        let t = c.t;
        let Some(g) = self.snap.system.gpus.iter().find(|g| g.name == id) else {
            return;
        };
        let mut clients: Vec<_> = g
            .clients
            .iter()
            .filter_map(|(&pid, &usage)| {
                let p = self.snap.by_pid(pid)?;
                Some((p.key, usage))
            })
            .collect();
        clients.sort_by(|(p, a), (q, b)| {
            let load = b.busy.unwrap_or(-1.).total_cmp(&a.busy.unwrap_or(-1.));
            let memory = b.memory.cmp(&a.memory);
            if self.views.gpu_by_load {
                load.then(memory)
            } else {
                memory.then(load)
            }
            .then(p.pid.cmp(&q.pid))
        });
        let caption = if g.driver == "nvidia" {
            "Загрузка по выборкам драйвера · Память без дубликатов"
        } else {
            "Доступные клиенты DRM · Общие буферы могут учитываться у нескольких процессов"
        };
        let top = area.with_y(area.y, 29);
        c.left(top, caption, 12, t.muted);
        let bar = area.with_y(top.bottom() + 5, 36);
        c.round(bar, 6, t.raised);
        let name = bar.with_x(bar.x + 12, bar.w - 405);
        let pid = bar.with_x(bar.right() - 380, 80);
        let gpu = bar.with_x(bar.right() - 285, 120);
        let mem = bar.with_x(bar.right() - 152, 136);
        c.strong(name, "Процесс", 13, t.label);
        c.right(pid, "PID", 12, t.label);
        for (b, label, active) in [
            (gpu, "Загрузка GPU", self.views.gpu_by_load),
            (mem, "Память GPU", !self.views.gpu_by_load),
        ] {
            if !active {
                self.hit(b, Cmd::Plot(PlotOp::GpuSort), "Сортировать по убыванию");
            }
            let label = if active {
                format!("{label}  ↓")
            } else {
                label.to_owned()
            };
            c.right(b, &label, 12, if active { t.accent } else { t.label });
        }
        let body = area.with_y(bar.bottom() + 4, area.bottom() - bar.bottom() - 4);
        if clients.is_empty() {
            c.center(body, "Нет доступных показаний по процессам", 14, t.muted);
            return;
        }
        let step = 42;
        let start = self.scroll_range(
            Scroll::Performance,
            body,
            clients.len() as i32 * step + body.h % step,
            step,
        ) / step;
        for (i, (key, usage)) in clients
            .into_iter()
            .skip(start as usize)
            .take((body.h / step) as usize)
            .enumerate()
        {
            let Some(p) = self.snap.process(key) else {
                continue;
            };
            let y = body.y + i as i32 * step;
            let r = body.with_y(y, step);
            let bg = if r.contains(self.input.pointer) {
                t.hover
            } else {
                t.surface
            };
            if bg != t.surface {
                c.round(r, 5, bg);
            }
            c.app_icon(
                &p.identity.name,
                p.identity.kernel,
                rect(name.x, y + 10, 22, 22),
                bg,
            );
            c.strong(
                rect(name.x + 34, y, name.w - 34, step),
                &p.identity.name,
                13,
                t.text,
            );
            c.right(pid.with_y(y, step), &key.pid.to_string(), 13, t.muted);
            c.right(
                gpu.with_y(y, step),
                &usage.busy.map_or_else(|| NA.into(), percent),
                13,
                t.pink,
            );
            c.right(
                mem.with_y(y, step),
                &usage.memory.map_or_else(|| NA.into(), bytes),
                13,
                t.text,
            );
            c.fill(rect(r.x + 7, r.bottom() - 1, r.w - 14, 1), t.rule);
            self.hits.push(Hit {
                rect: r,
                cmd: Cmd::Dialog(DialogOp::JumpProcess(key)),
                tip: format!("Открыть {} во вкладке процессов", p.identity.name),
            });
        }
        self.scrollbar(c, Scroll::Performance);
    }
}
