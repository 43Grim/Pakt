//! Arch Linux `pacman` backend (plus `checkupdates` and `paccache` from
//! the `pacman-contrib` package when they are installed).

use super::*;
use std::collections::HashSet;
use std::path::Path;
use std::process::Command;

pub struct Pacman {
    /// AUR helper found on the system (paru or yay).
    helper: Option<&'static str>,
}

impl Pacman {
    pub fn detect() -> Self {
        let helper = ["paru", "yay"].into_iter().find(|h| has_program(h));
        Self { helper }
    }
}

const ACTIONS: &[ActionDef] = &[
    ActionDef {
        id: "upgrade",
        label: "Update everything",
        help: "Downloads and installs every available update.",
        command: "pacman -Syu --noconfirm",
        root: true,
    },
    ActionDef {
        id: "install",
        label: "Install",
        help: "Installs the selected packages and anything they need.",
        command: "pacman -S --needed --noconfirm {packages}",
        root: true,
    },
    ActionDef {
        id: "reinstall",
        label: "Reinstall",
        help: "Installs the same version again, which repairs missing or broken files.",
        command: "pacman -S --noconfirm {packages}",
        root: true,
    },
    ActionDef {
        id: "remove",
        label: "Remove",
        help: "Uninstalls the selected packages and dependencies nothing else needs.",
        command: "pacman -Rs --noconfirm {packages}",
        root: true,
    },
    ActionDef {
        id: "remove_orphans",
        label: "Remove unused packages",
        help: "Uninstalls packages that were pulled in as dependencies but are no longer needed.",
        command: "pacman -Rns --noconfirm {packages}",
        root: true,
    },
    ActionDef {
        id: "clean_cache",
        label: "Clean package cache",
        help: "Deletes old downloaded package files, keeping the newest few of each.",
        command: "paccache -rk{keep}",
        root: true,
    },
    ActionDef {
        id: "clean_uninstalled",
        label: "Clean cache of removed packages",
        help: "Deletes downloaded files of packages that are no longer installed.",
        command: "paccache -ruk0",
        root: true,
    },
    ActionDef {
        id: "downgrade",
        label: "Install older version",
        help: "Installs a previously downloaded version of this package from the cache.",
        command: "pacman -U --noconfirm {file}",
        root: true,
    },
    ActionDef {
        id: "mark_explicit",
        label: "Mark as explicitly installed",
        help: "Tells pacman you want this package, so it is never treated as unused.",
        command: "pacman -D --asexplicit {packages}",
        root: true,
    },
    ActionDef {
        id: "mark_dependency",
        label: "Mark as dependency",
        help: "Tells pacman this package is only a dependency, so it can be cleaned up once unused.",
        command: "pacman -D --asdeps {packages}",
        root: true,
    },
    ActionDef {
        id: "list_files",
        label: "List files",
        help: "Shows every file the package installed.",
        command: "pacman -Ql {packages}",
        root: false,
    },
    ActionDef {
        id: "verify",
        label: "Check files",
        help: "Checks that the package's files are present and unmodified.",
        command: "pacman -Qkk {packages}",
        root: false,
    },
    ActionDef {
        id: "aur_install",
        label: "Install from AUR",
        help: "Builds and installs the packages from the AUR with your AUR helper. You may be asked for your password more than once.",
        command: "{helper} -S --needed --noconfirm --sudo pkexec {helper_flags} {packages}",
        root: false,
    },
    ActionDef {
        id: "aur_upgrade",
        label: "Update AUR packages",
        help: "Rebuilds AUR packages that have a newer version.",
        command: "{helper} -Sua --noconfirm --sudo pkexec {helper_flags}",
        root: false,
    },
    ActionDef {
        id: "rank_mirrors",
        label: "Rank mirrors",
        help: "Tests recent mirrors and saves the fastest ones, so downloads are quicker. The old list is kept as mirrorlist.bak.",
        command: "cp /etc/pacman.d/mirrorlist /etc/pacman.d/mirrorlist.bak && reflector --latest {count} --protocol https --sort rate {country} --save /etc/pacman.d/mirrorlist",
        root: true,
    },
    ActionDef {
        id: "write_conf",
        label: "Save pacman options",
        help: "Writes your changes to /etc/pacman.conf. The old file is kept as pacman.conf.bak.",
        command: "cp /etc/pacman.conf /etc/pacman.conf.bak && install -m644 {file} /etc/pacman.conf",
        root: true,
    },
    ActionDef {
        id: "verify_all",
        label: "Check all package files",
        help: "Compares every installed file with what its package installed. Takes a few minutes.",
        command: "pacman -Qkk",
        root: false,
    },
    ActionDef {
        id: "sync_files",
        label: "Download file lists",
        help: "Downloads the list of files in every package, so you can search packages you don't have.",
        command: "pacman -Fy",
        root: true,
    },
    ActionDef {
        id: "refresh_keys",
        label: "Fix keyring",
        help: "Updates the Arch Linux signing keys. Fixes 'invalid or corrupted package (PGP signature)' errors.",
        command: "pacman -Sy --needed --noconfirm archlinux-keyring",
        root: true,
    },
];

impl Backend for Pacman {
    fn name(&self) -> &'static str {
        "pacman"
    }

    fn label(&self) -> &'static str {
        "Arch repos"
    }

    fn helper(&self) -> Option<&'static str> {
        self.helper
    }

    fn vars(&self) -> Vec<(&'static str, String)> {
        let flags = match self.helper {
            Some("paru") => "--skipreview",
            Some("yay") => "--answerdiff None --answerclean None --answeredit None",
            _ => "",
        };
        vec![
            ("helper", self.helper.unwrap_or("paru").to_string()),
            ("helper_flags", flags.to_string()),
        ]
    }

    fn available(&self) -> bool {
        has_program("pacman")
    }

    fn actions(&self) -> &'static [ActionDef] {
        ACTIONS
    }

    fn check_updates(&self) -> Result<Vec<Update>> {
        // `checkupdates` syncs a temporary copy of the database, so it works
        // without root and without the risk of a partial upgrade. Exit code
        // 2 means "no updates". Without it, fall back to `pacman -Qu`, which
        // only knows about the last time the databases were synced.
        let (program, args): (&str, &[&str]) = if has_program("checkupdates") {
            ("checkupdates", &[])
        } else {
            ("pacman", &["-Qu"])
        };
        let out = Command::new(program)
            .args(args)
            .env("LC_ALL", "C")
            .output()
            .map_err(|e| format!("could not run {program}: {e}"))?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        let code = out.status.code().unwrap_or(-1);
        let none_code = if program == "checkupdates" { 2 } else { 1 };
        if !out.status.success() && !(code == none_code && stdout.trim().is_empty()) {
            return Err(format!(
                "{program} failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        let mut updates = parse_updates(&stdout, "repo");
        if let Some(h) = self.helper {
            // AUR updates; exit code 1 just means none.
            updates.extend(parse_updates(&run_or_empty(h, &["-Qua"]), "aur"));
        }
        Ok(updates)
    }

    fn search(&self, query: &str) -> Result<Vec<Package>> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(vec![]);
        }
        let terms: Vec<&str> = query.split_whitespace().collect();

        let installed = lines_set(run_or_empty("pacman", &["-Qq"]));
        let explicit = lines_set(run_or_empty("pacman", &["-Qqe"]));
        let reason = |name: &str| {
            if explicit.contains(name) {
                InstallReason::Explicit
            } else if installed.contains(name) {
                InstallReason::Dependency
            } else {
                InstallReason::NotInstalled
            }
        };

        // Repo packages (-Ss). Exit code 1 just means "no matches".
        let mut args = vec!["-Ss"];
        args.extend(&terms);
        let mut pkgs = parse_search(&run_or_empty("pacman", &args), &reason);

        // Installed packages that are in no repo (AUR builds, manual installs).
        let mut args = vec!["-Qs"];
        args.extend(&terms);
        let seen: HashSet<String> = pkgs.iter().map(|p| p.name.clone()).collect();
        let local = parse_search(&run_or_empty("pacman", &args), &reason);
        pkgs.extend(
            local
                .into_iter()
                .filter(|p| !seen.contains(&p.name))
                .map(|mut p| {
                    p.repo = "foreign".into();
                    p
                }),
        );
        // AUR, through the helper. An installed AUR package shows up as
        // "aur" instead of "foreign".
        if let Some(h) = self.helper {
            let mut args = vec!["-Ss", "--aur"];
            args.extend(&terms);
            let aur = parse_search(&run_or_empty(h, &args), &reason);
            let aur_names: HashSet<&str> = aur.iter().map(|p| p.name.as_str()).collect();
            pkgs.retain(|p| !(p.repo == "foreign" && aur_names.contains(p.name.as_str())));
            let have: HashSet<String> = pkgs.iter().map(|p| p.name.clone()).collect();
            pkgs.extend(
                aur.into_iter()
                    .filter(|p| !have.contains(&p.name))
                    .map(|mut p| {
                        p.repo = "aur".into();
                        p
                    }),
            );
        }
        Ok(pkgs)
    }

    fn details(&self, name: &str) -> Result<Details> {
        // Prefer local info (has install date, reason, ...) when installed.
        if let Ok(out) = run_capture("pacman", &["-Qi", name]) {
            let foreign = run_capture("pacman", &["-Qqm", name]).is_ok();
            return Ok(Details {
                source: "pacman",
                name: name.to_string(),
                aur: foreign && self.helper.is_some(),
                installed: true,
                fields: parse_info(&out),
            });
        }
        match run_capture("pacman", &["-Si", name]) {
            Ok(out) => Ok(Details {
                source: "pacman",
                name: name.to_string(),
                aur: false,
                installed: false,
                fields: parse_info(&out),
            }),
            Err(e) => {
                // Not in the repos: try the AUR.
                let Some(h) = self.helper else { return Err(e) };
                let out = run_capture(h, &["-Si", "--aur", name])?;
                Ok(Details {
                    source: "pacman",
                    name: name.to_string(),
                    aur: true,
                    installed: false,
                    fields: parse_info(&out),
                })
            }
        }
    }

    fn installed(&self) -> Result<Vec<InstalledPkg>> {
        // Reading pacman's local database directly is much faster than
        // `pacman -Qi` and gives exact sizes and timestamps.
        let db = conf_value("DBPath").unwrap_or_else(|| "/var/lib/pacman/".into());
        let local = Path::new(&db).join("local");
        let foreign = lines_set(run_or_empty("pacman", &["-Qqm"]));
        let entries = std::fs::read_dir(&local)
            .map_err(|e| format!("can't read {}: {e}", local.display()))?;
        let mut pkgs = Vec::new();
        for e in entries.flatten() {
            let Ok(desc) = std::fs::read_to_string(e.path().join("desc")) else {
                continue;
            };
            if let Some(mut p) = parse_desc(&desc) {
                p.foreign = foreign.contains(&p.name);
                pkgs.push(p);
            }
        }
        pkgs.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(pkgs)
    }

    fn orphans(&self) -> Result<Vec<Orphan>> {
        // -Qdtq: installed as dependency (d), required by nothing (t), quiet.
        let names: Vec<String> = run_or_empty("pacman", &["-Qdtq"])
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();
        if names.is_empty() {
            return Ok(vec![]);
        }
        let mut args = vec!["-Qi"];
        args.extend(names.iter().map(String::as_str));
        let info = run_capture("pacman", &args)?;
        let mut orphans = Vec::new();
        for block in info.split("\n\n") {
            let fields = parse_info(block);
            let get = |k: &str| {
                fields
                    .iter()
                    .find(|(key, _)| key == k)
                    .map(|(_, v)| v.clone())
            };
            if let Some(name) = get("Name") {
                let size = get("Installed Size").map(|s| parse_size(&s)).unwrap_or(0);
                orphans.push(Orphan {
                    name,
                    size_bytes: size,
                });
            }
        }
        orphans.sort_by_key(|o| std::cmp::Reverse(o.size_bytes));
        Ok(orphans)
    }

    fn cache_info(&self) -> Result<CacheInfo> {
        let path = cache_dir();
        let (size_bytes, file_count) = dir_size(Path::new(&path));
        Ok(CacheInfo {
            path,
            size_bytes,
            file_count,
            cleaner_available: has_program("paccache"),
        })
    }

    fn cached_versions(&self, name: &str) -> Result<Vec<CachedVersion>> {
        let dir = cache_dir();
        let mut out = Vec::new();
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Ok(out);
        };
        for e in entries.flatten() {
            let file = e.file_name().to_string_lossy().into_owned();
            if let Some((pkg, version)) = split_pkg_filename(&file)
                && pkg == name
            {
                out.push(CachedVersion {
                    version,
                    path: e.path().to_string_lossy().into_owned(),
                    size_bytes: e.metadata().map(|m| m.len()).unwrap_or(0),
                });
            }
        }
        out.sort_by(|a, b| b.version.cmp(&a.version));
        Ok(out)
    }

    fn history(&self) -> Result<Vec<Transaction>> {
        let path = conf_value("LogFile").unwrap_or_else(|| "/var/log/pacman.log".into());
        let log = std::fs::read_to_string(&path).map_err(|e| format!("can't read {path}: {e}"))?;
        Ok(parse_log(&log))
    }

    fn deps(&self, name: &str) -> Result<Deps> {
        let out = run_capture("pacman", &["-Qi", name])
            .or_else(|_| run_capture("pacman", &["-Si", name]))
            .or_else(|e| match self.helper {
                Some(h) => run_capture(h, &["-Si", "--aur", name]),
                None => Err(e),
            })?;
        Ok(deps_from_info(&parse_info(&out)))
    }

    fn files(&self, name: &str) -> Result<Vec<FileHit>> {
        let db = local_db();
        let entries =
            std::fs::read_dir(&db).map_err(|e| format!("can't read {}: {e}", db.display()))?;
        for e in entries.flatten() {
            let dir = e.file_name().to_string_lossy().into_owned();
            if pkg_from_dir(&dir) != Some(name) {
                continue;
            }
            let text = std::fs::read_to_string(e.path().join("files")).unwrap_or_default();
            let (files, backup) = parse_files(&text);
            return Ok(files
                .into_iter()
                .map(|f| FileHit {
                    package: name.to_string(),
                    config: backup.contains(&f),
                    path: format!("/{f}"),
                    installed: true,
                    repo: String::new(),
                })
                .collect());
        }
        Err(format!("{name} isn't installed"))
    }

    fn file_search(&self, needle: &str, remote: bool) -> Result<Vec<FileHit>> {
        const LIMIT: usize = 3000;
        let needle = needle.trim();
        if needle.is_empty() {
            return Ok(vec![]);
        }
        let lower = needle.to_lowercase();
        let absolute = needle.starts_with('/');
        let mut hits = Vec::new();
        let db = local_db();
        if let Ok(entries) = std::fs::read_dir(&db) {
            for e in entries.flatten() {
                let dir = e.file_name().to_string_lossy().into_owned();
                let Some(pkg) = pkg_from_dir(&dir) else {
                    continue;
                };
                let Ok(text) = std::fs::read_to_string(e.path().join("files")) else {
                    continue;
                };
                let (files, backup) = parse_files(&text);
                for f in files {
                    if f.ends_with('/') {
                        continue;
                    }
                    let path = format!("/{f}");
                    let hit = if absolute {
                        path.starts_with(needle)
                    } else {
                        path.to_lowercase().contains(&lower)
                    };
                    if hit && hits.len() < LIMIT {
                        hits.push(FileHit {
                            package: pkg.to_string(),
                            config: backup.contains(&f),
                            path,
                            installed: true,
                            repo: "local".into(),
                        });
                    }
                }
            }
        }
        if remote {
            let installed = lines_set(run_or_empty("pacman", &["-Qq"]));
            let out = Command::new("pacman")
                .args(["-F", "--machinereadable", "--", needle])
                .env("LC_ALL", "C")
                .output()
                .map_err(|e| format!("could not run pacman: {e}"))?;
            let err = String::from_utf8_lossy(&out.stderr);
            if err.contains("database file") && err.contains("does not exist") {
                return Err("NOFILESDB".into());
            }
            let seen: HashSet<(String, String)> = hits
                .iter()
                .map(|h| (h.package.clone(), h.path.clone()))
                .collect();
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let parts: Vec<&str> = line.split('\0').collect();
                if parts.len() < 4 || hits.len() >= LIMIT {
                    continue;
                }
                let path = format!("/{}", parts[3]);
                if path.ends_with('/') || seen.contains(&(parts[1].to_string(), path.clone())) {
                    continue;
                }
                hits.push(FileHit {
                    package: parts[1].to_string(),
                    installed: installed.contains(parts[1]),
                    config: false,
                    path,
                    repo: parts[0].to_string(),
                });
            }
        }
        Ok(hits)
    }

    fn files_db_action(&self) -> Option<&'static str> {
        Some("sync_files")
    }

    fn archive_versions(&self, name: &str) -> Result<Vec<CachedVersion>> {
        let first = name.chars().next().ok_or("empty name")?;
        let url = format!("https://archive.archlinux.org/packages/{first}/{name}/");
        let html = run_capture("curl", &["-fsSL", "--max-time", "15", &url])
            .map_err(|e| format!("Couldn't reach the Arch Linux Archive: {e}"))?;
        Ok(parse_archive(&html, name, &url))
    }

    fn parse_verify(&self, line: &str) -> VerifyLine {
        parse_verify_line(line)
    }

    fn config_suffixes(&self) -> &'static [(&'static str, ConfigKind)] {
        &[
            (".pacnew", ConfigKind::New),
            (".pacsave", ConfigKind::Saved),
        ]
    }

    fn availability(&self, names: &[String]) -> Result<Vec<Availability>> {
        let found_in = |program: &str, extra: &[&str]| -> HashSet<String> {
            let mut args = vec!["-Si"];
            args.extend(extra);
            args.extend(names.iter().map(String::as_str));
            run_or_empty(program, &args)
                .lines()
                .filter_map(|l| l.strip_prefix("Name"))
                .filter_map(|l| l.split_once(':').map(|(_, v)| v.trim().to_string()))
                .collect()
        };
        let repo = found_in("pacman", &[]);
        let aur = match self.helper {
            Some(h) if names.iter().any(|n| !repo.contains(n)) => found_in(h, &["--aur"]),
            _ => HashSet::new(),
        };
        Ok(names
            .iter()
            .map(|n| {
                if repo.contains(n) {
                    Availability::Repo
                } else if aur.contains(n) {
                    Availability::Aur
                } else {
                    Availability::NotFound
                }
            })
            .collect())
    }
}

fn local_db() -> std::path::PathBuf {
    let db = conf_value("DBPath").unwrap_or_else(|| "/var/lib/pacman/".into());
    Path::new(&db).join("local")
}

/// "bash-5.2.037-1" -> "bash".
fn pkg_from_dir(dir: &str) -> Option<&str> {
    let mut it = dir.rsplitn(3, '-');
    it.next()?;
    it.next()?;
    it.next()
}

/// A local db `files` file -> (paths, backup paths), without leading '/'.
fn parse_files(text: &str) -> (Vec<String>, HashSet<String>) {
    let mut files = Vec::new();
    let mut backup = HashSet::new();
    let mut section = "";
    for line in text.lines() {
        let l = line.trim_end();
        if l.starts_with('%') && l.ends_with('%') {
            section = if l == "%FILES%" {
                "files"
            } else if l == "%BACKUP%" {
                "backup"
            } else {
                ""
            };
            continue;
        }
        if l.is_empty() {
            continue;
        }
        match section {
            "files" => files.push(l.to_string()),
            "backup" => {
                backup.insert(l.split('\t').next().unwrap_or(l).to_string());
            }
            _ => {}
        }
    }
    (files, backup)
}

fn deps_from_info(fields: &[(String, String)]) -> Deps {
    let get = |k: &str| {
        fields
            .iter()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.as_str())
            .unwrap_or("None")
    };
    let words = |v: &str| -> Vec<String> {
        if v.trim() == "None" {
            return vec![];
        }
        v.split_whitespace()
            .map(|w| dep_name(w).to_string())
            .filter(|w| !w.is_empty())
            .collect()
    };
    let optional = get("Optional Deps")
        .lines()
        .filter(|l| l.trim() != "None" && !l.trim().is_empty())
        .map(|l| {
            let l = l.trim().trim_end_matches("[installed]").trim();
            match l.split_once(':') {
                Some((n, why)) => (dep_name(n).to_string(), why.trim().to_string()),
                None => (dep_name(l).to_string(), String::new()),
            }
        })
        .collect();
    Deps {
        depends: words(get("Depends On")),
        optional,
        required_by: words(get("Required By")),
    }
}

/// Package links from an Arch Linux Archive directory listing.
fn parse_archive(html: &str, name: &str, base: &str) -> Vec<CachedVersion> {
    let mut out: Vec<CachedVersion> = Vec::new();
    for part in html.split("href=\"").skip(1) {
        let Some(file) = part.split('"').next() else {
            continue;
        };
        if file.ends_with(".sig") {
            continue;
        }
        let arch_ok = file.contains("-x86_64.pkg") || file.contains("-any.pkg");
        if let Some((pkg, version)) = split_pkg_filename(file)
            && pkg == name
            && arch_ok
            && !out.iter().any(|c| c.version == version)
        {
            out.push(CachedVersion {
                version,
                path: format!("{base}{file}"),
                size_bytes: 0,
            });
        }
    }
    out.reverse(); // listing is oldest first
    out.truncate(40);
    out
}

fn parse_verify_line(line: &str) -> VerifyLine {
    let line = line.trim();
    if line.contains(" total files,") {
        return VerifyLine::PackageDone;
    }
    let (rest, config) = if let Some(r) = line.strip_prefix("warning: ") {
        (r, false)
    } else if let Some(r) = line.strip_prefix("backup file: ") {
        (r, true)
    } else {
        return VerifyLine::Other;
    };
    let Some((pkg, rest)) = rest.split_once(": ") else {
        return VerifyLine::Other;
    };
    let Some(open) = rest.rfind(" (") else {
        return VerifyLine::Other;
    };
    let path = &rest[..open];
    let reason = rest[open + 2..].trim_end_matches(')');
    let kind = if reason.contains("Permission denied") {
        IssueKind::Unreadable
    } else if reason.contains("No such file") {
        IssueKind::Missing
    } else if reason.contains("Modification time") {
        return VerifyLine::Other; // harmless on its own
    } else if config {
        IssueKind::Config
    } else if reason.contains("checksum") || reason.contains("Size mismatch") {
        IssueKind::Changed
    } else {
        IssueKind::Metadata
    };
    VerifyLine::Issue(FileIssue {
        package: pkg.to_string(),
        path: path.to_string(),
        kind,
        detail: reason.to_string(),
    })
}

// ---------------------------------------------------------------- helpers

/// Run a query and return stdout even if the exit code was non-zero
/// (pacman returns 1 for "nothing found", which is not an error for us).
fn run_or_empty(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

/// First value of a pacman.conf setting, via `pacman-conf`.
fn conf_value(key: &str) -> Option<String> {
    run_capture("pacman-conf", &[key])
        .ok()
        .and_then(|s| s.lines().next().map(|l| l.trim().to_string()))
        .filter(|s| !s.is_empty())
}

fn cache_dir() -> String {
    conf_value("CacheDir").unwrap_or_else(|| "/var/cache/pacman/pkg/".into())
}

fn lines_set(s: String) -> HashSet<String> {
    s.lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

/// `name old -> new` (pacman -Qu may append ` [ignored]`).
fn parse_updates(out: &str, origin: &str) -> Vec<Update> {
    out.lines()
        .filter_map(|line| {
            let mut it = line.split_whitespace();
            let name = it.next()?;
            let old = it.next()?;
            if it.next()? != "->" {
                return None;
            }
            let new = it.next()?;
            Some(Update {
                source: "pacman",
                origin: origin.into(),
                name: name.into(),
                old_version: old.into(),
                new_version: new.into(),
            })
        })
        .collect()
}

/// Parse `pacman -Ss` / `-Qs` output:
/// ```text
/// extra/firefox 120.0-1 (group) [installed]
///     Fast, Private & Safe Web Browser
/// ```
fn parse_search(out: &str, reason: &dyn Fn(&str) -> InstallReason) -> Vec<Package> {
    let mut pkgs: Vec<Package> = Vec::new();
    for line in out.lines() {
        if line.starts_with(char::is_whitespace) {
            if let Some(last) = pkgs.last_mut() {
                if !last.description.is_empty() {
                    last.description.push(' ');
                }
                last.description.push_str(line.trim());
            }
            continue;
        }
        let mut parts = line.split_whitespace();
        let (Some(full), Some(version)) = (parts.next(), parts.next()) else {
            continue;
        };
        let (repo, name) = full.split_once('/').unwrap_or(("", full));
        pkgs.push(Package {
            source: "pacman",
            repo: repo.into(),
            name: name.into(),
            version: version.into(),
            description: String::new(),
            reason: reason(name),
        });
    }
    pkgs
}

/// Parse `Key   : value` blocks from `pacman -Qi/-Si`. Indented lines
/// continue the previous value (e.g. Optional Deps).
fn parse_info(out: &str) -> Vec<(String, String)> {
    let mut fields: Vec<(String, String)> = Vec::new();
    for line in out.lines() {
        if line.trim().is_empty() {
            if !fields.is_empty() {
                break; // only the first block (-Si can print several repos)
            }
            continue;
        }
        if line.starts_with(char::is_whitespace) {
            if let Some((_, v)) = fields.last_mut() {
                v.push('\n');
                v.push_str(line.trim());
            }
        } else if let Some((k, v)) = line.split_once(" : ") {
            fields.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    fields
}

/// Parse a `local/<pkg>/desc` file from pacman's database.
fn parse_desc(desc: &str) -> Option<InstalledPkg> {
    let mut p = InstalledPkg {
        source: "pacman",
        name: String::new(),
        version: String::new(),
        description: String::new(),
        size_bytes: 0,
        install_date: 0,
        reason: InstallReason::Explicit, // no %REASON% section = explicit
        foreign: false,
    };
    let mut lines = desc.lines();
    while let Some(line) = lines.next() {
        let mut next = || lines.next().unwrap_or("").trim().to_string();
        match line.trim() {
            "%NAME%" => p.name = next(),
            "%VERSION%" => p.version = next(),
            "%DESC%" => p.description = next(),
            "%SIZE%" => p.size_bytes = next().parse().unwrap_or(0),
            "%INSTALLDATE%" => p.install_date = next().parse().unwrap_or(0),
            "%REASON%" if next() == "1" => p.reason = InstallReason::Dependency,
            _ => {}
        }
    }
    (!p.name.is_empty()).then_some(p)
}

/// "firefox-120.0-1-x86_64.pkg.tar.zst" -> ("firefox", "120.0-1").
fn split_pkg_filename(file: &str) -> Option<(String, String)> {
    let idx = file.find(".pkg.tar")?;
    if file.ends_with(".sig") || file.ends_with(".part") {
        return None;
    }
    let stem = &file[..idx];
    let mut parts = stem.rsplitn(4, '-');
    let _arch = parts.next()?;
    let rel = parts.next()?;
    let ver = parts.next()?;
    let name = parts.next()?;
    Some((name.to_string(), format!("{ver}-{rel}")))
}

/// Parse /var/log/pacman.log into transactions, newest first.
fn parse_log(log: &str) -> Vec<Transaction> {
    let mut txns: Vec<Transaction> = Vec::new();
    let mut pending_cmd: Option<String> = None;
    let mut open = false;
    for line in log.lines() {
        let Some(rest) = line.strip_prefix('[') else {
            continue;
        };
        let Some((ts, rest)) = rest.split_once("] ") else {
            continue;
        };
        let time: String = ts.chars().take(16).collect::<String>().replace('T', " ");
        if let Some(cmd) = rest.strip_prefix("[PACMAN] Running '") {
            pending_cmd = Some(cmd.trim_end_matches('\'').to_string());
            continue;
        }
        let Some(msg) = rest.strip_prefix("[ALPM] ") else {
            continue;
        };
        if msg.starts_with("transaction started") {
            txns.push(Transaction {
                source: "pacman",
                time,
                command: pending_cmd.take().unwrap_or_default(),
                changes: vec![],
            });
            open = true;
            continue;
        }
        if msg.starts_with("transaction completed") || msg.starts_with("transaction failed") {
            open = false;
            continue;
        }
        let kinds = [
            ("installed ", ChangeKind::Installed),
            ("upgraded ", ChangeKind::Upgraded),
            ("downgraded ", ChangeKind::Downgraded),
            ("reinstalled ", ChangeKind::Reinstalled),
            ("removed ", ChangeKind::Removed),
        ];
        for (prefix, kind) in kinds {
            if let Some(body) = msg.strip_prefix(prefix) {
                let (name, detail) = body.split_once(' ').unwrap_or((body, ""));
                let detail = detail.trim_start_matches('(').trim_end_matches(')');
                if !open || txns.is_empty() {
                    txns.push(Transaction {
                        source: "pacman",
                        time: time.clone(),
                        command: String::new(),
                        changes: vec![],
                    });
                    open = true;
                }
                txns.last_mut().unwrap().changes.push(Change {
                    kind,
                    name: name.to_string(),
                    detail: detail.to_string(),
                });
                break;
            }
        }
    }
    txns.retain(|t| !t.changes.is_empty());
    txns.reverse();
    txns.truncate(500);
    txns
}

/// "12.34 MiB" -> bytes.
fn parse_size(s: &str) -> u64 {
    let mut it = s.split_whitespace();
    let n: f64 = it.next().and_then(|n| n.parse().ok()).unwrap_or(0.0);
    let mult = match it.next().unwrap_or("B") {
        "KiB" => 1024.0,
        "MiB" => 1024.0 * 1024.0,
        "GiB" => 1024.0 * 1024.0 * 1024.0,
        "TiB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => 1.0,
    };
    (n * mult) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_lines() {
        match parse_verify_line("warning: mesa: /usr/share/x.conf (No such file or directory)") {
            VerifyLine::Issue(i) => {
                assert_eq!(i.package, "mesa");
                assert_eq!(i.path, "/usr/share/x.conf");
                assert_eq!(i.kind, IssueKind::Missing);
            }
            other => panic!("{other:?}"),
        }
        match parse_verify_line("backup file: base: /etc/pacman.conf (SHA256 checksum mismatch)") {
            VerifyLine::Issue(i) => assert_eq!(i.kind, IssueKind::Config),
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            parse_verify_line("warning: a: /x (Modification time mismatch)"),
            VerifyLine::Other
        ));
        assert!(matches!(
            parse_verify_line("bash: 120 total files, 0 altered files"),
            VerifyLine::PackageDone
        ));
    }

    #[test]
    fn local_files() {
        assert_eq!(pkg_from_dir("gtk3-1:3.24.43-4"), Some("gtk3"));
        assert_eq!(pkg_from_dir("lib32-glibc-2.40-1"), Some("lib32-glibc"));
        let (f, b) =
            parse_files("%FILES%\netc/\netc/a.conf\nusr/bin/x\n\n%BACKUP%\netc/a.conf\tabc\n");
        assert_eq!(f, vec!["etc/", "etc/a.conf", "usr/bin/x"]);
        assert!(b.contains("etc/a.conf"));
    }

    #[test]
    fn archive_listing() {
        let html = r#"<a href="vim-9.0-1-x86_64.pkg.tar.zst">a</a><a href="vim-9.0-1-x86_64.pkg.tar.zst.sig">s</a><a href="vim-9.1-1-x86_64.pkg.tar.zst">b</a><a href="vim-runtime-9.1-1-x86_64.pkg.tar.zst">c</a>"#;
        let v = parse_archive(html, "vim", "https://a/v/");
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].version, "9.1-1");
        assert_eq!(v[0].path, "https://a/v/vim-9.1-1-x86_64.pkg.tar.zst");
    }

    #[test]
    fn deps_info() {
        let fields = vec![
            ("Depends On".to_string(), "dbus  nss>=3.1".to_string()),
            (
                "Optional Deps".to_string(),
                "hunspell: spelling\nlibnotify: notes [installed]".to_string(),
            ),
            ("Required By".to_string(), "None".to_string()),
        ];
        let d = deps_from_info(&fields);
        assert_eq!(d.depends, vec!["dbus", "nss"]);
        assert_eq!(
            d.optional[1],
            ("libnotify".to_string(), "notes".to_string())
        );
        assert!(d.required_by.is_empty());
    }

    #[test]
    fn updates() {
        let u = parse_updates(
            "linux 6.6.1-1 -> 6.6.2-1\nvim 9.0-1 -> 9.1-1 [ignored]\n",
            "repo",
        );
        assert_eq!(u.len(), 2);
        assert_eq!(u[0].name, "linux");
        assert_eq!(u[1].new_version, "9.1-1");
    }

    #[test]
    fn search() {
        let out = "extra/firefox 120.0-1 [installed]\n    Fast browser\ncore/base 3-2 (base)\n    Minimal package set\n";
        let p = parse_search(out, &|n| {
            if n == "firefox" {
                InstallReason::Explicit
            } else {
                InstallReason::NotInstalled
            }
        });
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].repo, "extra");
        assert_eq!(p[0].description, "Fast browser");
        assert_eq!(p[0].reason, InstallReason::Explicit);
        assert_eq!(p[1].version, "3-2");
    }

    #[test]
    fn info() {
        let out = "Name            : vim\nVersion         : 9.1-1\nOptional Deps   : python: py\n                  ruby: rb\nInstalled Size  : 4.50 MiB\n\nName : other\n";
        let f = parse_info(out);
        assert_eq!(f.len(), 4);
        assert_eq!(f[2].1, "python: py\nruby: rb");
        assert_eq!(parse_size(&f[3].1), (4.5 * 1024.0 * 1024.0) as u64);
    }

    #[test]
    fn desc() {
        let d = "%NAME%\nlibfoo\n\n%VERSION%\n1.2-1\n\n%DESC%\nA lib\n\n%INSTALLDATE%\n1700000000\n\n%SIZE%\n2048\n\n%REASON%\n1\n";
        let p = parse_desc(d).unwrap();
        assert_eq!(p.name, "libfoo");
        assert_eq!(p.size_bytes, 2048);
        assert_eq!(p.reason, InstallReason::Dependency);
        let p = parse_desc("%NAME%\nvim\n").unwrap();
        assert_eq!(p.reason, InstallReason::Explicit);
    }

    #[test]
    fn filenames() {
        assert_eq!(
            split_pkg_filename("python-pip-24.0-1-any.pkg.tar.zst"),
            Some(("python-pip".into(), "24.0-1".into()))
        );
        assert_eq!(split_pkg_filename("vim-9.1-1-x86_64.pkg.tar.zst.sig"), None);
    }

    #[test]
    fn log() {
        let log = "[2024-11-20T10:00:00+0100] [PACMAN] Running 'pacman -Syu'\n\
[2024-11-20T10:00:05+0100] [ALPM] transaction started\n\
[2024-11-20T10:00:06+0100] [ALPM] upgraded linux (6.6.1-1 -> 6.6.2-1)\n\
[2024-11-20T10:00:06+0100] [ALPM] installed foo (1.0-1)\n\
[2024-11-20T10:00:07+0100] [ALPM] transaction completed\n\
[2024-11-21T09:00:00+0100] [PACMAN] Running 'pacman -R foo'\n\
[2024-11-21T09:00:01+0100] [ALPM] transaction started\n\
[2024-11-21T09:00:01+0100] [ALPM] removed foo (1.0-1)\n\
[2024-11-21T09:00:02+0100] [ALPM] transaction completed\n";
        let t = parse_log(log);
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].command, "pacman -R foo");
        assert_eq!(t[0].changes[0].kind, ChangeKind::Removed);
        assert_eq!(t[1].changes.len(), 2);
        assert_eq!(t[1].changes[0].detail, "6.6.1-1 -> 6.6.2-1");
        assert_eq!(t[1].time, "2024-11-20 10:00");
    }
}
