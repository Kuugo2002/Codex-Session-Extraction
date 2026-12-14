use crate::session::{self, Summary, Transcript};
use serde::Deserialize;
use std::{
    io::{self, BufReader, Write},
    process::{Command, Stdio},
};

#[derive(Clone, Deserialize)]
pub struct Remote {
    host: String,
    directory: String,
}

fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && !host.starts_with('-')
        && host.len() <= 255
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-@".contains(&b))
}

fn aliases(config: &str) -> Vec<String> {
    let mut hosts = Vec::new();
    for line in config.lines() {
        let mut fields = line
            .split('#')
            .next()
            .unwrap()
            .split(|c: char| c.is_whitespace() || c == '=')
            .filter(|s| !s.is_empty());
        if fields
            .next()
            .is_some_and(|k| k.eq_ignore_ascii_case("host"))
        {
            for name in fields
                .map(|s| s.trim_matches('"'))
                .filter(|s| valid_host(s))
            {
                hosts.push(name.to_owned());
            }
        }
    }
    hosts.sort();
    hosts.dedup();
    hosts
}

#[tauri::command]
pub fn ssh_hosts() -> Vec<String> {
    dirs::home_dir()
        .and_then(|dir| std::fs::read_to_string(dir.join(".ssh/config")).ok())
        .map(|s| aliases(&s))
        .unwrap_or_default()
}

#[derive(Deserialize)]
struct Entry {
    file: String,
    #[serde(flatten)]
    summary: Summary,
}

#[derive(Deserialize)]
struct Listing {
    home: String,
    rows: Vec<Entry>,
    failed: usize,
}

impl Remote {
    fn request(&self, file: &str) -> io::Result<Vec<u8>> {
        if !valid_host(&self.host) {
            return Err(io::Error::other("请输入 SSH 主机别名或 user@host"));
        }
        let mut cmd = Command::new("ssh");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        cmd.args([
            "-T",
            "-oBatchMode=yes",
            "-oStrictHostKeyChecking=yes",
            "-oClearAllForwardings=yes",
            "-oForwardAgent=no",
            "-oConnectTimeout=10",
            "-oServerAliveInterval=15",
            "-oServerAliveCountMax=2",
            "--",
            &self.host,
            "python3 -",
        ]);
        self.execute(cmd, file)
    }

    fn execute(&self, mut cmd: Command, file: &str) -> io::Result<Vec<u8>> {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| io::Error::other(format!("无法启动系统 SSH：{e}")))?;
        // Pass paths as data on stdin, outside both shell and Python source.
        let input = format!(
            "import json\nrequest = json.loads(bytes({:?}))\n{}",
            serde_json::to_vec(&[self.directory.as_str(), file])?,
            include_str!("remote.py")
        );
        let sent = child.stdin.take().unwrap().write_all(input.as_bytes());
        let output = child.wait_with_output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "SSH {}：{}",
                self.host,
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        sent?;
        Ok(output.stdout)
    }

    pub fn scan(&mut self) -> Result<(String, Vec<Summary>, usize), String> {
        let data = self.request("").map_err(|e| e.to_string())?;
        let result: Listing =
            serde_json::from_slice(&data).map_err(|e| format!("远程目录响应无效：{e}"))?;
        self.directory = result.home;
        let rows = result
            .rows
            .into_iter()
            .map(|mut entry| {
                entry.summary.path = entry.file.into();
                entry.summary
            })
            .collect();
        Ok((
            format!("SSH · {} · {}", self.host, self.directory),
            rows,
            result.failed,
        ))
    }

    pub fn read(&self, item: &Summary) -> io::Result<Transcript> {
        let file = item
            .path
            .to_str()
            .ok_or_else(|| io::Error::other("无效日志路径"))?;
        let data = self.request(file)?;
        if file.ends_with(".zst") {
            session::parse(BufReader::new(zstd::Decoder::new(data.as_slice())?))
        } else {
            session::parse(data.as_slice())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_list() {
        assert_eq!(
            aliases("Host lab lab2 # test\n HostName host\nhost=lab\nHost * !skip -bad"),
            ["lab", "lab2"]
        );
        assert!(valid_host("user@lab-1"));
        assert!(!valid_host("-option"));
        assert!(!valid_host("test host"));
    }

    #[test]
    #[ignore = "requires Python 3"]
    fn offline_remote() {
        use std::fs;
        let home = std::env::temp_dir().join(format!("codex-ssh-{}-测试", std::process::id()));
        fs::create_dir(&home).unwrap();
        let sessions = home.join("sessions");
        let archived = home.join("archived_sessions");
        fs::create_dir(&sessions).unwrap();
        fs::create_dir(&archived).unwrap();
        let log = r#"{"type":"session_meta","payload":{"id":"demo","cwd":"/demo/sub"}}
{"type":"event_msg","payload":{"type":"user_message","message":"**提问**"}}
{"type":"event_msg","payload":{"type":"agent_message","message":"回复"}}"#;
        fs::write(sessions.join("test.jsonl"), log).unwrap();
        fs::write(
            archived.join("old.jsonl.zst"),
            zstd::encode_all(log.as_bytes(), 1).unwrap(),
        )
        .unwrap();
        fs::write(
            home.join("session_index.jsonl"),
            r#"{"id":"demo","thread_name":"标题"}"#,
        )
        .unwrap();
        rusqlite::Connection::open(home.join("state_5.sqlite")).unwrap().execute_batch(
            "CREATE TABLE projects(id TEXT,name TEXT); INSERT INTO projects VALUES('p','项目');
             CREATE TABLE project_roots(project_id TEXT,path TEXT); INSERT INTO project_roots VALUES('p','/demo');"
        ).unwrap();
        let remote = Remote {
            host: "offline".into(),
            directory: home.to_str().unwrap().into(),
        };
        let run = |path: &str| {
            let mut python = Command::new(if cfg!(windows) { "python" } else { "python3" });
            python.args(["-X", "utf8", "-"]);
            remote.execute(python, path)
        };
        let listing: Listing = serde_json::from_slice(&run("").unwrap()).unwrap();
        assert_eq!((listing.rows.len(), listing.failed), (2, 0));
        for entry in listing.rows {
            let bytes = run(&entry.file).unwrap();
            let raw = if entry.summary.archived {
                zstd::decode_all(bytes.as_slice()).unwrap()
            } else {
                assert_eq!(entry.summary.title, "标题");
                assert_eq!(entry.summary.project.as_ref().unwrap().name, "项目");
                bytes
            };
            let transcript = session::parse(raw.as_slice()).unwrap();
            let md = transcript
                .markdown(
                    &entry.summary,
                    &session::Options {
                        progress: false,
                        timestamps: false,
                        metadata: false,
                    },
                )
                .unwrap();
            assert!(md.contains("**提问**") && md.contains("回复"));
        }
        assert!(run("sessions/../session_index.jsonl").is_err());
        let sample = sessions.join("rollout-fallback.jsonl");
        fs::write(&sample, r#"{"type":"session_meta","payload":{"id":"empty"}}
{"type":"event_msg","payload":{"type":"user_message","message":"<environment_context>自动上下文"}}
{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<permissions instructions>自动上下文"},{"type":"input_text","text":"<div>  如何布局？\n第二行"}]}}"#).unwrap();
        fs::write(
            sessions.join("rollout-legacy.jsonl"),
            log.replace("demo", "legacy"),
        )
        .unwrap();
        fs::write(
            sessions.join("rollout-blank.jsonl"),
            r#"{"type":"session_meta","payload":{"id":"blank"}}"#,
        )
        .unwrap();
        rusqlite::Connection::open(home.join("state_5.sqlite")).unwrap().execute_batch(
            "CREATE TABLE threads(id TEXT, cwd TEXT, title TEXT);
             INSERT INTO threads VALUES ('empty','/demo',''),('legacy','/demo','  '),('demo','/demo','数据库标题');"
        ).unwrap();
        let listing: Listing = serde_json::from_slice(&run("").unwrap()).unwrap();
        let local = session::scan(&home).unwrap().0;
        for id in ["empty", "legacy", "blank", "demo"] {
            let expected = local.iter().find(|s| !s.archived && s.id == id).unwrap();
            let actual = listing.rows.iter().find(|e| e.summary.id == id).unwrap();
            assert_eq!(actual.summary.title, expected.title, "{id}");
        }
        fs::remove_dir_all(home).unwrap();
    }
}
