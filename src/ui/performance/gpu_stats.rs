use super::*;
use linux::Gpu;
use tasker::lang::tr;

fn mhz(v: Option<u64>) -> String {
    v.map_or_else(
        || NA.into(),
        |n| tasker::local_format!("{n} МГц", "{n} MHz"),
    )
}

pub(super) fn readings(g: &Gpu) -> Stats {
    let load = g.activity().map_or_else(
        || {
            if g.sleeping {
                tr("Сон").into()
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
                tr("Вне RC6")
            } else {
                tr("Загрузка")
            },
            load,
        ),
        (tr("Частота GPU"), mhz(g.mhz)),
    ];
    if let Some(total) = g.vram {
        dedicated(g, total, &mut stats);
    } else {
        shared(g, &mut stats);
    }
    stats.push((tr("Драйвер"), or_na(&driver)));
    stats.push((tr("Адрес PCI"), or_na(&g.pci)));
    stats
}

fn dedicated(g: &Gpu, total: u64, stats: &mut Stats) {
    stats.extend([
        (
            tr("Занято VRAM"),
            g.vram_used.map_or_else(|| NA.into(), bytes),
        ),
        (tr("Объём VRAM"), bytes(total)),
        (tr("Температура"), temp(g.temp)),
        (tr("Мощность"), watts(g.watts)),
        (tr("Частота памяти"), mhz(g.memory_mhz)),
        (
            tr("Контроллер памяти"),
            g.mem_busy.map_or_else(|| NA.into(), percent),
        ),
        (tr("Лимит мощности"), watts(g.power_cap)),
        (tr("Режим"), power_mode(g)),
    ]);
}
fn power_mode(g: &Gpu) -> String {
    g.pstate.map_or_else(
        || {
            if g.sleeping {
                tr("Сон").into()
            } else {
                tr("Активно").into()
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
        tr("Память клиентов"),
        if client_mem > 0 {
            bytes(client_mem)
        } else {
            NA.into()
        },
    ));
    stats.push((tr("Процессы GPU"), g.clients.len().to_string()));
    for (name, v) in g.engines.iter().take(4) {
        let label = engine(name);
        stats.push((label, percent(*v)));
    }
    if g.temp.is_some() {
        stats.push((tr("Температура"), temp(g.temp)));
    }
    if g.watts.is_some() {
        stats.push((tr("Мощность"), watts(g.watts)));
    }
}

fn engine(name: &str) -> &'static str {
    match name {
        "render" | "rcs" => tr("Рендер · DRM"),
        "copy" | "bcs" => tr("Копирование · DRM"),
        "video" | "vcs" => tr("Видео · DRM"),
        "video-enhance" | "vecs" => tr("Обработка · DRM"),
        "compute" | "ccs" => tr("Вычисления · DRM"),
        _ => tr("Движок · DRM"),
    }
}
