//! Discover: browse well-known apps by category and install them in one
//! click, from your system's repos or Flatpak.

use crate::catalog::{APPS, Cat, CatApp};
use crate::{App, JobKind, Message};
use iced::Task;

#[derive(Debug, Default)]
pub struct State {
    pub cat: Option<Cat>,
    pub filter: String,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Cat(Option<Cat>),
    Filter(String),
    /// (app index, use Flatpak)
    Install(usize, bool),
    Remove(usize),
}

/// How an app can be installed here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    /// (source, package name, from the AUR)
    Native(&'static str, bool),
    Flatpak(&'static str),
}

impl App {
    /// Install options for a catalogue app, preferred first.
    pub fn app_options(&self, a: &CatApp) -> Vec<Via> {
        let mut v = Vec::new();
        let sys = self.backend().map(|b| b.name()).unwrap_or("");
        if let Some(p) = a.native(sys)
            && (!a.aur || self.aur_helper().is_some())
        {
            v.push(Via::Native(p, a.aur));
        }
        if let Some(f) = a.flatpak
            && self.flatpak_on()
        {
            v.push(Via::Flatpak(f));
        }
        // Prefer Flatpak if asked, and over AUR builds (no compiling).
        let flatpak_first =
            self.config.prefer_flatpak || matches!(v.first(), Some(Via::Native(_, true)));
        if flatpak_first && v.len() == 2 {
            v.swap(0, 1);
        }
        v
    }

    /// Where the app is installed from, if it is.
    pub fn app_installed(&self, a: &CatApp) -> Option<Via> {
        let sys = self.backend().map(|b| b.name()).unwrap_or("");
        for p in self.installed.all() {
            if p.source == sys && a.native(sys) == Some(p.name.as_str()) {
                return Some(Via::Native(a.native(sys).unwrap(), a.aur));
            }
            if p.source == "flatpak" && a.flatpak == Some(p.name.as_str()) {
                return a.flatpak.map(Via::Flatpak);
            }
        }
        None
    }

    pub fn catalog_shown(&self) -> Vec<(usize, &'static CatApp)> {
        let needle = self.discover.filter.trim().to_lowercase();
        APPS.iter()
            .enumerate()
            .filter(|(_, a)| self.discover.cat.is_none_or(|c| a.cat == c))
            .filter(|(_, a)| {
                needle.is_empty()
                    || a.name.to_lowercase().contains(&needle)
                    || a.summary.to_lowercase().contains(&needle)
            })
            .filter(|(_, a)| !self.app_options(a).is_empty() || self.app_installed(a).is_some())
            .collect()
    }

    pub fn on_discover(&mut self, m: Msg) -> Task<Message> {
        match m {
            Msg::Cat(c) => self.discover.cat = c,
            Msg::Filter(s) => self.discover.filter = s,
            Msg::Install(i, flatpak) => {
                let Some(a) = APPS.get(i) else {
                    return Task::none();
                };
                let opts = self.app_options(a);
                let via = opts
                    .iter()
                    .find(|v| matches!(v, Via::Flatpak(_)) == flatpak)
                    .copied();
                let (src, id, name) = match via {
                    Some(Via::Native(p, aur)) => (
                        self.backend().map(|b| b.name()).unwrap_or(""),
                        if aur { "aur_install" } else { "install" },
                        p,
                    ),
                    Some(Via::Flatpak(f)) => ("flatpak", "install", f),
                    None => return Task::none(),
                };
                let Some(b) = self.backend_named(src).cloned() else {
                    return Task::none();
                };
                if let Some(mut prep) = self.prepare(&b, id, self.vars(vec![name.to_string()])) {
                    prep.title = format!("Install {}", a.name);
                    return self.request_one(prep, JobKind::Packages);
                }
            }
            Msg::Remove(i) => {
                let Some(a) = APPS.get(i) else {
                    return Task::none();
                };
                let (src, name) = match self.app_installed(a) {
                    Some(Via::Native(p, _)) => (self.backend().map(|b| b.name()).unwrap_or(""), p),
                    Some(Via::Flatpak(f)) => ("flatpak", f),
                    None => return Task::none(),
                };
                let Some(b) = self.backend_named(src).cloned() else {
                    return Task::none();
                };
                if let Some(mut prep) =
                    self.prepare(&b, "remove", self.vars(vec![name.to_string()]))
                {
                    prep.title = format!("Remove {}", a.name);
                    return self.request_one(prep, JobKind::Packages);
                }
            }
        }
        Task::none()
    }
}
