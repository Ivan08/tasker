use super::*;
use tasker::lang::tr;

struct Hardware {
    icon: Icon,
    color: Color,
    title: String,
    name: String,
    sub: String,
    device: Option<Device>,
}

fn hardware_list(s: &System, t: Theme) -> Vec<Hardware> {
    let mut hardware = Vec::new();
    let host = &s.host;
    hardware.push(Hardware {
        icon: Icon::Computer,
        color: t.accent,
        title: host.name.clone(),
        name: host.os.clone(),
        sub: format!("Linux {}", host.kernel),
        device: None,
    });
    hardware.push(cpu(s, t));
    hardware.push(Hardware {
        icon: Icon::Memory,
        color: t.violet,
        title: tr("Память").into(),
        name: tasker::local_format!(
            "{} из {}",
            "{} of {}",
            bytes(s.memory.used()),
            bytes(s.memory.total)
        ),
        sub: tasker::local_format!("Доступно  {}", "Available  {}", bytes(s.memory.available)),
        device: Some(Device::Memory),
    });
    adapters(s, t, &mut hardware);
    hardware
}

fn cpu(s: &System, t: Theme) -> Hardware {
    let host = &s.host;
    Hardware {
        icon: Icon::Cpu,
        color: t.blue,
        title: tr("Процессор").into(),
        name: host.cpu.clone(),
        sub: tasker::local_format!(
            "Ядер  {}    ·    Потоков  {}",
            "Cores  {}    ·    Threads  {}",
            if host.physical > 0 {
                host.physical.to_string()
            } else {
                NA.into()
            },
            s.cores.len()
        ),
        device: Some(Device::Cpu),
    }
}
fn adapters(s: &System, t: Theme, hardware: &mut Vec<Hardware>) {
    for g in &s.gpus {
        hardware.push(Hardware {
            icon: Icon::Gpu,
            color: t.pink,
            title: format!("GPU   {}", g.name),
            name: g.model.clone(),
            sub: g.status_line(),
            device: Some(Device::Gpu(g.name.clone())),
        });
    }
    for d in &s.disks {
        hardware.push(Hardware {
            icon: Icon::Disk,
            color: t.orange,
            title: tasker::local_format!("Диск   {}", "Disk   {}", d.name),
            name: d.model.clone(),
            sub: format!("{}    ·    {}", d.kind, bytes(d.capacity)),
            device: Some(Device::Disk(d.name.clone())),
        });
    }
    for n in s.net.iter().filter(|n| n.name != "lo" && n.up) {
        hardware.push(Hardware {
            icon: Icon::Network,
            color: t.green,
            title: if n.wireless { "Wi-Fi" } else { tr("Сеть") }.into(),
            name: n.name.clone(),
            sub: format!("↓ {}    ↑ {}", speed(n.rates.input), speed(n.rates.output)),
            device: Some(Device::Network(n.name.clone())),
        });
    }
}
impl App {
    pub(super) fn hardware(&mut self, c: &mut Canvas, r: Rect, y: i32) {
        let t = c.t;
        let inner = r.inset(15, 0);
        let hardware = hardware_list(&self.snap.system, t);
        let body = rect(r.x + 1, y - 4, r.w - 2, r.bottom() - y - 3);
        let step = 79;
        let start = self.scroll_range(
            Scroll::Details,
            body,
            hardware.len() as i32 * step + body.h % step,
            step,
        ) / step;
        for (i, entry) in hardware
            .into_iter()
            .skip(start as usize)
            .take((body.h / step) as usize)
            .enumerate()
        {
            let b = body.with_y(body.y + i as i32 * step, step);
            self.hardware_entry(c, b, inner, entry);
        }
        self.scrollbar(c, Scroll::Details);
    }
    fn hardware_entry(&mut self, c: &mut Canvas, b: Rect, inner: Rect, entry: Hardware) {
        let t = c.t;
        let Hardware {
            icon,
            color,
            title,
            name,
            sub,
            device,
        } = entry;
        if let Some(dev) = device
            && self.hit(b, Cmd::Plot(PlotOp::Device(dev)), format!("{name} · {sub}"))
        {
            c.round(b.inset(6, 1), 7, t.hover);
        }
        let badge = rect(inner.x, b.y + 11, 31, 31);
        c.round(badge, 8, mix(t.surface, color, 0.12));
        c.icon(icon, badge.inset(6, 6), color);
        let text = rect(badge.right() + 11, b.y + 9, inner.w - 43, 17);
        c.strong(text, &title, 12, color);
        c.left(text.with_y(text.y + 20, 18), &name, 13, t.text);
        c.left(text.with_y(text.y + 40, 17), &sub, 12, t.muted);
        c.fill(rect(inner.x, b.bottom() - 1, inner.w, 1), t.rule);
    }
}
