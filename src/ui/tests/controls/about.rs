use super::*;
use crate::ui::about::{Op, Site, VERSION};

#[test]
fn about_dialog_shows_the_links_and_copies_them() {
    for page in [
        Page::Processes,
        Page::Performance,
        Page::Services,
        Page::Connections,
    ] {
        let mut app = app_for(page);
        click(&mut app, Cmd::Window(WindowOp::Menu(MenuKind::Options)));
        overlay(&mut app);
        click(
            &mut app,
            Cmd::Window(WindowOp::Extra(ExtraOp::About(Op::Show))),
        );
        assert!(matches!(app.dialog, Some(Dialog::Info(InfoPage::About))));
        overlay(&mut app);
        for site in Site::ALL {
            let row = hit_rect(
                &app,
                Cmd::Window(WindowOp::Extra(ExtraOp::About(Op::Open(site)))),
            );
            assert!(row.bottom() < hit_rect_last(&app, Cmd::Dialog(DialogOp::Cancel)).y);
        }
        assert_eq!(
            copied(&mut app, CopyKind::Inspect),
            format!(
                "Tasker {}\nhttps://github.com/Ivan08/tasker\nhttps://veresk.site",
                VERSION
            )
        );
        press_key(&mut app, k::Escape);
        assert!(app.dialog.is_none());
    }
}

fn hit_rect_last(app: &App, cmd: Cmd) -> Rect {
    app.hits.iter().rfind(|h| h.cmd == cmd).unwrap().rect
}
