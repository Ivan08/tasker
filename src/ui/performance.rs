use super::charts::{Plot, SECONDS, ceiling, top};
use super::*;
use std::collections::VecDeque;
use tasker::lang::tr;

type LineRef<'a> = Option<&'a VecDeque<Point>>;

mod chart;
mod clients;
mod cores;
mod gpu_stats;
mod overview;
mod panel;
mod sensors;
mod series;
use chart::DeviceChart;
mod info;
mod source;
mod stats;
use info::Info;
use source::{Source, Stats, or_na};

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
                let item = Source::lookup(&dev, sys)?.info(Theme::new(self.light));
                let aliases = match &dev {
                    Device::Cpu => tr("cpu процессор"),
                    Device::Memory => tr("ram память swap"),
                    Device::Network(_) => tr("сеть net network"),
                    Device::Disk(_) => "disk ssd hdd",
                    Device::Gpu(_) => tr("видеокарта gpu"),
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
            c.center(r, tr("По этому запросу нет устройств"), 15, t.muted);
            return;
        }
        if !devices.iter().any(|(key, _)| *key == self.history.selected) {
            self.history.set_device(devices[0].0.clone());
        }
        if self.views.all_charts {
            return self.chart_overview(c, r, &devices);
        }

        let panel = if r.w >= 900 {
            self.device_rail(c, r, &devices)
        } else {
            r
        };
        c.panel(panel, 10, t.surface, t.border);
        let area = panel.inset(if r.w > 1020 { 23 } else { 16 }, 14);
        if let Some((_, info)) = devices.iter().find(|(k, _)| *k == self.history.selected) {
            self.device_panel(c, area, info);
        }
    }

    fn device_rail(&mut self, c: &mut Canvas, r: Rect, devices: &[(Device, Info)]) -> Rect {
        let t = c.t;
        let width = (r.w * 22 / 100).clamp(225, 340);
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

            self.device_row(c, b, dev, info);
        }
        self.scrollbar(c, Scroll::Devices);
        rect(r.x + width + 13, r.y, r.w - width - 13, r.h)
    }
    fn device_row(&mut self, c: &mut Canvas, b: Rect, dev: &Device, info: &Info) {
        let t = c.t;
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
}
