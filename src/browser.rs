use crate::session::Summary;
use indexmap::IndexMap;
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Grouping {
    #[default]
    Project,
    Session,
    Flat,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    Active,
    Archived,
    #[default]
    All,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    Project(String),
    Path(String),
    Session(String),
    Single(usize),
}

impl Summary {
    fn key(&self, mode: Grouping, index: usize) -> Key {
        match mode {
            Grouping::Project => match &self.project {
                Some(p) => Key::Project(p.id.clone()),
                None => {
                    let path = self.cwd.replace('\\', "/");
                    let path = path
                        .strip_prefix("//?/")
                        .or_else(|| path.strip_prefix("/?/"))
                        .unwrap_or(&path);
                    let clean = path.trim_end_matches('/');
                    Key::Path(if clean.is_empty() && !path.is_empty() {
                        "/".into()
                    } else {
                        clean.into()
                    })
                }
            },
            Grouping::Session if !self.session_id.is_empty() => {
                Key::Session(self.session_id.clone())
            }
            _ => Key::Single(index),
        }
    }

    pub fn project_name(&self) -> &str {
        self.project
            .as_ref()
            .map(|p| p.name.as_str())
            .filter(|s| !s.is_empty())
            .or_else(|| self.cwd.rsplit(['/', '\\']).find(|s| !s.is_empty()))
            .unwrap_or(if self.cwd.is_empty() {
                "无项目"
            } else {
                "/"
            })
    }

    fn matches(&self, filter: Filter, query: &str) -> bool {
        (filter == Filter::All || self.archived == (filter == Filter::Archived))
            && (query.is_empty()
                || [
                    &self.title,
                    &self.cwd,
                    &self.id,
                    &self.session_id,
                    self.project_name(),
                ]
                .iter()
                .any(|value| value.to_lowercase().contains(query)))
    }
}

pub struct Group {
    key: Key,
    pub title: String,
    pub indices: Vec<usize>,
    pub grouped: bool,
}

#[derive(Clone, Copy)]
pub enum Entry {
    Header(usize),
    Record { index: usize, grouped: bool },
}

#[derive(Default)]
pub struct Browser {
    pub rows: Vec<Summary>,
    pub grouping: Grouping,
    pub filter: Filter,
    pub checked: BTreeSet<usize>,
    pub groups: Vec<Group>,
    pub versions: HashMap<usize, Vec<usize>>,
    pub filtered: Vec<usize>,
    pub entries: Vec<Entry>,
    expanded: HashSet<Key>,
    chosen: HashMap<(Key, String), usize>,
}

impl Browser {
    pub fn new(rows: Vec<Summary>, grouping: Grouping) -> Self {
        Self {
            rows,
            grouping,
            ..Self::default()
        }
    }
    // Indices always refer to the unfiltered scan, including hidden selections.
    pub fn rebuild(&mut self, query: &str, current: Option<usize>) -> Option<usize> {
        let query = query.trim().to_lowercase();
        let mut buckets = IndexMap::<Key, Vec<usize>>::new();
        for (i, row) in self.rows.iter().enumerate() {
            if row.matches(self.filter, &query) {
                buckets
                    .entry(row.key(self.grouping, i))
                    .or_default()
                    .push(i);
            }
        }
        self.groups.clear();
        self.versions.clear();
        self.filtered.clear();
        for (key, mut indices) in buckets {
            let project = self.grouping == Grouping::Project;
            if project {
                // Keep scan order (newest first). Missing IDs never identify a thread.
                let mut threads = IndexMap::<Key, Vec<usize>>::new();
                for i in indices {
                    let id = &self.rows[i].id;
                    let thread = if id.is_empty() {
                        Key::Single(i)
                    } else {
                        Key::Session(id.clone())
                    };
                    threads.entry(thread).or_default().push(i);
                }
                indices = threads
                    .into_values()
                    .map(|records| {
                        let first = records[0];
                        if records.len() == 1 {
                            return first;
                        }
                        let chosen = self
                            .chosen
                            .get(&(key.clone(), self.rows[first].id.clone()))
                            .copied()
                            .filter(|i| records.contains(i))
                            .unwrap_or(first);
                        self.versions.insert(chosen, records);
                        chosen
                    })
                    .collect();
            }
            let first = &self.rows[indices[0]];
            let title = match &key {
                Key::Session(id) => indices
                    .iter()
                    .map(|&i| &self.rows[i])
                    .find(|row| row.id == *id)
                    .unwrap_or(first)
                    .title
                    .clone(),
                _ => first.project_name().into(),
            };
            self.filtered.extend_from_slice(&indices);
            self.groups.push(Group {
                key,
                title,
                grouped: project || indices.len() > 1,
                indices,
            });
        }
        let selected = current
            .filter(|i| self.filtered.contains(i))
            .or_else(|| self.filtered.first().copied());
        for group in &self.groups {
            if group.grouped
                && (self.grouping == Grouping::Project
                    || !query.is_empty()
                    || selected.is_some_and(|i| group.indices.contains(&i)))
            {
                self.expanded.insert(group.key.clone());
            }
        }
        self.layout();
        selected
    }

    pub fn choose_version(&mut self, old: usize, new: usize) {
        let Some(records) = self.versions.remove(&old) else {
            return;
        };
        debug_assert!(records.contains(&new));
        self.versions.insert(new, records);
        // A version switch only replaces a single row. Preserve scroll and folded groups.
        for index in self
            .filtered
            .iter_mut()
            .chain(self.groups.iter_mut().flat_map(|group| &mut group.indices))
        {
            if *index == old {
                *index = new;
            }
        }
        self.layout();
        let row = &self.rows[old];
        self.chosen
            .insert((row.key(Grouping::Project, old), row.id.clone()), new);
        if self.checked.remove(&old) {
            self.checked.insert(new);
        }
    }

    pub fn expanded(&self, group: usize) -> bool {
        self.expanded.contains(&self.groups[group].key)
    }

    pub fn toggle(&mut self, group: usize) {
        let key = &self.groups[group].key;
        if !self.expanded.remove(key) {
            self.expanded.insert(key.clone());
        }
        self.layout();
    }

    pub fn all_open(&self) -> bool {
        self.groups
            .iter()
            .all(|g| !g.grouped || self.expanded.contains(&g.key))
    }

    pub fn toggle_all(&mut self) {
        if self.all_open() {
            self.expanded.clear();
        } else {
            self.expanded.extend(
                self.groups
                    .iter()
                    .filter(|g| g.grouped)
                    .map(|g| g.key.clone()),
            );
        }
        self.layout();
    }

    fn layout(&mut self) {
        self.entries.clear();
        for (i, group) in self.groups.iter().enumerate() {
            if group.grouped {
                self.entries.push(Entry::Header(i));
            }
            if !group.grouped || self.expanded.contains(&group.key) {
                self.entries
                    .extend(group.indices.iter().map(|&index| Entry::Record {
                        index,
                        grouped: group.grouped,
                    }));
            }
        }
    }

    pub fn check(&mut self, group: Option<usize>, value: bool) {
        let indices = group.map_or(&self.filtered, |i| &self.groups[i].indices);
        for &i in indices {
            if value {
                self.checked.insert(i);
            } else {
                self.checked.remove(&i);
            }
        }
    }

    pub fn count_checked(&self, indices: &[usize]) -> usize {
        indices.iter().filter(|i| self.checked.contains(i)).count()
    }

    pub fn export_items(&self, current: Option<usize>) -> Vec<Summary> {
        if self.checked.is_empty() {
            current.map(|i| self.rows[i].clone()).into_iter().collect()
        } else {
            self.checked.iter().map(|&i| self.rows[i].clone()).collect()
        }
    }
}

#[cfg(test)]
mod tests;
