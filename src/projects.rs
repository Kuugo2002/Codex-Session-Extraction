use super::*;
use rusqlite::{Connection, OpenFlags};

#[derive(Clone, Serialize, serde::Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
}

#[derive(Default)]
struct Projects {
    by_id: HashMap<String, Project>,
    threads: HashMap<String, String>,
    roots: Vec<(String, String)>,
}

fn normalized(path: &str) -> String {
    let path = path.replace('\\', "/");
    let path = path
        .strip_prefix("//?/")
        .unwrap_or(&path)
        .trim_end_matches('/');
    if path.as_bytes().get(1) == Some(&b':') || path.starts_with("//") {
        path.to_lowercase()
    } else {
        path.to_owned()
    }
}

fn pairs(db: &Connection, sql: &str) -> Vec<(String, String)> {
    let Ok(mut stmt) = db.prepare(sql) else {
        return vec![];
    };
    let Ok(rows) = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))) else {
        return vec![];
    };
    rows.flatten().collect()
}

impl Projects {
    fn from_db(&mut self, db: &Connection) {
        for (id, name) in pairs(db, "SELECT id,name FROM projects WHERE trim(name) <> ''") {
            self.by_id.insert(id.clone(), Project { id, name });
        }
        self.threads.extend(pairs(
            db,
            "SELECT id,project_id FROM threads WHERE project_id IS NOT NULL",
        ));
        for (id, path) in pairs(db, "SELECT project_id,path FROM project_roots") {
            self.roots.push((normalized(&path), id));
        }
    }

    fn legacy(&mut self, home: &Path) {
        let Ok(file) = File::open(home.join(".codex-global-state.json")) else {
            return;
        };
        let Ok(data) = serde_json::from_reader::<_, Value>(BufReader::new(file)) else {
            return;
        };
        if let Some(projects) = data["local-projects"].as_object() {
            for (id, p) in projects {
                let name = field(p, "name").trim();
                if name.is_empty() {
                    continue;
                }
                self.by_id.insert(
                    id.clone(),
                    Project {
                        id: id.clone(),
                        name: name.into(),
                    },
                );
                if let Some(paths) = p["rootPaths"].as_array() {
                    for path in paths.iter().filter_map(Value::as_str) {
                        self.roots.push((normalized(path), id.clone()));
                    }
                }
            }
        }
        if let Some(assignments) = data["thread-project-assignments"].as_object() {
            for (thread, p) in assignments {
                self.threads
                    .insert(thread.clone(), field(p, "projectId").to_owned());
            }
        }
    }

    fn resolve(&self, s: &Summary) -> Option<Project> {
        for thread in [&s.id, &s.session_id] {
            if let Some(p) = self.threads.get(thread).and_then(|id| self.by_id.get(id)) {
                return Some(p.clone());
            }
        }
        let cwd = normalized(&s.cwd);
        let mut matches = self.roots.iter().filter(|(root, id)| {
            !root.is_empty()
                && self.by_id.contains_key(id)
                && cwd
                    .strip_prefix(root)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        });
        let (best, id) = matches.next()?;
        // Do not guess when several projects share the same root.
        if matches.any(|(root, other)| root == best && other != id) {
            return None;
        }
        self.by_id.get(id).cloned()
    }
}

pub fn assign(root: &Path, rows: &mut [Summary]) {
    let home = if root.ends_with("sessions") || root.ends_with("archived_sessions") {
        root.parent().unwrap_or(root)
    } else {
        root
    };
    let mut projects = Projects::default();
    let mut databases = vec![];
    if let Ok(files) = std::fs::read_dir(home) {
        for entry in files.flatten() {
            let name = entry.file_name();
            let Some(version) = name
                .to_str()
                .and_then(|n| n.strip_prefix("state_"))
                .and_then(|n| n.strip_suffix(".sqlite"))
                .and_then(|n| n.parse::<u32>().ok())
            else {
                continue;
            };
            databases.push((version, entry.path()));
        }
    }
    databases.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    for (_, path) in databases {
        if let Ok(db) = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        ) {
            let _ = db.busy_timeout(std::time::Duration::from_millis(250));
            projects.from_db(&db);
            if !projects.by_id.is_empty() {
                break;
            }
        }
    }
    if projects.by_id.is_empty() {
        projects.legacy(home)
    }
    projects
        .roots
        .sort_by_key(|(path, _)| std::cmp::Reverse(path.len()));
    for row in rows {
        row.project = projects.resolve(row);
    }
}
