use super::*;

fn row(id: &str, session: &str, title: &str, archived: bool) -> Summary {
    serde_json::from_value(serde_json::json!({
        "id": id, "session_id": session, "title": title, "cwd": "/project",
        "archived": archived, "updated": 1
    }))
    .unwrap()
}

fn sample() -> Browser {
    Browser::new(
        vec![
            row("child", "a", "sub", true),
            row("a", "a", "main", false),
            row("b", "b", "main", false),
            row("", "", "main", false),
            row("", "", "main", false),
        ],
        Grouping::Session,
    )
}

#[test]
fn session_main_title_and_selection_across_filters() {
    let mut b = sample();
    assert_eq!(b.rebuild("", None), Some(0));
    assert_eq!(b.groups.len(), 4);
    assert_eq!(b.groups[0].title, "main");
    assert_eq!(b.groups[0].indices, [0, 1]);
    b.check(Some(0), true);
    b.filter = Filter::Active;
    assert_eq!(b.rebuild(" MAIN ", Some(0)), Some(1));
    assert_eq!(b.filtered, [1, 2, 3, 4]);
    assert_eq!(b.count_checked(&b.filtered), 1);
    b.check(None, false);
    assert_eq!(b.export_items(Some(1))[0].id, "child");
    b.filter = Filter::Archived;
    b.rebuild("", None);
    assert_eq!(b.filtered, [0]);
    b.check(None, false);
    assert_eq!(b.export_items(Some(1))[0].id, "a");
    assert!(b.export_items(None).is_empty());
}

#[test]
fn project_paths_versions_and_flat_view() {
    let mut b = sample();
    b.grouping = Grouping::Project;
    b.rows[0].cwd = "E:/项目/Codex".into();
    b.rows[1].cwd = r"\\?\E:\课程\工程伦理\".into();
    b.rows[2].cwd = "E:/课程/工程伦理".into();
    b.rows[2].id = "a".into();
    b.rebuild("", None);
    assert_eq!(
        b.groups.iter().map(|g| &g.title).collect::<Vec<_>>(),
        ["Codex", "工程伦理", "project"]
    );
    assert_eq!(b.filtered, [0, 1, 3, 4]);
    assert_eq!(b.versions[&1], [1, 2]);
    assert_eq!(b.entries.len(), 7);
    b.toggle_all();
    assert_eq!(b.entries.len(), 3);
    b.toggle(1);
    assert_eq!(b.entries.len(), 4);
    b.check(Some(1), true);
    b.choose_version(1, 2);
    assert_eq!(b.entries.len(), 4);
    assert_eq!(b.filtered, [0, 2, 3, 4]);
    assert_eq!(b.versions[&2], [1, 2]);
    assert_eq!(b.groups[1].indices, [2]);
    assert_eq!(b.rebuild("课程", Some(2)), Some(2));
    assert_eq!(b.filtered, [2]);
    assert_eq!(b.checked, BTreeSet::from([2]));
    assert_eq!(b.export_items(None)[0].cwd, "E:/课程/工程伦理");
    b.grouping = Grouping::Flat;
    b.rebuild("工程伦理", None);
    b.check(None, true);
    assert_eq!(b.entries.len(), 2);
    assert_eq!(b.checked, BTreeSet::from([1, 2]));
}

#[test]
fn project_identity_and_missing_ids() {
    let mut b = sample();
    for (i, id) in [(0, "first"), (3, "first"), (4, "second")] {
        b.rows[i].project = Some(
            serde_json::from_value(serde_json::json!({
                "id": id, "name": "自定义名称"
            }))
            .unwrap(),
        );
    }
    b.grouping = Grouping::Project;
    b.rebuild("自定义", None);
    assert_eq!(b.groups.len(), 2);
    assert_eq!(b.groups[0].title, "自定义名称");
    assert_eq!(b.filtered, [0, 3, 4]);
    b.check(Some(0), true);
    assert_eq!(b.checked, BTreeSet::from([0, 3]));
    assert_eq!(b.rebuild("no match", Some(3)), None);
    assert_eq!(b.export_items(None).len(), 2);
}
