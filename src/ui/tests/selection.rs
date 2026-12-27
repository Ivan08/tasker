use super::*;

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
        try_select_all(&mut app);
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

fn try_select_all(app: &mut App) {
    app.key(Key {
        sym: k::a,
        ch: None,
        code: 30,
        mods: Mods {
            ctrl: true,
            ..Mods::default()
        },
    });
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

    let row = hit_rect(&app, Cmd::Task(TaskOp::Row(0)));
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
