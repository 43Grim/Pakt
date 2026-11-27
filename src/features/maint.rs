//! Maintenance: leftover config files (.pacnew/.pacsave), the after-update
//! health check, and checking every package's files.

use crate::backend::{Backend, ConfigKind, FileIssue, IssueKind, VerifyLine, has_program, mtime};
use crate::commands::{Prepared, Vars, quote};
use crate::progress::Stage;
use crate::{App, JobKind, Loaded, Message, Page, blocking, write_temp};
use iced::Task;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Cleanup,
    Configs,
    Health,
}

#[derive(Debug, Clone)]
pub struct ConfigFile {
    /// The leftover file, e.g. /etc/pacman.conf.pacnew.
    pub path: String,
    /// The file it belongs to, e.g. /etc/pacman.conf.
    pub original: String,
    pub kind: ConfigKind,
    pub modified: i64,
    pub original_exists: bool,
}

#[derive(Debug, Clone)]
pub struct Unit {
    pub name: String,
    pub user: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Health {
    /// Running kernel, and whether its modules are still installed.
    pub kernel: Option<(String, bool)>,
    pub failed: Vec<Unit>,
    /// (free, total) bytes on /.
    pub disk: Option<(u64, u64)>,
    pub journal_errors: Option<usize>,
    pub checked_at: i64,
}

#[derive(Debug, Clone, Default)]
pub struct Integrity {
    pub issues: Vec<FileIssue>,
    pub checked: usize,
    pub total: usize,
    pub running: bool,
    pub finished: bool,
    pub ok: bool,
}

#[derive(Debug, Default)]
pub struct State {
    pub tab: Tab,
    pub configs: Loaded<Vec<ConfigFile>>,
    pub selected: Option<String>,
    pub diff: Loaded<String>,
    /// (leftover file, editable copy) of a merge in progress.
    pub merging: Option<(String, String)>,
    pub health: Loaded<Health>,
    pub health_running: bool,
    /// Show the after-update summary on Home.
    pub after_update: bool,
    pub integrity: Option<Integrity>,
    pub show_config_edits: bool,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Tab(Tab),
    RefreshConfigs,
    ConfigsLoaded(Result<Vec<ConfigFile>, String>),
    Select(String),
    DiffLoaded(String, Result<String, String>),
    KeepMine(String),
    UseNew(String),
    Restore(String),
    Merge(String),
    InstallMergeTool,
    ApplyMerge,
    CancelMerge,
    RunHealth,
    HealthLoaded(Health),
    DismissAfterUpdate,
    UnitLog(String, bool),
    RestartUnit(String, bool),
    ShowErrors,
    StartVerify,
    Reinstall(Vec<String>),
    ShowConfigEdits(bool),
}

/// Merge tools we know, best first.
const MERGE_TOOLS: &[&str] = &["meld", "kdiff3", "kompare", "diffuse"];

pub fn merge_tool() -> Option<&'static str> {
    MERGE_TOOLS.iter().copied().find(|t| has_program(t))
}

impl App {
    pub fn on_maint(&mut self, m: Msg) -> Task<Message> {
        let Some(b) = self.backend().cloned() else {
            return Task::none();
        };
        match m {
            Msg::Tab(t) => {
                self.maint.tab = t;
                self.page = Page::Maintenance;
                if t == Tab::Health && self.maint.health.is_none() {
                    return Task::done(Message::Maint(Msg::RunHealth));
                }
            }
            Msg::RefreshConfigs => {
                let suffixes = b.config_suffixes();
                return blocking(
                    move || scan_configs(suffixes),
                    |r| Message::Maint(Msg::ConfigsLoaded(r)),
                );
            }
            Msg::ConfigsLoaded(r) => {
                let keep = match (&r, &self.maint.selected) {
                    (Ok(v), Some(s)) => v.iter().any(|c| &c.path == s).then(|| s.clone()),
                    _ => None,
                };
                let first = match &r {
                    Ok(v) => v.first().map(|c| c.path.clone()),
                    Err(_) => None,
                };
                self.maint.configs = Some(r);
                self.maint.merging = self
                    .maint
                    .merging
                    .take()
                    .filter(|(p, _)| keep.as_ref() == Some(p));
                match keep.or(first) {
                    Some(path) => return Task::done(Message::Maint(Msg::Select(path))),
                    None => {
                        self.maint.selected = None;
                        self.maint.diff = None;
                    }
                }
            }
            Msg::Select(path) => {
                self.maint.selected = Some(path.clone());
                self.maint.diff = None;
                let Some(c) = self.config_file(&path).cloned() else {
                    return Task::none();
                };
                return blocking(
                    move || diff(&c),
                    move |r| Message::Maint(Msg::DiffLoaded(path.clone(), r)),
                );
            }
            Msg::DiffLoaded(path, r) => {
                if self.maint.selected.as_ref() == Some(&path) {
                    self.maint.diff = Some(r);
                }
            }
            Msg::KeepMine(path) => {
                let Some(c) = self.config_file(&path).cloned() else {
                    return Task::none();
                };
                let (title, explain) = match c.kind {
                    ConfigKind::New => (
                        format!("Keep your {}", c.original),
                        "Deletes the new default file the update brought. Your current file stays as it is.".to_string(),
                    ),
                    ConfigKind::Saved => (
                        format!("Delete {}", c.path),
                        "Deletes the copy of your old settings that was saved when the package was removed.".to_string(),
                    ),
                };
                let prep = Prepared {
                    title: title.clone(),
                    explain: explain.clone(),
                    command: format!("rm -f {}", quote(&c.path)),
                    root: true,
                };
                return self.request(title, explain, vec![prep], JobKind::Configs, None);
            }
            Msg::UseNew(path) => {
                let Some(c) = self.config_file(&path).cloned() else {
                    return Task::none();
                };
                let (o, n) = (quote(&c.original), quote(&c.path));
                let prep = Prepared {
                    title: format!("Use the new {}", c.original),
                    explain: format!(
                        "Replaces your file with the new default. Your current version is kept as {}.pakt-old.",
                        c.original
                    ),
                    command: format!("cp -a {o} {o}.pakt-old && mv -f {n} {o}"),
                    root: true,
                };
                let (t, e) = (prep.title.clone(), prep.explain.clone());
                return self.request(t, e, vec![prep], JobKind::Configs, None);
            }
            Msg::Restore(path) => {
                let Some(c) = self.config_file(&path).cloned() else {
                    return Task::none();
                };
                let (o, n) = (quote(&c.original), quote(&c.path));
                let command = if c.original_exists {
                    format!("cp -a {o} {o}.pakt-old && mv -f {n} {o}")
                } else {
                    format!("mv {n} {o}")
                };
                let prep = Prepared {
                    title: format!("Restore {}", c.original),
                    explain: "Puts your saved settings back in place.".into(),
                    command,
                    root: true,
                };
                let (t, e) = (prep.title.clone(), prep.explain.clone());
                return self.request(t, e, vec![prep], JobKind::Configs, None);
            }
            Msg::Merge(path) => {
                let Some(c) = self.config_file(&path).cloned() else {
                    return Task::none();
                };
                let Some(tool) = merge_tool() else {
                    return Task::done(Message::Maint(Msg::InstallMergeTool));
                };
                // Merge into an editable copy; apply it as admin afterwards.
                let text = match std::fs::read_to_string(&c.original) {
                    Ok(t) => t,
                    Err(e) => {
                        self.notice = Some(format!(
                            "Can't read {} as your user ({e}). Use \"Keep mine\" or \"Use new\" instead.",
                            c.original
                        ));
                        return Task::none();
                    }
                };
                let name = Path::new(&c.original)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "config".into());
                match write_temp(&format!("merged-{name}"), &text) {
                    Ok(tmp) => {
                        if let Err(e) = crate::features::launch(tool, &[&tmp, &c.path]) {
                            self.notice = Some(e);
                        } else {
                            self.maint.merging = Some((c.path.clone(), tmp));
                        }
                    }
                    Err(e) => self.notice = Some(format!("Couldn't make a copy to merge: {e}")),
                }
            }
            Msg::InstallMergeTool => {
                if let Some(prep) = self.prepare(&b, "install", self.vars(vec!["meld".into()])) {
                    let mut steps = vec![prep];
                    steps[0].explain = "Installs Meld, which shows both files side by side so you can copy over the changes you want.".into();
                    return self.request(
                        "Install Meld to merge files".into(),
                        steps[0].explain.clone(),
                        steps,
                        JobKind::Other,
                        None,
                    );
                }
            }
            Msg::ApplyMerge => {
                let Some((path, tmp)) = self.maint.merging.clone() else {
                    return Task::none();
                };
                let Some(c) = self.config_file(&path).cloned() else {
                    return Task::none();
                };
                let (o, n, t) = (quote(&c.original), quote(&c.path), quote(&tmp));
                let prep = Prepared {
                    title: format!("Save merged {}", c.original),
                    explain: format!(
                        "Writes your merged file over {}, then deletes the leftover. The previous version is kept as {}.pakt-old.",
                        c.original, c.original
                    ),
                    // `cat >` keeps the original file's owner and permissions.
                    command: format!("cp -a {o} {o}.pakt-old && cat {t} > {o} && rm -f {n}"),
                    root: true,
                };
                self.maint.merging = None;
                let (ti, e) = (prep.title.clone(), prep.explain.clone());
                return self.request(ti, e, vec![prep], JobKind::Configs, None);
            }
            Msg::CancelMerge => self.maint.merging = None,
            Msg::RunHealth => {
                if self.maint.health_running {
                    return Task::none();
                }
                self.maint.health_running = true;
                return blocking(check_health, |h| Message::Maint(Msg::HealthLoaded(h)));
            }
            Msg::HealthLoaded(h) => {
                self.maint.health_running = false;
                if self.maint.after_update && self.config.notify && self.hidden {
                    let n = h.failed.len() + h.kernel.as_ref().is_some_and(|k| !k.1) as usize;
                    if n > 0 {
                        crate::tray::notify(
                            "After-update check",
                            &format!("{n} thing{} need attention.", if n == 1 { "" } else { "s" }),
                        );
                    }
                }
                self.maint.health = Some(Ok(h));
            }
            Msg::DismissAfterUpdate => self.maint.after_update = false,
            Msg::UnitLog(unit, user) => {
                let scope = if user { "--user " } else { "" };
                let prep = Prepared {
                    title: format!("Log of {unit}"),
                    explain: String::new(),
                    command: format!("journalctl {scope}-u {} -b -n 60 --no-pager", quote(&unit)),
                    root: false,
                };
                return self.start_job(prep.title.clone(), vec![prep], JobKind::Other);
            }
            Msg::RestartUnit(unit, user) => {
                let prep = Prepared {
                    title: format!("Restart {unit}"),
                    explain: "Starts the service again. If it fails again, check its log.".into(),
                    command: if user {
                        format!("systemctl --user restart {}", quote(&unit))
                    } else {
                        format!("systemctl restart {}", quote(&unit))
                    },
                    root: !user,
                };
                let (t, e) = (prep.title.clone(), prep.explain.clone());
                return self.request(t, e, vec![prep], JobKind::Other, None);
            }
            Msg::ShowErrors => {
                let prep = Prepared {
                    title: "Errors since startup".into(),
                    explain: String::new(),
                    command: "journalctl -p 3 -b --no-pager -n 80".into(),
                    root: false,
                };
                return self.start_job(prep.title.clone(), vec![prep], JobKind::Other);
            }
            Msg::StartVerify => {
                let Some(prep) = self.prepare(&b, "verify_all", Vars::default()) else {
                    return Task::none();
                };
                let total = self
                    .installed
                    .by
                    .get(b.name())
                    .and_then(|r| r.as_ref().ok())
                    .map(|v| v.len())
                    .unwrap_or(0);
                self.maint.integrity = Some(Integrity {
                    total,
                    running: true,
                    ..Default::default()
                });
                let t = self.start_job(
                    "Check all package files".into(),
                    vec![prep],
                    JobKind::Verify,
                );
                if let Some(j) = &mut self.job {
                    j.progress.stage = Stage::Checking;
                    j.progress.step = Some((0, total.max(1)));
                    j.progress.current = "Reading files".into();
                }
                return t;
            }
            Msg::Reinstall(names) => {
                if let Some(prep) = self.prepare(&b, "reinstall", self.vars(names)) {
                    return self.request_one(prep, JobKind::Packages);
                }
            }
            Msg::ShowConfigEdits(v) => self.maint.show_config_edits = v,
        }
        Task::none()
    }

    fn config_file(&self, path: &str) -> Option<&ConfigFile> {
        match &self.maint.configs {
            Some(Ok(v)) => v.iter().find(|c| c.path == path),
            _ => None,
        }
    }

    pub fn pending_configs(&self) -> usize {
        match &self.maint.configs {
            Some(Ok(v)) => v.len(),
            _ => 0,
        }
    }

    /// Things the health check found that need attention.
    pub fn health_problems(&self) -> usize {
        match &self.maint.health {
            Some(Ok(h)) => h.failed.len() + h.kernel.as_ref().is_some_and(|k| !k.1) as usize,
            _ => 0,
        }
    }

    /// Feed one output line of a running file check. Returns whether the
    /// line should go to the log.
    pub fn feed_verify(&mut self, line: &str, b: &Arc<dyn Backend>) -> bool {
        let parsed = b.parse_verify(line);
        let Some(i) = &mut self.maint.integrity else {
            return true;
        };
        match parsed {
            VerifyLine::PackageDone => {
                i.checked += 1;
                if let Some(j) = &mut self.job {
                    j.progress.stage = Stage::Checking;
                    j.progress.step = Some((i.checked, i.total.max(i.checked)));
                    j.progress.current = format!(
                        "{} problem{} so far",
                        i.issues
                            .iter()
                            .filter(|x| x.kind <= IssueKind::Metadata)
                            .count(),
                        if i.issues.len() == 1 { "" } else { "s" }
                    );
                }
                false
            }
            VerifyLine::Issue(issue) => {
                let log = issue.kind <= IssueKind::Metadata;
                i.issues.push(issue);
                log
            }
            VerifyLine::Other => {
                let l = line.trim();
                !l.is_empty() && !l.starts_with("backup file") && !l.starts_with("warning:")
            }
        }
    }

    pub fn finish_verify(&mut self, ok: bool) {
        if let Some(i) = &mut self.maint.integrity {
            i.running = false;
            i.finished = true;
            i.ok = ok;
        }
    }
}

/// Find leftover config files under /etc.
fn scan_configs(
    suffixes: &'static [(&'static str, ConfigKind)],
) -> Result<Vec<ConfigFile>, String> {
    if suffixes.is_empty() {
        return Ok(vec![]);
    }
    let mut out = Vec::new();
    let mut stack = vec![std::path::PathBuf::from("/etc")];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let p = e.path();
            if ft.is_dir() {
                stack.push(p);
                continue;
            }
            let s = p.to_string_lossy().into_owned();
            for (suffix, kind) in suffixes {
                if let Some(orig) = s.strip_suffix(suffix) {
                    out.push(ConfigFile {
                        original_exists: Path::new(orig).exists(),
                        original: orig.to_string(),
                        modified: mtime(&p),
                        kind: *kind,
                        path: s.clone(),
                    });
                }
            }
        }
    }
    out.sort_by_key(|c| std::cmp::Reverse(c.modified));
    Ok(out)
}

/// Unified diff from the current file to the leftover one.
fn diff(c: &ConfigFile) -> Result<String, String> {
    if !c.original_exists {
        return std::fs::read_to_string(&c.path)
            .map(|t| t.lines().map(|l| format!("+{l}\n")).collect())
            .map_err(|e| format!("Can't read {} as your user: {e}", c.path));
    }
    let (a, b) = match c.kind {
        ConfigKind::New => ("your file", "new default"),
        ConfigKind::Saved => ("current file", "your saved settings"),
    };
    let out = Command::new("diff")
        .args(["-u", "--label", a, "--label", b])
        .arg(&c.original)
        .arg(&c.path)
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| format!("couldn't run diff: {e}"))?;
    // diff: 0 = same, 1 = different, 2 = trouble.
    match out.status.code() {
        Some(0) => Ok(String::new()),
        Some(1) => Ok(String::from_utf8_lossy(&out.stdout).into_owned()),
        _ => Err(String::from_utf8_lossy(&out.stderr).trim().to_string()),
    }
}

fn check_health() -> Health {
    let mut h = Health {
        checked_at: crate::features::now(),
        ..Default::default()
    };
    if let Ok(out) = Command::new("uname").arg("-r").output() {
        let running = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !running.is_empty() {
            let present = Path::new("/usr/lib/modules").join(&running).exists()
                || !Path::new("/usr/lib/modules").exists();
            h.kernel = Some((running, present));
        }
    }
    for user in [false, true] {
        let mut c = Command::new("systemctl");
        if user {
            c.arg("--user");
        }
        if let Ok(out) = c
            .args(["--failed", "--plain", "--no-legend", "--no-pager"])
            .env("LC_ALL", "C")
            .output()
        {
            for l in String::from_utf8_lossy(&out.stdout).lines() {
                if let Some(name) = l.split_whitespace().next() {
                    h.failed.push(Unit {
                        name: name.trim_start_matches('●').to_string(),
                        user,
                    });
                }
            }
        }
    }
    if let Ok(out) = Command::new("df")
        .args(["-B1", "--output=avail,size", "/"])
        .output()
    {
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(l) = text.lines().nth(1) {
            let n: Vec<u64> = l
                .split_whitespace()
                .filter_map(|x| x.parse().ok())
                .collect();
            if n.len() == 2 {
                h.disk = Some((n[0], n[1]));
            }
        }
    }
    if let Ok(out) = Command::new("journalctl")
        .args([
            "-p",
            "3",
            "-b",
            "-q",
            "--no-pager",
            "-o",
            "cat",
            "-n",
            "999",
        ])
        .output()
        && out.status.success()
    {
        h.journal_errors = Some(String::from_utf8_lossy(&out.stdout).lines().count());
    }
    h
}
