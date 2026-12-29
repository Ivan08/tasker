use super::*;

fn hover_branch(app: &mut App, kind: MenuKind) -> Rect {
    let cmd = Cmd::Window(WindowOp::Menu(kind));
    let row = hit_rect(app, cmd.clone());
    app.motion(row.cx(), row.mid());
    overlay(app);
    assert_eq!(hit_rect(app, cmd), row);
    row
}

#[test]
fn process_submenus_switch_on_hover_and_keep_the_parent() {
    let mut app = app_for(Page::Processes);
    right_click(&mut app, Cmd::Task(TaskOp::Row(2)));
    let copy = hover_branch(&mut app, MenuKind::Copy);
    let pid = Cmd::Control(ControlOp::Copy(CopyKind::Pid));
    let target = hit_rect(&app, pid.clone());
    assert!(target.right() < copy.x);
    app.motion(copy.x - 3, copy.mid());
    overlay(&mut app);
    app.motion(target.cx(), target.mid());
    overlay(&mut app);
    assert_eq!(hit_rect(&app, pid.clone()), target);
    let priority = hover_branch(&mut app, MenuKind::Priority);
    assert!(!app.hits.iter().any(|hit| hit.cmd == pid));
    let normal = Cmd::Process(ProcessOp::Action(Request::Nice(0)));
    assert!(hit_rect(&app, normal.clone()).right() < priority.x);
    let pin = hit_rect(&app, Cmd::Table(TableOp::Pin));
    app.motion(pin.cx(), pin.mid());
    overlay(&mut app);
    assert!(!app.hits.iter().any(|hit| hit.cmd == normal));
    assert_eq!(hit_rect(&app, Cmd::Table(TableOp::Pin)), pin);
}

#[test]
fn options_submenus_support_hover_keyboard_and_escape() {
    let mut app = app_for(Page::Processes);
    click(&mut app, Cmd::Window(WindowOp::Menu(MenuKind::Options)));
    overlay(&mut app);
    let columns = hover_branch(&mut app, MenuKind::Columns);
    assert!(hit_rect(&app, Cmd::Task(TaskOp::Column(Column::Ram))).right() < columns.x);
    let view = hover_branch(&mut app, MenuKind::View);
    let list = Cmd::Task(TaskOp::View(View::List));
    assert!(hit_rect(&app, list.clone()).right() < view.x);
    press_key(&mut app, k::Escape);
    overlay(&mut app);
    assert!(!app.hits.iter().any(|hit| hit.cmd == list));
    press_key(&mut app, k::Return);
    press_key(&mut app, k::Down);
    press_key(&mut app, k::Down);
    press_key(&mut app, k::Return);
    assert_eq!(app.tasks.view, View::Apps);
    assert!(app.menu.is_none());
}

#[test]
fn submenu_fits_beside_parent_at_left_and_bottom_edges() {
    let mut app = app_for(Page::Processes);
    app.open_menu(MenuKind::Task, 0, 850);
    overlay(&mut app);
    let row = hover_branch(&mut app, MenuKind::Priority);
    let last = hit_rect(&app, Cmd::Process(ProcessOp::Action(Request::Nice(19))));
    assert!(last.x > row.right() && last.bottom() <= app.size.bottom());
    app.motion(1000, 10);
    app.press(1, Mods::default());
    assert!(app.menu.is_none());
}
