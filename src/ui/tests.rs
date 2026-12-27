//! Exercise the real framebuffer renderer without depending on a display server.
use super::*;
use kbvm::syms as k;
use linux::{Gpu, GpuUsage, Identity, Process, Resources};
use std::sync::Arc;

fn frame(page: Page) -> Snapshot {
    let processes: Vec<Process> = (1..=5)
        .map(|pid| Process {
            key: ProcessKey { pid, start: 10 },
            identity: Arc::new(Identity {
                name: format!("Тестовый процесс {pid}"),
                user: "test".into(),
                kernel: pid == 1,
                ..Default::default()
            }),
            usage: Resources {
                rss: u64::from(pid) * (1 << 20),
                ..Default::default()
            },
            ..Default::default()
        })
        .collect();
    let mut system = System {
        processes: processes.len(),
        gpus: vec![Gpu {
            name: "card1".into(),
            model: "Ускоритель".into(),
            driver: "amdgpu".into(),
            busy: Some(31.5),
            mem_busy: Some(12.),
            watts: Some(33.),
            mhz: Some(900),
            vram: Some(8 << 30),
            vram_used: Some(234 << 20),
            temp: Some(55.),
            engines: vec![("gfx".into(), 29.)],
            clients: [(
                4,
                GpuUsage {
                    busy: Some(29.),
                    memory: Some(32 << 20),
                },
            )]
            .into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    system.memory.total = 32 << 30;
    system.memory.available = 28 << 30;
    Snapshot {
        page,
        at: Instant::now(),
        processes,
        connections: vec![],
        system,
        warning: None,
    }
}

fn paint(app: &mut App, w: u32, h: u32, scale: f32) {
    let mut pixels = vec![0; (w * h * 4) as usize];
    app.paint(&mut pixels, w, h, scale);
    assert!(
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[..] != pixels[0..4])
    );
    assert!(
        app.hits
            .iter()
            .any(|h| h.cmd == Cmd::Window(WindowOp::Page(Page::Performance)))
    );
}

fn click(app: &mut App, cmd: Cmd) {
    let hit = app
        .hits
        .iter()
        .find(|h| h.cmd == cmd)
        .unwrap_or_else(|| panic!("missing {cmd:?}"))
        .rect;
    app.motion(hit.cx(), hit.mid());
    app.press(1, Mods::default());
    app.release();
}

#[test]
fn gpu_navigation_search_and_client_jump() {
    let mut app = App::new(Page::Performance, 1000, false, 1.);
    app.accept(frame(app.page));
    assert!(!app.want_gpu());
    app.refresh = false;
    app.execute(Cmd::Control(ControlOp::Search));
    app.paste("ускоритель");
    assert_eq!(app.history.selected, Device::Gpu("card1".into()));
    assert!(app.refresh && app.want_gpu());
    app.execute(Cmd::Control(ControlOp::Clear));
    assert_eq!(
        app.history.sensors[&Device::Gpu("card1".into())][&Sensor::Temperature][0].value,
        55.
    );
    for &(w, h, scale) in &[
        (740, 495, 1.),
        (960, 620, 1.),
        (1360, 850, 1.),
        (1410, 900, 1.5),
    ] {
        for view in [GpuView::Overview, GpuView::Sensors, GpuView::Processes] {
            paint(&mut app, w, h, scale);
            click(&mut app, Cmd::Plot(PlotOp::GpuView(view)));
            assert_eq!(app.views.gpu_view, view);
        }
        app.execute(Cmd::Window(WindowOp::Light));
    }
    paint(&mut app, 1360, 850, 1.);
    let key = app.snap.by_pid(4).unwrap().key;
    click(&mut app, Cmd::Dialog(DialogOp::JumpProcess(key)));
    assert_eq!(app.page, Page::Processes);
    assert!(!app.ready);
    app.accept(frame(Page::Performance));
    assert!(!app.ready);
    app.accept(frame(Page::Processes));
    assert_eq!(app.single_key(), Some(key));
    app.execute(Cmd::Control(ControlOp::Copy(CopyKind::System)));
    assert!(
        matches!(app.out.last(),Some(WindowCmd::Copy(s)) if s.contains("Ускоритель") && s.contains("VRAM"))
    );
}

#[test]
fn freeze_order_only_keeps_positions_not_measurements() {
    let mut app = App::new(Page::Processes, 500, true, 1.);
    app.accept(frame(app.page));
    paint(&mut app, 1360, 850, 1.);
    click(&mut app, Cmd::Task(TaskOp::Row(0)));
    let selected = app.single_key().unwrap();
    let change = || {
        let mut f = frame(Page::Processes);
        f.processes[4].usage.rss = 0;
        f
    };
    app.accept(change());
    assert!(app.frozen);
    assert_eq!(app.tasks.rows[0].usage.rss, 0);
    app.leave();
    app.accept(change());
    assert!(!app.frozen);
    assert_ne!(app.tasks.rows[0].usage.rss, 0);
    assert_eq!(app.single_key(), Some(selected));
    app.execute(Cmd::Table(TableOp::Pin));
    assert_eq!(app.tasks.rows[0].usage.rss, 0);
    app.execute(Cmd::Table(TableOp::HideSystem));
    let key = app.snap.by_pid(1).unwrap().key;
    app.jump(key);
    assert_eq!(app.single_key(), Some(key));
}

#[test]
fn fast_page_switch_does_not_apply_old_data_or_row_actions() {
    let mut app = App::new(Page::Processes, 2000, false, 1.);
    let mut initial = frame(app.page);
    initial.system.gpus.clear();
    app.accept(initial);
    assert!(!app.want_gpu());
    for view in [View::List, View::Map, View::Tree, View::Apps, View::Users] {
        app.execute(Cmd::Task(TaskOp::View(view)));
        paint(&mut app, 740, 495, 1.);
    }
    for page in [Page::Connections, Page::Performance, Page::Processes] {
        app.execute(Cmd::Window(WindowOp::Page(page)));
        app.key(Key {
            sym: k::a,
            ch: None,
            code: 30,
            mods: Mods {
                ctrl: true,
                ..Mods::default()
            },
        });
        assert!(
            app.tasks.selected.is_empty() && app.tasks.rows.is_empty() && app.net.rows.is_empty()
        );
        paint(&mut app, 740, 495, 1.);
    }
    app.accept(frame(Page::Connections));
    assert!(!app.ready);
    app.accept(frame(Page::Processes));
    assert!(app.ready);
    app.execute(Cmd::Control(ControlOp::Search));
    app.paste("Процесс 3");
    assert_eq!(app.tasks.matched, 1);
    app.key(Key {
        sym: k::BackSpace,
        ch: None,
        code: 14,
        mods: Mods::default(),
    });
    assert_eq!(app.tasks.matched, 5);
    app.execute(Cmd::Control(ControlOp::Search));
    app.paste("pid:2");
    assert_eq!(app.tasks.matched, 1);
}

#[test]
fn hybrid_core_filter_can_be_cleared() {
    let mut app = App::new(Page::Performance, 1000, false, 1.);
    let mut snap = frame(app.page);
    snap.system.cores = (0..20)
        .map(|id| linux::Cpu {
            id,
            kind: if id < 12 {
                CoreKind::Performance
            } else {
                CoreKind::Efficiency
            },
            ..Default::default()
        })
        .collect();
    app.accept(snap);
    app.execute(Cmd::Plot(PlotOp::CpuView(CpuView::Cores)));
    for &(w, h) in &[(740, 495), (1360, 850)] {
        paint(&mut app, w, h, 1.);
        click(
            &mut app,
            Cmd::Plot(PlotOp::CoreFilter(CoreKind::Efficiency)),
        );
        assert_eq!(app.views.core_filter, CoreKind::Efficiency);
        paint(&mut app, w, h, 1.);
        assert!(
            !app.hits
                .iter()
                .any(|h| h.cmd == Cmd::Plot(PlotOp::Chart) && h.tip.starts_with("CPU 0 "))
        );
        click(
            &mut app,
            Cmd::Plot(PlotOp::CoreFilter(CoreKind::Efficiency)),
        );
        assert_eq!(app.views.core_filter, CoreKind::Unknown);
    }
}

#[test]
fn cpu_sensors_keep_physical_ids_without_polluting_gpu_history() {
    let mut app = App::new(Page::Performance, 1000, false, 1.);
    let mut s = frame(app.page);
    s.system.cpu_temp = Some(54.);
    s.system.cpu_power = Some(23.);
    s.system.core_temps = vec![(0, 31, 57.), (1, 31, 49.)];
    app.accept(s);
    let readings = &app.history.sensors[&Device::Cpu];
    assert_eq!(readings[&Sensor::PackageTemp][0].value, 54.);
    assert_eq!(readings[&Sensor::CoreTemp(0, 31)][0].value, 57.);
    assert_eq!(readings[&Sensor::CoreTemp(1, 31)][0].value, 49.);
    assert!(!readings.contains_key(&Sensor::Temperature));
    for (w, h) in [(740, 495), (1360, 850)] {
        paint(&mut app, w, h, 1.);
        click(&mut app, Cmd::Plot(PlotOp::CpuView(CpuView::Sensors)));
        paint(&mut app, w, h, 1.);
        assert!(app.hits.iter().any(|h| h.tip.contains("Ядро 31")));
        click(&mut app, Cmd::Plot(PlotOp::CpuView(CpuView::Overview)));
    }
}

#[test]
fn title_click_drag_and_controls_are_distinct() {
    let mut app = App::new(Page::Processes, 1000, false, 1.);
    app.accept(frame(app.page));
    paint(&mut app, 1360, 850, 1.);
    for (x, y) in [(31, 24), (334, 26), (947, 27)] {
        app.input.last_click = None;
        app.motion(x, y);
        app.press(1, Mods::default());
        assert!(app.out.is_empty());
        app.release();
        assert!(matches!(app.out.pop(), Some(WindowCmd::Maximize)));
        // A conventional double click must not undo the first click.
        app.press(1, Mods::default());
        app.release();
        assert!(app.out.is_empty());
    }
    app.motion(206, 26);
    app.press(1, Mods::default());
    app.motion(223, 33);
    app.release();
    assert!(matches!(app.out.pop(), Some(WindowCmd::Move)));
    app.motion(206, 26);
    app.press(1, Mods::default());
    app.lost_focus();
    app.release();
    assert!(app.out.is_empty());
    click(&mut app, Cmd::Control(ControlOp::Pause));
    assert!(app.paused && app.out.is_empty());
    click(&mut app, Cmd::Control(ControlOp::Search));
    assert!(app.searching && app.out.is_empty());
}

#[test]
fn process_charts_seed_measured_values_and_never_reuse_a_pid() {
    let mut app = App::new(Page::Processes, 1000, false, 1.);
    app.views.details = false;
    let base = Instant::now() - Duration::from_secs(8);
    for n in 0..=8 {
        let mut snap = frame(app.page);
        snap.at = base + Duration::from_secs(n);
        let p = &mut snap.processes[2];
        p.usage.cpu = n as f64;
        p.usage.io = Some(linux::Rates {
            input: (n * 2) as f64,
            output: 7.,
        });
        p.usage.tcp = Some(linux::Rates {
            input: 24.,
            output: 90.,
        });
        p.usage.gpu = Some(20.);
        p.usage.gpu_memory = Some(1234);
        app.accept(snap);
    }
    let key = app.snap.by_pid(3).unwrap().key;
    let idx = app.tasks.row_for(key, &app.snap.processes).unwrap();
    paint(&mut app, 1360, 850, 1.);
    click(&mut app, Cmd::Task(TaskOp::Row(idx)));
    assert!(app.views.details && app.want_gpu());
    assert_eq!(app.plan(false).selected, Some(key));
    assert!(!app.plan(false).tcp);
    use Series::*;
    for (series, value) in [
        (TaskCpu, 8.),
        (TaskRam, 3. * 1048576.),
        (TaskRead, 16.),
        (TaskWrite, 7.),
        (TaskRx, 24.),
        (TaskTx, 90.),
        (TaskGpu, 20.),
        (TaskVram, 1234.),
    ] {
        let line = app.history.line(series).unwrap();
        assert_eq!(line.len(), 9);
        assert_eq!(line.back().unwrap().value, value);
    }
    paint(&mut app, 1360, 850, 1.);
    assert!(app.hits.iter().any(|h| h.tip.contains("Резидентная")));
    app.execute(Cmd::Table(TableOp::Deselect));
    paint(&mut app, 740, 495, 1.);
    click(&mut app, Cmd::Task(TaskOp::Row(idx)));
    paint(&mut app, 740, 495, 1.);
    assert!(app.views.drawer);
    assert!(app.hits.iter().any(|h| h.tip.contains("Приём")));
    app.history.set_process(Some(ProcessKey {
        pid: key.pid,
        start: key.start + 1,
    }));
    assert!(app.history.line(TaskCpu).is_none());
    assert!(app.history.line(TaskRx).is_none());
}

#[test]
fn overview_sizing_search_and_detail_navigation() {
    let mut app = App::new(Page::Performance, 1000, false, 1.);
    let mut snap = frame(app.page);
    for i in 0..10 {
        snap.system.net.push(linux::Nic {
            name: format!("net{i}"),
            up: true,
            ..Default::default()
        });
    }
    app.accept(snap);
    for (w, h, scale) in [
        (740, 495, 1.),
        (1360, 850, 1.),
        (1200, 750, 1.5),
        (1920, 1080, 1.),
    ] {
        paint(&mut app, w, h, scale);
        click(&mut app, Cmd::Plot(PlotOp::AllCharts));
        paint(&mut app, w, h, scale);
        assert!(app.views.all_charts);
        assert!(
            !app.hits
                .iter()
                .any(|h| matches!(h.cmd, Cmd::Plot(PlotOp::CpuView(_))))
        );
        let cards: Vec<_> = app
            .hits
            .iter()
            .filter(|h| matches!(h.cmd, Cmd::Plot(PlotOp::Device(_))))
            .collect();
        assert!(cards.len() >= 4);
        for (i, h) in cards.iter().enumerate() {
            assert!(h.rect.bottom() <= app.size.bottom());
            assert!(h.rect.right() <= app.size.right());
            assert!(
                cards
                    .iter()
                    .skip(i + 1)
                    .all(|other| !other.rect.contains((h.rect.cx(), h.rect.mid())))
            );
        }
        click(&mut app, Cmd::Plot(PlotOp::Device(Device::Memory)));
        assert!(!app.views.all_charts && app.history.selected == Device::Memory);
    }
    app.execute(Cmd::Plot(PlotOp::AllCharts));
    app.execute(Cmd::Control(ControlOp::Search));
    app.paste("gpu");
    paint(&mut app, 1360, 850, 1.);
    assert!(app.views.all_charts);
    assert_eq!(
        app.hits
            .iter()
            .filter(|h| matches!(h.cmd, Cmd::Plot(PlotOp::Device(_))))
            .count(),
        1
    );
}

#[test]
fn animation_changes_only_graph_pixels_and_stops_on_pause() {
    let mut app = App::new(Page::Performance, 5000, false, 1.);
    let base = Instant::now() - Duration::from_secs(50);
    for n in 0..=10 {
        let mut snap = frame(app.page);
        snap.at = base + Duration::from_secs(n * 5);
        snap.system.cpu.usage = (n * 7) as f64;
        snap.system.cpu.kernel = (n * 2) as f64;
        app.accept(snap);
    }
    let mut pixels = vec![0; 1360 * 850 * 4];
    app.paint(&mut pixels, 1360, 850, 1.);
    let before = pixels.clone();
    let t = app.animation_deadline().unwrap();
    let changed = app
        .motion
        .scroll(&mut pixels, 1360, t + Duration::from_millis(450), 0);
    assert_ne!(before, pixels);
    assert!(!changed.is_empty());
    for (n, (a, b)) in before
        .as_chunks::<4>()
        .0
        .iter()
        .zip(pixels.as_chunks::<4>().0)
        .enumerate()
    {
        if a != b {
            let at = ((n % 1360) as i32, (n / 1360) as i32);
            assert!(changed.iter().any(|r| r.contains(at)));
        }
    }
    let mut alternate = before;
    app.motion
        .scroll(&mut alternate, 1360, t + Duration::from_millis(450), 1);
    assert_eq!(alternate, pixels);
    app.execute(Cmd::Control(ControlOp::Pause));
    app.paint(&mut pixels, 1360, 850, 1.);
    assert!(app.animation_deadline().is_none());
}

#[test]
fn background_frames_preserve_the_same_minute_on_all_charts() {
    let mut app = App::new(Page::Performance, 1000, false, 1.);
    let start = Instant::now() - Duration::from_secs(70);
    for n in 0..=70 {
        let mut snap = frame(app.page);
        snap.at = start + Duration::from_secs(n);
        snap.system.cpu.usage = n as f64;
        snap.system.cpu.mhz = 1400. + n as f64;
        snap.system.cpu_temp = Some(60.);
        snap.system.batteries.push(linux::Battery {
            name: "BAT0".into(),
            model: "Test".into(),
            status: "Charging".into(),
            percent: 77,
            cycles: None,
            watts: None,
            health: None,
            wh: None,
            full_wh: None,
        });
        snap.system.core_temps = vec![(0, 4, 55.)];
        snap.system.disks.push(linux::Disk {
            name: "test".into(),
            rates: linux::Rates {
                input: 5.,
                output: 10.,
            },
            ..Default::default()
        });
        if (10..52).contains(&n) {
            app.record_background(&snap);
            assert_eq!(app.snap.at, start + Duration::from_secs(9));
        } else {
            app.accept(snap);
        }
    }
    let h = &app.history;
    let sensors = &h.sensors[&Device::Cpu];
    for line in [
        h.line(Series::Cpu).unwrap(),
        &h.devices[&Device::Memory],
        &h.devices[&Device::Gpu("card1".into())],
        &h.devices[&Device::Battery("BAT0".into())],
        &h.tracks[&Device::Gpu("card1".into())][1],
        &h.tracks[&Device::Disk("test".into())][0],
        &h.tracks[&Device::Disk("test".into())][1],
        &sensors[&Sensor::PackageTemp],
        &sensors[&Sensor::CpuClock],
        &sensors[&Sensor::CoreTemp(0, 4)],
    ] {
        assert!(line.len() >= 61 && line.iter().all(|p| !p.break_before));
        assert_eq!(line.back().unwrap().at, app.snap.at);
        assert!(line.front().unwrap().at <= app.snap.at - WINDOW);
    }
}

#[test]
fn scrolling_keeps_the_tooltip_pixels_and_updates_the_hovered_chart() {
    let mut app = App::new(Page::Performance, 5000, false, 1.);
    let base = Instant::now() - Duration::from_secs(50);
    for n in 0..=10 {
        let mut snap = frame(app.page);
        snap.at = base + Duration::from_secs(n * 5);
        snap.system.cpu.usage = if n % 2 == 0 { 14. } else { 77. };
        app.accept(snap);
    }
    let mut pixels = vec![0; 1360 * 850 * 4];
    app.paint(&mut pixels, 1360, 850, 1.);
    let r = app
        .hits
        .iter()
        .find(|h| h.cmd == Cmd::Plot(PlotOp::Chart))
        .unwrap()
        .rect;
    app.motion(r.cx(), r.mid());
    app.paint(&mut pixels, 1360, 850, 1.);
    let mut alternate = pixels.clone();
    let t = app.animation_deadline().unwrap();
    let changes = app
        .motion
        .scroll(&mut pixels, 1360, t + Duration::from_millis(450), 0);
    // Only the moving part of the hovered plot needs a compositor update.
    let chart = changes
        .iter()
        .find(|b| b.contains((r.cx(), r.mid())))
        .unwrap();
    assert!(chart.x > r.x && chart.right() <= r.right());
    assert!(chart.y >= r.y && chart.bottom() <= r.bottom());
    assert!((chart.y..chart.bottom()).any(|y| {
        let start = ((y * 1360 + chart.x) * 4) as usize;
        let end = start + chart.w as usize * 4;
        pixels[start..end] != alternate[start..end]
    }));
    app.motion
        .scroll(&mut alternate, 1360, t + Duration::from_millis(450), 1);
    assert_eq!(alternate, pixels);
    // Stress alternating compositor buffers when some strips move and others stay put.
    for i in 1..=15 {
        let time = t + Duration::from_millis(450 + i * 120);
        app.motion.scroll(&mut alternate, 1360, time, 1);
        app.motion.scroll(&mut pixels, 1360, time, 0);
        assert_eq!(alternate, pixels);
    }
}

#[test]
fn optional_path_header_fits_and_sort_reverts_when_hidden() {
    let mut app = App::new(Page::Connections, 1000, false, 1.);
    app.accept(frame(app.page));
    paint(&mut app, 1360, 850, 1.);
    assert!(!app.net.show_path);
    click(&mut app, Cmd::Socket(SocketOp::SocketPath));
    paint(&mut app, 1360, 850, 1.);
    for col in SocketColumn::ALL {
        assert!(
            app.hits
                .iter()
                .any(|h| h.cmd == Cmd::Socket(SocketOp::SortSocket(col)))
        );
    }
    click(
        &mut app,
        Cmd::Socket(SocketOp::SortSocket(SocketColumn::Path)),
    );
    assert_eq!(app.net.by, SocketColumn::Path);
    click(&mut app, Cmd::Socket(SocketOp::SocketPath));
    assert!(!app.net.show_path);
    assert_eq!(app.net.by, SocketColumn::Process);
}

fn press_key(app: &mut App, sym: kbvm::Keysym) {
    app.key(Key {
        sym,
        ch: None,
        code: 0,
        mods: Mods::default(),
    });
}

fn inspect_frame(at: Instant, n: u64) -> Snapshot {
    let mut snap = frame(Page::Processes);
    snap.at = at;
    snap.processes[4].usage = Resources {
        cpu: n as f64,
        rss: (20 + n) << 20,
        io: Some(linux::Rates {
            input: n as f64 * 1024.,
            output: 100.,
        }),
        tcp: Some(linux::Rates {
            input: 30.,
            output: n as f64 * 2048.,
        }),
        gpu: Some(n as f64 * 2.),
        gpu_memory: Some((100 + n) << 20),
    };
    snap
}

#[test]
fn single_click_live_numbers_double_click_live_charts() {
    let mut app = App::new(Page::Processes, 5000, false, 1.);
    app.views.overview = false;
    let base = Instant::now() - Duration::from_secs(8);
    app.accept(inspect_frame(base, 1));
    let key = app.snap.by_pid(5).unwrap().key;
    paint(&mut app, 1360, 850, 1.);
    click(&mut app, Cmd::Task(TaskOp::Row(0)));
    let mut before = vec![0; 1360 * 850 * 4];
    app.paint(&mut before, 1360, 850, 1.);
    assert!(app.dialog.is_none() && app.pending.is_none());
    let mut after = vec![0; before.len()];
    app.accept(inspect_frame(base + Duration::from_secs(4), 2));
    app.paint(&mut after, 1360, 850, 1.);
    assert!(app.animation_deadline().is_none());
    assert!(!app.hits.iter().any(|h| h.cmd == Cmd::Plot(PlotOp::Chart)));
    let rows = app
        .hits
        .iter()
        .skip_while(|h| !h.tip.starts_with("Доля общей"))
        .take(6);
    let mut count = 0;
    for row in rows {
        let r = row.rect;
        assert!(r.h <= 29);
        // Only inspect the right-aligned numeric part of each row.
        assert!(
            (r.y..r.bottom()).any(|y| {
                let end = (1360 * y + r.right()) as usize * 4;
                before[end - 4 * 175..end] != after[end - 4 * 175..end]
            }),
            "unchanged number {}",
            row.tip
        );
        count += 1;
    }
    assert_eq!(count, 6);
    app.input.last_click = None;
    click(&mut app, Cmd::Task(TaskOp::Row(0)));
    click(&mut app, Cmd::Task(TaskOp::Row(0)));
    assert!(
        matches!(&app.dialog,Some(Dialog::Inspect(d)) if d.key==key && d.tab==ProcessTab::Load)
    );
    assert!(app.pending.is_none());
    app.accept(inspect_frame(base + Duration::from_secs(8), 3));
    app.paint(&mut after, 1360, 850, 1.);
    let plots: Vec<_> = app
        .hits
        .iter()
        .filter(|h| h.cmd == Cmd::Plot(PlotOp::Chart))
        .map(|h| h.rect)
        .collect();
    assert_eq!(plots.len(), 6);
    assert!(!app.hits.iter().any(|h| matches!(
        h.cmd,
        Cmd::Task(TaskOp::Row(_)) | Cmd::Window(WindowOp::Page(_))
    )));
    assert_eq!(app.history.line(Series::TaskCpu).unwrap().len(), 3);
    let t = app
        .animation_deadline()
        .expect("live charts should animate");
    let changes = app
        .motion
        .scroll(&mut after, 1360, t + Duration::from_secs(1), 0);
    assert_eq!(changes.len(), 6);
    assert!(changes.iter().all(|change| {
        plots.iter().any(|plot| {
            plot.contains((change.x, change.y))
                && plot.contains((change.right() - 1, change.bottom() - 1))
        })
    }));
    app.execute(Cmd::Control(ControlOp::Copy(CopyKind::Inspect)));
    let Some(WindowCmd::Copy(text)) = app.out.pop() else {
        panic!("no live data copied")
    };
    for part in [
        "PID 5",
        "3.0%",
        "23.0 МиБ",
        "3.0 КиБ/с",
        "6.0 КиБ/с",
        "6.0%",
        "103 МиБ",
    ] {
        assert!(text.contains(part), "{part} missing in {text}");
    }
    press_key(&mut app, k::space);
    app.paint(&mut after, 1360, 850, 1.);
    assert!(app.paused && app.animation_deadline().is_none());
    app.refresh = false;
    press_key(&mut app, k::F5);
    assert!(app.refresh && app.pending.is_none());
    press_key(&mut app, k::Escape);
    assert!(app.dialog.is_none() && app.single_key() == Some(key));
    assert!(app.paused);
}

#[test]
fn double_click_survives_drawer_or_table_reflow_and_dialog_resize() {
    for &(w, h) in &[(740u32, 495u32), (1360, 850)] {
        let mut app = App::new(Page::Processes, 1000, true, 1.);
        app.views.details = false;
        app.accept(frame(app.page));
        paint(&mut app, w, h, 1.);
        let row = app
            .hits
            .iter()
            .find(|h| h.cmd == Cmd::Task(TaskOp::Row(0)))
            .unwrap()
            .rect;
        app.motion(row.right() - 70, row.mid());
        app.press(1, Mods::default());
        app.release();
        let key = app.single_key().unwrap();
        paint(&mut app, w, h, 1.);
        assert!(app.dialog.is_none());
        assert_ne!(
            app.hovered().map(|i| &app.hits[i].cmd),
            Some(&Cmd::Task(TaskOp::Row(0)))
        );
        app.input.last_click.as_mut().unwrap().at = Instant::now();
        app.press(1, Mods::default());
        app.release();
        assert!(matches!(&app.dialog,Some(Dialog::Inspect(d)) if d.key==key));
        for (width, height, scale) in [(740u32, 495u32, 1.), (1200, 820, 1.5), (1640, 900, 1.)] {
            let mut pixels = vec![0; (width * height * 4) as usize];
            app.paint(&mut pixels, width, height, scale);
            assert_eq!(app.plan(false).selected, Some(key));
            assert_eq!(app.plan(true).selected, Some(key));
            assert_eq!(
                app.hits
                    .iter()
                    .filter(|h| matches!(h.cmd, Cmd::Dialog(DialogOp::InspectTab(_))))
                    .count(),
                5
            );
            let plots: Vec<_> = app
                .hits
                .iter()
                .filter(|h| h.cmd == Cmd::Plot(PlotOp::Chart))
                .collect();
            assert_eq!(plots.len(), 6);
            for (i, p) in plots.iter().enumerate() {
                let r = p.rect;
                assert!(r.w > 300 && r.h > 80 && r.right() < app.size.w && r.bottom() < app.size.h);
                assert!(
                    plots
                        .iter()
                        .skip(i + 1)
                        .all(|other| r.right() <= other.rect.x || r.bottom() <= other.rect.y)
                );
            }
        }
        app.motion(6, 10);
        app.press(1, Mods::default());
        app.release();
        assert!(app.dialog.is_none() && app.single_key() == Some(key));
    }
}

#[test]
fn inspector_freezes_on_exit_and_rejects_recycled_pid() {
    let mut app = App::new(Page::Processes, 1000, false, 1.);
    let at = Instant::now();
    app.accept(inspect_frame(at, 1));
    app.execute(Cmd::Task(TaskOp::Row(0)));
    let key = app.single_key().unwrap();
    press_key(&mut app, k::Return);
    let mut hidden = inspect_frame(at + Duration::from_secs(1), 2);
    hidden.processes.drain(..4);
    app.record_background(&hidden);
    let mut replacement = inspect_frame(at + Duration::from_secs(2), 40);
    replacement.processes[4].key.start += 1;
    app.accept(replacement);
    assert_eq!(app.single_key(), None);
    assert_eq!(app.tracked_process(), None);
    assert_eq!(app.history.process, Some(key));
    let mut later = inspect_frame(at + Duration::from_secs(95), 50);
    later.processes[4].key.start += 1;
    app.accept(later);
    let line = app.history.line(Series::TaskCpu).unwrap();
    assert_eq!(line.len(), 2);
    assert_eq!(line.back().unwrap().value, 2.);
    let mut pixels = vec![0; 740 * 495 * 4];
    app.paint(&mut pixels, 740, 495, 1.);
    assert!(app.animation_deadline().is_none());
    assert!(
        !app.hits
            .iter()
            .any(|h| h.cmd == Cmd::Control(ControlOp::Pause))
    );
    app.execute(Cmd::Control(ControlOp::Copy(CopyKind::Inspect)));
    assert!(
        matches!(app.out.pop(),Some(WindowCmd::Copy(s)) if s.contains("22.0 МиБ") && !s.contains("70.0 МиБ"))
    );
    app.execute(Cmd::Dialog(DialogOp::Cancel));
    assert!(app.history.line(Series::TaskCpu).is_none());
}

#[test]
fn inspector_loads_snapshot_tabs_lazily_and_ignores_late_replies() {
    let mut app = App::new(Page::Processes, 1000, false, 1.);
    app.accept(frame(app.page));
    app.execute(Cmd::Task(TaskOp::Row(0)));
    let key = app.single_key().unwrap();
    press_key(&mut app, k::Return);
    assert!(app.pending.is_none());
    press_key(&mut app, k::Right);
    let (old_id, work) = app.pending.take().unwrap();
    assert!(matches!(work,Work::Inspect(k) if k==key));
    press_key(&mut app, k::Escape);
    app.execute(Cmd::Task(TaskOp::Row(1)));
    app.execute(Cmd::Dialog(DialogOp::Inspect));
    press_key(&mut app, k::Left);
    let (id, work) = app.pending.take().unwrap();
    assert!(matches!(work,Work::Inspect(k) if k!=key));
    let result = |text: &str| {
        Outcome::Inspect(Ok(Box::new(Inspect {
            command: "cmd".into(),
            cwd: "/".into(),
            status: vec![],
            threads: vec!["thread".into()],
            files: vec!["file".into()],
            modules: vec![text.to_string()],
        })))
    };
    app.completed(old_id, result("wrong"));
    assert!(
        matches!(&app.dialog,Some(Dialog::Inspect(d)) if d.data.is_none() && d.loading==Some(id))
    );
    app.completed(id, result("module"));
    for (tab, name) in [
        (ProcessTab::Modules, "module"),
        (ProcessTab::General, "cmd"),
        (ProcessTab::Threads, "thread"),
        (ProcessTab::Files, "file"),
    ] {
        app.execute(Cmd::Dialog(DialogOp::InspectTab(tab)));
        let mut pixels = vec![0; 740 * 495 * 4];
        app.paint(&mut pixels, 740, 495, 1.);
        assert!(app.pending.is_none());
        assert!(app.animation_deadline().is_none());
        assert!(matches!(&app.dialog,Some(Dialog::Inspect(d)) if d.copy_text().contains(name)));
    }
    press_key(&mut app, k::F5);
    let (id, _) = app.pending.take().unwrap();
    app.execute(Cmd::Dialog(DialogOp::InspectTab(ProcessTab::Load)));
    app.completed(id, result("new"));
    assert!(matches!(&app.dialog,Some(Dialog::Inspect(d)) if d.tab==ProcessTab::Load));
    press_key(&mut app, k::Left);
    assert!(matches!(&app.dialog,Some(Dialog::Inspect(d)) if d.copy_text()=="new"));
}

#[test]
fn narrow_list_can_switch_processes_and_open_tree_parent() {
    let mut app = App::new(Page::Processes, 1000, false, 1.);
    let mut snap = frame(app.page);
    snap.processes[2].parent = 5;
    let parent = snap.processes[4].key;
    app.accept(snap);
    paint(&mut app, 740, 495, 1.);
    click(&mut app, Cmd::Task(TaskOp::Row(0)));
    paint(&mut app, 740, 495, 1.);
    let row = app
        .hits
        .iter()
        .find(|h| h.cmd == Cmd::Task(TaskOp::Row(0)))
        .unwrap()
        .rect;
    let side = app
        .hits
        .iter()
        .find(|h| h.tip.starts_with("Доля общей"))
        .unwrap()
        .rect;
    assert!(row.right() < side.x);
    click(&mut app, Cmd::Task(TaskOp::Row(1)));
    assert_ne!(app.single_key(), Some(parent));
    assert!(app.dialog.is_none());
    app.execute(Cmd::Task(TaskOp::View(View::Tree)));
    paint(&mut app, 740, 495, 1.);
    let idx = app.tasks.row_for(parent, &app.snap.processes).unwrap();
    click(&mut app, Cmd::Task(TaskOp::Expand(idx)));
    paint(&mut app, 740, 495, 1.);
    assert!(app.tasks.rows[idx].expanded);
    click(&mut app, Cmd::Task(TaskOp::Row(idx)));
    click(&mut app, Cmd::Task(TaskOp::Row(idx)));
    assert!(matches!(&app.dialog,Some(Dialog::Inspect(d)) if d.key==parent));
    app.execute(Cmd::Dialog(DialogOp::Cancel));
    assert!(app.tasks.rows[idx].expanded);
    app.execute(Cmd::Task(TaskOp::View(View::Users)));
    paint(&mut app, 740, 495, 1.);
    click(&mut app, Cmd::Task(TaskOp::Row(0)));
    click(&mut app, Cmd::Task(TaskOp::Row(0)));
    assert!(app.dialog.is_none() && app.tasks.rows[0].expanded);
}

mod controls;
