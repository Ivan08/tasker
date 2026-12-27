use super::*;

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

    assert_live_numbers(&app, &before, &after);
    app.input.last_click = None;
    click(&mut app, Cmd::Task(TaskOp::Row(0)));
    click(&mut app, Cmd::Task(TaskOp::Row(0)));
    assert!(
        matches!(&app.dialog,Some(Dialog::Inspect(d)) if d.key==key && d.tab==ProcessTab::Load)
    );
    assert!(app.pending.is_none());
    app.accept(inspect_frame(base + Duration::from_secs(8), 3));
    app.paint(&mut after, 1360, 850, 1.);

    check_plot_updates(&mut app, &mut after);
    check_inspector_clipboard(&mut app);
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

fn assert_live_numbers(app: &App, before: &[u8], after: &[u8]) {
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
}
fn check_plot_updates(app: &mut App, after: &mut [u8]) {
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
        .scroll(after, 1360, t + Duration::from_secs(1), 0);
    assert_eq!(changes.len(), 6);
    assert!(changes.iter().all(|change| {
        plots.iter().any(|plot| {
            plot.contains((change.x, change.y))
                && plot.contains((change.right() - 1, change.bottom() - 1))
        })
    }));
}
fn check_inspector_clipboard(app: &mut App) {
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
}
#[test]
fn double_click_survives_drawer_or_table_reflow_and_dialog_resize() {
    for &(w, h) in &[(740u32, 495u32), (1360, 850)] {
        let mut app = App::new(Page::Processes, 1000, true, 1.);
        app.views.details = false;
        app.accept(frame(app.page));
        paint(&mut app, w, h, 1.);
        let row = hit_rect(&app, Cmd::Task(TaskOp::Row(0)));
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

        check_inspector_sizes(&mut app, key);
        app.motion(6, 10);
        app.press(1, Mods::default());
        app.release();
        assert!(app.dialog.is_none() && app.single_key() == Some(key));
    }
}

fn check_inspector_sizes(app: &mut App, key: ProcessKey) {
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
