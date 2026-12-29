use super::*;
#[test]
fn round_trip() {
    let mut a = App::configured(true);
    a.restore("width=1000\nheight=-1\nzoom=NaN\ncolumns=Pid,Pid,Name,Tcp\nsort=Cpu\nlight=true\nnet_sort=Sent");
    let mut b = App::configured(true);
    b.restore(&a.settings());
    assert_eq!(b.initial_size(), (1000, START_HEIGHT));
    assert_eq!(b.tasks.columns, [Column::Name, Column::Pid, Column::Tcp]);
    assert_eq!(b.tasks.by, Column::Cpu);
    assert_eq!(b.net.by, SocketColumn::Sent);
    assert!(b.light && b.zoom == 1. && b.views.prefs.path.is_none());
}

#[test]
fn no_gpu_preserves_saved_columns_and_mini_layout() {
    let mut app = App::configured(true);
    app.restore("columns=Name");
    app.accept(crate::ui::state::empty_snapshot(Page::Processes));
    assert_eq!(app.tasks.columns, [Column::Name]);
    let mut mini = App::configured(true);
    mini.mini();
    mini.accept(crate::ui::state::empty_snapshot(Page::Performance));
    assert!(mini.tasks.columns.is_empty());
}
