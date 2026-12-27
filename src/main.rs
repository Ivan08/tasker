mod display;
mod runtime;
mod snapshot;
mod ui;
mod work;
use std::io;
use tasker::linux::Page;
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
        if console(&arg)? {
            return Ok(());
        }
        match arg.as_str() {
            "--light" => light = true,
            "--portable" => portable = true,
            "--page" => page = parse_page(args.next().as_deref())?,
            "--interval" => interval = parse_interval(args.next())?,
            "--scale" => zoom = parse_scale(args.next())?,
            "--backend" => backend = args.next().ok_or("Нужен сервер отображения")?,
            _ => return Err(format!("Неизвестный параметр {arg} · tasker --help").into()),
        }
    }
    display::run(App::new(page, interval, light, zoom), &backend, portable)
}

fn console(arg: &str) -> io::Result<bool> {
    match arg {
        "-h" | "--help" => {
            println!("{HELP}");
        }
        "--version" | "-V" => {
            println!(
                "tasker {} · Linux {}",
                env!("CARGO_PKG_VERSION"),
                std::env::consts::ARCH
            );
        }
        "--licenses" => {
            println!(
                "{}\n{}",
                include_str!("../assets/AdwaitaSans-LICENSE.txt"),
                include_str!("../THIRD-PARTY.txt")
            );
        }
        "--snapshot" => snapshot::print()?,
        _ => return Ok(false),
    }
    Ok(true)
}

fn parse_page(page: Option<&str>) -> display::Result<Page> {
    Ok(match page {
        Some("processes") => Page::Processes,
        Some("performance") => Page::Performance,
        Some("connections") => Page::Connections,
        _ => return Err("Укажите processes, performance или connections".into()),
    })
}

fn parse_interval(arg: Option<String>) -> display::Result<u64> {
    let interval = arg.ok_or("Нужен интервал")?.parse()?;
    if ![500, 1000, 2000, 5000].contains(&interval) {
        return Err("Допустимы 500, 1000, 2000, 5000 мс".into());
    }

    Ok(interval)
}

fn parse_scale(arg: Option<String>) -> display::Result<f32> {
    let zoom = arg.ok_or("Нужен масштаб")?.parse()?;
    if !(0.7..=2.0).contains(&zoom) {
        return Err("Допустимый масштаб от 0.7 до 2.0".into());
    }

    Ok(zoom)
}
