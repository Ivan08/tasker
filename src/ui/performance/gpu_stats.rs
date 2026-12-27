use super::*;
use linux::Gpu;

fn mhz(v: Option<u64>) -> String {
    v.map_or_else(|| NA.into(), |n| format!("{n} МГц"))
}

pub(super) fn readings(g: &Gpu) -> Stats {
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
        dedicated(g, total, &mut stats);
    } else {
        shared(g, &mut stats);
    }
    stats.push(("Драйвер", or_na(&driver)));
    stats.push(("Адрес PCI", or_na(&g.pci)));
    stats
}

fn dedicated(g: &Gpu, total: u64, stats: &mut Stats) {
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
        ("Режим", power_mode(g)),
    ]);
}
fn power_mode(g: &Gpu) -> String {
    g.pstate.map_or_else(
        || {
            if g.sleeping {
                "Сон".into()
            } else {
                "Активно".into()
            }
        },
        |p| format!("P{p}"),
    )
}

fn shared(g: &Gpu, stats: &mut Stats) {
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
        let label = engine(name);
        stats.push((label, percent(*v)));
    }
    if g.temp.is_some() {
        stats.push(("Температура", temp(g.temp)));
    }
    if g.watts.is_some() {
        stats.push(("Мощность", watts(g.watts)));
    }
}

fn engine(name: &str) -> &'static str {
    match name {
        "render" | "rcs" => "Рендер · DRM",
        "copy" | "bcs" => "Копирование · DRM",
        "video" | "vcs" => "Видео · DRM",
        "video-enhance" | "vecs" => "Обработка · DRM",
        "compute" | "ccs" => "Вычисления · DRM",
        _ => "Движок · DRM",
    }
}
