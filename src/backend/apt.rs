//! Debian / Ubuntu / Mint: `apt`, `apt-cache`, `dpkg`.

use super::*;
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub struct Apt;

const ACTIONS: &[ActionDef] = &[
    ActionDef {
        id: "upgrade",
        label: "Update everything",
        help: "Refreshes the package lists, then downloads and installs every available update.",
        command: "apt-get update && apt-get -y upgrade",
        root: true,
    },
    ActionDef {
        id: "install",
        label: "Install",
        help: "Installs the selected packages and anything they need.",
        command: "apt-get install -y {packages}",
        root: true,
    },
    ActionDef {
        id: "reinstall",
        label: "Reinstall",
        help: "Installs the same version again, which repairs missing or broken files.",
        command: "apt-get install -y --reinstall {packages}",
        root: true,
    },
    ActionDef {
        id: "remove",
        label: "Remove",
        help: "Uninstalls the selected packages.",
        command: "apt-get remove -y {packages}",
        root: true,
    },
    ActionDef {
        id: "remove_orphans",
        label: "Remove unused packages",
        help: "Uninstalls packages that were pulled in automatically and are no longer needed.",
        command: "apt-get autoremove -y",
        root: true,
    },
    ActionDef {
        id: "clean_cache",
        label: "Clean package cache",
        help: "Deletes downloaded package files that can no longer be downloaded (old versions).",
        command: "apt-get autoclean",
        root: true,
    },
    ActionDef {
        id: "clean_uninstalled",
        label: "Empty package cache",
        help: "Deletes every downloaded package file.",
        command: "apt-get clean",
        root: true,
    },
    ActionDef {
        id: "downgrade",
        label: "Install older version",
        help: "Installs a previously downloaded version of this package.",
        command: "apt-get install -y --allow-downgrades {file}",
        root: true,
    },
    ActionDef {
        id: "mark_explicit",
        label: "Mark as installed by me",
        help: "Tells apt you want this package, so autoremove never removes it.",
        command: "apt-mark manual {packages}",
        root: true,
    },
    ActionDef {
        id: "mark_dependency",
        label: "Mark as dependency",
        help: "Tells apt this package was installed automatically, so it can be cleaned up once unused.",
        command: "apt-mark auto {packages}",
        root: true,
    },
    ActionDef {
        id: "list_files",
        label: "List files",
        help: "Shows every file the package installed.",
        command: "dpkg -L {packages}",
        root: false,
    },
    ActionDef {
        id: "verify",
        label: "Check files",
        help: "Checks that the package's files are present and unmodified.",
        command: "dpkg --verify {packages}",
        root: false,
    },
    ActionDef {
        id: "verify_all",
        label: "Check all package files",
        help: "Compares every installed file with what its package installed.",
        command: "dpkg --verify",
        root: false,
    },
    ActionDef {
        id: "sync_files",
        label: "Download file lists",
        help: "Installs apt-file and downloads its file lists, so you can search packages you don't have.",
        command: "apt-get install -y apt-file && apt-file update",
        root: true,
    },
];

fn lines(s: String) -> HashSet<String> {
    s.lines()
        .map(|l| l.trim().split(':').next().unwrap_or("").to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

/// "pkg/stable 1.2-1 amd64 [upgradable from: 1.1-1]"
fn parse_upgradable(out: &str) -> Vec<Update> {
    out.lines()
        .filter(|l| l.contains("[upgradable from:"))
        .filter_map(|l| {
            let (name, rest) = l.split_once('/')?;
            let mut it = rest.split_whitespace();
            let suite = it.next()?;
            let new = it.next()?;
            let old = l
                .rsplit("from:")
                .next()?
                .trim()
                .trim_end_matches(']')
                .trim();
            Some(Update {
                source: "apt",
                origin: suite.split(',').next().unwrap_or("").to_string(),
                name: name.to_string(),
                old_version: old.to_string(),
                new_version: new.to_string(),
            })
        })
        .collect()
}

/// /var/log/apt/history.log blocks.
fn parse_history(log: &str) -> Vec<Transaction> {
    let mut out = Vec::new();
    for block in log.split("\n\n") {
        let mut t = Transaction {
            source: "apt",
            time: String::new(),
            command: String::new(),
            changes: vec![],
        };
        for line in block.lines() {
            let Some((k, v)) = line.split_once(": ") else {
                continue;
            };
            let kind = match k {
                "Start-Date" => {
                    t.time = v.split_whitespace().collect::<Vec<_>>().join(" ");
                    t.time.truncate(16);
                    continue;
                }
                "Commandline" => {
                    t.command = v.to_string();
                    continue;
                }
                "Install" => ChangeKind::Installed,
                "Upgrade" => ChangeKind::Upgraded,
                "Downgrade" => ChangeKind::Downgraded,
                "Reinstall" => ChangeKind::Reinstalled,
                "Remove" | "Purge" => ChangeKind::Removed,
                _ => continue,
            };
            // "a:amd64 (1.0, automatic), b:amd64 (1.0, 1.1)"
            for item in v.split("), ") {
                let Some((name, ver)) = item.split_once(" (") else {
                    continue;
                };
                let ver = ver.trim_end_matches(')').replace(", automatic", "");
                let detail = match ver.split_once(", ") {
                    Some((a, b)) => format!("{a} -> {b}"),
                    None => ver,
                };
                t.changes.push(Change {
                    kind,
                    name: name.split(':').next().unwrap_or(name).to_string(),
                    detail,
                });
            }
        }
        if !t.time.is_empty() && !t.changes.is_empty() {
            out.push(t);
        }
    }
    out.reverse();
    out
}

/// `dpkg --verify`: "??5??????  c /etc/foo" or "missing     /usr/bin/x".
fn parse_verify_line(line: &str) -> VerifyLine {
    let mut it = line.split_whitespace();
    let (Some(flags), Some(second)) = (it.next(), it.next()) else {
        return VerifyLine::Other;
    };
    let (config, path) = if second == "c" {
        (true, it.next().unwrap_or(""))
    } else {
        (false, second)
    };
    if !path.starts_with('/') {
        return VerifyLine::Other;
    }
    let kind = if flags == "missing" {
        IssueKind::Missing
    } else if config {
        IssueKind::Config
    } else if flags.as_bytes().get(2) == Some(&b'5') {
        IssueKind::Changed
    } else {
        IssueKind::Metadata
    };
    let package = run_lenient("dpkg", &["-S", path])
        .split(':')
        .next()
        .unwrap_or("")
        .to_string();
    VerifyLine::Issue(FileIssue {
        package,
        path: path.to_string(),
        kind,
        detail: flags.to_string(),
    })
}

impl Backend for Apt {
    fn name(&self) -> &'static str {
        "apt"
    }

    fn label(&self) -> &'static str {
        "apt"
    }

    fn available(&self) -> bool {
        has_program("apt-get") && has_program("dpkg-query")
    }

    fn actions(&self) -> &'static [ActionDef] {
        ACTIONS
    }

    fn check_updates(&self) -> Result<Vec<Update>> {
        // Uses the package lists from the last `apt update`.
        Ok(parse_upgradable(&run_lenient(
            "apt",
            &["list", "--upgradable"],
        )))
    }

    fn search(&self, query: &str) -> Result<Vec<Package>> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(vec![]);
        }
        let installed = lines(run_lenient("dpkg-query", &["-W", "-f=${Package}\n"]));
        let manual = lines(run_lenient("apt-mark", &["showmanual"]));
        let mut args = vec!["search"];
        args.extend(query.split_whitespace());
        Ok(run_lenient("apt-cache", &args)
            .lines()
            .filter_map(|l| l.split_once(" - "))
            .map(|(name, desc)| Package {
                source: "apt",
                repo: "apt".into(),
                reason: if manual.contains(name) {
                    InstallReason::Explicit
                } else if installed.contains(name) {
                    InstallReason::Dependency
                } else {
                    InstallReason::NotInstalled
                },
                name: name.to_string(),
                version: String::new(),
                description: desc.to_string(),
            })
            .collect())
    }

    fn details(&self, name: &str) -> Result<Details> {
        let status = run_lenient("dpkg-query", &["-W", "-f=${Status}", name]);
        let installed = status.contains("install ok installed");
        let out = run_capture("apt-cache", &["show", "--no-all-versions", name])?;
        let mut fields: Vec<(String, String)> = key_values(&out)
            .into_iter()
            .map(|(k, v)| match k.as_str() {
                "Depends" => ("Depends On".into(), v),
                "Homepage" => ("URL".into(), v),
                "Installed-Size" => (
                    "Installed Size".into(),
                    human_size(v.parse::<u64>().unwrap_or(0) * 1024),
                ),
                _ => (k, v),
            })
            .collect();
        if let Some(i) = fields.iter().position(|(k, _)| k == "Description") {
            // First line only; the rest is the long description.
            let v = fields[i].1.clone();
            fields[i].1 = v.split(" . ").next().unwrap_or(&v).to_string();
        }
        Ok(Details {
            source: "apt",
            name: name.to_string(),
            aur: false,
            installed,
            fields,
        })
    }

    fn installed(&self) -> Result<Vec<InstalledPkg>> {
        let manual = lines(run_lenient("apt-mark", &["showmanual"]));
        let out = run_capture(
            "dpkg-query",
            &[
                "-W",
                "-f=${db:Status-Abbrev}\t${Package}\t${Version}\t${Installed-Size}\t${binary:Summary}\n",
            ],
        )?;
        Ok(out
            .lines()
            .filter_map(|l| {
                let c: Vec<&str> = l.split('\t').collect();
                if c.len() < 5 || !c[0].starts_with("ii") {
                    return None;
                }
                let name = c[1].to_string();
                let list = format!("/var/lib/dpkg/info/{name}.list");
                Some(InstalledPkg {
                    source: "apt",
                    version: c[2].to_string(),
                    size_bytes: c[3].parse::<u64>().unwrap_or(0) * 1024,
                    description: c[4].to_string(),
                    install_date: mtime(Path::new(&list)),
                    reason: if manual.contains(&name) {
                        InstallReason::Explicit
                    } else {
                        InstallReason::Dependency
                    },
                    foreign: false,
                    name,
                })
            })
            .collect())
    }

    fn orphans(&self) -> Result<Vec<Orphan>> {
        let sizes: HashMap<String, u64> = self
            .installed()
            .unwrap_or_default()
            .into_iter()
            .map(|p| (p.name, p.size_bytes))
            .collect();
        Ok(run_lenient("apt-get", &["-s", "autoremove"])
            .lines()
            .filter_map(|l| l.strip_prefix("Remv "))
            .filter_map(|l| l.split_whitespace().next())
            .map(|n| Orphan {
                name: n.to_string(),
                size_bytes: sizes.get(n).copied().unwrap_or(0),
            })
            .collect())
    }

    fn cache_info(&self) -> Result<CacheInfo> {
        let path = "/var/cache/apt/archives";
        let (size_bytes, file_count) = dir_size(Path::new(path));
        Ok(CacheInfo {
            path: path.into(),
            size_bytes,
            file_count,
            cleaner_available: true,
        })
    }

    fn cached_versions(&self, name: &str) -> Result<Vec<CachedVersion>> {
        let mut out = Vec::new();
        if let Ok(rd) = std::fs::read_dir("/var/cache/apt/archives") {
            for e in rd.flatten() {
                let f = e.file_name().to_string_lossy().into_owned();
                let Some(stem) = f.strip_suffix(".deb") else {
                    continue;
                };
                let parts: Vec<&str> = stem.split('_').collect();
                if parts.len() == 3 && parts[0] == name {
                    out.push(CachedVersion {
                        version: parts[1].replace("%3a", ":"),
                        path: e.path().to_string_lossy().into_owned(),
                        size_bytes: e.metadata().map(|m| m.len()).unwrap_or(0),
                    });
                }
            }
        }
        Ok(out)
    }

    fn history(&self) -> Result<Vec<Transaction>> {
        let log = std::fs::read_to_string("/var/log/apt/history.log")
            .map_err(|e| format!("can't read /var/log/apt/history.log: {e}"))?;
        Ok(parse_history(&log))
    }

    fn deps(&self, name: &str) -> Result<Deps> {
        let out = run_capture("apt-cache", &["depends", name])?;
        let mut d = Deps::default();
        for l in out.lines().skip(1) {
            let l = l.trim().trim_start_matches('|');
            if let Some(v) = l.strip_prefix("Depends: ") {
                let n = dep_name(v.trim_matches(['<', '>'])).to_string();
                if !n.is_empty() && !d.depends.contains(&n) {
                    d.depends.push(n);
                }
            } else if let Some(v) = l
                .strip_prefix("Recommends: ")
                .or_else(|| l.strip_prefix("Suggests: "))
            {
                d.optional.push((dep_name(v).to_string(), String::new()));
            }
        }
        d.required_by = run_lenient("apt-cache", &["rdepends", "--installed", name])
            .lines()
            .skip(2)
            .map(|l| l.trim().trim_start_matches('|').to_string())
            .filter(|l| !l.is_empty())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        Ok(d)
    }

    fn files(&self, name: &str) -> Result<Vec<FileHit>> {
        let conf: HashSet<String> = run_lenient("dpkg-query", &["-W", "-f=${Conffiles}\n", name])
            .lines()
            .filter_map(|l| l.split_whitespace().next().map(String::from))
            .collect();
        Ok(run_capture("dpkg", &["-L", name])?
            .lines()
            .filter(|l| l.starts_with('/') && !Path::new(l).is_dir())
            .map(|l| FileHit {
                package: name.to_string(),
                path: l.to_string(),
                installed: true,
                config: conf.contains(l),
                repo: String::new(),
            })
            .collect())
    }

    fn file_search(&self, needle: &str, remote: bool) -> Result<Vec<FileHit>> {
        let needle = needle.trim();
        let pattern = if needle.starts_with('/') {
            needle.to_string()
        } else {
            format!("*{needle}*")
        };
        let mut hits: Vec<FileHit> = run_lenient("dpkg", &["-S", &pattern])
            .lines()
            .filter_map(|l| l.split_once(": "))
            .filter(|(_, p)| !Path::new(p).is_dir())
            .flat_map(|(pkgs, path)| {
                pkgs.split(", ")
                    .map(|p| FileHit {
                        package: p.split(':').next().unwrap_or(p).to_string(),
                        path: path.to_string(),
                        installed: true,
                        config: path.starts_with("/etc/"),
                        repo: "local".into(),
                    })
                    .collect::<Vec<_>>()
            })
            .take(3000)
            .collect();
        if remote {
            if !has_program("apt-file") {
                return Err("NOFILESDB".into());
            }
            let seen: HashSet<String> = hits.iter().map(|h| h.path.clone()).collect();
            for l in run_lenient("apt-file", &["search", needle])
                .lines()
                .take(3000)
            {
                if let Some((pkg, path)) = l.split_once(": ")
                    && !seen.contains(path)
                {
                    hits.push(FileHit {
                        package: pkg.to_string(),
                        path: path.to_string(),
                        installed: false,
                        config: false,
                        repo: "apt".into(),
                    });
                }
            }
        }
        Ok(hits)
    }

    fn files_db_action(&self) -> Option<&'static str> {
        Some("sync_files")
    }

    fn parse_verify(&self, line: &str) -> VerifyLine {
        parse_verify_line(line)
    }

    fn config_suffixes(&self) -> &'static [(&'static str, ConfigKind)] {
        &[
            (".dpkg-dist", ConfigKind::New),
            (".dpkg-new", ConfigKind::New),
            (".ucf-dist", ConfigKind::New),
            (".dpkg-old", ConfigKind::Saved),
        ]
    }

    fn availability(&self, names: &[String]) -> Result<Vec<Availability>> {
        let mut args = vec!["policy"];
        args.extend(names.iter().map(String::as_str));
        let out = run_lenient("apt-cache", &args);
        let found: HashSet<String> = out
            .lines()
            .filter(|l| !l.starts_with(' '))
            .filter_map(|l| l.strip_suffix(':'))
            .map(String::from)
            .collect();
        Ok(names
            .iter()
            .map(|n| {
                if found.contains(n) {
                    Availability::Repo
                } else {
                    Availability::NotFound
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgradable() {
        let out = "Listing...\nfirefox/jammy-updates 120.0-1 amd64 [upgradable from: 119.0-1]\n";
        let u = parse_upgradable(out);
        assert_eq!(u.len(), 1);
        assert_eq!(u[0].name, "firefox");
        assert_eq!(u[0].old_version, "119.0-1");
        assert_eq!(u[0].new_version, "120.0-1");
    }

    #[test]
    fn history() {
        let log = "\nStart-Date: 2024-11-26  10:15:02\nCommandline: apt install vlc\nInstall: vlc:amd64 (3.0.20-1), libvlc5:amd64 (3.0.20-1, automatic)\nUpgrade: curl:amd64 (8.4-1, 8.5-1)\nEnd-Date: 2024-11-26  10:15:30\n";
        let t = parse_history(log);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].time, "2024-11-26 10:15");
        assert_eq!(t[0].changes.len(), 3);
        assert_eq!(t[0].changes[2].detail, "8.4-1 -> 8.5-1");
        assert_eq!(t[0].changes[1].name, "libvlc5");
    }
}
