#[path = "projects.rs"]
mod projects;
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::HashMap,
    fs::File,
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

#[derive(Serialize, serde::Deserialize, Clone)]
pub struct Summary {
    pub title: String,
    pub id: String,
    pub session_id: String,
    pub cwd: String,
    pub project: Option<projects::Project>,
    pub updated: u64,
    pub archived: bool,
    #[serde(skip)]
    pub path: PathBuf,
}

#[derive(Serialize)]
pub struct Message {
    role: &'static str,
    time: String,
    text: String,
    progress: bool,
}
#[derive(Default, Serialize)]
pub struct Transcript {
    messages: Vec<Message>,
    pub skipped: usize,
}

fn reader(path: &Path) -> io::Result<impl BufRead> {
    let file = File::open(path)?;
    let input: Box<dyn Read> = if path.extension().is_some_and(|x| x == "zst") {
        Box::new(zstd::Decoder::new(file)?)
    } else {
        Box::new(file)
    };
    Ok(BufReader::new(input))
}
fn field<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

fn is_context(text: &str) -> bool {
    let text = text.trim();
    [
        "<environment_context>",
        "<permissions instructions>",
        "# AGENTS.md instructions for ",
        "<turn_aborted>",
        "<subagent_notification>",
        "<external_codex_apps_",
        "<skill>",
    ]
    .iter()
    .any(|prefix| text.starts_with(prefix))
        || matches!(text, "<image>" | "</image>")
}

fn message(v: &Value) -> Option<Message> {
    let p = &v["payload"];
    let (role, text) = match (field(v, "type"), field(p, "type")) {
        ("response_item", "message") => {
            let role = match field(p, "role") {
                "user" => "user",
                "assistant" => "assistant",
                _ => return None,
            };
            let text = if let Some(s) = p["content"].as_str() {
                s.to_owned()
            } else {
                p["content"]
                    .as_array()?
                    .iter()
                    .filter_map(|item| match field(item, "type") {
                        "input_text" | "output_text" | "text" => item["text"].as_str(),
                        "input_image" | "output_image" => Some("〔图片〕"),
                        _ => None,
                    })
                    .filter(|part| role != "user" || !is_context(part))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            (role, text)
        }
        ("event_msg", "user_message") => ("user", field(p, "message").to_owned()),
        ("event_msg", "agent_message") => ("assistant", field(p, "message").to_owned()),
        _ => return None,
    };
    let s = text.trim();
    if s.is_empty() || (role == "user" && is_context(s)) {
        return None;
    }
    Some(Message {
        role,
        time: field(v, "timestamp").to_owned(),
        text,
        progress: field(p, "phase") == "commentary",
    })
}

fn summarize(path: &Path, names: &HashMap<String, String>) -> io::Result<Summary> {
    let mut id = String::new();
    let mut session_id = String::new();
    let mut cwd = String::new();
    let mut title = String::new();
    for line in reader(path)?.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line?.trim_start_matches('\u{feff}')) else {
            continue;
        };
        if v["type"] == "session_meta" {
            let p = &v["payload"];
            id = field(p, "id").to_owned();
            session_id = field(p, "session_id").to_owned();
            if id.is_empty() {
                id.clone_from(&session_id);
            } else if session_id.is_empty() {
                session_id.clone_from(&id);
            }
            cwd = field(p, "cwd").to_owned();
            if let Some(name) = names.get(&id) {
                title = name.clone();
                break;
            }
        }
        if let Some(m) = message(&v) {
            if m.role == "user" {
                title = m
                    .text
                    .trim()
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .take(90)
                    .collect();
                break;
            }
        }
    }
    if title.is_empty() && id.is_empty() {
        return Err(io::Error::other("未识别到 Codex 会话"));
    }
    if title.is_empty() {
        title = "未命名会话".into()
    }
    Ok(Summary {
        title: title.split_whitespace().collect::<Vec<_>>().join(" "),
        id,
        session_id,
        cwd,
        project: None,
        updated: path
            .metadata()?
            .modified()?
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
        archived: path
            .components()
            .any(|c| c.as_os_str() == "archived_sessions"),
        path: path.into(),
    })
}

pub fn scan(root: &Path) -> Result<(Vec<Summary>, usize), String> {
    if !root.is_dir() {
        return Err(format!("找不到目录 {}", root.display()));
    }
    let mut names = HashMap::new();
    let index = if root.join("session_index.jsonl").exists() {
        root.join("session_index.jsonl")
    } else {
        root.parent().unwrap_or(root).join("session_index.jsonl")
    };
    if let Ok(r) = reader(&index) {
        for line in r.lines().map_while(Result::ok) {
            if let Ok(v) = serde_json::from_str::<Value>(&line) {
                let title = field(&v, "thread_name").trim();
                if !title.is_empty() {
                    names.insert(field(&v, "id").to_owned(), title.to_owned());
                }
            }
        }
    }
    let mut roots: Vec<_> = ["sessions", "archived_sessions"]
        .iter()
        .map(|n| root.join(n))
        .filter(|p| p.is_dir())
        .collect();
    if roots.is_empty() {
        roots.push(root.to_owned())
    }
    let mut rows = vec![];
    let mut failed = 0;
    for dir in roots {
        for entry in walkdir::WalkDir::new(dir) {
            let Ok(e) = entry else {
                failed += 1;
                continue;
            };
            let name = e.file_name().to_string_lossy();
            if !e.file_type().is_file()
                || name == "session_index.jsonl"
                || !(name.ends_with(".jsonl") || name.ends_with(".jsonl.zst"))
            {
                continue;
            }
            match summarize(e.path(), &names) {
                Ok(s) => rows.push(s),
                Err(_) => failed += 1,
            }
        }
    }
    projects::assign(root, &mut rows);
    rows.sort_by_key(|s| std::cmp::Reverse(s.updated));
    Ok((rows, failed))
}

pub fn read(path: &Path) -> io::Result<Transcript> {
    parse(reader(path)?)
}

pub fn parse(input: impl BufRead) -> io::Result<Transcript> {
    let mut result = Transcript::default();
    let mut events = vec![];
    let mut has_user = false;
    let mut has_assistant = false;
    for line in input.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line?.trim_start_matches('\u{feff}')) else {
            result.skipped += 1;
            continue;
        };
        if let Some(m) = message(&v) {
            if v["type"] == "response_item" {
                has_user |= m.role == "user";
                has_assistant |= m.role == "assistant";
                result.messages.push(m);
            } else {
                events.push((result.messages.len(), m))
            }
        }
    }
    // Older logs can contain both event and response representations of one turn.
    for (pos, m) in events.into_iter().rev() {
        if (m.role == "user" && !has_user) || (m.role == "assistant" && !has_assistant) {
            result.messages.insert(pos, m)
        }
    }
    Ok(result)
}

#[derive(serde::Deserialize)]
pub struct Options {
    pub progress: bool,
    pub timestamps: bool,
    pub metadata: bool,
}
impl Transcript {
    pub fn markdown(&self, s: &Summary, o: &Options) -> io::Result<String> {
        if !self.messages.iter().any(|m| o.progress || !m.progress) {
            return Err(io::Error::other("没有可导出的对话消息"));
        }
        let mut out = format!("# {}\n\n", s.title);
        if o.metadata {
            out.push_str(&format!("- 会话 ID：{}\n- 工作目录：{}\n\n", s.id, s.cwd));
        }
        for m in &self.messages {
            if m.progress && !o.progress {
                continue;
            }
            out.push_str(if m.role == "user" {
                "## 用户"
            } else if m.progress {
                "## Codex · 过程"
            } else {
                "## Codex"
            });
            if o.timestamps && !m.time.is_empty() {
                out.push_str(&format!(" · {}", m.time))
            }
            out.push_str("\n\n");
            out.push_str(&m.text);
            out.push_str("\n\n");
        }
        Ok(out)
    }
}

pub fn save(dir: &Path, title: &str, md: &str) -> io::Result<PathBuf> {
    let name: String = title
        .chars()
        .take(64)
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let base = format!("Codex - {}", name.trim_matches([' ', '.']));
    for i in 1..=10000 {
        let path = dir.join(if i == 1 {
            format!("{base}.md")
        } else {
            format!("{base} ({i}).md")
        });
        match File::create_new(&path) {
            Ok(mut f) => {
                if let Err(err) = f.write_all(md.as_bytes()).and_then(|_| f.sync_all()) {
                    drop(f);
                    let _ = std::fs::remove_file(&path);
                    return Err(err);
                }
                return Ok(path);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("同名文件过多"))
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
