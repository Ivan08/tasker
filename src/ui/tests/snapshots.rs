use super::*;

#[test]
fn process_charts_seed_measured_values_and_never_reuse_a_pid() {
    let mut app = App::new(Page::Processes, 1000, false, 1.);
    app.views.details = false;
    seed_task(&mut app);
    let key = app.snap.by_pid(3).unwrap().key;
    let idx = app.tasks.row_for(key, &app.snap.processes).unwrap();
    paint(&mut app, 1360, 850, 1.);
    click(&mut app, Cmd::Task(TaskOp::Row(idx)));
    assert!(app.views.details && app.want_gpu());
    assert_eq!(app.plan(false).selected, Some(key));
    assert!(!app.plan(false).tcp);
    use Series::*;
    assert_task_series(&app.history);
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

fn seed_task(app: &mut App) {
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
}
fn assert_task_series(history: &History) {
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
        let line = history.line(series).unwrap();
        assert_eq!(line.len(), 9);
        assert_eq!(line.back().unwrap().value, value);
    }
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
    app.completed(old_id, result("wrong"));
    assert!(
        matches!(&app.dialog,Some(Dialog::Inspect(d)) if d.data.is_none() && d.loading==Some(id))
    );
    app.completed(id, result("module"));
    check_tabs(&mut app);
    press_key(&mut app, k::F5);
    let (id, _) = app.pending.take().unwrap();
    app.execute(Cmd::Dialog(DialogOp::InspectTab(ProcessTab::Load)));
    app.completed(id, result("new"));
    assert!(matches!(&app.dialog,Some(Dialog::Inspect(d)) if d.tab==ProcessTab::Load));
    press_key(&mut app, k::Left);
    assert!(matches!(&app.dialog,Some(Dialog::Inspect(d)) if d.copy_text()=="new"));
}

fn result(text: &str) -> Outcome {
    Outcome::Inspect(Ok(Box::new(Inspect {
        command: "cmd".into(),
        cwd: "/".into(),
        status: vec![],
        threads: vec!["thread".into()],
        files: vec!["file".into()],
        modules: vec![text.to_string()],
    })))
}
fn check_tabs(app: &mut App) {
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
}
