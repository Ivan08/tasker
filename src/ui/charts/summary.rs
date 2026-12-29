use super::*;
use std::borrow::Cow;
use tasker::lang::tr;

struct Summary<'a> {
    icon: Icon,
    label: Cow<'static, str>,
    color: Color,
    value: String,
    unit: Cow<'static, str>,
    sub: String,
    line: Line<'a>,
    max: f64,
}

fn devices(s: &System, area: Rect) -> Vec<Device> {
    let mut devices = vec![Device::Cpu, Device::Memory];
    if let Some(d) = s
        .disks
        .iter()
        .filter(|d| d.physical)
        .max_by(|a, b| a.rates.total().total_cmp(&b.rates.total()))
        .or_else(|| s.disks.first())
    {
        devices.push(Device::Disk(d.name.clone()));
    }
    if let Some(n) = s
        .net
        .iter()
        .filter(|n| n.name != "lo")
        .max_by(|a, b| a.rates.total().total_cmp(&b.rates.total()))
        .or_else(|| s.net.first())
    {
        devices.push(Device::Network(n.name.clone()));
    }
    let slots = (area.w / 184 - devices.len() as i32).max(1) as usize;
    if s.gpus.len() > slots {
        // Keep the overview stable as workload shifts between adapters.
        if let Some(g) = s
            .gpus
            .iter()
            .max_by_key(|g| (!g.sleeping, g.vram.is_some(), !g.outside_rc6))
        {
            devices.push(Device::Gpu(g.name.clone()));
        }
    } else {
        devices.extend(s.gpus.iter().map(|g| Device::Gpu(g.name.clone())));
    }
    devices
}

impl App {
    pub(in crate::ui) fn summary(&mut self, c: &mut Canvas, area: Rect) {
        let t = c.t;
        c.panel(area, 11, t.surface, t.border);
        let devices = devices(&self.snap.system, area);
        let n = devices.len() as i32;
        for (i, key) in devices.into_iter().enumerate() {
            let i = i as i32;
            let x = area.x + i * area.w / n;
            let r = rect(x, area.y, area.x + (i + 1) * area.w / n - x, area.h);
            let hot = self.hit(
                r,
                Cmd::Plot(PlotOp::Device(key.clone())),
                tr("Открыть на вкладке «Производительность»"),
            );
            if hot {
                c.round(r.inset(3, 3), 8, mix(t.surface, t.hover, 0.65));
            }
            if i > 0 {
                c.fill(rect(r.x, r.y + 1, 1, r.h - 2), t.border);
            }
            if let Some(tile) = self.tile(&key, t) {
                tile.paint(c, r, self.snap.at);
            }
        }
    }

    fn tile(&self, key: &Device, t: Theme) -> Option<Summary<'_>> {
        let s = &self.snap.system;
        Some(match key {
            Device::Cpu => self.cpu_tile(t),
            Device::Memory => self.memory_tile(t),
            Device::Disk(_) => self.rate_tile(
                Series::Disk,
                s.disk_rates(),
                (Icon::Disk, tr("Диски"), t.orange),
            ),
            Device::Network(_) => self.rate_tile(
                Series::Network,
                s.net_rates(),
                (Icon::Network, tr("Сеть"), t.green),
            ),
            Device::Gpu(id) => {
                let g = s.gpus.iter().find(|g| &g.name == id)?;
                self.gpu_tile(key, g, t)
            }
            Device::Battery(_) => return None,
        })
    }

    fn cpu_tile(&self, t: Theme) -> Summary<'_> {
        let s = &self.snap.system;
        let mut sub = frequency(s.cpu.mhz);
        if let Some(v) = s.cpu_temp {
            sub.push_str(&format!("   ·   {v:.0} °C"));
        }
        Summary {
            icon: Icon::Cpu,
            label: tr("Процессор").into(),
            color: t.blue,
            value: format!("{:.1}", s.cpu.usage),
            unit: "%".into(),
            sub,
            line: self.history.line(Series::Cpu),
            max: 100.,
        }
    }
    fn memory_tile(&self, t: Theme) -> Summary<'_> {
        let m = &self.snap.system.memory;
        Summary {
            icon: Icon::Memory,
            label: tr("Память").into(),
            color: t.violet,
            value: format!("{:.1}", m.percent()),
            unit: "%".into(),
            sub: tasker::local_format!("{} из {}", "{} of {}", bytes(m.used()), bytes(m.total)),
            line: self.history.line(Series::Memory),
            max: m.total as f64,
        }
    }
    fn rate_tile(
        &self,
        series: Series,
        rates: linux::Rates,
        (icon, label, color): (Icon, &'static str, Color),
    ) -> Summary<'_> {
        let (value, unit) = quantity(rates.total());
        let line = self.history.line(series);
        let sub = format!(
            "↓ {}   ↑ {}",
            bytes(rates.input as u64),
            bytes(rates.output as u64)
        );
        Summary {
            icon,
            label: label.into(),
            color,
            value,
            unit: tasker::local_format!("{unit}/с", "{unit}/s").into(),
            sub,
            line,
            max: ceiling(top(line)),
        }
    }
    fn gpu_tile(&self, key: &Device, g: &linux::Gpu, t: Theme) -> Summary<'_> {
        let s = &self.snap.system;
        let label = format!(
            "GPU · {}",
            if s.gpus.iter().filter(|v| v.vendor() == g.vendor()).count() > 1 {
                &g.name
            } else {
                g.vendor()
            }
        );
        let value = g.activity().map_or_else(
            || {
                if g.sleeping {
                    tr("Сон").into()
                } else {
                    NA.into()
                }
            },
            |v| format!("{v:.1}"),
        );
        Summary {
            icon: Icon::Gpu,
            label: label.into(),
            color: if g.outside_rc6 {
                mix(t.pink, t.violet, 0.65)
            } else {
                t.pink
            },
            value,
            unit: if g.activity().is_some() { "%" } else { "" }.into(),
            sub: gpu_details(g),
            line: self.history.devices.get(key),
            max: 100.,
        }
    }
}
fn gpu_details(g: &linux::Gpu) -> String {
    if g.outside_rc6 {
        tr("Вне режима RC6").into()
    } else if let Some(used) = g.vram_used {
        let mut text = format!("{} VRAM", bytes(used));
        if g.temp.is_some() {
            text.push_str(&format!("  ·  {}", temp(g.temp)));
        }
        text
    } else if g.temp.is_some() {
        temp(g.temp)
    } else {
        g.model.clone()
    }
}
impl Summary<'_> {
    fn paint(self, c: &mut Canvas, r: Rect, now: Instant) {
        let t = c.t;
        let Self {
            icon,
            label,
            color,
            value,
            unit,
            sub,
            line,
            max,
        } = self;
        let pad = if r.w < 210 { 12 } else { 17 };
        let text_area = r.inset(pad, 0);
        let top = r.y + if r.h >= 126 { 12 } else { 8 };
        c.icon(icon, rect(r.x + pad, top, 18, 18), color);
        c.strong(
            rect(r.x + pad + 25, top, text_area.w - 25, 18),
            &label,
            13,
            t.label,
        );
        let sz = if r.h >= 126 { 27 } else { 23 };
        let vw = c.measure(&value, sz, true) + 3;
        c.strong(text_area.with_y(top + 22, sz + 4), &value, sz, t.text);
        c.left(
            rect(text_area.x + vw, top + 22 + sz - 15, text_area.w - vw, 17),
            &unit,
            15,
            t.label,
        );
        c.left(text_area.with_y(top + sz + 29, 17), &sub, 12, t.muted);
        let y = top + sz + 50;
        let plot = rect(r.x + 6, y, r.w - 12, (r.bottom() - y - 5).max(5));
        Plot::new(plot, now, max).spark(c, line, color);
    }
}
