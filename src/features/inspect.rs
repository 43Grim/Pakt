//! The tabs of the package details panel: dependencies (as a tree), files
//! and versions (downgrade from the cache or the Arch Linux Archive).

use crate::backend::{CachedVersion, Deps, FileHit, pacman_conf};
use crate::commands::Vars;
use crate::{App, JobKind, Key2, Loaded, Message, query, write_temp};
use iced::Task;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Overview,
    Deps,
    Files,
    Versions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DepsMode {
    /// What this package needs.
    #[default]
    Needs,
    /// What needs this package.
    NeededBy,
}

#[derive(Debug, Default)]
pub struct State {
    pub tab: Tab,
    pub deps_mode: DepsMode,
    /// Loaded dependency info, by package.
    pub deps: HashMap<Key2, Loaded<Deps>>,
    /// Expanded tree nodes, as "root/child/grandchild" paths.
    pub open: HashSet<String>,
    pub files: Loaded<Vec<FileHit>>,
    pub files_key: Option<Key2>,
    pub files_filter: String,
    pub config_only: bool,
    pub archive: Loaded<Vec<CachedVersion>>,
    pub archive_key: Option<Key2>,
    /// Add to IgnorePkg after downgrading.
    pub hold: bool,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Tab(Tab),
    DepsMode(DepsMode),
    DepsLoaded(Key2, Result<Deps, String>),
    Toggle(String, String),
    FilesLoaded(Key2, Result<Vec<FileHit>, String>),
    FilesFilter(String),
    ConfigOnly(bool),
    ArchiveLoaded(Key2, Result<Vec<CachedVersion>, String>),
    LoadArchive,
    Hold(bool),
    /// (package, file or URL)
    Downgrade(String, String),
}

impl App {
    /// Load whatever the open tab needs for the newly selected package.
    pub fn inspect_selected(&mut self) -> Task<Message> {
        self.inspect.open.clear();
        self.inspect.files_filter.clear();
        self.inspect.archive = None;
        self.inspect.archive_key = None;
        self.load_tab()
    }

    fn load_tab(&mut self) -> Task<Message> {
        let Some(key) = self.selected_key.clone() else {
            return Task::none();
        };
        match self.inspect.tab {
            Tab::Overview => Task::none(),
            Tab::Deps => self.load_deps(key),
            Tab::Files => {
                if self.inspect.files_key.as_ref() == Some(&key) {
                    return Task::none();
                }
                self.inspect.files = None;
                self.inspect.files_key = Some(key.clone());
                let Some(b) = self.backend_named(key.0).cloned() else {
                    return Task::none();
                };
                let name = key.1.clone();
                query(
                    &b,
                    move |b| b.files(&name),
                    move |r| Message::Inspect(Msg::FilesLoaded(key.clone(), r)),
                )
            }
            Tab::Versions => Task::none(),
        }
    }

    fn load_deps(&mut self, key: Key2) -> Task<Message> {
        if self.inspect.deps.contains_key(&key) {
            return Task::none();
        }
        let Some(b) = self.backend_named(key.0).cloned() else {
            return Task::none();
        };
        self.inspect.deps.insert(key.clone(), None);
        let name = key.1.clone();
        query(
            &b,
            move |b| b.deps(&name),
            move |r| Message::Inspect(Msg::DepsLoaded(key.clone(), r)),
        )
    }

    pub fn on_inspect(&mut self, m: Msg) -> Task<Message> {
        match m {
            Msg::Tab(t) => {
                self.inspect.tab = t;
                return self.load_tab();
            }
            Msg::DepsMode(d) => self.inspect.deps_mode = d,
            Msg::DepsLoaded(k, r) => {
                self.inspect.deps.insert(k, Some(r));
            }
            Msg::Toggle(path, name) => {
                if !self.inspect.open.remove(&path) {
                    self.inspect.open.insert(path);
                    if let Some((src, _)) = &self.selected_key {
                        return self.load_deps((src, name));
                    }
                }
            }
            Msg::FilesLoaded(k, r) => {
                if self.inspect.files_key.as_ref() == Some(&k) {
                    self.inspect.files = Some(r);
                }
            }
            Msg::FilesFilter(s) => self.inspect.files_filter = s,
            Msg::ConfigOnly(v) => self.inspect.config_only = v,
            Msg::LoadArchive => {
                let Some(key) = self.selected_key.clone() else {
                    return Task::none();
                };
                let Some(b) = self.backend_named(key.0).cloned() else {
                    return Task::none();
                };
                self.inspect.archive = None;
                self.inspect.archive_key = Some(key.clone());
                let name = key.1.clone();
                return query(
                    &b,
                    move |b| b.archive_versions(&name),
                    move |r| Message::Inspect(Msg::ArchiveLoaded(key.clone(), r)),
                );
            }
            Msg::ArchiveLoaded(k, r) => {
                if self.inspect.archive_key.as_ref() == Some(&k) {
                    self.inspect.archive = Some(r);
                }
            }
            Msg::Hold(v) => self.inspect.hold = v,
            Msg::Downgrade(name, file) => return self.downgrade(name, file),
        }
        Task::none()
    }

    fn downgrade(&mut self, name: String, file: String) -> Task<Message> {
        let Some(b) = self.backend().cloned() else {
            return Task::none();
        };
        let vars = Vars {
            file: Some(file.clone()),
            ..self.vars(vec![name.clone()])
        };
        let Some(prep) = self.prepare(&b, "downgrade", vars) else {
            return Task::none();
        };
        let version = file
            .rsplit('/')
            .next()
            .unwrap_or(&file)
            .trim_start_matches(&format!("{name}-"))
            .split(".pkg")
            .next()
            .unwrap_or("")
            .to_string();
        let mut steps = vec![prep];
        let mut explain = if file.starts_with("http") {
            format!("Downloads {name} {version} from the Arch Linux Archive and installs it.")
        } else {
            format!("Installs {name} {version} from your package cache.")
        };
        if self.inspect.hold && self.is_pacman() {
            match hold_step(&name) {
                Ok(Some(path)) => {
                    let vars = Vars {
                        file: Some(path),
                        ..Default::default()
                    };
                    if let Some(mut p) = self.prepare(&b, "write_conf", vars) {
                        p.title = format!("Hold {name} at this version");
                        steps.push(p);
                        explain.push_str(&format!(
                            " Then {name} is added to \"Never update\" so the next update doesn't undo this. Remove it from the System page later."
                        ));
                    }
                }
                Ok(None) => explain.push_str(" It's already in \"Never update\"."),
                Err(e) => self.notice = Some(format!("Couldn't prepare pacman.conf: {e}")),
            }
        } else if self.is_pacman() {
            explain
                .push_str(" The next update will bring the new version back unless you hold it.");
        }
        self.request(
            format!("Go back to {name} {version}"),
            explain,
            steps,
            JobKind::Packages,
            None,
        )
    }
}

/// pacman.conf with `name` added to IgnorePkg, written to a temp file.
/// `None` if it's already there.
fn hold_step(name: &str) -> Result<Option<String>, String> {
    let raw = std::fs::read_to_string(pacman_conf::PATH).map_err(|e| e.to_string())?;
    let mut o = pacman_conf::parse(&raw);
    if o.ignore_pkg.split_whitespace().any(|p| p == name) {
        return Ok(None);
    }
    o.ignore_pkg = format!("{} {name}", o.ignore_pkg).trim().to_string();
    let text = pacman_conf::apply(&raw, &o);
    write_temp("pacman.conf", &text).map(Some)
}
