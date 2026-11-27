//! RPM-based systems: Fedora (`dnf`) and openSUSE (`zypper`).
//! Both use `rpm` for everything about installed packages.

use super::*;
use std::collections::HashSet;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Dnf,
    Zypper,
}

pub struct Rpm {
    tool: Tool,
}

const DNF_ACTIONS: &[ActionDef] = &[
    ActionDef {
        id: "upgrade",
        label: "Update everything",
        help: "Downloads and installs every available update.",
        command: "dnf upgrade -y",
        root: true,
    },
    ActionDef {
        id: "install",
        label: "Install",
        help: "Installs the selected packages and anything they need.",
        command: "dnf install -y {packages}",
        root: true,
    },
    ActionDef {
        id: "reinstall",
        label: "Reinstall",
        help: "Installs the same version again, which repairs missing or broken files.",
        command: "dnf reinstall -y {packages}",
        root: true,
    },
    ActionDef {
        id: "remove",
        label: "Remove",
        help: "Uninstalls the selected packages and dependencies nothing else needs.",
        command: "dnf remove -y {packages}",
        root: true,
    },
    ActionDef {
        id: "remove_orphans",
        label: "Remove unused packages",
        help: "Uninstalls packages that were pulled in as dependencies and are no longer needed.",
        command: "dnf autoremove -y",
        root: true,
    },
    ActionDef {
        id: "clean_cache",
        label: "Clean package cache",
        help: "Deletes downloaded package files.",
        command: "dnf clean packages",
        root: true,
    },
    ActionDef {
        id: "clean_uninstalled",
        label: "Clean all caches",
        help: "Deletes downloaded packages and cached repository data.",
        command: "dnf clean all",
        root: true,
    },
    ActionDef {
        id: "downgrade",
        label: "Install older version",
        help: "Goes back to the previous version available in the repositories.",
        command: "dnf downgrade -y {package}",
        root: true,
    },
    ActionDef {
        id: "mark_explicit",
        label: "Mark as installed by me",
        help: "Tells dnf you want this package, so autoremove never removes it.",
        command: "dnf mark install {packages}",
        root: true,
    },
    ActionDef {
        id: "mark_dependency",
        label: "Mark as dependency",
        help: "Tells dnf this package is only a dependency.",
        command: "dnf mark remove {packages}",
        root: true,
    },
    ActionDef {
        id: "list_files",
        label: "List files",
        help: "Shows every file the package installed.",
        command: "rpm -ql {packages}",
        root: false,
    },
    ActionDef {
        id: "verify",
        label: "Check files",
        help: "Checks that the package's files are present and unmodified.",
        command: "rpm -V {packages}",
        root: false,
    },
    ActionDef {
        id: "verify_all",
        label: "Check all package files",
        help: "Compares every installed file with what its package installed. Takes a few minutes.",
        command: "rpm -Va",
        root: false,
    },
];

const ZYPPER_ACTIONS: &[ActionDef] = &[
    ActionDef {
        id: "upgrade",
        label: "Update everything",
        help: "Downloads and installs every available update. (On Tumbleweed, change this to `zypper -n dup` in Settings.)",
        command: "zypper -n update",
        root: true,
    },
    ActionDef {
        id: "install",
        label: "Install",
        help: "Installs the selected packages and anything they need.",
        command: "zypper -n install {packages}",
        root: true,
    },
    ActionDef {
        id: "reinstall",
        label: "Reinstall",
        help: "Installs the same version again, which repairs missing or broken files.",
        command: "zypper -n install -f {packages}",
        root: true,
    },
    ActionDef {
        id: "remove",
        label: "Remove",
        help: "Uninstalls the selected packages and dependencies nothing else needs.",
        command: "zypper -n remove -u {packages}",
        root: true,
    },
    ActionDef {
        id: "remove_orphans",
        label: "Remove unused packages",
        help: "Uninstalls packages nothing needs any more.",
        command: "zypper packages --unneeded | awk -F'|' 'NR>4 {print $3}' | xargs -r zypper -n remove",
        root: true,
    },
    ActionDef {
        id: "clean_cache",
        label: "Clean package cache",
        help: "Deletes downloaded package files.",
        command: "zypper clean",
        root: true,
    },
    ActionDef {
        id: "clean_uninstalled",
        label: "Clean all caches",
        help: "Deletes downloaded packages and cached repository data.",
        command: "zypper clean -a",
        root: true,
    },
    ActionDef {
        id: "downgrade",
        label: "Install older version",
        help: "Installs a previously downloaded version of this package.",
        command: "zypper -n install --oldpackage {file}",
        root: true,
    },
    ActionDef {
        id: "list_files",
        label: "List files",
        help: "Shows every file the package installed.",
        command: "rpm -ql {packages}",
        root: false,
    },
    ActionDef {
        id: "verify",
        label: "Check files",
        help: "Checks that the package's files are present and unmodified.",
        command: "rpm -V {packages}",
        root: false,
    },
    ActionDef {
        id: "verify_all",
        label: "Check all package files",
        help: "Compares every installed file with what its package installed. Takes a few minutes.",
        command: "rpm -Va",
        root: false,
    },
];

impl Rpm {
    pub fn dnf() -> Self {
        Self { tool: Tool::Dnf }
    }
    pub fn zypper() -> Self {
        Self { tool: Tool::Zypper }
    }
    fn program(&self) -> &'static str {
        match self.tool {
            Tool::Dnf => "dnf",
            Tool::Zypper => "zypper",
        }
    }
}

fn installed_names() -> HashSet<String> {
    run_lenient("rpm", &["-qa", "--qf", "%{NAME}\n"])
        .lines()
        .map(String::from)
        .collect()
}

/// "name.arch" -> "name".
fn strip_arch(s: &str) -> &str {
    match s.rsplit_once('.') {
        Some((n, "x86_64" | "noarch" | "i686" | "aarch64" | "armv7hl" | "ppc64le" | "s390x")) => n,
        _ => s,
    }
}

/// `dnf check-update`: "name.arch   version   repo".
fn parse_dnf_updates(out: &str) -> Vec<(String, String, String)> {
    out.lines()
        .take_while(|l| !l.starts_with("Obsoleting"))
        .filter_map(|l| {
            let c: Vec<&str> = l.split_whitespace().collect();
            (c.len() == 3 && c[0].contains('.')).then(|| {
                (
                    strip_arch(c[0]).to_string(),
                    c[1].to_string(),
                    c[2].to_string(),
                )
            })
        })
        .collect()
}

/// zypper tables: "v | repo | name | current | available | arch".
fn zypper_rows(out: &str) -> Vec<Vec<String>> {
    out.lines()
        .filter(|l| l.contains('|') && !l.starts_with("--"))
        .skip(1) // header
        .map(|l| l.split('|').map(|c| c.trim().to_string()).collect())
        .collect()
}

/// `rpm -Va`: "S.5....T.  c /etc/foo" or "missing   c /etc/bar".
fn parse_verify_line(line: &str) -> VerifyLine {
    let mut it = line.split_whitespace();
    let Some(flags) = it.next() else {
        return VerifyLine::Other;
    };
    let mut path = it.next().unwrap_or("");
    let mut config = false;
    if path.len() == 1 {
        config = path == "c";
        path = it.next().unwrap_or("");
    }
    if !path.starts_with('/') {
        return VerifyLine::Other;
    }
    let kind = if flags == "missing" {
        IssueKind::Missing
    } else if config {
        IssueKind::Config
    } else if flags.contains('5') || flags.starts_with('S') {
        IssueKind::Changed
    } else if flags.chars().all(|c| c == '.' || c == 'T') {
        return VerifyLine::Other; // only the timestamp
    } else {
        IssueKind::Metadata
    };
    let package = run_lenient("rpm", &["-qf", "--qf", "%{NAME}", path]);
    VerifyLine::Issue(FileIssue {
        package,
        path: path.to_string(),
        kind,
        detail: flags.to_string(),
    })
}

impl Backend for Rpm {
    fn name(&self) -> &'static str {
        self.program()
    }

    fn available(&self) -> bool {
        has_program(self.program()) && has_program("rpm")
    }

    fn actions(&self) -> &'static [ActionDef] {
        match self.tool {
            Tool::Dnf => DNF_ACTIONS,
            Tool::Zypper => ZYPPER_ACTIONS,
        }
    }

    fn check_updates(&self) -> Result<Vec<Update>> {
        let current = |n: &str| run_lenient("rpm", &["-q", "--qf", "%{VERSION}-%{RELEASE}", n]);
        let src = self.name();
        let rows: Vec<(String, String, String)> = match self.tool {
            // Exit code 100 means "updates available".
            Tool::Dnf => parse_dnf_updates(&run_lenient("dnf", &["check-update", "-q"])),
            Tool::Zypper => zypper_rows(&run_lenient("zypper", &["-q", "list-updates"]))
                .into_iter()
                .filter(|r| r.len() >= 5)
                .map(|r| (r[2].clone(), r[4].clone(), r[1].clone()))
                .collect(),
        };
        Ok(rows
            .into_iter()
            .map(|(name, new, repo)| Update {
                source: src,
                origin: repo,
                old_version: current(&name),
                name,
                new_version: new,
            })
            .collect())
    }

    fn search(&self, query: &str) -> Result<Vec<Package>> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(vec![]);
        }
        let installed = installed_names();
        let src = self.name();
        let mk = |name: &str, desc: &str| Package {
            source: src,
            repo: src.into(),
            reason: if installed.contains(name) {
                InstallReason::Explicit
            } else {
                InstallReason::NotInstalled
            },
            name: name.to_string(),
            version: String::new(),
            description: desc.to_string(),
        };
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        match self.tool {
            Tool::Dnf => {
                let mut args = vec!["search", "-q"];
                args.extend(query.split_whitespace());
                for l in run_lenient("dnf", &args).lines() {
                    // dnf4: "name.arch : summary"; dnf5: " name.arch\tsummary"
                    let (n, d) = match l.split_once(" : ").or_else(|| l.split_once('\t')) {
                        Some(x) => x,
                        None => continue,
                    };
                    let n = strip_arch(n.trim());
                    if !n.is_empty() && !n.contains(' ') && seen.insert(n.to_string()) {
                        out.push(mk(n, d.trim()));
                    }
                }
            }
            Tool::Zypper => {
                let mut args = vec!["-q", "search"];
                args.extend(query.split_whitespace());
                for r in zypper_rows(&run_lenient("zypper", &args)) {
                    if r.len() >= 3 && seen.insert(r[1].clone()) {
                        out.push(mk(&r[1], &r[2]));
                    }
                }
            }
        }
        Ok(out)
    }

    fn details(&self, name: &str) -> Result<Details> {
        let installed = run_capture("rpm", &["-q", name]).is_ok();
        let out = if installed {
            run_capture("rpm", &["-qi", name])?
        } else {
            match self.tool {
                Tool::Dnf => run_capture("dnf", &["info", "-q", name])?,
                Tool::Zypper => run_capture("zypper", &["-q", "info", name])?,
            }
        };
        let fields = key_values(&out)
            .into_iter()
            .map(|(k, v)| match k.as_str() {
                "Summary" => ("Description".to_string(), v),
                "Size" | "Installed Size" => ("Installed Size".to_string(), {
                    if v.chars().all(|c| c.is_ascii_digit()) {
                        human_size(v.parse().unwrap_or(0))
                    } else {
                        v
                    }
                }),
                "Url" => ("URL".to_string(), v),
                _ => (k, v),
            })
            .collect();
        Ok(Details {
            source: self.name(),
            name: name.to_string(),
            aur: false,
            installed,
            fields,
        })
    }

    fn installed(&self) -> Result<Vec<InstalledPkg>> {
        let user: HashSet<String> = match self.tool {
            Tool::Dnf => run_lenient(
                "dnf",
                &["repoquery", "--userinstalled", "--qf", "%{name}\n"],
            )
            .lines()
            .map(String::from)
            .collect(),
            Tool::Zypper => HashSet::new(),
        };
        let out = run_capture(
            "rpm",
            &[
                "-qa",
                "--qf",
                "%{NAME}\t%{VERSION}-%{RELEASE}\t%{SIZE}\t%{INSTALLTIME}\t%{SUMMARY}\n",
            ],
        )?;
        let src = self.name();
        Ok(out
            .lines()
            .filter_map(|l| {
                let c: Vec<&str> = l.split('\t').collect();
                (c.len() >= 5).then(|| InstalledPkg {
                    source: src,
                    name: c[0].to_string(),
                    version: c[1].to_string(),
                    size_bytes: c[2].parse().unwrap_or(0),
                    install_date: c[3].parse().unwrap_or(0),
                    description: c[4].to_string(),
                    reason: if user.is_empty() || user.contains(c[0]) {
                        InstallReason::Explicit
                    } else {
                        InstallReason::Dependency
                    },
                    foreign: false,
                })
            })
            .collect())
    }

    fn orphans(&self) -> Result<Vec<Orphan>> {
        let names: Vec<String> = match self.tool {
            Tool::Dnf => run_lenient("dnf", &["repoquery", "--unneeded", "--qf", "%{name}\n"])
                .lines()
                .map(String::from)
                .collect(),
            Tool::Zypper => zypper_rows(&run_lenient("zypper", &["-q", "packages", "--unneeded"]))
                .into_iter()
                .filter_map(|r| r.get(2).cloned())
                .collect(),
        };
        Ok(names
            .into_iter()
            .filter(|n| !n.is_empty())
            .map(|n| {
                let size = run_lenient("rpm", &["-q", "--qf", "%{SIZE}", &n])
                    .parse()
                    .unwrap_or(0);
                Orphan {
                    name: n,
                    size_bytes: size,
                }
            })
            .collect())
    }

    fn cache_info(&self) -> Result<CacheInfo> {
        let candidates = match self.tool {
            Tool::Dnf => vec!["/var/cache/libdnf5", "/var/cache/dnf"],
            Tool::Zypper => vec!["/var/cache/zypp/packages"],
        };
        let path = candidates
            .into_iter()
            .find(|p| Path::new(p).exists())
            .unwrap_or("/var/cache");
        let (size_bytes, file_count) = dir_size(Path::new(path));
        Ok(CacheInfo {
            path: path.into(),
            size_bytes,
            file_count,
            cleaner_available: true,
        })
    }

    fn cached_versions(&self, _name: &str) -> Result<Vec<CachedVersion>> {
        Ok(vec![])
    }

    fn history(&self) -> Result<Vec<Transaction>> {
        match self.tool {
            Tool::Dnf => {
                // "ID | Command line | Date and time | Action(s) | Altered"
                let out = run_capture("dnf", &["history", "list"])?;
                Ok(out
                    .lines()
                    .filter(|l| l.contains('|'))
                    .skip(1)
                    .filter_map(|l| {
                        let c: Vec<&str> = l.split('|').map(str::trim).collect();
                        (c.len() >= 4 && c[0].parse::<u32>().is_ok()).then(|| Transaction {
                            source: "dnf",
                            time: c[2].chars().take(16).collect(),
                            command: format!("dnf {}", c[1]),
                            changes: vec![],
                        })
                    })
                    .collect())
            }
            Tool::Zypper => {
                // /var/log/zypp/history: "date|install|name|version|arch|..."
                let log = std::fs::read_to_string("/var/log/zypp/history").unwrap_or_default();
                let mut out: Vec<Transaction> = Vec::new();
                for l in log.lines().filter(|l| !l.starts_with('#')) {
                    let c: Vec<&str> = l.split('|').collect();
                    if c.len() < 4 {
                        continue;
                    }
                    let kind = match c[1] {
                        "install" => ChangeKind::Installed,
                        "remove " | "remove" => ChangeKind::Removed,
                        _ => continue,
                    };
                    let time: String = c[0].chars().take(16).collect();
                    let change = Change {
                        kind,
                        name: c[2].to_string(),
                        detail: c[3].to_string(),
                    };
                    match out.last_mut() {
                        Some(t) if t.time == time => t.changes.push(change),
                        _ => out.push(Transaction {
                            source: "zypper",
                            time,
                            command: String::new(),
                            changes: vec![change],
                        }),
                    }
                }
                out.reverse();
                Ok(out)
            }
        }
    }

    fn deps(&self, name: &str) -> Result<Deps> {
        let mut d = Deps::default();
        let resolve = |args: &[&str]| -> Vec<String> {
            let mut v: Vec<String> = run_lenient("dnf", args)
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty() && l != name)
                .collect();
            v.sort();
            v.dedup();
            v
        };
        match self.tool {
            Tool::Dnf => {
                d.depends = resolve(&[
                    "repoquery",
                    "-q",
                    "--requires",
                    "--resolve",
                    "--qf",
                    "%{name}\n",
                    name,
                ]);
                d.required_by = resolve(&[
                    "repoquery",
                    "-q",
                    "--installed",
                    "--whatrequires",
                    name,
                    "--qf",
                    "%{name}\n",
                ]);
            }
            Tool::Zypper => {
                let out = run_capture("rpm", &["-q", "--requires", name])?;
                let mut v: Vec<String> = out
                    .lines()
                    .filter(|l| !l.starts_with("rpmlib(") && !l.starts_with('/'))
                    .map(|l| dep_name(l).to_string())
                    .collect();
                v.sort();
                v.dedup();
                d.depends = v;
                d.required_by =
                    run_lenient("rpm", &["-q", "--whatrequires", name, "--qf", "%{NAME}\n"])
                        .lines()
                        .filter(|l| !l.starts_with("no package"))
                        .map(String::from)
                        .collect();
            }
        }
        Ok(d)
    }

    fn files(&self, name: &str) -> Result<Vec<FileHit>> {
        let conf: HashSet<String> = run_lenient("rpm", &["-qc", name])
            .lines()
            .map(String::from)
            .collect();
        Ok(run_capture("rpm", &["-ql", name])?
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
        let mut hits = Vec::new();
        if needle.starts_with('/') {
            let out = run_lenient("rpm", &["-qf", "--qf", "%{NAME}\n", needle]);
            for p in out
                .lines()
                .filter(|l| !l.contains("not owned") && !l.is_empty())
            {
                hits.push(FileHit {
                    package: p.to_string(),
                    path: needle.to_string(),
                    installed: true,
                    config: needle.starts_with("/etc/"),
                    repo: "local".into(),
                });
            }
        } else {
            // Every installed file: rpm -qa --filesbypkg is one pass.
            let lower = needle.to_lowercase();
            for l in run_lenient("rpm", &["-qa", "--filesbypkg"]).lines() {
                let mut it = l.split_whitespace();
                let (Some(pkg), Some(path)) = (it.next(), it.next()) else {
                    continue;
                };
                if path.to_lowercase().contains(&lower) && !Path::new(path).is_dir() {
                    hits.push(FileHit {
                        package: pkg.to_string(),
                        path: path.to_string(),
                        installed: true,
                        config: path.starts_with("/etc/"),
                        repo: "local".into(),
                    });
                    if hits.len() >= 3000 {
                        break;
                    }
                }
            }
        }
        if remote && self.tool == Tool::Dnf {
            let pattern = if needle.starts_with('/') {
                needle.to_string()
            } else {
                format!("*/{needle}")
            };
            let installed = installed_names();
            for l in run_lenient(
                "dnf",
                &["repoquery", "-q", "--file", &pattern, "--qf", "%{name}\n"],
            )
            .lines()
            {
                if !l.is_empty() && !hits.iter().any(|h| h.package == l) {
                    hits.push(FileHit {
                        package: l.to_string(),
                        path: pattern.clone(),
                        installed: installed.contains(l),
                        config: false,
                        repo: "dnf".into(),
                    });
                }
            }
        }
        Ok(hits)
    }

    fn parse_verify(&self, line: &str) -> VerifyLine {
        parse_verify_line(line)
    }

    fn config_suffixes(&self) -> &'static [(&'static str, ConfigKind)] {
        &[
            (".rpmnew", ConfigKind::New),
            (".rpmsave", ConfigKind::Saved),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dnf_updates() {
        let out =
            "\nfirefox.x86_64    121.0-1.fc39    updates\nkernel.x86_64  6.6.8-200.fc39  updates\n";
        let u = parse_dnf_updates(out);
        assert_eq!(u.len(), 2);
        assert_eq!(u[0].0, "firefox");
        assert_eq!(u[1].1, "6.6.8-200.fc39");
    }

    #[test]
    fn zypper_table() {
        let out = "S | Repository | Name | Current | Available | Arch\n--+-----------+------+---------+-----------+-----\nv | Main      | vim  | 9.0     | 9.1       | x86_64\n";
        let r = zypper_rows(out);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0][2], "vim");
        assert_eq!(r[0][4], "9.1");
    }
}
