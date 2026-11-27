//! "Files" mode of the search page: which package owns a file, and
//! which packages contain files with a given name.

use crate::backend::FileHit;
use crate::commands::Vars;
use crate::{App, JobKind, Loaded, Message, query};
use iced::Task;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Packages,
    Files,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    All,
    Config,
    Programs,
    Libraries,
}

impl Kind {
    pub fn matches(self, h: &FileHit) -> bool {
        match self {
            Kind::All => true,
            Kind::Config => h.config || h.path.starts_with("/etc/"),
            Kind::Programs => h.path.contains("/bin/"),
            Kind::Libraries => h.path.contains(".so"),
        }
    }
}

#[derive(Debug, Default)]
pub struct State {
    pub mode: Mode,
    pub query: String,
    /// Also search packages that aren't installed.
    pub remote: bool,
    pub kind: Kind,
    pub results: Loaded<Vec<FileHit>>,
    pub searching: bool,
    /// The online file lists haven't been downloaded yet.
    pub needs_db: bool,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Mode(Mode),
    Query(String),
    Search,
    Done(Result<Vec<FileHit>, String>),
    Remote(bool),
    Kind(Kind),
    SyncDb,
    Install(String),
}

impl App {
    pub fn on_files(&mut self, m: Msg) -> Task<Message> {
        match m {
            Msg::Mode(mode) => {
                self.files.mode = mode;
                return iced::widget::text_input::focus(crate::search_input_id());
            }
            Msg::Query(q) => self.files.query = q,
            Msg::Search => {
                let q = self.files.query.trim().to_string();
                let Some(b) = self.backend().cloned() else {
                    return Task::none();
                };
                if q.is_empty() || self.files.searching {
                    return Task::none();
                }
                self.files.searching = true;
                self.files.needs_db = false;
                let remote = self.files.remote;
                return query(
                    &b,
                    move |b| b.file_search(&q, remote),
                    |r| Message::Files(Msg::Done(r)),
                );
            }
            Msg::Done(r) => {
                self.files.searching = false;
                if matches!(&r, Err(e) if e == "NOFILESDB") {
                    self.files.needs_db = true;
                    self.files.remote = false;
                    return Task::done(Message::Files(Msg::Search));
                }
                self.files.results = Some(r);
            }
            Msg::Remote(v) => {
                self.files.remote = v;
                if !self.files.query.trim().is_empty() {
                    return Task::done(Message::Files(Msg::Search));
                }
            }
            Msg::Kind(k) => self.files.kind = k,
            Msg::SyncDb => {
                let Some(b) = self.backend().cloned() else {
                    return Task::none();
                };
                if let Some(id) = b.files_db_action()
                    && let Some(prep) = self.prepare(&b, id, Vars::default())
                {
                    self.files.needs_db = false;
                    self.files.remote = true;
                    return self.request_one(prep, JobKind::Other);
                }
            }
            Msg::Install(name) => {
                let Some(b) = self.backend().cloned() else {
                    return Task::none();
                };
                // Packages found in the file lists are always repo packages.
                if let Some(prep) = self.prepare(&b, "install", self.vars(vec![name])) {
                    return self.request_one(prep, JobKind::Packages);
                }
            }
        }
        Task::none()
    }

    /// File search results grouped by package, in result order.
    pub fn file_groups(&self) -> Vec<(&str, bool, Vec<&FileHit>)> {
        let mut groups: Vec<(&str, bool, Vec<&FileHit>)> = Vec::new();
        let Some(Ok(hits)) = &self.files.results else {
            return groups;
        };
        for h in hits.iter().filter(|h| self.files.kind.matches(h)) {
            match groups.iter_mut().find(|g| g.0 == h.package) {
                Some(g) => g.2.push(h),
                None => groups.push((&h.package, h.installed, vec![h])),
            }
        }
        groups
    }
}
