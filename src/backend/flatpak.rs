//! Flatpak, used alongside the system package manager.

use super::*;
use std::collections::HashMap;
use std::process::Command;

pub struct Flatpak;

const ACTIONS: &[ActionDef] = &[
    ActionDef {
        id: "upgrade",
        label: "Update Flatpak apps",
        help: "Updates every Flatpak app and runtime.",
        command: "flatpak update -y --noninteractive",
        root: false,
    },
    ActionDef {
        id: "install",
        label: "Install",
        help: "Installs the selected Flatpak apps and the runtimes they need.",
        command: "flatpak install -y --noninteractive {packages}",
        root: false,
    },
    ActionDef {
        id: "reinstall",
        label: "Reinstall",
        help: "Installs the app again, which repairs missing or broken files.",
        command: "flatpak install -y --noninteractive --reinstall {packages}",
        root: false,
    },
    ActionDef {
        id: "remove",
        label: "Remove",
        help: "Uninstalls the selected Flatpak apps.",
        command: "flatpak uninstall -y --noninteractive {packages}",
        root: false,
    },
    ActionDef {
        id: "remove_unused",
        label: "Remove unused runtimes",
        help: "Removes Flatpak runtimes and extensions that no installed app needs.",
        command: "flatpak uninstall -y --noninteractive --unused",
        root: false,
    },
];

fn run_or_empty(args: &[&str]) -> String {
    Command::new("flatpak")
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

/// Tab-separated columns.
fn rows(out: &str) -> Vec<Vec<String>> {
    out.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.split('\t').map(|c| c.trim().to_string()).collect())
        .collect()
}

fn col(r: &[String], i: usize) -> String {
    r.get(i).cloned().unwrap_or_default()
}

impl Backend for Flatpak {
    fn name(&self) -> &'static str {
        "flatpak"
    }

    fn label(&self) -> &'static str {
        "Flatpak"
    }

    fn kind(&self) -> SourceKind {
        SourceKind::Extra
    }

    fn available(&self) -> bool {
        has_program("flatpak")
    }

    fn actions(&self) -> &'static [ActionDef] {
        ACTIONS
    }

    fn check_updates(&self) -> Result<Vec<Update>> {
        let installed: HashMap<String, String> =
            rows(&run_or_empty(&["list", "--columns=application,version"]))
                .into_iter()
                .map(|r| (col(&r, 0), col(&r, 1)))
                .collect();
        let out = run_capture(
            "flatpak",
            &[
                "remote-ls",
                "--updates",
                "--columns=application,version,origin",
            ],
        )?;
        Ok(rows(&out)
            .into_iter()
            .filter(|r| !col(r, 0).is_empty())
            .map(|r| {
                let name = col(&r, 0);
                Update {
                    source: "flatpak",
                    origin: col(&r, 2),
                    old_version: installed.get(&name).cloned().unwrap_or_default(),
                    new_version: col(&r, 1),
                    name,
                }
            })
            .collect())
    }

    fn search(&self, query: &str) -> Result<Vec<Package>> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(vec![]);
        }
        let installed: std::collections::HashSet<String> =
            rows(&run_or_empty(&["list", "--columns=application"]))
                .into_iter()
                .map(|r| col(&r, 0))
                .collect();
        let out = run_or_empty(&[
            "search",
            "--columns=application,version,remotes,name,description",
            query,
        ]);
        Ok(parse_search(&out, &installed))
    }

    fn details(&self, name: &str) -> Result<Details> {
        if let Ok(out) = run_capture("flatpak", &["info", name]) {
            return Ok(Details {
                source: "flatpak",
                name: name.to_string(),
                aur: false,
                installed: true,
                fields: parse_info(&out),
            });
        }
        // Not installed: ask each remote.
        let remotes = rows(&run_or_empty(&["remotes", "--columns=name"]));
        for r in remotes {
            if let Ok(out) = run_capture("flatpak", &["remote-info", &col(&r, 0), name]) {
                return Ok(Details {
                    source: "flatpak",
                    name: name.to_string(),
                    aur: false,
                    installed: false,
                    fields: parse_info(&out),
                });
            }
        }
        Err(format!("{name} wasn't found in any Flatpak remote"))
    }

    fn installed(&self) -> Result<Vec<InstalledPkg>> {
        let out = run_capture(
            "flatpak",
            &[
                "list",
                "--app",
                "--columns=application,version,size,name,description",
            ],
        )?;
        Ok(rows(&out)
            .into_iter()
            .filter(|r| !col(r, 0).is_empty())
            .map(|r| InstalledPkg {
                source: "flatpak",
                name: col(&r, 0),
                version: col(&r, 1),
                size_bytes: parse_size(&col(&r, 2)),
                description: {
                    let (n, d) = (col(&r, 3), col(&r, 4));
                    if d.is_empty() { n } else { format!("{n}: {d}") }
                },
                install_date: 0,
                reason: InstallReason::Explicit,
                foreign: false,
            })
            .collect())
    }

    fn orphans(&self) -> Result<Vec<Orphan>> {
        Ok(vec![])
    }

    fn cache_info(&self) -> Result<CacheInfo> {
        Err("Flatpak has no download cache".into())
    }

    fn cached_versions(&self, _name: &str) -> Result<Vec<CachedVersion>> {
        Ok(vec![])
    }

    fn history(&self) -> Result<Vec<Transaction>> {
        let out = run_capture(
            "flatpak",
            &["history", "--columns=time,change,application,branch"],
        )?;
        let mut txns: Vec<Transaction> = Vec::new();
        for r in rows(&out) {
            let kind = match col(&r, 1).as_str() {
                "install" => ChangeKind::Installed,
                "update" | "deploy update" => ChangeKind::Upgraded,
                "uninstall" => ChangeKind::Removed,
                _ => continue,
            };
            let app = col(&r, 2);
            if app.is_empty() {
                continue;
            }
            txns.push(Transaction {
                source: "flatpak",
                time: col(&r, 0),
                command: String::new(),
                changes: vec![Change {
                    kind,
                    name: app,
                    detail: col(&r, 3),
                }],
            });
        }
        txns.reverse();
        txns.truncate(300);
        Ok(txns)
    }
}

fn parse_search(out: &str, installed: &std::collections::HashSet<String>) -> Vec<Package> {
    rows(out)
        .into_iter()
        .filter(|r| r.len() >= 3 && r[0].contains('.'))
        .map(|r| {
            let id = col(&r, 0);
            let (name, desc) = (col(&r, 3), col(&r, 4));
            Package {
                source: "flatpak",
                repo: col(&r, 2)
                    .split(',')
                    .next()
                    .unwrap_or("flatpak")
                    .to_string(),
                reason: if installed.contains(&id) {
                    InstallReason::Explicit
                } else {
                    InstallReason::NotInstalled
                },
                version: col(&r, 1),
                description: if desc.is_empty() {
                    name
                } else {
                    format!("{name}: {desc}")
                },
                name: id,
            }
        })
        .collect()
}

/// `flatpak info` prints "   Key: value" lines after a title line.
fn parse_info(out: &str) -> Vec<(String, String)> {
    let mut fields = Vec::new();
    for line in out.lines() {
        if let Some((k, v)) = line.split_once(": ") {
            let k = k.trim();
            if !k.is_empty() && !k.contains("  ") {
                fields.push((k.to_string(), v.trim().to_string()));
            }
        } else if !line.trim().is_empty() && fields.is_empty() {
            // Title line, e.g. "Firefox - Fast, Private & Safe Web Browser".
            if let Some((_, d)) = line.split_once(" - ") {
                fields.push(("Description".into(), d.trim().to_string()));
            }
        }
    }
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search() {
        let out = "org.mozilla.firefox\t132.0\tflathub\tFirefox\tFast browser\n";
        let mut inst = std::collections::HashSet::new();
        inst.insert("org.mozilla.firefox".to_string());
        let p = parse_search(out, &inst);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].repo, "flathub");
        assert_eq!(p[0].reason, InstallReason::Explicit);
        assert_eq!(p[0].description, "Firefox: Fast browser");
    }

    #[test]
    fn info() {
        let out = "\nFirefox - Fast browser\n\n          ID: org.mozilla.firefox\n     Version: 132.0\n   Installed: 250.1 MB\n";
        let f = parse_info(out);
        assert_eq!(f[0], ("Description".into(), "Fast browser".into()));
        assert_eq!(f[1].0, "ID");
        assert_eq!(parse_size(&f[3].1), 250_100_000);
    }
}
