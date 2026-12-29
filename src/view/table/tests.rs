use super::*;

use crate::linux::Identity;
fn task(pid: u32, parent: u32, name: &str, rss: u64) -> Process {
    Process {
        key: ProcessKey {
            pid,
            start: pid as u64,
        },
        parent,
        identity: Arc::new(Identity {
            name: name.into(),
            uid: current_uid(),
            ..Identity::default()
        }),
        usage: Resources {
            rss,
            ..Default::default()
        },
        ..Process::default()
    }
}
#[test]
fn tree_keeps_ancestors_and_expansion() {
    let tasks = [
        task(1, 0, "init", 12),
        task(2, 1, "child", 16),
        task(3, 2, "bird", 10),
        task(4, 1, "fox", 20),
    ];
    let mut table = TaskTable {
        view: View::Tree,
        ..Default::default()
    };
    table.rebuild(&tasks);
    assert_eq!(table.rows.len(), 1);
    table.toggle(Group::Branch(tasks[0].key));
    table.rebuild(&tasks);
    assert_eq!(table.rows[1].index, 3);
    table.query = "BIRD".into();
    table.rebuild(&tasks);
    assert_eq!(
        table.rows.iter().map(|r| r.depth).collect::<Vec<_>>(),
        [0, 1, 2]
    );
    table.query.clear();
    table.rebuild(&tasks);
    assert_eq!(table.rows.len(), 3);
}
#[test]
fn groups_sum_sort_and_selection_follow_identity() {
    let mut tasks = [
        task(1, 0, "cat", 12),
        task(2, 1, "child", 20),
        task(3, 2, "cat", 10),
    ];
    let mut table = TaskTable {
        view: View::Apps,
        ..Default::default()
    };
    table.rebuild(&tasks);
    assert_eq!(table.rows[0].usage.rss, 22);
    table.select(0, &tasks, false, false);
    assert_eq!(table.selected.len(), 2);
    table.select(1, &tasks, true, false);
    assert_eq!(table.selected.len(), 3);
    tasks[0].key.start = 542;
    table.query = "1 | 2".into();
    table.rebuild(&tasks);
    assert_eq!(table.selected, HashSet::from([tasks[1].key]));
}

#[test]
fn gpu_rank_pin_and_reused_pid() {
    let mut tasks = [
        task(7, 0, "fox", 12),
        task(50, 0, "owl", 18),
        task(70, 0, "cat", 4),
    ];
    tasks[0].usage.gpu_memory = Some(42);
    tasks[2].usage.gpu_memory = Some(128);
    let mut table = TaskTable::default();
    table.sort(Column::GpuMemory);
    table.rebuild(&tasks);
    let order = |t: &TaskTable| t.rows.iter().map(|r| r.index).collect::<Vec<_>>();
    assert_eq!(order(&table), [2, 0, 1]);
    table.select(1, &tasks, false, false);
    table.toggle_pin();
    table.rebuild(&tasks);
    assert_eq!(order(&table), [0, 2, 1]);
    tasks[0].key.start += 1;
    table.rebuild(&tasks);
    assert_eq!(order(&table), [2, 0, 1]);
    assert!(table.selected.is_empty() && table.pinned.is_empty());
}
#[test]
fn mouse_freeze_survives_new_indices_and_tracks_shift_anchor() {
    let old = [task(4, 0, "a", 9), task(6, 0, "b", 6), task(8, 0, "c", 2)];
    let tasks = [
        task(1, 0, "new", 22),
        task(4, 0, "a", 7),
        task(8, 0, "c", 10),
    ];
    let mut table = TaskTable::default();
    table.rebuild(&old);
    table.update(&tasks, Some(&old));
    assert_eq!(
        table.rows.iter().map(|r| r.index).collect::<Vec<_>>(),
        [1, 2, 0]
    );
    table.select(0, &tasks, false, false);
    table.select(2, &tasks, false, true);
    assert_eq!(table.selected.len(), 3);
    assert_eq!(table.focused(&tasks), Some(2));
    table.select(1, &tasks, false, true);
    assert_eq!(table.selected, HashSet::from([tasks[1].key, tasks[2].key]));
    assert_eq!(table.anchor, Some(tasks[1].key));
    table.rebuild(&tasks);
    assert_eq!(table.rows[0].index, 0);
}

#[test]
fn users_sum_resources_and_allow_singletons_to_expand() {
    let mut tasks = [
        task(7, 0, "zed", 12),
        task(8, 0, "fox", 20),
        task(9, 0, "cat", 31),
    ];
    for (i, p) in tasks.iter_mut().enumerate() {
        let id = Arc::make_mut(&mut p.identity);
        id.uid = if i == 2 { 1001 } else { 1000 };
        id.user = if i == 2 { "bob" } else { "alice" }.into();
    }
    let mut table = TaskTable {
        view: View::Users,
        ..Default::default()
    };
    table.sort(Column::Name);
    table.rebuild(&tasks);
    assert_eq!(table.rows.len(), 2);
    assert_eq!(table.rows[0].name(&tasks), "alice");
    assert_eq!(table.rows[0].usage.rss, 32);
    assert!(table.rows[1].user_group());
    table.toggle(Group::User(1001));
    table.rebuild(&tasks);
    assert_eq!(table.rows.len(), 3);
    assert_eq!(table.rows[2].name(&tasks), "cat");
    table.select(0, &tasks, false, false);
    assert_eq!(table.selected.len(), 2);
    table.query = "pid:8".into();
    table.rebuild(&tasks);
    assert_eq!(table.rows[0].usage.rss, 20);
    assert_eq!(table.rows[1].name(&tasks), "fox");
}

#[test]
fn process_conditions_combine_and_keep_literal_search() {
    let mut p = task(42, 1, "two words", 1 << 30);
    Arc::make_mut(&mut p.identity).user = "root".into();
    p.state.0 = b'Z';
    p.usage.cpu = 50.1;
    for q in [
        "cpu:>50 ram:>=1G user:ROOT state:zombie",
        "pid:22 | state:z",
        "two words",
        "ram:=1024MiB",
        "cpu:<=50.1%",
    ] {
        assert!(task_matches(&p, &terms(q)), "{q}");
    }
    for q in [
        "cpu:>nan",
        "ram:>1G",
        "ram:>1X",
        "user:roo",
        "state:sleeping",
        "pid:42 cpu:<10",
    ] {
        assert!(!task_matches(&p, &terms(q)), "{q}");
    }
}
