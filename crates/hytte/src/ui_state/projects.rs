//! Working-directory groups and the few project details explicitly saved by the user.

use super::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const VERSION: u8 = 1;
const MAX_PROJECTS: usize = 24;
const MAX_ATTACHMENTS: usize = 24;
pub const PROJECT_PAGE: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Attachment {
    Note(u64),
    File(u64),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shortcut {
    Mic,
    Timer,
    Inbox,
    Projects,
    Project(String),
    Pane(String),
    Script(String, Option<String>),
    Focus(String),
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectStore {
    version: u8,
    pub pins: BTreeMap<String, Vec<Attachment>>,
    unpinned: BTreeSet<String>,
    pub shortcuts: Vec<Shortcut>,
    pub recent: Vec<String>,
    #[serde(skip)]
    pub read_only: bool,
}

impl Default for ProjectStore {
    fn default() -> Self {
        Self {
            version: VERSION,
            pins: BTreeMap::new(),
            unpinned: BTreeSet::new(),
            shortcuts: vec![Shortcut::Mic, Shortcut::Timer, Shortcut::Inbox],
            recent: Vec::new(),
            read_only: false,
        }
    }
}

pub fn project_path() -> PathBuf {
    crate::config::data_dir().join("projects.json")
}

impl ProjectStore {
    pub fn load(path: &Path) -> Self {
        match std::fs::read(path) {
            Ok(data) => {
                if let Ok(mut store) = serde_json::from_slice::<Self>(&data) {
                    if store.version == VERSION {
                        store.pins.retain(|key, items| {
                            items.truncate(MAX_ATTACHMENTS);
                            !key.is_empty()
                        });
                        while store.pins.len() > MAX_PROJECTS {
                            store.pins.pop_last();
                        }
                        store.unpinned.retain(|key| store.pins.contains_key(key));
                        store.recent.truncate(5);
                        let mut seen = Vec::new();
                        store.shortcuts.retain(|key| {
                            if seen.contains(key) {
                                false
                            } else {
                                seen.push(key.clone());
                                true
                            }
                        });
                        return store;
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Self::default(),
            Err(_) => {}
        }
        Self {
            read_only: true,
            ..Self::default()
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if self.read_only {
            return Err(std::io::Error::other(
                "Could not read the existing project store",
            ));
        }
        crate::setup::write_file(path, &serde_json::to_vec(self)?)
    }

    pub fn touch_recent(&mut self, key: &str) {
        self.recent.retain(|old| old != key);
        self.recent.insert(0, key.to_owned());
        self.recent.truncate(5);
    }

    pub fn toggle_project(&mut self, key: &str) -> bool {
        if self.pins.contains_key(key) {
            if !self.unpinned.remove(key) {
                self.unpinned.insert(key.to_owned());
            }
            return true;
        }
        if self.pins.len() == MAX_PROJECTS {
            return false;
        }
        self.pins.insert(key.to_owned(), Vec::new());
        true
    }

    pub fn remove_project(&mut self, key: &str) -> bool {
        self.unpinned.remove(key);
        self.pins.remove(key).is_some()
    }

    pub fn create_project(&mut self, key: &str) -> bool {
        self.unpinned.remove(key);
        if self.pins.contains_key(key) {
            return true;
        }
        if self.pins.len() == MAX_PROJECTS {
            return false;
        }
        self.pins.insert(key.to_owned(), Vec::new());
        true
    }

    pub fn toggle_attachment(&mut self, key: &str, item: Attachment) -> bool {
        let Some(items) = self.pins.get_mut(key) else {
            return false;
        };
        if let Some(i) = items.iter().position(|&candidate| candidate == item) {
            items.remove(i);
            return true;
        }
        if items.len() == MAX_ATTACHMENTS {
            return false;
        }
        items.push(item);
        true
    }
}

pub struct Project<'a> {
    pub key: &'a str,
    pub tasks: Vec<&'a TaskView>,
    pub ports: Vec<&'a hytte_proto::ports::PortInfo>,
    pub pin: Option<&'a [Attachment]>,
    pub pinned: bool,
}

impl Project<'_> {
    pub fn name(&self) -> &str {
        self.key
            .trim_end_matches(['/', '\\'])
            .rsplit(['/', '\\'])
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or(self.key)
    }
}

impl Model {
    pub fn projects(&self) -> BTreeMap<&str, Project<'_>> {
        let mut projects = BTreeMap::new();
        for (key, items) in &self.project_store.pins {
            projects.insert(
                key.as_str(),
                Project {
                    key,
                    tasks: Vec::new(),
                    ports: Vec::new(),
                    pin: Some(items),
                    pinned: !self.project_store.unpinned.contains(key),
                },
            );
        }
        for task in self.tasks.iter().filter(|t| self.visible(t)) {
            if let Some(key) = project_key(task) {
                projects
                    .entry(key)
                    .or_insert_with(|| Project {
                        key,
                        tasks: Vec::new(),
                        ports: Vec::new(),
                        pin: None,
                        pinned: false,
                    })
                    .tasks
                    .push(task);
            }
        }
        if self.panes.tasks {
            for port in &self.ports {
                if let Some(project) = self
                    .task_for_port(port)
                    .filter(|task| self.visible(task))
                    .and_then(project_key)
                    .and_then(|key| projects.get_mut(key))
                {
                    project.ports.push(port);
                }
            }
        }
        projects
    }
}

fn project_key(task: &TaskView) -> Option<&str> {
    let cwd = task.cwd.as_deref()?.trim();
    (!cwd.is_empty() && cwd != ".").then_some(cwd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_shortcuts_keep_legacy_ids_and_bound_recent_projects() {
        let mut store: ProjectStore =
            serde_json::from_str(r#"{"shortcuts":["mic","timer","inbox"]}"#).unwrap();
        assert_eq!(
            store.shortcuts,
            [Shortcut::Mic, Shortcut::Timer, Shortcut::Inbox]
        );
        assert!(store.recent.is_empty());
        for key in ["a", "b", "c", "d", "e", "f", "b"] {
            store.touch_recent(key);
        }
        store.shortcuts.push(Shortcut::Focus("Writing".into()));
        let json = serde_json::to_vec(&store).unwrap();
        let loaded: ProjectStore = serde_json::from_slice(&json).unwrap();
        assert_eq!(loaded.recent, ["b", "f", "e", "d", "c"]);
        assert_eq!(
            loaded.shortcuts.last(),
            Some(&Shortcut::Focus("Writing".into()))
        );
    }

    #[test]
    fn pins_round_trip_by_folder_and_keep_attachment_identity() {
        let mut store = ProjectStore::default();
        assert!(store.toggle_project(r"C:\one\app"));
        assert!(store.toggle_project(r"C:\two\app"));
        assert!(store.toggle_attachment(r"C:\one\app", Attachment::File(55)));
        assert!(store.toggle_attachment(r"C:\one\app", Attachment::Note(55)));
        let json = serde_json::to_string(&store).unwrap();
        let mut loaded: ProjectStore = serde_json::from_str(&json).unwrap();
        assert_eq!(
            loaded.pins[r"C:\one\app"],
            [Attachment::File(55), Attachment::Note(55)]
        );
        assert!(loaded.pins[r"C:\two\app"].is_empty());
        assert!(loaded.toggle_attachment(r"C:\one\app", Attachment::File(55)));
        assert_eq!(loaded.pins[r"C:\one\app"], [Attachment::Note(55)]);
    }

    #[test]
    fn unpin_keeps_attachments_on_disk_and_repin_restores_priority() {
        let mut model = Model::default();
        let key = r"C:\workpp";
        assert!(model.project_store.toggle_project(key));
        assert!(model
            .project_store
            .toggle_attachment(key, Attachment::Note(7)));
        assert!(model.project_store.toggle_project(key));
        let bytes = serde_json::to_vec(&model.project_store).unwrap();
        model.project_store = serde_json::from_slice(&bytes).unwrap();
        assert!(!model.projects()[key].pinned);
        assert_eq!(model.projects()[key].pin, Some(&[Attachment::Note(7)][..]));
        assert!(model.project_store.toggle_project(key));
        assert!(model.projects()[key].pinned);
        assert!(model.project_store.remove_project(key));
        assert!(model.projects().is_empty());
    }

    #[test]
    fn creating_a_project_is_idempotent_and_keeps_it_empty() {
        let mut store = ProjectStore::default();
        assert!(store.create_project(r"C:\work\app"));
        assert!(store.create_project(r"C:\work\app"));
        assert_eq!(store.pins.len(), 1);
        assert!(store.pins[r"C:\work\app"].is_empty());
    }
}
