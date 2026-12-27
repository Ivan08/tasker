use super::*;

fn inspecting() -> (App, ProcessKey) {
    let mut app = App::new(Page::Processes, 1000, false, 1.);
    app.accept(inspect_frame(Instant::now() - Duration::from_secs(1), 1));
    app.refresh = false;
    let key = app.snap.by_pid(5).unwrap().key;
    app.tasks.selected.insert(key);
    assert!(!app.plan(false).history_only);
    app.open_inspect();
    app.dirty = false;
    (app, key)
}

#[test]
fn focused_sample_updates_live_metrics_without_discarding_table() {
    let (mut app, key) = inspecting();
    let plan = app.plan(false);
    assert!(plan.history_only && plan.gpu && plan.drm);
    assert_eq!(plan.selected, Some(key));
    let mut single = inspect_frame(Instant::now(), 3);
    single.processes.retain(|p| p.key == key);
    app.record_focused(&single, plan.selected);
    assert!(app.needs_paint() && !app.dirty && !app.refresh);
    assert_eq!(app.snap.processes.len(), 5);
    let series = app.history.line(Series::TaskCpu).unwrap();
    assert_eq!(series.len(), 2);
    assert_eq!(series.back().unwrap().value, 3.);
    let Some(Dialog::Inspect(dialog)) = &app.dialog else {
        panic!("lost inspector");
    };
    assert!(dialog.copy_text().contains("23.0 МиБ"));
    app.execute(Cmd::Dialog(DialogOp::Cancel));
    assert!(app.refresh && !app.plan(false).history_only);
}

#[test]
fn regular_scans_manual_refresh_and_global_tcp_use_the_whole_table() {
    let (mut app, _) = inspecting();
    app.tasks.columns.push(Column::Tcp);
    assert!(!app.plan(false).history_only);
    app.tasks.columns.pop();
    app.refresh = true;
    assert!(!app.plan(false).history_only);
    app.refresh = false;
    app.snap.at = Instant::now() - Duration::from_secs(4);
    assert!(!app.plan(false).history_only);
    app.paused = true;
    app.execute(Cmd::Dialog(DialogOp::Cancel));
    assert!(!app.refresh);
}

#[test]
fn focused_exit_is_confirmed_and_never_uses_a_recycled_pid() {
    let (mut app, key) = inspecting();
    let mut recycled = inspect_frame(Instant::now(), 2);
    let new = ProcessKey { start: 99, ..key };
    recycled.processes[4].key = new;
    app.record_focused(&recycled, Some(new));
    assert!(!app.refresh && !app.dirty);
    app.record_focused(&recycled, Some(key));
    assert!(app.refresh && !app.plan(false).history_only);
    app.accept(recycled);
    assert_eq!(app.tracked_process(), None);
    assert_eq!(app.history.line(Series::TaskCpu).unwrap().len(), 1);
}

#[test]
fn live_card_repaint_matches_full_frame_without_retinting_the_table() {
    for (w, h, scale, light) in [
        (740, 495, 1., true),
        (1360, 850, 1., false),
        (1650, 920, 1.5, true),
    ] {
        let (mut app, key) = inspecting();
        app.views.overview = false;
        app.light = light;
        // A stationary playhead makes the two paints directly comparable.
        app.paused = true;
        app.dirty = true;
        let mut pixels = vec![0; (w * h * 4) as usize];
        app.paint(&mut pixels, w, h, scale);
        for n in 2..5 {
            let mut snap = inspect_frame(Instant::now() + Duration::from_secs(n), n);
            snap.processes.retain(|p| p.key == key);
            app.record_focused(&snap, Some(key));
            assert!(app.load_only());
            app.paint(&mut pixels, w, h, scale);
            let mut full = vec![0; pixels.len()];
            app.dirty = true;
            app.paint(&mut full, w, h, scale);
            let changed = full.iter().zip(&pixels).position(|(a, b)| a != b);
            assert_eq!(changed, None, "{w}x{h} at {scale}x, frame {n}");
        }
    }
}
