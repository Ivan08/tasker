mod display;
mod runtime;
mod ui;
mod work;
use std::io::{self, Write};
use std::time::Duration;
use tasker::linux::{Page, Sampler};
use tasker::view::{NA, bytes, percent, speed, temp, watts};
use ui::App;

const HELP: &str = "Tasker · диспетчер задач Linux

  tasker                         открыть графическое окно
  tasker --page processes        процессы (по умолчанию)
  tasker --page performance      графики устройств
  tasker --page connections      подключения TCP и UDP

  --backend auto|wayland|x11     при auto сначала Wayland, затем X11
  --interval 500|1000|2000|5000 интервал обновления в миллисекундах
  --scale 0.7..2.0               масштаб интерфейса
  --light                        светлая тема
  --portable                     не записывать значок и ярлык в профиль
  --snapshot                     выдать сводку без графической сессии
  --licenses                     показать сведения о компонентах
  -V, --version                  версия
  -h, --help                     справка

Горячие клавиши в окне — F1. Для запуска достаточно одного файла tasker.";

fn snapshot() -> io::Result<()> {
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
    )?;
    for g in &m.gpus {
        let load = g.activity().map_or_else(|| NA.into(), percent);
        let label = if g.outside_rc6 {
            "Вне RC6"
        } else if g.driver == "nvidia" && !g.engines.is_empty() {
            "Макс. по движкам"
        } else {
            "Загрузка"
        };
        let freq = |v: Option<u64>| v.map_or_else(|| NA.into(), |n| format!("{n} МГц"));
        let size = |n: Option<u64>| n.map_or_else(|| NA.into(), bytes);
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
            continue;
        }
        writeln!(
            stdout,
            "  {label} {load} · {} · {} · {}",
            freq(g.mhz),
            temp(g.temp),
            watts(g.watts)
        )?;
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
                let name: String = p
                    .identity
                    .name
                    .chars()
                    .filter(|v| !v.is_control())
                    .collect();
                writeln!(
                    stdout,
                    "  PID {pid} · {name} · {} · {}",
                    u.busy.map_or_else(|| NA.into(), percent),
                    size(u.memory)
                )?;
            }
        }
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
    writeln!(stdout, "{:>8} {:>8} {:>14}    ПРОЦЕСС", "PID", "CPU", "RSS")?;
    s.processes.sort_unstable_by(|a, b| {
        b.usage
            .cpu
            .total_cmp(&a.usage.cpu)
            .then(b.usage.rss.cmp(&a.usage.rss))
    });
    for p in s.processes.iter().take(12) {
        let name: String = p
            .identity
            .name
            .chars()
            .filter(|v| !v.is_control())
            .collect();
        writeln!(
            stdout,
            "{:>8} {:>8} {:>14}    {}",
            p.key.pid,
            percent(p.usage.cpu),
            bytes(p.usage.rss),
            name
        )?;
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    if let Err(e) = run() {
        if e.downcast_ref::<io::Error>()
            .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe)
        {
            return std::process::ExitCode::SUCCESS;
        }
        eprintln!("Tasker · {e}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}
fn run() -> display::Result<()> {
    let mut args = std::env::args().skip(1);
    let mut page = Page::Processes;
    let mut light = false;
    let mut portable = false;
    let mut interval = 1000;
    let mut zoom = 1f32;
    let mut backend = String::from("auto");
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(());
            }
            "--version" | "-V" => {
                println!(
                    "tasker {} · Linux {}",
                    env!("CARGO_PKG_VERSION"),
                    std::env::consts::ARCH
                );
                return Ok(());
            }
            "--licenses" => {
                println!(
                    "{}\n{}",
                    include_str!("../assets/AdwaitaSans-LICENSE.txt"),
                    include_str!("../THIRD-PARTY.txt")
                );
                return Ok(());
            }
            "--light" => light = true,
            "--portable" => portable = true,
            "--snapshot" => return Ok(snapshot()?),
            "--page" => {
                page = match args.next().as_deref() {
                    Some("processes") => Page::Processes,
                    Some("performance") => Page::Performance,
                    Some("connections") => Page::Connections,
                    _ => return Err("Укажите processes, performance или connections".into()),
                }
            }
            "--interval" => {
                interval = args.next().ok_or("Нужен интервал")?.parse()?;
                if ![500, 1000, 2000, 5000].contains(&interval) {
                    return Err("Допустимы 500, 1000, 2000, 5000 мс".into());
                }
            }
            "--scale" => {
                zoom = args.next().ok_or("Нужен масштаб")?.parse()?;
                if !(0.7..=2.0).contains(&zoom) {
                    return Err("Допустимый масштаб от 0.7 до 2.0".into());
                }
            }
            "--backend" => backend = args.next().ok_or("Нужен сервер отображения")?,
            _ => return Err(format!("Неизвестный параметр {arg} · tasker --help").into()),
        }
    }
    display::run(App::new(page, interval, light, zoom), &backend, portable)
}
