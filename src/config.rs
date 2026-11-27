//! User settings, saved to `~/.config/pakt/config.toml`.
//!
//! The file is plain TOML, so power users can also edit it by hand.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Show power-user features (command previews, command editor).
    pub advanced: bool,
    pub dark: bool,
    pub accent: Accent,
    /// Show a confirmation dialog before anything changes the system.
    pub confirm: bool,
    /// How many versions of each package `Clean cache` keeps.
    pub keep_versions: u32,
    /// Check for updates when the app starts.
    pub check_on_start: bool,
    /// Check in the background every N hours (0 = never).
    pub check_interval_hours: u32,
    /// Show Flatpak apps alongside system packages.
    pub flatpak: bool,
    /// Search and update AUR packages with paru/yay when installed.
    pub aur: bool,
    /// Show Snap apps alongside system packages.
    pub snap: bool,
    /// Manage AppImages in `appimage_dir`.
    pub appimage: bool,
    pub appimage_dir: String,
    /// Discover installs the Flatpak version when there's a choice.
    pub prefer_flatpak: bool,
    /// Show a tray icon.
    pub tray: bool,
    /// What closing the window does: ask, hide to the tray, or quit.
    pub on_close: CloseAction,
    /// Desktop notifications for new updates and finished jobs.
    pub notify: bool,
    /// Show Arch News you haven't read before updating.
    pub news_check: bool,
    /// Newest news item you've marked as read (unix time).
    pub news_read_until: i64,
    /// reflector settings.
    pub mirror_country: String,
    pub mirror_count: u32,
    /// Your own command for a built-in action, keyed "<manager>.<action id>",
    /// e.g. "pacman.upgrade".
    pub overrides: BTreeMap<String, CommandOverride>,
    /// Your own buttons.
    pub custom: Vec<CustomAction>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            advanced: false,
            dark: true,
            accent: Accent::Blue,
            confirm: true,
            keep_versions: 3,
            check_on_start: true,
            check_interval_hours: 3,
            flatpak: true,
            aur: true,
            snap: true,
            appimage: true,
            appimage_dir: "~/Applications".into(),
            prefer_flatpak: false,
            tray: true,
            on_close: CloseAction::Ask,
            notify: true,
            news_check: true,
            news_read_until: 0,
            mirror_country: String::new(),
            mirror_count: 20,
            overrides: BTreeMap::new(),
            custom: vec![CustomAction {
                name: "Mirror status".into(),
                command: "pacman-conf --repo-list && grep -m5 '^Server' /etc/pacman.d/mirrorlist"
                    .into(),
                root: false,
                per_package: false,
            }],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CommandOverride {
    pub command: String,
    pub root: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CustomAction {
    pub name: String,
    /// Shell command. Placeholders: {package}, {packages}.
    pub command: String,
    /// Run as administrator (asks for your password).
    pub root: bool,
    /// Show on the package details panel instead of the Home page.
    pub per_package: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Accent {
    Blue,
    Violet,
    Teal,
    Green,
    Orange,
    Pink,
}

impl Accent {
    pub const ALL: [Accent; 6] = [
        Self::Blue,
        Self::Violet,
        Self::Teal,
        Self::Green,
        Self::Orange,
        Self::Pink,
    ];

    pub fn rgb(self) -> (u8, u8, u8) {
        match self {
            Self::Blue => (0x5b, 0x8d, 0xef),
            Self::Violet => (0x8b, 0x6c, 0xf6),
            Self::Teal => (0x14, 0xb8, 0xa6),
            Self::Green => (0x34, 0xc7, 0x59),
            Self::Orange => (0xf5, 0x9e, 0x0b),
            Self::Pink => (0xec, 0x48, 0x99),
        }
    }
}

impl std::fmt::Display for Accent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

pub fn path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("pakt").join("config.toml")
}

impl Config {
    /// Load settings; falls back to defaults if the file is missing or broken.
    pub fn load() -> (Self, Option<String>) {
        let p = path();
        match std::fs::read_to_string(&p) {
            Ok(s) => match toml::from_str(&s) {
                Ok(c) => (c, None),
                Err(e) => (
                    Self::default(),
                    Some(format!("Settings file has an error, using defaults: {e}")),
                ),
            },
            Err(_) => (Self::default(), None),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let p = path();
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let s = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&p, s).map_err(|e| e.to_string())
    }
}

/// What closing the window does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CloseAction {
    /// Ask every time.
    #[default]
    Ask,
    /// Hide to the tray and keep running.
    Tray,
    /// Quit Pakt.
    Quit,
}
