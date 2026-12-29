use crate::lang::tr;
use std::fmt::Write;

pub const NA: &str = "—";

pub fn quantity(value: f64) -> (String, &'static str) {
    let mut v = value.max(0.);
    let units = if crate::lang::english() {
        ["B", "KiB", "MiB", "GiB", "TiB", "PiB"]
    } else {
        ["Б", "КиБ", "МиБ", "ГиБ", "ТиБ", "ПиБ"]
    };
    let mut i = 0;
    while i < units.len() - 1 && v >= 1024. {
        v /= 1024.;
        i += 1;
    }
    let text = if v >= 100. || i == 0 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    };
    (text, units[i])
}

pub fn bytes(n: u64) -> String {
    let (text, unit) = quantity(n as f64);
    format!("{text} {unit}")
}
pub fn speed(n: f64) -> String {
    let (text, unit) = quantity(n);
    crate::local_format!("{text} {unit}/с", "{text} {unit}/s")
}
pub fn rate_cell(n: Option<f64>) -> String {
    match n {
        None => NA.into(),
        Some(n) if n < 0.5 => "0".into(),
        Some(n) => speed(n),
    }
}
pub fn percent(n: f64) -> String {
    if n > 0. && n < 0.05 {
        "<0.1%".into()
    } else if n == 0. {
        "0%".into()
    } else {
        format!("{n:.1}%")
    }
}
pub fn uptime(secs: u64) -> String {
    let mut out = String::new();
    if secs >= 86400 {
        let _ = write!(out, "{} {} ", secs / 86400, tr("д"));
    }
    let _ = write!(
        out,
        "{:02}:{:02}:{:02}",
        (secs / 3600) % 24,
        (secs / 60) % 60,
        secs % 60
    );
    out
}
pub fn frequency(mhz: f64) -> String {
    if mhz <= 0. {
        NA.into()
    } else {
        crate::local_format!("{:.2} ГГц", "{:.2} GHz", mhz / 1000.)
    }
}
pub fn temp(c: Option<f64>) -> String {
    c.map_or_else(|| NA.into(), |v| format!("{v:.0} °C"))
}
pub fn watts(w: Option<f64>) -> String {
    w.map_or_else(
        || NA.into(),
        |v| crate::local_format!("{v:.1} Вт", "{v:.1} W"),
    )
}
pub fn compact_count(n: u64) -> String {
    let mut s = n.to_string();
    for at in (1..s.len()).rev().skip(2).step_by(3) {
        s.insert(at, ' ');
    }
    s
}
pub fn battery_state(s: &str) -> &str {
    match s {
        "Charging" => tr("Заряжается"),
        "Discharging" => tr("Разряжается"),
        "Not charging" => tr("Не заряжается"),
        "Full" => tr("Заряжена"),
        _ => tr("Нет данных"),
    }
}

impl crate::linux::Gpu {
    pub fn status_line(&self) -> String {
        if self.sleeping {
            return tr("Режим сна").into();
        }
        let mut parts = Vec::new();
        if let Some(v) = self.activity() {
            parts.push(if self.outside_rc6 {
                crate::local_format!("Вне RC6  {}", "Outside RC6  {}", percent(v))
            } else {
                percent(v)
            });
        }
        if self.temp.is_some() {
            parts.push(temp(self.temp));
        }
        if let Some(n) = self.vram_used {
            parts.push(bytes(n));
        }
        if parts.is_empty() {
            return self.driver.clone();
        }
        parts.join("  ·  ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn units() {
        assert_eq!(speed(1536.), "1.5 КиБ/с");
        assert_eq!(bytes(1 << 30), "1.0 ГиБ");
        assert_eq!(uptime(90061), "1 д 01:01:01");
        assert_eq!(compact_count(8_050_123), "8 050 123");
        assert_eq!(compact_count(123), "123");
        assert_eq!(rate_cell(None), "—");
    }
}
