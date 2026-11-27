//! Package-manager backends.
//!
//! Every package manager (pacman, apt, dnf, ...) implements [`Backend`].
//! The GUI only talks to this trait, so adding a new manager means writing
//! one new file in this folder and registering it in [`all_backends`].
//!
//! Two kinds of operations exist:
//! * **Queries** (search, details, list updates, ...) run as the normal user,
//!   block until done, and return parsed data. The GUI runs them on a
//!   background thread.
//! * **Actions** (install, remove, upgrade, clean, ...) change the system.
//!   The backend only supplies *default command templates* for them
//!   ([`Backend::actions`]); the user can override every template in
//!   Settings, and the GUI runs them and streams the output.

pub mod appimage;
pub mod apt;
pub mod flatpak;
pub mod pacman;
pub mod pacman_conf;
pub mod rpm;
pub mod snap;

use std::sync::Arc;

/// One available upgrade.
#[derive(Debug, Clone)]
pub struct Update {
    /// Backend this came from, e.g. "pacman" or "flatpak".
    pub source: &'static str,
    /// Where the new version comes from: "repo", "aur", "flathub", ...
    pub origin: String,
    pub name: String,
    pub old_version: String,
    pub new_version: String,
}

/// How a package ended up installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallReason {
    NotInstalled,
    Explicit,
    Dependency,
}

/// One search result.
#[derive(Debug, Clone)]
pub struct Package {
    pub source: &'static str,
    pub repo: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub reason: InstallReason,
}

/// One installed package.
#[derive(Debug, Clone)]
pub struct InstalledPkg {
    pub source: &'static str,
    pub name: String,
    pub version: String,
    pub description: String,
    pub size_bytes: u64,
    /// Unix timestamp.
    pub install_date: i64,
    pub reason: InstallReason,
    /// Not from any configured repo (AUR builds, manual installs).
    pub foreign: bool,
}

/// Full package information as ordered key/value pairs, straight from the
/// package manager. Kept generic on purpose: every manager has different
/// fields.
#[derive(Debug, Clone)]
pub struct Details {
    pub source: &'static str,
    pub name: String,
    /// Comes from the AUR (install with the AUR helper).
    pub aur: bool,
    pub installed: bool,
    pub fields: Vec<(String, String)>,
}

/// An installed package nothing depends on any more.
#[derive(Debug, Clone)]
pub struct Orphan {
    pub name: String,
    pub size_bytes: u64,
}

/// State of the package download cache.
#[derive(Debug, Clone)]
pub struct CacheInfo {
    pub path: String,
    pub size_bytes: u64,
    pub file_count: usize,
    /// Whether the cache-cleaning tool (e.g. `paccache`) is installed.
    pub cleaner_available: bool,
}

/// A package file in the cache that can be (re)installed, e.g. to downgrade.
#[derive(Debug, Clone)]
pub struct CachedVersion {
    pub version: String,
    pub path: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Installed,
    Upgraded,
    Downgraded,
    Reinstalled,
    Removed,
}

#[derive(Debug, Clone)]
pub struct Change {
    pub kind: ChangeKind,
    pub name: String,
    /// Version text, e.g. "1.0-1" or "1.0-1 -> 1.1-1".
    pub detail: String,
}

/// One past transaction (everything one command changed).
#[derive(Debug, Clone)]
pub struct Transaction {
    pub source: &'static str,
    /// "2024-11-26 10:15"
    pub time: String,
    /// The command that ran, if the log recorded it.
    pub command: String,
    pub changes: Vec<Change>,
}

/// A built-in action and its default command template.
///
/// Placeholders the GUI fills in:
/// `{packages}` selected package names, `{package}` the first one,
/// `{keep}` cache versions to keep, `{file}` a package file path.
#[derive(Debug, Clone, Copy)]
pub struct ActionDef {
    pub id: &'static str,
    pub label: &'static str,
    /// Plain-language explanation shown to basic users.
    pub help: &'static str,
    pub command: &'static str,
    pub root: bool,
}

pub type Result<T> = std::result::Result<T, String>;

/// What a package needs and what needs it.
#[derive(Debug, Clone, Default)]
pub struct Deps {
    /// Package names (version constraints removed).
    pub depends: Vec<String>,
    /// (name, why) pairs.
    pub optional: Vec<(String, String)>,
    pub required_by: Vec<String>,
}

/// A file that belongs to a package.
#[derive(Debug, Clone)]
pub struct FileHit {
    pub package: String,
    /// Absolute path.
    pub path: String,
    /// Package is installed (false for results from the online file lists).
    pub installed: bool,
    /// A config file the package manager tracks (kept on updates).
    pub config: bool,
    pub repo: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum IssueKind {
    /// File is gone.
    Missing,
    /// Contents differ from what the package installed.
    Changed,
    /// Permissions, owner or link target differ.
    Metadata,
    /// A config file you edited. Normal.
    Config,
    /// Couldn't be read without admin rights.
    Unreadable,
}

/// One problem found by a package file check.
#[derive(Debug, Clone)]
pub struct FileIssue {
    pub package: String,
    pub path: String,
    pub kind: IssueKind,
    pub detail: String,
}

/// One line of output from the "check all files" action.
#[derive(Debug, Clone)]
pub enum VerifyLine {
    Issue(FileIssue),
    /// A package has been fully checked (for the progress bar).
    PackageDone,
    Other,
}

/// Leftover config files after updates or removals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigKind {
    /// A new default config the package shipped (.pacnew, .rpmnew, .dpkg-dist).
    New,
    /// Your config, saved when the package was removed (.pacsave, .rpmsave).
    Saved,
}

/// What an install of a named package would use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    /// The normal install action.
    Repo,
    /// Needs the AUR helper.
    Aur,
    NotFound,
}

pub fn unsupported<T>(what: &str) -> Result<T> {
    Err(format!("{what} isn't available for this package manager"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    /// The system package manager (pacman, apt, dnf). One is active.
    System,
    /// An add-on source used alongside it (Flatpak, ...).
    Extra,
}

pub trait Backend: Send + Sync {
    /// Short id, e.g. "pacman". Also used in settings keys.
    fn name(&self) -> &'static str;

    /// Name shown to people, e.g. "Flatpak".
    fn label(&self) -> &'static str {
        self.name()
    }

    fn kind(&self) -> SourceKind {
        SourceKind::System
    }

    /// Extra placeholder values for command templates, e.g. `{helper}`.
    fn vars(&self) -> Vec<(&'static str, String)> {
        vec![]
    }

    /// Optional, e.g. the AUR helper in use.
    fn helper(&self) -> Option<&'static str> {
        None
    }

    /// Is this manager installed on the machine?
    fn available(&self) -> bool;

    // ---- queries (run as user, blocking) ----
    fn check_updates(&self) -> Result<Vec<Update>>;
    fn search(&self, query: &str) -> Result<Vec<Package>>;
    fn details(&self, name: &str) -> Result<Details>;
    fn installed(&self) -> Result<Vec<InstalledPkg>>;
    fn orphans(&self) -> Result<Vec<Orphan>>;
    fn cache_info(&self) -> Result<CacheInfo>;
    fn cached_versions(&self, name: &str) -> Result<Vec<CachedVersion>>;
    /// Most recent transaction first.
    fn history(&self) -> Result<Vec<Transaction>>;

    /// Default command templates for every action the GUI offers.
    fn actions(&self) -> &'static [ActionDef];

    // ---- optional extras (defaults: not supported) ----

    /// Direct dependencies and reverse dependencies.
    fn deps(&self, _name: &str) -> Result<Deps> {
        unsupported("Dependency info")
    }

    /// Files an installed package owns.
    fn files(&self, _name: &str) -> Result<Vec<FileHit>> {
        unsupported("File lists")
    }

    /// Files whose path contains `needle` (or the owner of an absolute
    /// path). `remote` also searches packages that aren't installed.
    fn file_search(&self, _needle: &str, _remote: bool) -> Result<Vec<FileHit>> {
        unsupported("File search")
    }

    /// Older versions downloadable from an archive (path = URL).
    fn archive_versions(&self, _name: &str) -> Result<Vec<CachedVersion>> {
        Ok(vec![])
    }

    /// Parse one line of the `verify_all` action's output.
    fn parse_verify(&self, _line: &str) -> VerifyLine {
        VerifyLine::Other
    }

    /// File suffixes of leftover config files.
    fn config_suffixes(&self) -> &'static [(&'static str, ConfigKind)] {
        &[]
    }

    /// Where each of these package names can be installed from.
    fn availability(&self, names: &[String]) -> Result<Vec<Availability>> {
        Ok(names.iter().map(|_| Availability::Repo).collect())
    }

    /// Command that downloads the file lists `file_search(.., true)` needs.
    fn files_db_action(&self) -> Option<&'static str> {
        None
    }
}

/// Every system package manager Pakt knows, in picker order. The picker
/// greys out the ones that aren't installed.
pub const SYSTEM_MANAGERS: &[&str] = &["pacman", "apt", "dnf", "zypper"];

/// Every backend compiled into the app; the GUI keeps the `available()` ones.
pub fn all_backends(appimage_dir: &str) -> Vec<Arc<dyn Backend>> {
    vec![
        Arc::new(pacman::Pacman::detect()),
        Arc::new(apt::Apt),
        Arc::new(rpm::Rpm::dnf()),
        Arc::new(rpm::Rpm::zypper()),
        Arc::new(flatpak::Flatpak),
        Arc::new(snap::Snap),
        Arc::new(appimage::AppImage::new(appimage_dir)),
    ]
}

/// Package name from a dependency string: "glibc>=2.38: why" -> "glibc".
pub fn dep_name(s: &str) -> &str {
    let s = s.trim();
    let end = s.find(['<', '>', '=', ':', ' ', '(']).unwrap_or(s.len());
    &s[..end]
}

/// Like `run_capture` but keeps stdout even when the exit code isn't 0
/// (many tools return 1 for "nothing found").
pub(crate) fn run_lenient(program: &str, args: &[&str]) -> String {
    std::process::Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

/// Total size and file count of a directory tree.
pub(crate) fn dir_size(path: &std::path::Path) -> (u64, usize) {
    let mut size = 0;
    let mut count = 0;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let Ok(meta) = e.metadata() else { continue };
            if meta.is_dir() {
                stack.push(e.path());
            } else {
                size += meta.len();
                count += 1;
            }
        }
    }
    (size, count)
}

/// Lines of `key: value` (or `key : value`) into pairs; indented lines
/// continue the previous value.
pub(crate) fn key_values(out: &str) -> Vec<(String, String)> {
    let mut fields: Vec<(String, String)> = Vec::new();
    for line in out.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if line.starts_with(char::is_whitespace) {
            if let Some((_, v)) = fields.last_mut() {
                if !v.is_empty() {
                    v.push(' ');
                }
                v.push_str(line.trim());
            }
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            fields.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    fields
}

/// Unix time of a file's last change.
pub(crate) fn mtime(path: &std::path::Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Run a command as the current user and return stdout, or stderr on failure.
pub(crate) fn run_capture(program: &str, args: &[&str]) -> Result<String> {
    let out = std::process::Command::new(program)
        .args(args)
        .env("LC_ALL", "C") // stable, parseable English output
        .output()
        .map_err(|e| format!("could not run {program}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// Is `program` on PATH?
pub fn has_program(program: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|p| p.join(program).is_file()))
        .unwrap_or(false)
}

/// "12.3 MB" / "1.2 GiB" -> bytes (decimal and binary units).
pub fn parse_size(s: &str) -> u64 {
    let s = s.trim().replace('\u{a0}', " ");
    let (num, unit) = match s.find(|c: char| c.is_alphabetic()) {
        Some(i) => (s[..i].trim(), s[i..].trim()),
        None => (s.as_str(), "B"),
    };
    let n: f64 = num.replace(',', ".").parse().unwrap_or(0.0);
    let mult = match unit {
        "kB" | "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        "KiB" => 1024.0,
        "MiB" => 1024.0 * 1024.0,
        "GiB" => 1024.0 * 1024.0 * 1024.0,
        "TiB" => 1024.0f64.powi(4),
        _ => 1.0,
    };
    (n * mult) as u64
}

/// Human-readable byte size, e.g. "1.4 GiB".
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[i])
    }
}

/// Unix timestamp -> "2024-11-26" (UTC, no extra dependency needed).
pub fn format_date(ts: i64) -> String {
    let days = ts.div_euclid(86_400);
    // Civil-from-days algorithm (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn date() {
        assert_eq!(super::format_date(0), "1970-01-01");
        assert_eq!(super::format_date(1_732_579_200), "2024-11-26");
    }
}
