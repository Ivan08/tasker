//! User input is dispatched through App. Pending actions are inspected and
//! discarded here. No process signal or socket destruction is performed.
use super::*;

mod about;
mod submenus;

pub(super) fn app_for(page: Page) -> App {
    let mut app = App::new(page, 1000, false, 1.);
    app.accept(frame(page));
    paint(&mut app, 1360, 850, 1.);
    app
}

fn ctrl(app: &mut App, code: u32) {
    app.key(Key {
        sym: k::Control_L,
        ch: None,
        code,
        mods: Mods::from_mask(4),
    });
}

fn overlay(app: &mut App) {
    let mut pixels = vec![0; 1360 * 850 * 4];
    app.paint(&mut pixels, 1360, 850, 1.);
    assert!(
        app.hits
            .iter()
            .any(|h| h.cmd == Cmd::Dialog(DialogOp::Cancel))
    );
    assert!(
        !app.hits
            .iter()
            .any(|h| matches!(h.cmd, Cmd::Window(WindowOp::Page(_))))
    );
}

fn right_click(app: &mut App, cmd: Cmd) {
    let rect = app.hits.iter().find(|h| h.cmd == cmd).unwrap().rect;
    app.motion(rect.cx(), rect.mid());
    app.press(3, Mods::default());
    app.release();
    overlay(app);
}

fn copied(app: &mut App, kind: CopyKind) -> String {
    app.execute(Cmd::Control(ControlOp::Copy(kind)));
    let Some(WindowCmd::Copy(text)) = app.out.pop() else {
        panic!("no text copied for {kind:?}");
    };
    text
}

#[test]
fn interval_menu_keyboard_and_modal_focus() {
    let mut app = app_for(Page::Processes);
    click(&mut app, Cmd::Window(WindowOp::Menu(MenuKind::Interval)));
    overlay(&mut app);
    press_key(&mut app, k::Down);
    press_key(&mut app, k::Return);
    assert_eq!(app.interval, 500);
    assert!(app.menu.is_none() && app.refresh);

    paint(&mut app, 1360, 850, 1.);
    click(&mut app, Cmd::Window(WindowOp::Menu(MenuKind::Options)));
    overlay(&mut app);
    press_key(&mut app, k::Up);
    press_key(&mut app, k::Up);
    press_key(&mut app, k::Return);
    assert!(matches!(app.dialog, Some(Dialog::Info(InfoPage::Help))));
    overlay(&mut app);
    ctrl(&mut app, 4);
    assert_eq!(app.page, Page::Processes);
    press_key(&mut app, k::Escape);
    ctrl(&mut app, 4);
    assert_eq!(app.page, Page::Connections);
    ctrl(&mut app, 15);
    assert_eq!(app.page, Page::Services);
    ctrl(&mut app, 15);
    assert_eq!(app.page, Page::Processes);
    ctrl(&mut app, 5);
    assert_eq!(app.page, Page::Services);
}

#[test]
fn unicode_search_uses_character_boundaries_and_limits_paste() {
    let mut app = app_for(Page::Processes);
    ctrl(&mut app, 33);
    app.paste("я\n🦀\tт");
    assert_eq!(app.query(), "я🦀т");
    press_key(&mut app, k::Left);
    press_key(&mut app, k::BackSpace);
    assert_eq!(app.query(), "ят");
    press_key(&mut app, k::Home);
    press_key(&mut app, k::Delete);
    assert_eq!(app.query(), "т");
    press_key(&mut app, k::End);
    app.paste(&"é".repeat(300));
    assert_eq!(app.query().chars().count(), 256);
    ctrl(&mut app, 30);
    ctrl(&mut app, 45);
    assert!(app.query().is_empty());
    assert!(matches!(app.out.pop(), Some(WindowCmd::Copy(s)) if s.chars().count() == 256));
    ctrl(&mut app, 47);
    assert!(matches!(app.out.pop(), Some(WindowCmd::Paste)));
    app.paste("pid:3");
    press_key(&mut app, k::Return);
    assert_eq!(app.single_key().unwrap().pid, 3);
    press_key(&mut app, k::Escape);
    assert!(app.query().is_empty() && !app.searching);
    assert_eq!(copied(&mut app, CopyKind::Name), "Тестовый процесс 3");
    assert_eq!(copied(&mut app, CopyKind::Pid), "3");
}

#[test]
fn context_menus_pin_process_and_keep_the_name_column_visible() {
    let mut app = app_for(Page::Processes);
    right_click(&mut app, Cmd::Task(TaskOp::Row(2)));
    let key = app.single_key().unwrap();
    click(&mut app, Cmd::Table(TableOp::Pin));
    assert!(app.tasks.rows[0].pinned);
    assert_eq!(app.snap.processes[app.tasks.rows[0].index].key, key);
    paint(&mut app, 1360, 850, 1.);
    right_click(&mut app, Cmd::Task(TaskOp::Row(0)));
    click(&mut app, Cmd::Window(WindowOp::Menu(MenuKind::Copy)));
    overlay(&mut app);
    click(&mut app, Cmd::Control(ControlOp::Copy(CopyKind::Pid)));
    assert!(matches!(app.out.pop(), Some(WindowCmd::Copy(v)) if v == key.pid.to_string()));
    paint(&mut app, 1360, 850, 1.);
    right_click(&mut app, Cmd::Task(TaskOp::Sort(Column::Ram)));
    click(&mut app, Cmd::Task(TaskOp::Column(Column::Ram)));
    assert!(!app.tasks.columns.contains(&Column::Ram));
    assert_eq!(app.tasks.by, Column::Name);
    app.execute(Cmd::Task(TaskOp::Column(Column::Name)));
    assert!(app.tasks.columns.contains(&Column::Name));
    app.execute(Cmd::Task(TaskOp::Column(Column::Tcp)));
    assert!(app.plan(false).tcp);
    app.execute(Cmd::Task(TaskOp::Column(Column::Tcp)));
    assert!(!app.plan(false).tcp);
}

#[test]
fn actions_wait_for_confirmation_and_protect_pid_one() {
    let mut app = app_for(Page::Processes);
    app.jump(ProcessKey { pid: 1, start: 10 });
    press_key(&mut app, k::Delete);
    assert!(app.dialog.is_none() && app.pending.is_none());
    assert!(app.notice.as_ref().is_some_and(|n| n.error));
    let key = ProcessKey { pid: 4, start: 10 };
    app.jump(key);
    for req in [
        Request::Terminate,
        Request::Kill,
        Request::Stop,
        Request::Continue,
        Request::Tree,
        Request::Nice(5),
    ] {
        app.execute(Cmd::Process(ProcessOp::Action(req)));
        assert!(matches!(&app.dialog, Some(Dialog::Action{keys,..}) if keys == &[key]));
        overlay(&mut app);
        press_key(&mut app, k::Escape);
        assert!(app.dialog.is_none() && app.pending.is_none());
    }
    app.execute(Cmd::Process(ProcessOp::Action(Request::Nice(5))));
    overlay(&mut app);
    click(&mut app, Cmd::Dialog(DialogOp::Confirm));
    let Some((id, Work::Apply(Action::Nice(5), keys))) = app.pending.take() else {
        panic!("wrong queued action")
    };
    assert_eq!(keys, [key]);
    assert!(matches!(app.dialog,Some(Dialog::Waiting{id:token,..}) if token==id));
    app.completed(id, Outcome::Notice("done".into(), false));
    assert!(app.dialog.is_none() && app.refresh);
}

#[test]
fn cpu_affinity_rejects_empty_selection_and_keeps_sparse_cpu_ids() {
    let mut app = app_for(Page::Processes);
    app.snap.system.cores = [0, 5, 12]
        .map(|id| linux::Cpu {
            id,
            ..Default::default()
        })
        .to_vec();
    let key = app.snap.processes[3].key;
    app.dialog = Some(Dialog::Affinity {
        keys: vec![key],
        selected: [0].into(),
    });
    overlay(&mut app);
    click(&mut app, Cmd::Process(ProcessOp::AllCpus));
    click(&mut app, Cmd::Process(ProcessOp::AllCpus));
    click(&mut app, Cmd::Dialog(DialogOp::Confirm));
    assert!(app.pending.is_none() && app.notice.as_ref().is_some_and(|n| n.error));
    overlay(&mut app);
    click(&mut app, Cmd::Process(ProcessOp::CpuId(12)));
    click(&mut app, Cmd::Dialog(DialogOp::Confirm));
    assert!(
        matches!(app.pending.take(), Some((_, Work::Apply(Action::Affinity(ids), keys))) if ids == [12] && keys == [key])
    );
}

#[test]
fn late_disk_report_cannot_replace_a_new_request() {
    let mut app = app_for(Page::Performance);
    app.execute(Cmd::Dialog(DialogOp::Smart("nvme0n1".into())));
    let (a, _) = app.pending.take().unwrap();
    press_key(&mut app, k::Escape);
    app.execute(Cmd::Dialog(DialogOp::Smart("nvme1n1".into())));
    let (b, _) = app.pending.take().unwrap();
    app.completed(a, Outcome::Report("old".into(), vec!["old".into()]));
    assert!(matches!(app.dialog, Some(Dialog::Waiting { id, .. }) if id == b));
    overlay(&mut app);
    app.completed(
        b,
        Outcome::Report("SMART".into(), vec!["line 1".into(), "line 2".into()]),
    );
    overlay(&mut app);
    assert_eq!(copied(&mut app, CopyKind::Inspect), "line 1\nline 2");
    press_key(&mut app, k::Escape);
    assert!(copied(&mut app, CopyKind::System).contains("Ускоритель"));
}

#[test]
fn socket_menu_shows_the_owner_and_protects_listening_sockets() {
    use std::net::{TcpListener, TcpStream};
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let client = TcpStream::connect(addr).unwrap();
    let (_peer, _) = listener.accept().unwrap();
    let mut app = App::new(Page::Connections, 1000, false, 1.);
    let mut snap = linux::Sampler::default()
        .sample(Page::Connections, true)
        .unwrap();
    snap.connections.retain(|c| c.id.local == addr);
    let me = snap.by_pid(std::process::id()).unwrap().key;
    app.accept(snap);
    assert_listener_actions(&mut app, addr, me);
    app.execute(Cmd::Socket(SocketOp::State(StateFilter::Connected)));
    app.execute(Cmd::Socket(SocketOp::Connection(0)));
    assert_eq!(
        copied(&mut app, CopyKind::Remote),
        client.local_addr().unwrap().to_string()
    );
    app.execute(Cmd::Table(TableOp::Pin));
    assert!(app.net.pinned.contains(&app.net.selected.unwrap()));
    if app.net.selected(&app.snap).unwrap().can_disconnect() {
        press_key(&mut app, k::Delete);
        overlay(&mut app);
        assert!(matches!(app.dialog, Some(Dialog::Disconnect(_))));
        press_key(&mut app, k::Escape);
        assert!(app.pending.is_none());
    }
    press_key(&mut app, k::Return);
    assert_eq!(app.page, Page::Processes);
    assert_eq!(app.pending_jump, Some(me));
    app.execute(Cmd::Socket(SocketOp::JumpSockets(me)));
    assert_eq!(app.net.query, format!("pid:{}", me.pid));
    assert_eq!(app.net.protocol, ProtoFilter::All);
    assert_eq!(app.net.state, StateFilter::All);
}

fn assert_listener_actions(app: &mut App, addr: std::net::SocketAddr, me: ProcessKey) {
    app.execute(Cmd::Socket(SocketOp::SocketPath));
    app.execute(Cmd::Socket(SocketOp::Proto(ProtoFilter::Tcp4)));
    app.execute(Cmd::Socket(SocketOp::State(StateFilter::Listen)));
    assert_eq!(app.net.rows.len(), 1);
    paint(app, 1360, 850, 1.);
    right_click(app, Cmd::Socket(SocketOp::Connection(0)));
    assert!(
        app.hits
            .iter()
            .any(|h| h.cmd == Cmd::Dialog(DialogOp::JumpProcess(me)))
    );
    assert!(
        !app.hits
            .iter()
            .any(|h| h.cmd == Cmd::Dialog(DialogOp::Disconnect))
    );
    press_key(app, k::Escape);
    assert_eq!(copied(app, CopyKind::Local), addr.to_string());
    assert_eq!(copied(app, CopyKind::Pid), me.pid.to_string());
    assert_eq!(
        copied(app, CopyKind::Path),
        app.snap.process(me).unwrap().identity.path
    );
    assert!(copied(app, CopyKind::Rows).contains("LISTEN"));
    app.execute(Cmd::Dialog(DialogOp::Disconnect));
    assert!(app.dialog.is_none() && app.pending.is_none());
}
#[test]
fn device_pages_handle_missing_sensors_and_hot_unplug() {
    let snap = hotplug_devices();
    let mut app = App::new(Page::Performance, 500, true, 1.);
    app.accept(snap);
    for (q, target) in [
        ("ram", Device::Memory),
        ("ssd", Device::Disk("nvme0n1".into())),
        ("net", Device::Network("wlan0".into())),
        ("battery", Device::Battery("BAT0".into())),
    ] {
        app.execute(Cmd::Control(ControlOp::Search));
        app.paste(q);
        press_key(&mut app, k::Return);
        paint(&mut app, 1360, 850, 1.);
        assert_eq!(app.history.selected, target);
        assert_eq!(
            app.hits
                .iter()
                .any(|h| matches!(h.cmd, Cmd::Dialog(DialogOp::Smart(_)))),
            matches!(target, Device::Disk(_))
        );
        press_key(&mut app, k::Escape);
        paint(&mut app, 740, 495, 1.);
    }
    app.accept(frame(app.page));
    paint(&mut app, 1360, 850, 1.);
    assert_eq!(app.history.selected, Device::Cpu);
}

fn hotplug_devices() -> Snapshot {
    let mut snap = frame(Page::Performance);
    snap.system.disks.push(linux::Disk {
        name: "nvme0n1".into(),
        capacity: 1 << 40,
        physical: true,
        ..Default::default()
    });
    snap.system.net.push(linux::Nic {
        name: "wlan0".into(),
        up: true,
        wireless: true,
        addresses: vec!["192.0.2.1".into()],
        ..Default::default()
    });
    snap.system.batteries.push(linux::Battery {
        name: "BAT0".into(),
        model: "test".into(),
        status: "Discharging".into(),
        percent: 57,
        cycles: None,
        watts: Some(12.),
        health: Some(88.),
        wh: None,
        full_wh: None,
    });
    snap
}
#[test]
fn invalid_background_jobs_report_errors_without_changing_the_selection() {
    let mut app = app_for(Page::Processes);
    app.execute(Cmd::Task(TaskOp::Row(0)));
    let key = app.single_key();
    let invalid = ProcessKey {
        pid: u32::MAX,
        start: 0,
    };
    for task in [
        Work::Smart("unsupported".into()),
        Work::Apply(Action::Nice(5), vec![invalid]),
    ] {
        app.submit(task, "test");
        let (id, task) = app.pending.take().unwrap();
        app.completed(id, task.run());
        assert!(app.notice.as_ref().is_some_and(|n| n.error));
        assert!(app.dialog.is_none());
        assert_eq!(app.single_key(), key);
    }
    assert!(matches!(
        Work::Inspect(invalid).run(),
        Outcome::Inspect(Err(_))
    ));
}
