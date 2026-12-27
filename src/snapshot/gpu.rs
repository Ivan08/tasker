use std::io::{self, Write};
use tasker::linux::{Gpu, Snapshot};
use tasker::view::{NA, bytes, percent, temp, watts};

pub(super) fn print(stdout: &mut impl Write, g: &Gpu, s: &Snapshot) -> io::Result<()> {
    let driver = format!("{} {}", g.driver, g.version);
    writeln!(
        stdout,
        "GPU {} · {} · {} · {}",
        g.name,
        g.model,
        driver.trim(),
        g.pci
    )?;
    if g.sleeping {
        writeln!(stdout, "  Энергосбережение · сон")?;
        return Ok(());
    }
    let load = g.activity().map_or_else(|| NA.into(), percent);
    let label = if g.outside_rc6 {
        "Вне RC6"
    } else if g.driver == "nvidia" && !g.engines.is_empty() {
        "Макс. по движкам"
    } else {
        "Загрузка"
    };
    writeln!(
        stdout,
        "  {label} {load} · {} · {} · {}",
        freq(g.mhz),
        temp(g.temp),
        watts(g.watts)
    )?;

    memory(stdout, g)?;
    clients(stdout, g, s)
}

fn freq(v: Option<u64>) -> String {
    v.map_or_else(|| NA.into(), |n| format!("{n} МГц"))
}
fn size(n: Option<u64>) -> String {
    n.map_or_else(|| NA.into(), bytes)
}

fn memory(stdout: &mut impl Write, g: &Gpu) -> io::Result<()> {
    if g.vram.is_some() || g.mem_busy.is_some() {
        writeln!(
            stdout,
            "  VRAM {} / {} · Память {} · Загрузка контроллера {}",
            size(g.vram_used),
            size(g.vram),
            freq(g.memory_mhz),
            g.mem_busy.map_or_else(|| NA.into(), percent)
        )?;
    }
    if let Some(link) = &g.pcie {
        writeln!(
            stdout,
            "  PCIe {link} · Макс. {} · Резерв VRAM {}",
            g.pcie_max.as_deref().unwrap_or(NA),
            size(g.vram_reserved)
        )?;
    }

    Ok(())
}

fn clients(stdout: &mut impl Write, g: &Gpu, s: &Snapshot) -> io::Result<()> {
    if !g.engines.is_empty() {
        writeln!(
            stdout,
            "  {}",
            g.engines
                .iter()
                .map(|(n, v)| format!("{n} {}", percent(*v)))
                .collect::<Vec<_>>()
                .join(" · ")
        )?;
    }
    let mut clients: Vec<_> = g
        .clients
        .iter()
        .filter(|(_, u)| u.memory.unwrap_or(0) > 0 || u.busy.unwrap_or(0.) > 0.)
        .collect();
    clients.sort_by_key(|(_, u)| std::cmp::Reverse(u.memory));
    for (&pid, u) in clients.into_iter().take(6) {
        if let Some(p) = s.by_pid(pid) {
            let name = super::process::name(p);
            writeln!(
                stdout,
                "  PID {pid} · {name} · {} · {}",
                u.busy.map_or_else(|| NA.into(), percent),
                size(u.memory)
            )?;
        }
    }

    Ok(())
}
