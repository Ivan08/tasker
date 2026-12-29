mod display;
mod manager;
mod profile;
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
  tasker --page services         службы и автозагрузка
  tasker --page connections      подключения TCP и UDP

  --backend auto|wayland|x11     при auto сначала Wayland, затем X11
  --interval 500|1000|2000|5000 интервал обновления в миллисекундах
  --scale 0.7..2.0               масштаб интерфейса
  --palette 0..3                 цветовая схема
  --mini                         мини-монитор CPU, RAM, GPU и сети
  --lang ru|en                   язык интерфейса
  --light                        светлая тема
  --portable                     без настроек, значка и ярлыка в профиле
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
    let portable = std::env::args().skip(1).any(|s| s == "--portable");
    let mut app = App::configured(portable);
    let mut mini = false;
    let mut backend = String::from("auto");
    while let Some(arg) = args.next() {
        if console(&arg)? {
            return Ok(());
        }
        match arg.as_str() {
            "--portable" => {}
            "--mini" => mini = true,
            "--lang" => language(args.next())?,
            "--backend" => backend = args.next().ok_or("Нужен сервер отображения")?,
            _ => extra(&mut app, &arg, &mut args)?,
        }
    }
    if mini {
        app.mini();
    }
    display::run(app, &backend, portable || mini)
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
        Some("services") => Page::Services,
        Some("connections") => Page::Connections,
        _ => return Err("Укажите processes, performance, connections или services".into()),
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
fn language(v: Option<String>) -> display::Result<()> {
    match v.as_deref() {
        Some("ru") => tasker::lang::set(false),
        Some("en") => tasker::lang::set(true),
        _ => return Err("ru | en".into()),
    }
    Ok(())
}
fn extra(app: &mut App, arg: &str, args: &mut impl Iterator<Item = String>) -> display::Result<()> {
    match arg {
        "--light" => app.light = true,
        "--page" => app.page = parse_page(args.next().as_deref())?,
        "--interval" => app.interval = parse_interval(args.next())?,
        "--scale" => app.zoom = parse_scale(args.next())?,

        "--palette" => app.palette(
            args.next()
                .and_then(|s| s.parse().ok())
                .filter(|n| *n < 4)
                .ok_or("0..3")?,
        ),
        _ => return Err(format!("Неизвестный параметр {arg} · tasker --help").into()),
    }
    Ok(())
}
