#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod remote;
mod session;
use session::{Options, Summary};
use std::{path::PathBuf, sync::Mutex};
use tauri::State;

#[derive(Default)]
struct Library(Mutex<(PathBuf, Vec<Summary>, Option<remote::Remote>)>);
struct Item(Summary, Option<remote::Remote>);
impl Item {
    fn read(&self) -> std::io::Result<session::Transcript> {
        match &self.1 {
            Some(remote) => remote.read(&self.0),
            None => session::read(&self.0.path),
        }
    }
}
impl Library {
    fn get(&self, index: usize) -> Result<Item, String> {
        let state = self.0.lock().unwrap();
        state
            .1
            .get(index)
            .cloned()
            .map(|s| Item(s, state.2.clone()))
            .ok_or_else(|| "会话已变化，请刷新".into())
    }
}

#[derive(serde::Serialize)]
struct Catalog {
    root: String,
    rows: Vec<Summary>,
    failed: usize,
}

async fn worker<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn scan(
    mode: String,
    remote: Option<remote::Remote>,
    state: State<'_, Library>,
) -> Result<Option<Catalog>, String> {
    let (last, active) = {
        let library = state.0.lock().unwrap();
        (library.0.clone(), library.2.clone())
    };
    let target = match mode.as_str() {
        "ssh" => Some(remote.ok_or("请选择 SSH 主机")?),
        "refresh" => active,
        _ => None,
    };
    if let Some(mut target) = target {
        let (target, (root, rows, failed)) = worker(move || {
            let data = target.scan()?;
            Ok((target, data))
        })
        .await?;
        *state.0.lock().unwrap() = (last, rows.clone(), Some(target));
        return Ok(Some(Catalog { root, rows, failed }));
    }
    let root = match mode.as_str() {
        "choose" => match rfd::AsyncFileDialog::new()
            .set_title("选择 .codex 或会话目录")
            .pick_folder()
            .await
        {
            Some(f) => f.path().to_owned(),
            None => return Ok(None),
        },
        "refresh" if !last.as_os_str().is_empty() => last,
        _ => std::env::var_os("CODEX_HOME")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| dirs::home_dir().map(|p| p.join(".codex")))
            .ok_or("找不到用户目录")?,
    };
    let dir = root.clone();
    let (rows, failed) = worker(move || session::scan(&dir)).await?;
    let catalog = Catalog {
        root: root.display().to_string(),
        rows: rows.clone(),
        failed,
    };
    *state.0.lock().unwrap() = (root, rows, None);
    Ok(Some(catalog))
}

#[tauri::command]
async fn preview(index: usize, state: State<'_, Library>) -> Result<session::Transcript, String> {
    let s = state.get(index)?;
    worker(move || s.read().map_err(|e| e.to_string())).await
}

#[derive(Default, serde::Serialize)]
struct Report {
    files: Vec<String>,
    errors: Vec<String>,
    skipped: usize,
}
#[tauri::command]
async fn export(
    indices: Vec<usize>,
    options: Options,
    state: State<'_, Library>,
) -> Result<Option<Report>, String> {
    let items = indices
        .into_iter()
        .map(|i| state.get(i))
        .collect::<Result<Vec<_>, _>>()?;
    let Some(folder) = rfd::AsyncFileDialog::new()
        .set_title("选择 Markdown 保存目录")
        .pick_folder()
        .await
    else {
        return Ok(None);
    };
    worker(move || {
        let mut report = Report::default();
        for item in items {
            let result = item.read().and_then(|t| {
                report.skipped += t.skipped;
                let md = t.markdown(&item.0, &options)?;
                session::save(folder.path(), &item.0.title, &md)
            });
            match result {
                Ok(p) => report.files.push(p.display().to_string()),
                Err(e) => report.errors.push(format!("{}：{e}", item.0.title)),
            }
        }
        Ok(Some(report))
    })
    .await
}

fn main() {
    tauri::Builder::default()
        .manage(Library::default())
        .invoke_handler(tauri::generate_handler![
            scan,
            preview,
            export,
            remote::ssh_hosts
        ])
        .run(tauri::generate_context!())
        .expect("无法启动 Codex 会话提取器");
}
