use super::*;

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
    check_gpu_views(&mut app);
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

fn check_gpu_views(app: &mut App) {
    for &(w, h, scale) in &[
        (740, 495, 1.),
        (960, 620, 1.),
        (1360, 850, 1.),
        (1410, 900, 1.5),
    ] {
        for view in [GpuView::Overview, GpuView::Sensors, GpuView::Processes] {
            paint(app, w, h, scale);
            click(app, Cmd::Plot(PlotOp::GpuView(view)));
            assert_eq!(app.views.gpu_view, view);
        }
        app.execute(Cmd::Window(WindowOp::Light));
    }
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
        check_overview(&app);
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

fn check_overview(app: &App) {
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
}
