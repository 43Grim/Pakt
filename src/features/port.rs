//! Export your package list (as commands or a plain list) and import one
//! on another computer.

use crate::backend::Availability;
use crate::commands;
use crate::{App, JobKind, Key2, Message, blocking, query};
use iced::Task;
use iced::widget::text_editor;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Export,
    Import,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    /// Commands to paste in a terminal.
    #[default]
    Commands,
    /// A plain list Pakt can import.
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Installed,
    Checking,
    Ready,
    NotFound,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub source: &'static str,
    pub aur: bool,
    pub name: String,
    pub status: Status,
}

#[derive(Debug)]
pub struct State {
    pub tab: Tab,
    pub picks: BTreeSet<Key2>,
    pub filter: String,
    pub format: Format,
    pub text: text_editor::Content,
    pub items: Vec<Item>,
    /// Path typed in when there's no file picker.
    pub path: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Open,
    Close,
    Tab(Tab),
    Toggle(Key2),
    All,
    None,
    Filter(String),
    Format(Format),
    Copy,
    Save,
    Saved(Result<String, String>),
    Edit(text_editor::Action),
    Load,
    Loaded(Result<String, String>),
    Path(String),
    PathSubmit,
    Check,
    Checked(&'static str, Vec<String>, Result<Vec<Availability>, String>),
    InstallMissing,
}

impl App {
    /// Packages that make sense to export: things you installed yourself.
    pub fn exportable(&self) -> Vec<&crate::backend::InstalledPkg> {
        let needle = self
            .port
            .as_ref()
            .map(|p| p.filter.trim().to_lowercase())
            .unwrap_or_default();
        self.installed
            .all()
            .into_iter()
            .filter(|p| p.source != "appimage")
            .filter(|p| p.reason == crate::backend::InstallReason::Explicit)
            .filter(|p| needle.is_empty() || p.name.to_lowercase().contains(&needle))
            .collect()
    }

    /// The export text for the current picks.
    pub fn export_text(&self) -> String {
        let Some(port) = &self.port else {
            return String::new();
        };
        // Group: (source, aur) -> names, in source order.
        let mut groups: BTreeMap<(usize, bool), (&'static str, Vec<String>)> = BTreeMap::new();
        let order: Vec<&str> = self.sources().iter().map(|b| b.name()).collect();
        for p in self.installed.all() {
            let key = (p.source, p.name.clone());
            if !port.picks.contains(&key) {
                continue;
            }
            let i = order.iter().position(|s| *s == p.source).unwrap_or(99);
            let aur = p.foreign && p.source == "pacman";
            groups
                .entry((i, aur))
                .or_insert((p.source, vec![]))
                .1
                .push(p.name.clone());
        }
        let mut out = String::new();
        match port.format {
            Format::List => {
                out.push_str(&format!("# Pakt package list, {}\n", super::today()));
                for ((_, aur), (src, names)) in &groups {
                    out.push_str(&format!("\n# {}\n", if *aur { "aur" } else { src }));
                    for n in names {
                        out.push_str(n);
                        out.push('\n');
                    }
                }
            }
            Format::Commands => {
                for ((_, aur), (src, names)) in &groups {
                    let Some(b) = self.backend_named(src) else {
                        continue;
                    };
                    let line = if *aur {
                        let helper = self.aur_helper().unwrap_or("paru");
                        format!(
                            "{helper} -S --needed {}",
                            names
                                .iter()
                                .map(|n| commands::quote(n))
                                .collect::<Vec<_>>()
                                .join(" ")
                        )
                    } else {
                        match commands::prepare(
                            b.as_ref(),
                            &self.config,
                            "install",
                            &self.vars(names.clone()),
                        ) {
                            Some(p) if p.root => format!("sudo {}", p.command),
                            Some(p) => p.command,
                            None => continue,
                        }
                    };
                    out.push_str(&line);
                    out.push('\n');
                }
            }
        }
        out
    }

    pub fn on_port(&mut self, m: Msg) -> Task<Message> {
        if let Msg::Open = m {
            let picks = self
                .exportable()
                .into_iter()
                .map(|p| (p.source, p.name.clone()))
                .collect();
            self.port = Some(State {
                tab: Tab::Export,
                picks,
                filter: String::new(),
                format: Format::Commands,
                text: text_editor::Content::new(),
                items: vec![],
                path: None,
                note: None,
            });
            return Task::none();
        }
        if self.port.is_none() {
            return Task::none();
        }
        match m {
            Msg::Open => {}
            Msg::Close => self.port = None,
            Msg::Tab(t) => self.port_mut().tab = t,
            Msg::Toggle(k) => {
                let p = self.port_mut();
                if !p.picks.remove(&k) {
                    p.picks.insert(k);
                }
            }
            Msg::All => {
                let keys: Vec<Key2> = self
                    .exportable()
                    .into_iter()
                    .map(|p| (p.source, p.name.clone()))
                    .collect();
                self.port_mut().picks.extend(keys);
            }
            Msg::None => {
                let keys: Vec<Key2> = self
                    .exportable()
                    .into_iter()
                    .map(|p| (p.source, p.name.clone()))
                    .collect();
                for k in keys {
                    self.port_mut().picks.remove(&k);
                }
            }
            Msg::Filter(s) => self.port_mut().filter = s,
            Msg::Format(f) => self.port_mut().format = f,
            Msg::Copy => {
                self.port_mut().note = Some("Copied to the clipboard.".into());
                return iced::clipboard::write(self.export_text());
            }
            Msg::Save => {
                let text = self.export_text();
                let name = format!("pakt-packages-{}.txt", super::today());
                return blocking(
                    move || {
                        let path = match super::pick_save("Save package list", &name) {
                            Ok(p) => p,
                            Err(e) if e == super::NO_PICKER => {
                                let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
                                format!("{home}/{name}")
                            }
                            Err(e) => return Err(e),
                        };
                        std::fs::write(&path, text)
                            .map(|_| path)
                            .map_err(|e| e.to_string())
                    },
                    |r| Message::Port(Msg::Saved(r)),
                );
            }
            Msg::Saved(r) => {
                self.port_mut().note = match r {
                    Ok(p) => Some(format!("Saved to {p}")),
                    Err(e) if e.is_empty() => None,
                    Err(e) => Some(format!("Couldn't save: {e}")),
                };
            }
            Msg::Edit(a) => {
                let p = self.port_mut();
                p.text.perform(a);
                p.items.clear();
            }
            Msg::Load => {
                return blocking(
                    || super::pick_file("Open a package list", Some("*.txt *.sh *")),
                    |r| Message::Port(Msg::Loaded(r.and_then(|p| read_list(&p)))),
                );
            }
            Msg::Loaded(r) => match r {
                Ok(text) => {
                    let p = self.port_mut();
                    p.text = text_editor::Content::with_text(&text);
                    p.path = None;
                    return Task::done(Message::Port(Msg::Check));
                }
                Err(e) if e == super::NO_PICKER => self.port_mut().path = Some(String::new()),
                Err(e) if e.is_empty() => {}
                Err(e) => self.port_mut().note = Some(e),
            },
            Msg::Path(s) => self.port_mut().path = Some(s),
            Msg::PathSubmit => {
                if let Some(path) = self.port.as_ref().and_then(|p| p.path.clone()) {
                    let path = crate::backend::appimage::expand_home(path.trim())
                        .to_string_lossy()
                        .into_owned();
                    return Task::done(Message::Port(Msg::Loaded(read_list(&path))));
                }
            }
            Msg::Check => return self.check_import(),
            Msg::Checked(src, names, r) => {
                let p = self.port_mut();
                for it in p.items.iter_mut().filter(|i| i.source == src) {
                    if it.status != Status::Checking {
                        continue;
                    }
                    let found = names
                        .iter()
                        .position(|n| *n == it.name)
                        .and_then(|i| r.as_ref().ok().and_then(|v| v.get(i).copied()));
                    match found {
                        Some(Availability::Repo) => it.status = Status::Ready,
                        Some(Availability::Aur) => {
                            it.aur = true;
                            it.status = Status::Ready;
                        }
                        Some(Availability::NotFound) => it.status = Status::NotFound,
                        None => it.status = Status::Ready,
                    }
                }
            }
            Msg::InstallMissing => {
                let mut groups: BTreeMap<(&'static str, bool), Vec<String>> = BTreeMap::new();
                for it in &self.port.as_ref().unwrap().items {
                    if it.status == Status::Ready {
                        groups
                            .entry((it.source, it.aur))
                            .or_default()
                            .push(it.name.clone());
                    }
                }
                let mut steps = Vec::new();
                let mut n = 0;
                for ((src, aur), names) in groups {
                    if let Some(b) = self.backend_named(src).cloned() {
                        n += names.len();
                        let id = if aur { "aur_install" } else { "install" };
                        steps.extend(self.prepare(&b, id, self.vars(names)));
                    }
                }
                self.port = None;
                return self.request(
                    format!("Install {n} package{}", if n == 1 { "" } else { "s" }),
                    "Installs everything from the list that isn't on this computer yet.".into(),
                    steps,
                    JobKind::Packages,
                    None,
                );
            }
        }
        Task::none()
    }

    fn port_mut(&mut self) -> &mut State {
        self.port.as_mut().expect("export dialog open")
    }

    fn check_import(&mut self) -> Task<Message> {
        let system = self.backend().map(|b| b.name()).unwrap_or("pacman");
        let text = self
            .port
            .as_ref()
            .map(|p| p.text.text())
            .unwrap_or_default();
        let parsed = parse_import(&text, system);
        let installed: BTreeSet<(&str, &str)> = self
            .installed
            .all()
            .into_iter()
            .map(|p| (p.source, p.name.as_str()))
            .collect();
        let mut items: Vec<Item> = Vec::new();
        for (src, aur, name) in parsed {
            // Skip sources this computer doesn't have.
            let Some(b) = self.backend_named(src) else {
                continue;
            };
            let src = b.name();
            if items.iter().any(|i| i.source == src && i.name == name) {
                continue;
            }
            let status = if installed.contains(&(src, name.as_str())) {
                Status::Installed
            } else {
                Status::Checking
            };
            items.push(Item {
                source: src,
                aur,
                name,
                status,
            });
        }
        let mut tasks = Vec::new();
        let by_src: BTreeMap<&'static str, Vec<String>> = items
            .iter()
            .filter(|i| i.status == Status::Checking)
            .fold(BTreeMap::new(), |mut m, i| {
                m.entry(i.source)
                    .or_insert_with(Vec::new)
                    .push(i.name.clone());
                m
            });
        for (src, names) in by_src {
            if let Some(b) = self.backend_named(src).cloned() {
                let n2 = names.clone();
                tasks.push(query(
                    &b,
                    move |b| b.availability(&n2),
                    move |r| Message::Port(Msg::Checked(src, names.clone(), r)),
                ));
            }
        }
        if let Some(p) = &mut self.port {
            p.items = items;
        }
        Task::batch(tasks)
    }
}

fn read_list(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("Couldn't read {path}: {e}"))
}

/// Words that appear in install commands but aren't package names.
const NOT_NAMES: &[&str] = &[
    "sudo",
    "doas",
    "pkexec",
    "install",
    "add",
    "-S",
    "flathub",
    "pacman",
    "paru",
    "yay",
    "apt",
    "apt-get",
    "dnf",
    "zypper",
    "flatpak",
    "snap",
    "--needed",
    "--noconfirm",
    "-y",
    "-n",
];

/// Read an exported list or pasted commands into (source, aur, name).
pub fn parse_import(text: &str, system: &'static str) -> Vec<(&'static str, bool, String)> {
    let mut out = Vec::new();
    let mut section: (&'static str, bool) = (system, false);
    let text = text.replace("\\\n", " ");
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(h) = line.strip_prefix('#') {
            section = match h.trim() {
                "aur" => ("pacman", true),
                "flatpak" => ("flatpak", false),
                "snap" => ("snap", false),
                "pacman" | "apt" | "dnf" | "zypper" => (system, false),
                _ => section,
            };
            continue;
        }
        for cmd in line.split("&&").flat_map(|c| c.split(';')) {
            let words: Vec<&str> = cmd.split_whitespace().collect();
            let tool = words
                .iter()
                .find(|w| !matches!(**w, "sudo" | "doas" | "pkexec"))
                .copied()
                .unwrap_or("");
            let src = match tool {
                "pacman" | "apt" | "apt-get" | "dnf" | "zypper" => Some((system, false)),
                "paru" | "yay" => Some(("pacman", true)),
                "flatpak" => Some(("flatpak", false)),
                "snap" => Some(("snap", false)),
                _ => None,
            };
            let (src, aur, names): (&'static str, bool, Vec<&str>) = match src {
                Some((s, a)) => (s, a, words),
                None => (section.0, section.1, words),
            };
            for w in names {
                let w = w.trim_matches(['\'', '"']);
                if w.starts_with('-') || NOT_NAMES.contains(&w) || w.contains('{') {
                    continue;
                }
                out.push((src, aur, w.to_string()));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_commands() {
        let t = "sudo pacman -S --needed --noconfirm firefox vlc\nparu -S --needed spotify\nflatpak install -y --noninteractive org.gimp.GIMP";
        let v = parse_import(t, "pacman");
        assert_eq!(
            v,
            vec![
                ("pacman", false, "firefox".into()),
                ("pacman", false, "vlc".into()),
                ("pacman", true, "spotify".into()),
                ("flatpak", false, "org.gimp.GIMP".into()),
            ]
        );
    }

    #[test]
    fn import_list() {
        let t = "# Pakt package list\n\n# pacman\nfirefox\n\n# aur\nparu-bin\n# flatpak\ncom.spotify.Client\n";
        let v = parse_import(t, "pacman");
        assert_eq!(v.len(), 3);
        assert_eq!(v[1], ("pacman", true, "paru-bin".into()));
        assert_eq!(v[2].0, "flatpak");
    }
}
