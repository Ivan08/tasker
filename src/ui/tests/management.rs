use super::controls::app_for;
use super::*;
#[test]
fn management_requires_confirmation_at_both_sizes() {
    use crate::manager::{Action as Change, Entry, List, Scope};
    for (w, h) in [(740, 495), (1360, 850)] {
        let mut app = app_for(Page::Services);
        app.switch_scope(Scope::User);
        app.show_services(List {
            scope: Scope::User,
            entries: vec![Entry {
                id: "test.service".into(),
                name: "test.service".into(),
                detail: "Example".into(),
                status: crate::manager::Status::Service {
                    active: "active".into(),
                    sub: "running".into(),
                },
                executable: "/opt/app".into(),
                actions: &[Change::Start, Change::Stop, Change::Restart, Change::Log],
            }],
        });
        let mut pixels = vec![0; (w * h * 4) as usize];
        app.paint(&mut pixels, w, h, 1.);
        click(
            &mut app,
            Cmd::Window(WindowOp::Extra(ExtraOp::ManageAction(
                Change::Stop,
                "test.service".into(),
            ))),
        );
        assert!(app.pending.is_none() && matches!(app.dialog, Some(Dialog::Change(_))));
        app.paint(&mut pixels, w, h, 1.);
        click(&mut app, Cmd::Dialog(DialogOp::Confirm));
        let (_, Work::Manager(job)) = app.pending.take().unwrap() else {
            panic!()
        };
        assert_eq!(job.scope, Scope::User);
        assert_eq!(job.change, Some((Change::Stop, "test.service".into())));
    }
}
#[test]
fn mini_only_has_drag_and_close() {
    let mut app = app_for(Page::Performance);
    app.mini();
    assert!(app.plan(false).gpu);
    app.paint(&mut vec![0; 410 * 68 * 4], 410, 68, 1.);
    assert_eq!(app.hits.len(), 2);
    click(&mut app, Cmd::Window(WindowOp::Drag));
    assert!(app.out.is_empty());
    click(&mut app, Cmd::Window(WindowOp::Close));
    assert!(matches!(app.out.last(), Some(WindowCmd::Close)));
}

fn extra(op: ExtraOp) -> Cmd {
    Cmd::Window(WindowOp::Extra(op))
}

#[test]
fn settings_stay_open_for_multiple_choices() {
    let mut app = app_for(Page::Processes);
    let mut buffer = vec![0; 740 * 495 * 4];
    app.paint(&mut buffer, 740, 495, 1.);
    click(&mut app, extra(ExtraOp::Settings));
    for cmd in [
        extra(ExtraOp::Palette(2)),
        Cmd::Window(WindowOp::Light),
        extra(ExtraOp::Language(tasker::lang::english())),
        Cmd::Control(ControlOp::Interval(2000)),
    ] {
        app.paint(&mut buffer, 740, 495, 1.);
        click(&mut app, cmd);
        assert!(matches!(app.dialog, Some(Dialog::Settings)));
    }
    assert!(app.light);
    assert_eq!(app.views.prefs.palette, 2);
    assert_eq!(app.interval, 2000);
    press_key(&mut app, k::Escape);
    assert!(app.dialog.is_none());
}
#[test]
fn switching_services_ignores_late_results() {
    use crate::manager::{List, Scope};
    let mut app = app_for(Page::Processes);
    click(&mut app, Cmd::Window(WindowOp::Page(Page::Services)));
    app.tick(Instant::now());
    let (old, _) = app.pending.take().unwrap();
    paint(&mut app, 740, 495, 1.);
    click(&mut app, extra(ExtraOp::Manage(Scope::System)));
    app.tick(Instant::now());
    let (current, _) = app.pending.take().unwrap();
    app.completed(old, Outcome::Report("old".into(), vec!["old".into()]));
    assert_eq!(app.views.services.loading, Some(current));
    app.completed(
        current,
        Outcome::Manager(List {
            scope: Scope::System,
            entries: vec![],
        }),
    );
    assert!(app.dialog.is_none() && app.views.services.loading.is_none());
    paint(&mut app, 740, 495, 1.);
    click(&mut app, extra(ExtraOp::Manage(Scope::User)));
    assert_eq!(app.views.services.scope, Scope::User);
    assert!(app.views.services.reload);
}

#[test]
fn service_filter_and_path_search_work_together() {
    use crate::manager::Scope;
    use crate::ui::management::Filter;
    let mut app = startup_fixture();
    app.execute(Cmd::Control(ControlOp::Search));
    app.paste("/OPT");
    paint(&mut app, 740, 495, 1.);
    click(
        &mut app,
        Cmd::Window(WindowOp::Menu(MenuKind::ServiceFilter)),
    );
    let mut pixels = vec![0; 740 * 495 * 4];
    app.paint(&mut pixels, 740, 495, 1.);
    click(&mut app, extra(ExtraOp::Filter(Filter::Disabled)));
    for (w, h) in [(740, 495), (1360, 850)] {
        paint(&mut app, w, h, 1.);
        assert_eq!(
            app.hits
                .iter()
                .filter(|hit| matches!(
                    hit.cmd,
                    Cmd::Window(WindowOp::Extra(ExtraOp::CopyExecutable(_)))
                ))
                .count(),
            1
        );
        click(&mut app, extra(ExtraOp::CopyExecutable("/opt/demo".into())));
        assert!(matches!(app.out.pop(),Some(WindowCmd::Copy(path)) if path=="/opt/demo"));
    }
    app.switch_scope(Scope::System);
    assert_eq!(app.views.services.filter, Filter::All);
}

fn startup_fixture() -> App {
    use crate::manager::{Entry, List, Scope, Status};
    let mut app = app_for(Page::Services);
    let entries = ["/bin/demo", "/opt/demo", "/opt/tool"]
        .into_iter()
        .enumerate()
        .map(|(i, path)| Entry {
            id: format!("{i}.desktop"),
            name: format!("Item {i}"),
            detail: String::new(),
            status: Status::Startup { disabled: i != 2 },
            executable: path.into(),
            actions: &[],
        })
        .collect();
    app.show_services(List {
        scope: Scope::Startup,
        entries,
    });
    app
}
