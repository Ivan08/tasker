use super::controls::app_for;
use super::*;
#[test]
fn management_requires_confirmation_at_both_sizes() {
    use crate::manager::{Action as Change, Entry, List, Scope};
    for (w, h) in [(740, 495), (1360, 850)] {
        let mut app = app_for(Page::Processes);
        app.dialog = Some(Dialog::Manager(List {
            scope: Scope::User,
            query: String::new(),
            entries: vec![Entry {
                id: "test.service".into(),
                name: "test.service".into(),
                detail: "Example".into(),
                status: "active".into(),
                actions: &[Change::Start, Change::Stop, Change::Restart, Change::Log],
            }],
        }));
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
