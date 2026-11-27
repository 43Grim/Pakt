//! Snap packages, used alongside the system package manager.

use super::*;
use std::collections::HashMap;

pub struct Snap;

const ACTIONS: &[ActionDef] = &[
    ActionDef {
        id: "upgrade",
        label: "Update Snap apps",
        help: "Updates every Snap app now instead of waiting for the automatic refresh.",
        command: "snap refresh",
        root: true,
    },
    ActionDef {
        id: "install",
        label: "Install",
        help: "Installs the selected Snap apps.",
        command: "snap install {packages}",
        root: true,
    },
    ActionDef {
        id: "reinstall",
        label: "Refresh",
        help: "Refreshes the app to its latest revision.",
        command: "snap refresh {packages}",
        root: true,
    },
    ActionDef {
        id: "remove",
        label: "Remove",
        help: "Uninstalls the selected Snap apps.",
        command: "snap remove {packages}",
        root: true,
    },
    ActionDef {
        id: "revert",
        label: "Go back to the previous revision",
        help: "Snap keeps the previous revision, so you can switch back to it.",
        command: "snap revert {package}",
        root: true,
    },
];

/// Split a table by the start positions of its header columns.
fn table(out: &str) -> Vec<HashMap<String, String>> {
    let mut lines = out.lines().filter(|l| !l.trim().is_empty());
    let Some(header) = lines.next() else {
        return vec![];
    };
    let mut cols: Vec<(usize, String)> = Vec::new();
    let mut prev_space = true;
    for (i, c) in header.char_indices() {
        if !c.is_whitespace() && prev_space {
            cols.push((i, String::new()));
        }
        if !c.is_whitespace()
            && let Some(last) = cols.last_mut()
        {
            last.1.push(c);
        }
        prev_space = c.is_whitespace();
    }
    lines
        .map(|line| {
            let chars: Vec<char> = line.chars().collect();
            let mut row = HashMap::new();
            for (n, (start, name)) in cols.iter().enumerate() {
                let end = cols.get(n + 1).map(|c| c.0).unwrap_or(usize::MAX);
                let cell: String = chars
                    .iter()
                    .skip(*start)
                    .take(end.saturating_sub(*start))
                    .collect();
                row.insert(name.clone(), cell.trim().to_string());
            }
            row
        })
        .collect()
}

fn get(r: &HashMap<String, String>, k: &str) -> String {
    r.get(k).cloned().unwrap_or_default()
}

impl Backend for Snap {
    fn name(&self) -> &'static str {
        "snap"
    }

    fn label(&self) -> &'static str {
        "Snap"
    }

    fn kind(&self) -> SourceKind {
        SourceKind::Extra
    }

    fn available(&self) -> bool {
        has_program("snap")
    }

    fn actions(&self) -> &'static [ActionDef] {
        ACTIONS
    }

    fn check_updates(&self) -> Result<Vec<Update>> {
        let installed: HashMap<String, String> = table(&run_lenient("snap", &["list"]))
            .into_iter()
            .map(|r| (get(&r, "Name"), get(&r, "Version")))
            .collect();
        let out = run_lenient("snap", &["refresh", "--list"]);
        if !out.contains("Name") {
            return Ok(vec![]); // "All snaps up to date."
        }
        Ok(table(&out)
            .into_iter()
            .map(|r| {
                let name = get(&r, "Name");
                Update {
                    source: "snap",
                    origin: "snapcraft".into(),
                    old_version: installed.get(&name).cloned().unwrap_or_default(),
                    new_version: get(&r, "Version"),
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
        let installed: std::collections::HashSet<String> = table(&run_lenient("snap", &["list"]))
            .into_iter()
            .map(|r| get(&r, "Name"))
            .collect();
        Ok(table(&run_lenient("snap", &["find", query]))
            .into_iter()
            .filter(|r| !get(r, "Name").is_empty())
            .map(|r| {
                let name = get(&r, "Name");
                Package {
                    source: "snap",
                    repo: "snap".into(),
                    reason: if installed.contains(&name) {
                        InstallReason::Explicit
                    } else {
                        InstallReason::NotInstalled
                    },
                    version: get(&r, "Version"),
                    description: get(&r, "Summary"),
                    name,
                }
            })
            .collect())
    }

    fn details(&self, name: &str) -> Result<Details> {
        let out = run_capture("snap", &["info", name])?;
        let fields: Vec<(String, String)> = key_values(&out)
            .into_iter()
            .map(|(k, v)| {
                let k = match k.as_str() {
                    "summary" => "Description".to_string(),
                    "installed" => "Version".to_string(),
                    other => {
                        let mut c = other.chars();
                        c.next()
                            .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                            .unwrap_or_default()
                    }
                };
                (k, v)
            })
            .collect();
        let installed = out.lines().any(|l| l.starts_with("installed:"));
        Ok(Details {
            source: "snap",
            name: name.to_string(),
            aur: false,
            installed,
            fields,
        })
    }

    fn installed(&self) -> Result<Vec<InstalledPkg>> {
        let out = run_capture("snap", &["list"])?;
        Ok(table(&out)
            .into_iter()
            .filter(|r| !get(r, "Name").is_empty())
            .map(|r| {
                let name = get(&r, "Name");
                let file = format!("/var/lib/snapd/snaps/{name}_{}.snap", get(&r, "Rev"));
                let path = std::path::Path::new(&file);
                let notes = get(&r, "Notes");
                InstalledPkg {
                    source: "snap",
                    version: get(&r, "Version"),
                    description: format!("by {}", get(&r, "Publisher").trim_end_matches('✓')),
                    size_bytes: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
                    install_date: mtime(path),
                    // Bases and snapd itself are like dependencies.
                    reason: if notes.contains("base") || notes.contains("snapd") {
                        InstallReason::Dependency
                    } else {
                        InstallReason::Explicit
                    },
                    foreign: false,
                    name,
                }
            })
            .collect())
    }

    fn orphans(&self) -> Result<Vec<Orphan>> {
        Ok(vec![])
    }

    fn cache_info(&self) -> Result<CacheInfo> {
        unsupported("A download cache")
    }

    fn cached_versions(&self, _name: &str) -> Result<Vec<CachedVersion>> {
        Ok(vec![])
    }

    fn history(&self) -> Result<Vec<Transaction>> {
        // `snap changes`: ID Status Spawn Ready Summary
        let out = run_lenient("snap", &["changes"]);
        let mut v: Vec<Transaction> = table(&out)
            .into_iter()
            .filter(|r| get(r, "Status") == "Done")
            .map(|r| Transaction {
                source: "snap",
                time: get(&r, "Ready")
                    .replace('T', " ")
                    .chars()
                    .take(16)
                    .collect(),
                command: get(&r, "Summary"),
                changes: vec![],
            })
            .collect();
        v.reverse();
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns() {
        let out = "Name      Version    Rev    Tracking       Publisher   Notes\n\
                   core22    20240111   1122   latest/stable  canonical✓  base\n\
                   spotify   1.2.26     75     latest/stable  spotify✓    -\n";
        let t = table(out);
        assert_eq!(t.len(), 2);
        assert_eq!(get(&t[1], "Name"), "spotify");
        assert_eq!(get(&t[1], "Rev"), "75");
        assert_eq!(get(&t[0], "Notes"), "base");
    }
}
