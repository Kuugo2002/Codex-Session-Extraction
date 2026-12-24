use crate::{
    remote::Remote,
    session::{self, Options, Summary, Transcript},
};
use std::{
    io,
    path::{Path, PathBuf},
};

#[derive(Clone)]
pub enum Source {
    Local(PathBuf),
    Ssh(Remote),
}

impl Source {
    pub fn local() -> Result<Self, String> {
        std::env::var_os("CODEX_HOME")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| dirs::home_dir().map(|p| p.join(".codex")))
            .map(Self::Local)
            .ok_or_else(|| "找不到用户目录".into())
    }

    pub fn label(&self) -> String {
        match self {
            Self::Local(path) => path.display().to_string(),
            Self::Ssh(remote) => format!("SSH · {} · {}", remote.host, remote.directory),
        }
    }

    pub fn scan(&mut self) -> Result<(Vec<Summary>, usize), String> {
        match self {
            Self::Local(path) => session::scan(path),
            Self::Ssh(remote) => remote.scan(),
        }
    }

    pub fn read(&self, item: &Summary) -> io::Result<Transcript> {
        match self {
            Self::Local(_) => session::read(&item.path),
            Self::Ssh(remote) => remote.read(item),
        }
    }

    pub fn export(&self, items: &[Summary], folder: &Path, options: Options) -> Report {
        let mut report = Report::default();
        for item in items {
            let result = self.read(item).and_then(|t| {
                report.skipped += t.skipped;
                let md = t.markdown(item, &options)?;
                session::save(folder, &item.title, &md)
            });
            match result {
                Ok(p) => report.files.push(p.display().to_string()),
                Err(e) => report.errors.push(format!("{}：{e}", item.title)),
            }
        }
        report
    }
}

#[derive(Default)]
pub struct Report {
    pub files: Vec<String>,
    pub errors: Vec<String>,
    pub skipped: usize,
}
