use super::*;
use std::fs;

fn fixture() -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "codex-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&p).unwrap();
    p
}
const LOG: &str = r##"{"type":"session_meta","payload":{"id":"abc","cwd":"/work/demo"}}
{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>secret"}]}}
{"type":"event_msg","payload":{"type":"user_message","message":"你好"}}
{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"你好"}]}}
{"type":"response_item","payload":{"type":"message","role":"developer","content":"secret"}}
{"type":"event_msg","payload":{"type":"agent_message","message":"duplicate"}}
{"type":"response_item","payload":{"type":"message","role":"assistant","phase":"commentary","content":"正在检查"}}
{"type":"response_item","timestamp":"2026-01-01T00:00:00Z","payload":{"type":"message","role":"assistant","phase":"final_answer","content":[{"type":"output_text","text":"完成\n\n~~~rust\n    foo()\n~~~"}]}}
invalid
"##;
#[test]
fn compressed_archive_and_index() {
    let dir = fixture();
    let sub = dir.join("archived_sessions");
    fs::create_dir(&sub).unwrap();
    fs::write(
        dir.join("session_index.jsonl"),
        r#"{"id":"abc","thread_name":"中文标题"}"#,
    )
    .unwrap();
    fs::write(
        sub.join("test.jsonl.zst"),
        zstd::encode_all(LOG.as_bytes(), 1).unwrap(),
    )
    .unwrap();
    let (rows, failed) = scan(&dir).unwrap();
    assert_eq!((rows.len(), failed), (1, 0));
    let s = &rows[0];
    assert!(s.archived);
    assert_eq!(s.title, "中文标题");
    let t = read(&s.path).unwrap();
    assert_eq!(t.skipped, 1);
    let mut o = Options {
        progress: false,
        timestamps: false,
        metadata: false,
    };
    assert_eq!(
        t.markdown(s, &o).unwrap(),
        "# 中文标题\n\n## 用户\n\n你好\n\n## Codex\n\n完成\n\n~~~rust\n    foo()\n~~~\n\n"
    );
    o.progress = true;
    o.timestamps = true;
    o.metadata = true;
    let md = t.markdown(s, &o).unwrap();
    for value in ["正在检查", "2026-01-01", "/work/demo"] {
        assert!(md.contains(value))
    }
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn legacy_and_no_overwrite() {
    let dir = fixture();
    fs::write(
        dir.join("legacy.jsonl"),
        r#"{"type":"event_msg","payload":{"type":"user_message","message":"问题"}}
{"type":"event_msg","payload":{"type":"agent_message","message":"回答"}}"#,
    )
    .unwrap();
    let (rows, _) = scan(&dir).unwrap();
    assert_eq!(rows[0].title, "问题");
    let t = read(&rows[0].path).unwrap();
    assert_eq!(t.messages.len(), 2);
    assert_eq!(t.messages[1].text, "回答");
    let a = save(&dir, "a:/b?", "原文").unwrap();
    let b = save(&dir, "a:/b?", "新内容").unwrap();
    assert_ne!(a, b);
    assert_eq!(fs::read_to_string(a).unwrap(), "原文");
    assert_eq!(fs::read_to_string(b).unwrap(), "新内容");
    fs::remove_dir_all(dir).unwrap();
}
#[test]
#[ignore = "requires a local Codex directory"]
fn local_read_only() {
    let dir = PathBuf::from(std::env::var_os("CODEX_HOME").unwrap());
    let (rows, failed) = scan(&dir).unwrap();
    println!(
        "mapped={} unarchived_mapped={} renamed={}",
        rows.iter().filter(|s| s.project.is_some()).count(),
        rows.iter()
            .filter(|s| !s.archived && s.project.is_some())
            .count(),
        rows.iter()
            .filter(|s| s
                .project
                .as_ref()
                .is_some_and(|p| !s.cwd.ends_with(&p.name)))
            .count()
    );
    let mut empty = 0;
    let mut skipped = 0;
    let mut errors = 0;
    let mut messages = 0;
    for s in &rows {
        match read(&s.path) {
            Ok(t) => {
                skipped += t.skipped;
                messages += t.messages.len();
                empty += usize::from(t.messages.is_empty());
            }
            Err(_) => errors += 1,
        }
    }
    println!(
        "rows={} failed={failed} empty={empty} skipped={skipped} errors={errors} messages={messages}",
        rows.len()
    );
    assert!(messages > 0);
    assert_eq!(errors, 0);
}

#[test]
fn session_and_thread_ids() {
    let dir = fixture();
    for (name, meta) in [
        ("main", r#"{"id":"root"}"#),
        ("child", r#"{"id":"child","session_id":"root"}"#),
        ("legacy", r#"{"session_id":"root"}"#),
    ] {
        fs::write(
            dir.join(format!("{name}.jsonl")),
            format!(r#"{{"type":"session_meta","payload":{meta}}}"#),
        )
        .unwrap();
    }
    let (rows, failed) = scan(&dir).unwrap();
    assert_eq!((rows.len(), failed), (3, 0));
    assert!(rows.iter().all(|s| s.session_id == "root"));
    assert_eq!(rows.iter().filter(|s| s.id == "child").count(), 1);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn project_names_and_assignments() {
    let home = fixture();
    let dir = home.join("sessions");
    fs::create_dir(&dir).unwrap();
    let db = rusqlite::Connection::open(home.join("state_5.sqlite")).unwrap();
    db.execute_batch(
        "CREATE TABLE projects(id TEXT,name TEXT);
        CREATE TABLE project_roots(project_id TEXT,path TEXT);
        CREATE TABLE threads(id TEXT,project_id TEXT);
        INSERT INTO projects VALUES('a','工作区'),('b','对话');
        INSERT INTO project_roots VALUES('a','D:/work'),('b','D:/work/temp');
        INSERT INTO threads VALUES('explicit','a');",
    )
    .unwrap();
    drop(db);
    for (id, cwd) in [
        ("explicit", "D:/work/temp"),
        ("nested", r"d:\WORK\temp\sub"),
        ("other", "D:/work2"),
    ] {
        let data = serde_json::json!({"type":"session_meta","payload":{"id":id,"cwd":cwd}});
        fs::write(dir.join(format!("{id}.jsonl")), data.to_string()).unwrap();
    }
    let (rows, _) = scan(&dir).unwrap();
    let project = |id: &str| {
        rows.iter()
            .find(|s| s.id == id)
            .unwrap()
            .project
            .as_ref()
            .map(|p| p.name.as_str())
    };
    assert_eq!(project("explicit"), Some("工作区"));
    assert_eq!(project("nested"), Some("对话"));
    assert_eq!(project("other"), None);
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn legacy_project_name() {
    let home = fixture();
    fs::write(
        home.join(".codex-global-state.json"),
        r#"{"local-projects":{"p":{"name":"展示名称","rootPaths":["/work"]}}}"#,
    )
    .unwrap();
    fs::write(home.join("sample.jsonl"), LOG).unwrap();
    let (rows, _) = scan(&home).unwrap();
    assert_eq!(rows[0].project.as_ref().unwrap().name, "展示名称");
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn batch_export_keeps_original_markdown_and_reports_partial_failures() {
    use crate::library::Source;
    let dir = fixture();
    let output = dir.join("out");
    fs::create_dir(&output).unwrap();
    let log = LOG.replace(
        "完成",
        "完成 ![演示](https://example.org/demo.png) <b>原文</b>",
    );
    fs::write(dir.join("one.jsonl"), &log).unwrap();
    fs::write(dir.join("two.jsonl"), &log).unwrap();
    fs::write(
        dir.join("empty.jsonl"),
        r#"{"type":"session_meta","payload":{"id":"empty"}}"#,
    )
    .unwrap();
    let mut source = Source::Local(dir.clone());
    let (rows, failed) = source.scan().unwrap();
    assert_eq!(failed, 0);
    let report = source.export(
        &rows,
        &output,
        Options {
            timestamps: true,
            progress: true,
            metadata: true,
        },
    );
    assert_eq!(report.files.len(), 2);
    assert_ne!(report.files[0], report.files[1]);
    assert_eq!(report.errors.len(), 1);
    assert!(report.errors[0].contains("没有可导出的对话消息"));
    assert_eq!(report.skipped, 2);
    for path in report.files {
        let md = fs::read_to_string(path).unwrap();
        assert!(md.contains("![演示](https://example.org/demo.png) <b>原文</b>"));
        assert!(md.contains("正在检查") && md.contains("2026-01-01") && md.contains("/work/demo"));
    }
    fs::remove_dir_all(dir).unwrap();
}
