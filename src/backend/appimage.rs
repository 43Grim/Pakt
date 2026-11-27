//! AppImages kept in one folder (default `~/Applications`).
//!
//! There's no package manager behind AppImages, so the actions call Pakt
//! itself (`pakt appimage add|remove|integrate|update`) to copy files and
//! create app-menu entries. See [`cli`].

use super::*;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct AppImage {
    dir: PathBuf,
}

const ACTIONS: &[ActionDef] = &[
    ActionDef {
        id: "install",
        label: "Add AppImage",
        help: "Copies the AppImage into your apps folder, makes it runnable and adds it to your app menu.",
        command: "{pakt} appimage add {dir} {file}",
        root: false,
    },
    ActionDef {
        id: "remove",
        label: "Remove",
        help: "Deletes the AppImage and its app-menu entry.",
        command: "{pakt} appimage remove {dir} {packages}",
        root: false,
    },
    ActionDef {
        id: "reinstall",
        label: "Add to app menu again",
        help: "Recreates the app-menu entry and icon.",
        command: "{pakt} appimage integrate {dir} {packages}",
        root: false,
    },
    ActionDef {
        id: "upgrade",
        label: "Update AppImages",
        help: "Updates AppImages that support it, using appimageupdatetool.",
        command: "{pakt} appimage update {dir}",
        root: false,
    },
];

pub fn expand_home(p: &str) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) => home().join(rest),
        None => PathBuf::from(p),
    }
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn data_home() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".local/share"))
}

fn is_appimage(p: &Path) -> bool {
    p.extension()
        .map(|e| e.eq_ignore_ascii_case("appimage"))
        .unwrap_or(false)
}

fn stem(p: &Path) -> String {
    p.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn desktop_path(stem: &str) -> PathBuf {
    data_home()
        .join("applications")
        .join(format!("pakt-{}.desktop", slug(stem)))
}

fn icon_dir() -> PathBuf {
    data_home().join("icons").join("pakt")
}

fn slug(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// "Obsidian-1.5.3" -> ("Obsidian", "1.5.3").
pub fn split_version(stem: &str) -> (String, String) {
    let parts: Vec<&str> = stem.split(['-', '_']).collect();
    for (i, p) in parts.iter().enumerate().skip(1) {
        let p2 = p.strip_prefix('v').unwrap_or(p);
        if p2.chars().next().is_some_and(|c| c.is_ascii_digit()) && p2.contains('.') {
            return (parts[..i].join("-"), p2.to_string());
        }
    }
    (stem.to_string(), String::new())
}

impl AppImage {
    pub fn new(dir: &str) -> Self {
        Self {
            dir: expand_home(dir),
        }
    }

    fn files(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(&self.dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_file() && is_appimage(p))
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }
}

impl Backend for AppImage {
    fn name(&self) -> &'static str {
        "appimage"
    }

    fn label(&self) -> &'static str {
        "AppImage"
    }

    fn kind(&self) -> SourceKind {
        SourceKind::Extra
    }

    fn available(&self) -> bool {
        true
    }

    fn vars(&self) -> Vec<(&'static str, String)> {
        let exe = std::env::current_exe()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|_| "pakt".into());
        vec![
            ("pakt", crate::commands::quote(&exe)),
            ("dir", crate::commands::quote(&self.dir.to_string_lossy())),
        ]
    }

    fn actions(&self) -> &'static [ActionDef] {
        ACTIONS
    }

    fn check_updates(&self) -> Result<Vec<Update>> {
        if !has_program("appimageupdatetool") {
            return Ok(vec![]);
        }
        let mut out = Vec::new();
        for f in self.files() {
            // -j: exit code 1 means an update is available.
            let code = Command::new("appimageupdatetool")
                .arg("-j")
                .arg(&f)
                .output()
                .ok()
                .and_then(|o| o.status.code());
            if code == Some(1) {
                let s = stem(&f);
                let (_, v) = split_version(&s);
                out.push(Update {
                    source: "appimage",
                    origin: "appimage".into(),
                    name: s,
                    old_version: v,
                    new_version: "newer".into(),
                });
            }
        }
        Ok(out)
    }

    fn search(&self, _query: &str) -> Result<Vec<Package>> {
        Ok(vec![]) // no central catalogue
    }

    fn details(&self, name: &str) -> Result<Details> {
        let f = self
            .files()
            .into_iter()
            .find(|p| stem(p) == name)
            .ok_or_else(|| format!("{name} isn't in {}", self.dir.display()))?;
        let meta = std::fs::metadata(&f).map_err(|e| e.to_string())?;
        let (title, version) = split_version(name);
        let desktop = desktop_path(name);
        Ok(Details {
            source: "appimage",
            name: name.to_string(),
            aur: false,
            installed: true,
            fields: vec![
                ("Description".into(), format!("{title} (AppImage)")),
                ("Version".into(), version),
                ("File".into(), f.to_string_lossy().into_owned()),
                ("Installed Size".into(), human_size(meta.len())),
                ("Install Date".into(), format_date(mtime(&f))),
                (
                    "App menu".into(),
                    if desktop.exists() {
                        "Yes".into()
                    } else {
                        "No (use \"Add to app menu again\")".into()
                    },
                ),
            ],
        })
    }

    fn installed(&self) -> Result<Vec<InstalledPkg>> {
        Ok(self
            .files()
            .into_iter()
            .map(|f| {
                let s = stem(&f);
                let (_, version) = split_version(&s);
                InstalledPkg {
                    source: "appimage",
                    version,
                    description: format!("AppImage in {}", self.dir.display()),
                    size_bytes: std::fs::metadata(&f).map(|m| m.len()).unwrap_or(0),
                    install_date: mtime(&f),
                    reason: InstallReason::Explicit,
                    foreign: false,
                    name: s,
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
        Ok(vec![])
    }
}

// ------------------------------------------------------------------ CLI

/// `pakt appimage <add|remove|integrate|update> <dir> [args]`.
/// Returns the exit code. Output goes to stdout so it shows in Pakt's log.
pub fn cli(args: &[String]) -> i32 {
    let (Some(cmd), Some(dir)) = (args.first(), args.get(1)) else {
        eprintln!("usage: pakt appimage <add|remove|integrate|update> <dir> [files or names]");
        return 2;
    };
    let dir = expand_home(dir);
    let rest = &args[2..];
    let result = match cmd.as_str() {
        "add" => rest.iter().try_for_each(|f| add(&dir, Path::new(f))),
        "remove" => rest.iter().try_for_each(|n| remove(&dir, n)),
        "integrate" => rest
            .iter()
            .try_for_each(|n| find(&dir, n).and_then(|p| integrate(&p))),
        "update" => update(&dir),
        _ => Err(format!("unknown command {cmd}")),
    };
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    }
}

fn find(dir: &Path, name: &str) -> std::result::Result<PathBuf, String> {
    std::fs::read_dir(dir)
        .map_err(|e| format!("can't read {}: {e}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .find(|p| is_appimage(p) && stem(p) == name)
        .ok_or_else(|| format!("{name} not found in {}", dir.display()))
}

fn add(dir: &Path, src: &Path) -> std::result::Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    if !src.is_file() {
        return Err(format!("{} doesn't exist", src.display()));
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let name = src.file_name().ok_or("bad file name")?;
    let mut dst = dir.join(name);
    if !is_appimage(&dst) {
        dst.set_extension("AppImage");
    }
    if src.canonicalize().ok() != dst.canonicalize().ok() {
        println!("Copying {} to {}", src.display(), dst.display());
        std::fs::copy(src, &dst).map_err(|e| format!("copy failed: {e}"))?;
    }
    std::fs::set_permissions(&dst, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| e.to_string())?;
    println!("Made it runnable");
    integrate(&dst)
}

fn remove(dir: &Path, name: &str) -> std::result::Result<(), String> {
    let f = find(dir, name)?;
    std::fs::remove_file(&f).map_err(|e| format!("can't delete {}: {e}", f.display()))?;
    println!("Deleted {}", f.display());
    let _ = std::fs::remove_file(desktop_path(name));
    for ext in ["png", "svg"] {
        let _ = std::fs::remove_file(icon_dir().join(format!("{}.{ext}", slug(name))));
    }
    println!("Removed the app-menu entry");
    refresh_menu();
    Ok(())
}

fn update(dir: &Path) -> std::result::Result<(), String> {
    if !has_program("appimageupdatetool") {
        return Err("appimageupdatetool isn't installed, so AppImages can't be updated automatically. Download the new version and add it again.".into());
    }
    let files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_appimage(p))
        .collect();
    for f in files {
        println!("Checking {}", f.display());
        let status = Command::new("appimageupdatetool")
            .arg("-O")
            .arg(&f)
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            println!("{}: no update or it can't update itself", stem(&f));
        }
    }
    Ok(())
}

/// Create the app-menu entry and icon for an AppImage.
fn integrate(app: &Path) -> std::result::Result<(), String> {
    let name = stem(app);
    let tmp = std::env::temp_dir().join(format!("pakt-appimage-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let extract = |pattern: &str| {
        let _ = Command::new(app)
            .arg("--appimage-extract")
            .arg(pattern)
            .current_dir(&tmp)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    };
    let root = tmp.join("squashfs-root");
    extract("*.desktop");
    extract(".DirIcon");

    let desktop_src = std::fs::read_dir(&root).ok().and_then(|rd| {
        rd.flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|e| e == "desktop"))
    });
    let original = desktop_src
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();

    // Icon: .DirIcon, following one symlink inside the image.
    let mut icon = root.join(".DirIcon");
    if let Ok(target) = std::fs::read_link(&icon) {
        let rel = target.to_string_lossy().trim_start_matches('/').to_string();
        extract(&rel);
        icon = root.join(rel);
    }
    if !icon.is_file() {
        let wanted = original
            .lines()
            .find_map(|l| l.strip_prefix("Icon="))
            .unwrap_or("")
            .trim()
            .to_string();
        for ext in ["png", "svg"] {
            extract(&format!("{wanted}.{ext}"));
            let p = root.join(format!("{wanted}.{ext}"));
            if p.is_file() {
                icon = p;
                break;
            }
        }
    }
    let mut icon_value = "application-x-executable".to_string();
    if icon.is_file() {
        let bytes = std::fs::read(&icon).unwrap_or_default();
        let ext = if bytes.starts_with(b"<") || bytes.starts_with(b"\xef\xbb\xbf<") {
            "svg"
        } else {
            "png"
        };
        let _ = std::fs::create_dir_all(icon_dir());
        let dst = icon_dir().join(format!("{}.{ext}", slug(&name)));
        if std::fs::write(&dst, bytes).is_ok() {
            icon_value = dst.to_string_lossy().into_owned();
            println!("Saved icon to {}", dst.display());
        }
    }

    let entry = desktop_entry(&original, app, &name, &icon_value);
    let path = desktop_path(&name);
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, entry).map_err(|e| format!("can't write {}: {e}", path.display()))?;
    println!("Added to the app menu: {}", path.display());
    let _ = std::fs::remove_dir_all(&tmp);
    refresh_menu();
    Ok(())
}

/// Rewrite the AppImage's own .desktop file to point at the AppImage.
fn desktop_entry(original: &str, app: &Path, name: &str, icon: &str) -> String {
    let exe = crate::commands::quote(&app.to_string_lossy());
    let mut out = String::new();
    let mut in_main = false;
    let mut saw_main = false;
    for line in original.lines() {
        if line.starts_with('[') {
            if in_main {
                while out.ends_with("\n\n") {
                    out.pop();
                }
                out.push_str(&format!("X-Pakt-AppImage={}\n\n", app.display()));
            }
            in_main = line.trim() == "[Desktop Entry]";
            saw_main |= in_main;
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if let Some(cmd) = line.strip_prefix("Exec=") {
            let args = cmd.split_once(' ').map(|(_, a)| a).unwrap_or("");
            out.push_str(format!("Exec={exe} {args}").trim_end());
            out.push('\n');
        } else if line.starts_with("Icon=") {
            out.push_str(&format!("Icon={icon}\n"));
        } else if line.starts_with("TryExec=") || line.starts_with("X-AppImage-") {
            continue;
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    if in_main {
        out.push_str(&format!("X-Pakt-AppImage={}\n", app.display()));
    }
    if !saw_main {
        let (title, _) = split_version(name);
        out = format!(
            "[Desktop Entry]\nType=Application\nName={title}\nExec={exe} %U\nIcon={icon}\nCategories=Utility;\nTerminal=false\nX-Pakt-AppImage={}\n",
            app.display()
        );
    }
    out
}

fn refresh_menu() {
    if has_program("update-desktop-database") {
        let _ = Command::new("update-desktop-database")
            .arg(data_home().join("applications"))
            .status();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(
            split_version("Obsidian-1.5.3"),
            ("Obsidian".into(), "1.5.3".into())
        );
        assert_eq!(
            split_version("Cura_v5.7.1-x86_64"),
            ("Cura".into(), "5.7.1".into())
        );
        assert_eq!(split_version("tool"), ("tool".into(), String::new()));
    }

    #[test]
    fn desktop() {
        let orig = "[Desktop Entry]\nName=Obsidian\nExec=AppRun --no-sandbox %U\nIcon=obsidian\nTryExec=x\n";
        let e = desktop_entry(
            orig,
            Path::new("/h/Apps/Obsidian.AppImage"),
            "Obsidian",
            "/i.png",
        );
        assert!(e.contains("Exec=/h/Apps/Obsidian.AppImage --no-sandbox %U\n"));
        assert!(e.contains("Icon=/i.png\n"));
        assert!(!e.contains("TryExec"));
        assert!(e.contains("X-Pakt-AppImage=/h/Apps/Obsidian.AppImage"));
        let e = desktop_entry("", Path::new("/a/T.AppImage"), "T", "x");
        assert!(e.starts_with("[Desktop Entry]\nType=Application\nName=T\n"));
    }
}
