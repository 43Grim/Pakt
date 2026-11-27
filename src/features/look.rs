//! Appearance: one place for the settings of the theming apps you have
//! (GTK, qt5ct/qt6ct, Kvantum, Plasma colour schemes, cursor and icons),
//! plus buttons to open those apps or install them.
//!
//! Everything here is per-user (files in your home folder and gsettings),
//! so nothing needs a password. Each file is backed up once to
//! `<file>.pakt-bak` before Pakt first changes it.

use crate::backend::has_program;
use crate::{App, JobKind, Loaded, Message, blocking};
use iced::Task;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A theming app Pakt knows about.
#[derive(Debug, Clone, Copy)]
pub struct Tool {
    pub name: &'static str,
    pub what: &'static str,
    /// Program to run.
    pub exe: &'static str,
    pub args: &'static [&'static str],
    /// Arch package that provides it.
    pub pkg: &'static str,
    /// Only offered on these desktops ("" = any).
    pub desktop: &'static str,
}

pub const TOOLS: &[Tool] = &[
    Tool {
        name: "nwg-look",
        what: "GTK themes, icons, cursor and fonts (great on Hyprland and Sway)",
        exe: "nwg-look",
        args: &[],
        pkg: "nwg-look",
        desktop: "",
    },
    Tool {
        name: "LXAppearance",
        what: "GTK themes, icons, cursor and fonts",
        exe: "lxappearance",
        args: &[],
        pkg: "lxappearance",
        desktop: "",
    },
    Tool {
        name: "qt6ct",
        what: "Style, colours, icons and fonts for Qt 6 apps",
        exe: "qt6ct",
        args: &[],
        pkg: "qt6ct",
        desktop: "",
    },
    Tool {
        name: "qt5ct",
        what: "Style, colours, icons and fonts for Qt 5 apps",
        exe: "qt5ct",
        args: &[],
        pkg: "qt5ct",
        desktop: "",
    },
    Tool {
        name: "Kvantum Manager",
        what: "SVG themes for Qt apps",
        exe: "kvantummanager",
        args: &[],
        pkg: "kvantum",
        desktop: "",
    },
    Tool {
        name: "GNOME Tweaks",
        what: "Fonts, themes and window buttons on GNOME",
        exe: "gnome-tweaks",
        args: &[],
        pkg: "gnome-tweaks",
        desktop: "GNOME",
    },
    Tool {
        name: "KDE System Settings",
        what: "Everything about Plasma's look",
        exe: "systemsettings",
        args: &["kcm_lookandfeel"],
        pkg: "systemsettings",
        desktop: "KDE",
    },
    Tool {
        name: "Xfce Appearance",
        what: "Themes, icons and fonts on Xfce",
        exe: "xfce4-appearance-settings",
        args: &[],
        pkg: "xfce4-settings",
        desktop: "XFCE",
    },
    Tool {
        name: "Cinnamon Themes",
        what: "Themes on Cinnamon",
        exe: "cinnamon-settings",
        args: &["themes"],
        pkg: "cinnamon",
        desktop: "X-Cinnamon",
    },
    Tool {
        name: "LXQt Appearance",
        what: "Themes on LXQt",
        exe: "lxqt-config-appearance",
        args: &[],
        pkg: "lxqt-config",
        desktop: "LXQt",
    },
    Tool {
        name: "dconf Editor",
        what: "Every hidden GNOME and GTK setting",
        exe: "dconf-editor",
        args: &[],
        pkg: "dconf-editor",
        desktop: "",
    },
];

/// Popular theme packages to offer (Arch names).
pub const THEME_PACKAGES: &[(&str, &str)] = &[
    ("papirus-icon-theme", "Papirus icons"),
    ("adw-gtk-theme", "libadwaita look for GTK 3 apps"),
    ("arc-gtk-theme", "Arc GTK theme"),
    ("materia-gtk-theme", "Materia GTK theme"),
    ("breeze-gtk", "KDE Breeze for GTK apps"),
    ("capitaine-cursors", "Capitaine cursors"),
    ("kvantum", "Kvantum for Qt apps"),
    ("qt6ct", "Qt 6 settings"),
];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Gtk {
    pub theme: String,
    pub icons: String,
    pub cursor: String,
    pub cursor_size: u32,
    pub font: String,
    pub font_size: u32,
    pub dark: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Qt {
    pub style: String,
    pub icons: String,
    /// Path of a colour scheme, empty = the style's own colours.
    pub scheme: String,
}

#[derive(Debug, Clone)]
pub struct QtData {
    /// "qt6ct" and/or "qt5ct".
    pub tools: Vec<&'static str>,
    pub styles: Vec<String>,
    pub schemes: Vec<(String, String)>,
    pub current: Qt,
}

#[derive(Debug, Clone)]
pub struct Data {
    pub desktop: String,
    pub gtk_themes: Vec<String>,
    pub icon_themes: Vec<String>,
    pub cursor_themes: Vec<String>,
    pub fonts: Vec<String>,
    pub gtk: Gtk,
    pub gsettings: bool,
    pub qt: Option<QtData>,
    pub platform_theme: String,
    pub kvantum: Option<(Vec<String>, String)>,
    pub plasma: Option<(Vec<String>, String)>,
    pub tools: Vec<(Tool, bool)>,
}

impl Data {
    pub fn is(&self, desktop: &str) -> bool {
        self.desktop
            .split(':')
            .any(|d| d.eq_ignore_ascii_case(desktop))
    }
}

#[derive(Debug, Default)]
pub struct State {
    pub data: Loaded<Data>,
    pub gtk: Gtk,
    pub qt: Qt,
    pub kvantum: String,
    pub note: Option<(bool, String)>,
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum Msg {
    Refresh,
    Loaded(Result<Data, String>),
    GtkTheme(String),
    Icons(String),
    Cursor(String),
    CursorSize(u32),
    Font(String),
    FontSize(u32),
    Dark(bool),
    ApplyGtk,
    RevertGtk,
    QtStyle(String),
    QtIcons(String),
    QtScheme(String),
    ApplyQt,
    Kvantum(String),
    ApplyKvantum,
    FixPlatform,
    PlasmaScheme(String),
    Launch(usize),
    Install(Vec<String>),
}

impl App {
    pub fn on_look(&mut self, m: Msg) -> Task<Message> {
        match m {
            Msg::Refresh => return blocking(load, |r| Message::Look(Msg::Loaded(r))),
            Msg::Loaded(r) => {
                if let Ok(d) = &r {
                    self.look.gtk = d.gtk.clone();
                    if let Some(q) = &d.qt {
                        self.look.qt = q.current.clone();
                    }
                    if let Some((_, cur)) = &d.kvantum {
                        self.look.kvantum = cur.clone();
                    }
                }
                self.look.data = Some(r);
            }
            Msg::GtkTheme(s) => self.look.gtk.theme = s,
            Msg::Icons(s) => self.look.gtk.icons = s,
            Msg::Cursor(s) => self.look.gtk.cursor = s,
            Msg::CursorSize(n) => self.look.gtk.cursor_size = n,
            Msg::Font(s) => self.look.gtk.font = s,
            Msg::FontSize(n) => self.look.gtk.font_size = n,
            Msg::Dark(v) => self.look.gtk.dark = v,
            Msg::RevertGtk => {
                if let Some(Ok(d)) = &self.look.data {
                    self.look.gtk = d.gtk.clone();
                }
            }
            Msg::ApplyGtk => {
                let gsettings = matches!(&self.look.data, Some(Ok(d)) if d.gsettings);
                self.look.note = Some(match apply_gtk(&self.look.gtk, gsettings) {
                    Ok(()) => (true, "GTK settings saved. Most apps pick them up right away; restart the others.".into()),
                    Err(e) => (false, format!("Couldn't save GTK settings: {e}")),
                });
                return Task::done(Message::Look(Msg::Refresh));
            }
            Msg::QtStyle(s) => self.look.qt.style = s,
            Msg::QtIcons(s) => self.look.qt.icons = s,
            Msg::QtScheme(s) => self.look.qt.scheme = s,
            Msg::ApplyQt => {
                let tools = match &self.look.data {
                    Some(Ok(Data { qt: Some(q), .. })) => q.tools.clone(),
                    _ => vec![],
                };
                self.look.note = Some(match apply_qt(&self.look.qt, &tools) {
                    Ok(()) => (
                        true,
                        "Qt settings saved. Restart Qt apps to see the change.".into(),
                    ),
                    Err(e) => (false, format!("Couldn't save Qt settings: {e}")),
                });
                return Task::done(Message::Look(Msg::Refresh));
            }
            Msg::Kvantum(s) => self.look.kvantum = s,
            Msg::ApplyKvantum => {
                let path = config_home().join("Kvantum/kvantum.kvconfig");
                self.look.note = Some(
                    match edit_ini(&path, &[("General", "theme", &self.look.kvantum)]) {
                        Ok(()) => (true, "Kvantum theme saved. Qt apps using the kvantum style will show it after a restart.".into()),
                        Err(e) => (false, format!("Couldn't save the Kvantum theme: {e}")),
                    },
                );
                return Task::done(Message::Look(Msg::Refresh));
            }
            Msg::FixPlatform => {
                let tool = match &self.look.data {
                    Some(Ok(Data { qt: Some(q), .. })) => {
                        q.tools.first().copied().unwrap_or("qt6ct")
                    }
                    _ => "qt6ct",
                };
                let path = config_home().join("environment.d/90-pakt-qt.conf");
                let r = path
                    .parent()
                    .map(std::fs::create_dir_all)
                    .unwrap_or(Ok(()))
                    .and_then(|_| std::fs::write(&path, format!("QT_QPA_PLATFORMTHEME={tool}\n")));
                self.look.note = Some(match r {
                    Ok(()) => (
                        true,
                        format!(
                            "Saved {}. Log out and back in so Qt apps use {tool}.",
                            path.display()
                        ),
                    ),
                    Err(e) => (false, format!("Couldn't write {}: {e}", path.display())),
                });
            }
            Msg::PlasmaScheme(s) => {
                let r = Command::new("plasma-apply-colorscheme").arg(&s).output();
                self.look.note = Some(match r {
                    Ok(o) if o.status.success() => (true, format!("Colour scheme set to {s}.")),
                    Ok(o) => (false, String::from_utf8_lossy(&o.stderr).trim().to_string()),
                    Err(e) => (false, e.to_string()),
                });
                return Task::done(Message::Look(Msg::Refresh));
            }
            Msg::Launch(i) => {
                if let Some(t) = TOOLS.get(i)
                    && let Err(e) = crate::features::launch(t.exe, t.args)
                {
                    self.look.note = Some((false, e));
                }
            }
            Msg::Install(pkgs) => {
                let Some(b) = self.backend().cloned() else {
                    return Task::none();
                };
                if let Some(prep) = self.prepare(&b, "install", self.vars(pkgs)) {
                    return self.request_one(prep, JobKind::Look);
                }
            }
        }
        Task::none()
    }
}

// ------------------------------------------------------------------ reading

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".config"))
}

fn data_dirs(sub: &str, legacy: &str) -> Vec<PathBuf> {
    vec![
        PathBuf::from("/usr/share").join(sub),
        home().join(".local/share").join(sub),
        home().join(legacy),
    ]
}

fn subdirs(dirs: &[PathBuf], keep: impl Fn(&Path) -> bool) -> Vec<String> {
    let mut v: Vec<String> = dirs
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|rd| rd.flatten())
        .map(|e| e.path())
        .filter(|p| p.is_dir() && keep(p))
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    v.sort_by_key(|s| s.to_lowercase());
    v.dedup();
    v
}

/// Value of `key` in `[section]` of an ini-style file.
pub fn ini_get(text: &str, section: &str, key: &str) -> Option<String> {
    let mut in_section = section.is_empty();
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_section = l.trim_matches(['[', ']']) == section;
            continue;
        }
        if in_section
            && let Some((k, v)) = l.split_once('=')
            && k.trim() == key
        {
            return Some(v.trim().trim_matches('"').to_string());
        }
    }
    None
}

/// Set `key=value` in `[section]`, adding the key or section if missing.
/// Everything else stays as it was.
pub fn ini_set(text: &str, section: &str, key: &str, value: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut in_section = section.is_empty();
    let mut found_section = section.is_empty();
    let mut done = false;
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            if in_section && !done {
                // Insert before the next section, after trailing blank lines.
                let at = out
                    .iter()
                    .rposition(|x| !x.trim().is_empty())
                    .map(|i| i + 1)
                    .unwrap_or(out.len());
                out.insert(at, format!("{key}={value}"));
                done = true;
            }
            in_section = l.trim_matches(['[', ']']) == section;
            found_section |= in_section;
        } else if in_section
            && !done
            && let Some((k, _)) = l.split_once('=')
            && k.trim() == key
        {
            out.push(format!("{key}={value}"));
            done = true;
            continue;
        }
        out.push(line.to_string());
    }
    if !done {
        if !found_section {
            if out.last().is_some_and(|l| !l.trim().is_empty()) {
                out.push(String::new());
            }
            out.push(format!("[{section}]"));
        }
        out.push(format!("{key}={value}"));
    }
    let mut s = out.join("\n");
    s.push('\n');
    s
}

/// Change several keys in an ini file, backing it up first.
fn edit_ini(path: &Path, changes: &[(&str, &str, &str)]) -> Result<(), String> {
    let old = std::fs::read_to_string(path).unwrap_or_default();
    let mut text = old.clone();
    for (section, key, value) in changes {
        text = ini_set(&text, section, key, value);
    }
    if text == old {
        return Ok(());
    }
    write_with_backup(path, &old, &text)
}

fn write_with_backup(path: &Path, old: &str, new: &str) -> Result<(), String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let bak = PathBuf::from(format!("{}.pakt-bak", path.display()));
    if !old.is_empty() && !bak.exists() {
        let _ = std::fs::write(&bak, old);
    }
    std::fs::write(path, new).map_err(|e| format!("{}: {e}", path.display()))
}

fn gsettings_get(key: &str) -> Option<String> {
    let out = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", key])
        .output()
        .ok()?;
    out.status.success().then(|| {
        String::from_utf8_lossy(&out.stdout)
            .trim()
            .trim_matches('\'')
            .to_string()
    })
}

/// "Noto Sans 11" -> ("Noto Sans", 11).
fn split_font(s: &str) -> (String, u32) {
    match s.rsplit_once(' ') {
        Some((f, n)) if n.parse::<u32>().is_ok() => {
            (f.trim_end_matches(',').to_string(), n.parse().unwrap())
        }
        _ => (s.to_string(), 11),
    }
}

fn qt_styles(qt6: bool) -> Vec<String> {
    let dirs: &[&str] = if qt6 {
        &[
            "/usr/lib/qt6/plugins/styles",
            "/usr/lib64/qt6/plugins/styles",
            "/usr/lib/x86_64-linux-gnu/qt6/plugins/styles",
        ]
    } else {
        &[
            "/usr/lib/qt/plugins/styles",
            "/usr/lib64/qt5/plugins/styles",
            "/usr/lib/x86_64-linux-gnu/qt5/plugins/styles",
        ]
    };
    let mut v = vec!["Fusion".to_string(), "Windows".to_string()];
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(d) else {
            continue;
        };
        for e in rd.flatten() {
            let f = e.file_name().to_string_lossy().into_owned();
            let name = f.trim_start_matches("lib").trim_end_matches(".so");
            let style = match name {
                n if n.starts_with("breeze") => "Breeze".to_string(),
                "kvantum" => "kvantum".to_string(),
                n if n.contains("qt5ct") || n.contains("qt6ct") => continue,
                n => n.to_string(),
            };
            if !v.contains(&style) {
                v.push(style);
            }
        }
    }
    v
}

fn load() -> Result<Data, String> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let gtk_themes = subdirs(&data_dirs("themes", ".themes"), |p| {
        p.join("gtk-3.0").is_dir() || p.join("gtk-4.0").is_dir()
    });
    let icon_dirs = data_dirs("icons", ".icons");
    let icon_themes = subdirs(&icon_dirs, |p| {
        std::fs::read_to_string(p.join("index.theme"))
            .map(|t| t.contains("Directories="))
            .unwrap_or(false)
    });
    let cursor_themes = subdirs(&icon_dirs, |p| p.join("cursors").is_dir());
    let mut fonts: Vec<String> = Command::new("fc-list")
        .args([":", "family"])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter_map(|l| l.split(',').next())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    fonts.sort_by_key(|s| s.to_lowercase());
    fonts.dedup();

    // Current GTK settings: gsettings wins, then settings.ini.
    let ini =
        std::fs::read_to_string(config_home().join("gtk-3.0/settings.ini")).unwrap_or_default();
    let get = |k: &str| ini_get(&ini, "Settings", k).unwrap_or_default();
    let gsettings = has_program("gsettings") && gsettings_get("gtk-theme").is_some();
    let pick = |gkey: &str, ikey: &str| {
        let i = get(ikey);
        if !i.is_empty() {
            return i;
        }
        if gsettings {
            gsettings_get(gkey).unwrap_or_default()
        } else {
            String::new()
        }
    };
    let (font, font_size) = split_font(&pick("font-name", "gtk-font-name"));
    let dark = get("gtk-application-prefer-dark-theme") == "1"
        || get("gtk-application-prefer-dark-theme") == "true"
        || (gsettings && gsettings_get("color-scheme").as_deref() == Some("prefer-dark"));
    let gtk = Gtk {
        theme: pick("gtk-theme", "gtk-theme-name"),
        icons: pick("icon-theme", "gtk-icon-theme-name"),
        cursor: pick("cursor-theme", "gtk-cursor-theme-name"),
        cursor_size: pick("cursor-size", "gtk-cursor-theme-size")
            .parse()
            .unwrap_or(24),
        font,
        font_size,
        dark,
    };

    // qt6ct / qt5ct
    let mut qt_tools = vec![];
    if has_program("qt6ct") {
        qt_tools.push("qt6ct");
    }
    if has_program("qt5ct") {
        qt_tools.push("qt5ct");
    }
    let qt = qt_tools.first().map(|tool| {
        let conf = std::fs::read_to_string(config_home().join(format!("{tool}/{tool}.conf")))
            .unwrap_or_default();
        let custom = ini_get(&conf, "Appearance", "custom_palette").as_deref() == Some("true");
        let mut schemes = vec![];
        for d in [
            PathBuf::from(format!("/usr/share/{tool}/colors")),
            config_home().join(format!("{tool}/colors")),
        ] {
            if let Ok(rd) = std::fs::read_dir(d) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.extension().is_some_and(|x| x == "conf") {
                        schemes.push((
                            p.file_stem().unwrap().to_string_lossy().into_owned(),
                            p.to_string_lossy().into_owned(),
                        ));
                    }
                }
            }
        }
        schemes.sort();
        QtData {
            tools: qt_tools.clone(),
            styles: qt_styles(*tool == "qt6ct"),
            schemes,
            current: Qt {
                style: ini_get(&conf, "Appearance", "style").unwrap_or_else(|| "Fusion".into()),
                icons: ini_get(&conf, "Appearance", "icon_theme").unwrap_or_default(),
                scheme: if custom {
                    ini_get(&conf, "Appearance", "color_scheme_path").unwrap_or_default()
                } else {
                    String::new()
                },
            },
        }
    });

    let kvantum = has_program("kvantummanager").then(|| {
        let mut themes = subdirs(
            &[
                PathBuf::from("/usr/share/Kvantum"),
                config_home().join("Kvantum"),
            ],
            |_| true,
        );
        themes.retain(|t| t != "Kvantum");
        let cur = std::fs::read_to_string(config_home().join("Kvantum/kvantum.kvconfig"))
            .ok()
            .and_then(|t| ini_get(&t, "General", "theme"))
            .unwrap_or_default();
        (themes, cur)
    });

    let plasma = has_program("plasma-apply-colorscheme").then(|| {
        let out = Command::new("plasma-apply-colorscheme")
            .arg("--list-schemes")
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        let mut cur = String::new();
        let names = out
            .lines()
            .filter_map(|l| l.trim().strip_prefix("* "))
            .map(|l| {
                let name = l.split(" (").next().unwrap_or(l).trim().to_string();
                if l.contains("(current") {
                    cur = name.clone();
                }
                name
            })
            .collect();
        (names, cur)
    });

    let tools = TOOLS.iter().map(|t| (*t, has_program(t.exe))).collect();

    Ok(Data {
        desktop,
        gtk_themes,
        icon_themes,
        cursor_themes,
        fonts,
        gtk,
        gsettings,
        qt,
        platform_theme: std::env::var("QT_QPA_PLATFORMTHEME").unwrap_or_default(),
        kvantum,
        plasma,
        tools,
    })
}

// ------------------------------------------------------------------ writing

fn apply_gtk(g: &Gtk, gsettings: bool) -> Result<(), String> {
    let font = format!("{} {}", g.font, g.font_size);
    let size = g.cursor_size.to_string();
    let dark = if g.dark { "1" } else { "0" };
    let mut keys: Vec<(&str, &str, &str)> = vec![];
    if !g.theme.is_empty() {
        keys.push(("Settings", "gtk-theme-name", &g.theme));
    }
    if !g.icons.is_empty() {
        keys.push(("Settings", "gtk-icon-theme-name", &g.icons));
    }
    if !g.cursor.is_empty() {
        keys.push(("Settings", "gtk-cursor-theme-name", &g.cursor));
        keys.push(("Settings", "gtk-cursor-theme-size", &size));
    }
    if !g.font.is_empty() {
        keys.push(("Settings", "gtk-font-name", &font));
    }
    keys.push(("Settings", "gtk-application-prefer-dark-theme", dark));
    edit_ini(&config_home().join("gtk-3.0/settings.ini"), &keys)?;
    edit_ini(&config_home().join("gtk-4.0/settings.ini"), &keys)?;

    // GTK 2: key="value" lines without sections.
    let rc = home().join(".gtkrc-2.0");
    let old = std::fs::read_to_string(&rc).unwrap_or_default();
    let mut text = old.clone();
    for (_, k, v) in &keys {
        if k.contains("prefer-dark") {
            continue;
        }
        let value = if k.ends_with("size") {
            v.to_string()
        } else {
            format!("\"{v}\"")
        };
        text = ini_set(&text, "", k, &value);
    }
    if text != old {
        write_with_backup(&rc, &old, &text)?;
    }

    // Default cursor for X11 apps and the desktop background.
    if !g.cursor.is_empty() {
        let idx = home().join(".icons/default/index.theme");
        let old = std::fs::read_to_string(&idx).unwrap_or_default();
        let text = ini_set(&old, "Icon Theme", "Inherits", &g.cursor);
        if text != old {
            write_with_backup(&idx, &old, &text)?;
        }
    }

    if gsettings {
        let set = |k: &str, v: &str| {
            let _ = Command::new("gsettings")
                .args(["set", "org.gnome.desktop.interface", k, v])
                .status();
        };
        if !g.theme.is_empty() {
            set("gtk-theme", &g.theme);
        }
        if !g.icons.is_empty() {
            set("icon-theme", &g.icons);
        }
        if !g.cursor.is_empty() {
            set("cursor-theme", &g.cursor);
            set("cursor-size", &size);
        }
        if !g.font.is_empty() {
            set("font-name", &font);
        }
        set(
            "color-scheme",
            if g.dark { "prefer-dark" } else { "default" },
        );
    }
    // Hyprland changes the cursor live.
    if !g.cursor.is_empty() && std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        let _ = Command::new("hyprctl")
            .args(["setcursor", &g.cursor, &size])
            .status();
    }
    Ok(())
}

fn apply_qt(q: &Qt, tools: &[&str]) -> Result<(), String> {
    for tool in tools {
        let path = config_home().join(format!("{tool}/{tool}.conf"));
        let custom = if q.scheme.is_empty() { "false" } else { "true" };
        let mut keys = vec![
            ("Appearance", "style", q.style.as_str()),
            ("Appearance", "custom_palette", custom),
        ];
        if !q.icons.is_empty() {
            keys.push(("Appearance", "icon_theme", q.icons.as_str()));
        }
        if !q.scheme.is_empty() {
            // qt5ct and qt6ct ship schemes with the same names.
            let scheme = q.scheme.replace("qt6ct", tool).replace("qt5ct", tool);
            let scheme = if Path::new(&scheme).exists() {
                scheme
            } else {
                q.scheme.clone()
            };
            edit_ini(&path, &[("Appearance", "color_scheme_path", &scheme)])?;
        }
        edit_ini(&path, &keys)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ini_editing() {
        let t = "[Settings]\ngtk-theme-name=Adwaita\n\n[Other]\nx=1\n";
        let t2 = ini_set(t, "Settings", "gtk-theme-name", "Arc");
        assert_eq!(t2, "[Settings]\ngtk-theme-name=Arc\n\n[Other]\nx=1\n");
        let t3 = ini_set(&t2, "Settings", "gtk-font-name", "Inter 11");
        assert_eq!(
            t3,
            "[Settings]\ngtk-theme-name=Arc\ngtk-font-name=Inter 11\n\n[Other]\nx=1\n"
        );
        assert_eq!(
            ini_set("", "General", "theme", "KvArc"),
            "[General]\ntheme=KvArc\n"
        );
        assert_eq!(ini_get(&t3, "Other", "x").as_deref(), Some("1"));
        assert_eq!(ini_set("a=1\n", "", "b", "\"x\""), "a=1\nb=\"x\"\n");
        assert_eq!(
            ini_get("gtk-theme-name=\"Arc\"\n", "", "gtk-theme-name").as_deref(),
            Some("Arc")
        );
    }

    #[test]
    fn fonts() {
        assert_eq!(split_font("Noto Sans 11"), ("Noto Sans".into(), 11));
        assert_eq!(split_font("Inter"), ("Inter".into(), 11));
    }
}
