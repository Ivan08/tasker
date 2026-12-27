//! Human-readable sample for terminals without a display.
use std::io::{self, Write};
use std::time::Duration;
use tasker::linux::{Page, Sampler, System};
use tasker::view::{bytes, percent, speed};
mod gpu;
mod process;

pub fn print() -> io::Result<()> {
    let mut sampler = Sampler::default();
    let first = sampler.sample_with_gpu(Page::Processes, false, true)?;
    let warmup = if first
        .system
        .gpus
        .iter()
        .any(|g| g.driver == "nvidia" && !g.sleeping)
    {
        1100
    } else {
        350
    };
    drop(first);
    std::thread::sleep(Duration::from_millis(warmup));
    let mut s = sampler.sample_with_gpu(Page::Processes, false, true)?;
    let connections = sampler.sample(Page::Connections, false)?;
    let mut stdout = io::stdout().lock();
    let m = &s.system;

    overview(&mut stdout, m)?;
    for g in &m.gpus {
        gpu::print(&mut stdout, g, &s)?;
    }
    writeln!(
        stdout,
        "Процессы {} · Потоки {} · Сокеты TCP/UDP {}",
        m.processes,
        m.threads,
        connections.connections.len()
    )?;
    if let Some(message) = connections.warning {
        writeln!(stdout, "{message}")?;
    }

    process::print(&mut stdout, &mut s.processes)
}

fn overview(stdout: &mut impl Write, m: &System) -> io::Result<()> {
    writeln!(
        stdout,
        "Tasker {} · {} · Linux {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::ARCH,
        m.host.kernel
    )?;
    writeln!(
        stdout,
        "CPU {} · {} потоков CPU · RAM {} / {}",
        percent(m.cpu.usage),
        m.cores.len(),
        bytes(m.memory.used()),
        bytes(m.memory.total)
    )?;
    writeln!(
        stdout,
        "Диски ↓ {} ↑ {} · Сеть ↓ {} ↑ {}",
        speed(m.disk_rates().input),
        speed(m.disk_rates().output),
        speed(m.net_rates().input),
        speed(m.net_rates().output)
    )
}
