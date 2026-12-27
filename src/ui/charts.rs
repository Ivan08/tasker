use super::curve::Curve;
use super::*;
use std::collections::VecDeque;

pub(super) fn top(line: Option<&VecDeque<Point>>) -> f64 {
    line.into_iter()
        .flatten()
        .map(|p| p.value)
        .fold(0., f64::max)
}
pub(super) fn ceiling(n: f64) -> f64 {
    let n = n.max(1.);
    let base = 10f64.powf(n.log10().floor());
    let step = n / base;
    base * if step <= 1. {
        1.
    } else if step <= 2. {
        2.
    } else if step <= 5. {
        5.
    } else {
        10.
    }
}
// A fixed window avoids jumps in scale at 10 and 30 seconds.
pub(super) const SECONDS: f64 = WINDOW.as_secs() as f64;
type Line<'a> = Option<&'a VecDeque<Point>>;

#[derive(Clone, Copy)]
pub(super) struct Plot {
    pub r: Rect,
    pub now: Instant,
    pub seconds: f64,
    pub max: f64,
}
impl Plot {
    fn pos(self, p: &Point) -> (f32, f32) {
        let age = self.now.saturating_duration_since(p.at).as_secs_f64();
        let x = (self.r.right() - 2) as f64 - age / self.seconds * (self.r.w - 4) as f64;
        let y = (self.r.bottom() - 2) as f64
            - (self.r.h - 4) as f64 * (p.value / self.max.max(1.)).clamp(0., 1.);
        (x as f32, y as f32)
    }
    pub fn nearest(self, c: &Canvas, line: Line<'_>, x: i32) -> Option<(Point, i32, i32)> {
        let shift = c.motion.shift(c.physical(self.r)) as f32 / c.scale;
        line?
            .iter()
            .filter_map(|p| {
                let (xx, yy) = self.pos(p);
                let col = (xx + shift).round() as i32;
                (col >= self.r.x && col < self.r.right()).then_some((*p, col, yy.round() as i32))
            })
            .min_by_key(|(_, col, _)| (col - x).abs())
    }
    pub fn draw(
        self,
        c: &mut Canvas,
        first: (Line<'_>, Color),
        second: (Line<'_>, Color),
        grid: (i32, i32),
    ) {
        let r = c.physical(self.r);
        if r.w < 3 || r.h < 4 {
            return;
        }
        let stride = c.pix.width() as usize * 4;
        let middle = r.mid() as usize * stride + r.cx() as usize * 4;
        let background =
            u32::from_le_bytes(c.pix.data_mut()[middle..middle + 4].try_into().unwrap())
                & 0x00ff_ffff;
        let cols: Vec<usize> = (0..=grid.1)
            .filter(|_| grid.1 > 0)
            .map(|i| ((r.w - 1) * i / grid.1) as usize)
            .collect();
        let rows: Vec<i32> = (0..=grid.0)
            .filter(|_| grid.0 > 0)
            .map(|i| (r.h - 1) * i / grid.0)
            .collect();
        let rule = c.t.rule;
        let pad = (2.0 * c.scale).max(1.).min((r.h.min(r.w) as f32 - 1.) / 2.);
        let width = (r.w as f32 - 2. * pad).max(1.);
        let height = (r.h as f32 - 2. * pad).max(1.);
        let speed = width as f64 / self.seconds;
        let peak = top(first.0).max(top(second.0));
        let occupied = (height as f64 * (peak / self.max.max(1.)).clamp(0., 1.)) as i32;
        // Don't copy empty plot rows above the peak on every animation frame.
        let skip = (r.h - occupied - (2. * pad).ceil() as i32 - 3).max(0);
        let y = r.y + skip;
        let data = c.pix.data_mut().as_chunks_mut::<4>().0;
        let line = (rule | 0xff00_0000).to_le_bytes();
        let pitch = stride / 4;
        for i in r.y..y {
            let start = i as usize * pitch + r.x as usize;
            let row = &mut data[start..start + r.w as usize];
            if rows.contains(&(i - r.y)) {
                row.fill(line)
            } else {
                for &x in &cols {
                    row[x] = line
                }
            }
        }
        // The short warmup sample and a newly selected PID may have less
        // history than the interval. Always leave the first sample visible.
        let span = [first.0, second.0]
            .into_iter()
            .flatten()
            .filter_map(|s| s.front())
            .map(|p| self.now.saturating_duration_since(p.at).as_secs_f64())
            .fold(0., f64::max);
        let delay = c.motion.delay(self.now).min(span);
        // Once a flat signal fills the time window there is nothing to move.
        let moves = [first.0, second.0].into_iter().flatten().any(|series| {
            let Some(first) = series.front() else {
                return false;
            };
            self.now.saturating_duration_since(first.at).as_secs_f64() < self.seconds + delay
                || series.back().is_some_and(|p| p.at != self.now)
                || series
                    .iter()
                    .skip(1)
                    .any(|p| p.value != first.value || p.break_before)
        });
        let extra = if moves {
            (delay * speed).round() as usize
        } else {
            0
        };
        let w = r.w as usize + extra;
        let h = r.h - skip;
        let mut raster = vec![0; w * h as usize * 4];
        let pixels = raster.as_chunks_mut::<4>().0;
        pixels.fill((background | 0xff00_0000).to_le_bytes());
        for yy in rows.into_iter().filter(|&yy| yy >= skip) {
            pixels[(yy - skip) as usize * w..][..w].fill(line);
        }
        let mut curve = Curve::new(w, h as usize);
        let thick = if self.r.h > 80 { 2.05 } else { 1.65 };
        let double = second.0.is_some_and(|l| !l.is_empty());
        for (samples, col, primary) in [(first.0, first.1, true), (second.0, second.1, false)] {
            let Some(samples) = samples else { continue };
            let mut points = Vec::with_capacity(samples.len());
            let thickness = (c.scale
                * if primary && double {
                    // Keep a visible rim of the first series on coincident values.
                    thick + 1.15
                } else if primary {
                    thick
                } else {
                    thick - 0.18
                })
            .max(1.);
            for p in samples {
                if p.break_before && !points.is_empty() {
                    curve.stroke(&points, thickness, primary);
                    points.clear();
                }
                let age = self.now.saturating_duration_since(p.at).as_secs_f64();
                let x = w as f32 - pad - (age * speed) as f32;
                let y = h as f32 - pad - height * (p.value / self.max.max(1.)).clamp(0., 1.) as f32;
                points.push((x, y));
            }
            curve.stroke(&points, thickness, primary);
            curve.composite(
                &mut raster,
                col,
                primary.then_some((r.h, if c.t.light { 65 } else { 92 })),
            );
        }
        let strip = super::motion::Strip {
            r: r.with_y(y, h),
            raster,
            extra,
            pixels_per_sec: speed,
            columns: cols,
            grid: rule,
            background,
            offset: extra,
            synced: [0; 2],
            covered: vec![],
        };
        c.motion.add(strip, c.pix.data_mut(), stride);
    }
}

pub(super) fn spark(
    c: &mut Canvas,
    r: Rect,
    line: Option<&VecDeque<Point>>,
    now: Instant,
    max: f64,
    color: Color,
) {
    let p = Plot {
        r,
        now,
        seconds: SECONDS,
        max,
    };
    p.draw(c, (line, color), (None, 0), (0, 0));
}

impl App {
    pub(super) fn summary(&mut self, c: &mut Canvas, area: Rect) {
        let t = c.t;
        c.panel(area, 11, t.surface, t.border);
        let s = &self.snap.system;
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
        let n = devices.len() as i32;
        for (i, key) in devices.into_iter().enumerate() {
            let i = i as i32;
            let x = area.x + i * area.w / n;
            let r = rect(x, area.y, area.x + (i + 1) * area.w / n - x, area.h);
            let hot = self.hit(
                r,
                Cmd::Device(key.clone()),
                "Открыть на вкладке «Производительность»",
            );
            if hot {
                c.round(r.inset(3, 3), 8, mix(t.surface, t.hover, 0.65));
            }
            if i > 0 {
                c.fill(rect(r.x, r.y + 1, 1, r.h - 2), t.border);
            }
            let s = &self.snap.system;
            let net = s.net_rates();
            let disk = s.disk_rates();
            let gpu_label;
            let (icon, label, color, value, unit, sub, line, max) = match &key {
                Device::Cpu => {
                    let mut sub = frequency(s.cpu.mhz);
                    if let Some(v) = s.cpu_temp {
                        sub.push_str(&format!("   ·   {v:.0} °C"));
                    }
                    (
                        Icon::Cpu,
                        "Процессор",
                        t.blue,
                        format!("{:.1}", s.cpu.usage),
                        "%".into(),
                        sub,
                        self.history.line(Series::Cpu),
                        100.,
                    )
                }
                Device::Memory => {
                    let m = &s.memory;
                    (
                        Icon::Memory,
                        "Память",
                        t.violet,
                        format!("{:.1}", m.percent()),
                        "%".into(),
                        format!("{} из {}", bytes(m.used()), bytes(m.total)),
                        self.history.line(Series::Memory),
                        m.total as f64,
                    )
                }
                Device::Disk(_) => {
                    let (v, u) = quantity(disk.total());
                    let line = self.history.line(Series::Disk);
                    let sub = format!(
                        "↓ {}   ↑ {}",
                        bytes(disk.input as u64),
                        bytes(disk.output as u64)
                    );
                    (
                        Icon::Disk,
                        "Диски",
                        t.orange,
                        v,
                        format!("{u}/с"),
                        sub,
                        line,
                        ceiling(top(line)),
                    )
                }
                Device::Network(_) => {
                    let (v, u) = quantity(net.total());
                    let line = self.history.line(Series::Network);
                    let sub = format!(
                        "↓ {}   ↑ {}",
                        bytes(net.input as u64),
                        bytes(net.output as u64)
                    );
                    (
                        Icon::Network,
                        "Сеть",
                        t.green,
                        v,
                        format!("{u}/с"),
                        sub,
                        line,
                        ceiling(top(line)),
                    )
                }
                Device::Gpu(id) => {
                    let Some(g) = s.gpus.iter().find(|g| &g.name == id) else {
                        continue;
                    };
                    gpu_label = format!(
                        "GPU · {}",
                        if s.gpus.iter().filter(|v| v.vendor() == g.vendor()).count() > 1 {
                            &g.name
                        } else {
                            g.vendor()
                        }
                    );
                    let val = g.activity().map_or_else(
                        || {
                            if g.sleeping {
                                "Сон".into()
                            } else {
                                NA.into()
                            }
                        },
                        |v| format!("{v:.1}"),
                    );
                    let sub = if g.outside_rc6 {
                        "Вне режима RC6".into()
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
                    };
                    (
                        Icon::Gpu,
                        gpu_label.as_str(),
                        if g.outside_rc6 {
                            mix(t.pink, t.violet, 0.65)
                        } else {
                            t.pink
                        },
                        val,
                        if g.activity().is_some() {
                            "%".into()
                        } else {
                            String::new()
                        },
                        sub,
                        self.history.devices.get(&key),
                        100.,
                    )
                }
                _ => continue,
            };
            let pad = if r.w < 210 { 12 } else { 17 };
            let text_area = r.inset(pad, 0);
            let top = r.y + if r.h >= 126 { 12 } else { 8 };
            c.icon(icon, rect(r.x + pad, top, 18, 18), color);
            c.strong(
                rect(r.x + pad + 25, top, text_area.w - 25, 18),
                label,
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
            spark(c, plot, line, self.snap.at, max, color);
        }
    }
}
