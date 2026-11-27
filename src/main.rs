//! Pakt: a friendly front end for your package manager.
//!
//! Structure:
//! * `backend/`    – one file per package source behind the `Backend` trait
//!   (pacman + AUR helper, apt, dnf/zypper, Flatpak, Snap, AppImage), plus
//!   pacman.conf editing
//! * `features/`   – areas with their own state and messages (details tabs,
//!   file search, maintenance, export/import, Discover, Appearance)
//! * `catalog.rs`  – the Discover app list
//! * `commands.rs` – fills in command templates ({packages}, {keep}, ...)
//! * `config.rs`   – settings saved to ~/.config/pakt/config.toml
//! * `runner.rs`   – runs commands (via pkexec) and streams their output
//! * `progress.rs` – turns command output into a progress bar and stats
//! * `news.rs`     – Arch News feed
//! * `tray.rs`     – tray icon and desktop notifications
//! * `main.rs`     – app state and how it reacts to messages (this file)
//! * `ui/`         – how everything is drawn

mod backend;
mod catalog;
mod commands;
mod config;
mod features;
mod news;
mod progress;
mod runner;
mod tray;
mod ui;

use backend::pacman_conf::{self, PacmanOptions};
use backend::{
    Backend, CacheInfo, CachedVersion, Details, InstallReason, InstalledPkg, Orphan, Package,
    SourceKind, Transaction, Update,
};
use commands::{Prepared, Vars};
use config::{Accent, CloseAction, CommandOverride, Config, CustomAction};
use iced::keyboard::{self, Key, Modifiers, key};
use iced::widget::text_input;
use iced::{Subscription, Task, Theme, window};
use news::NewsItem;
use progress::Progress;
use runner::RunEvent;
use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;
use tray::{TrayEvent, TrayHandle};

fn main() -> iced::Result {
    // Helper mode used by AppImage actions: `pakt appimage ...`.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("appimage") {
        std::process::exit(backend::appimage::cli(&args[1..]));
    }
    // A daemon keeps running with no window open, so "minimise to tray" can
    // really close the window (hiding a window isn't supported on Wayland)
    // and open a fresh one from the tray.
    iced::daemon("Pakt", App::update, App::view_window)
        .theme(App::theme)
        .subscription(App::subscription)
        .font(include_bytes!("../assets/lucide.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/Geist-Regular.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/Geist-Medium.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/Geist-SemiBold.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/GeistMono-Regular.ttf").as_slice())
        .default_font(ui::style::SANS)
        .antialiasing(true)
        .run_with(App::new)
}

/// Settings for the main window.
fn window_settings() -> window::Settings {
    window::Settings {
        size: iced::Size::new(1260.0, 840.0),
        min_size: Some(iced::Size::new(900.0, 600.0)),
        // We decide what closing does (ask, tray or quit).
        exit_on_close_request: false,
        #[cfg(target_os = "linux")]
        platform_specific: window::settings::PlatformSpecific {
            // Matches pakt.desktop, so docks and Wayland compositors show the icon.
            application_id: "pakt".into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

// ------------------------------------------------------------------ types

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Discover,
    Updates,
    Search,
    Installed,
    Maintenance,
    History,
    System,
    Appearance,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Commands,
    Buttons,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallFilter {
    All,
    Installed,
    Explicit,
    Dependency,
    NotInstalled,
}

impl InstallFilter {
    pub const ALL: [InstallFilter; 5] = [
        Self::All,
        Self::Installed,
        Self::Explicit,
        Self::Dependency,
        Self::NotInstalled,
    ];

    fn matches(self, r: InstallReason) -> bool {
        match self {
            Self::All => true,
            Self::Installed => r != InstallReason::NotInstalled,
            Self::Explicit => r == InstallReason::Explicit,
            Self::Dependency => r == InstallReason::Dependency,
            Self::NotInstalled => r == InstallReason::NotInstalled,
        }
    }
}

impl std::fmt::Display for InstallFilter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::All => "Any status",
            Self::Installed => "Installed",
            Self::Explicit => "Installed by you",
            Self::Dependency => "Installed as dependency",
            Self::NotInstalled => "Not installed",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstalledView {
    All,
    Explicit,
    Dependency,
    Foreign,
    /// Only one extra source: Flatpak, Snap or AppImage.
    Source(&'static str),
}

impl InstalledView {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Explicit => "Installed by you",
            Self::Dependency => "Dependencies",
            Self::Foreign => "AUR / foreign",
            Self::Source("flatpak") => "Flatpak",
            Self::Source("snap") => "Snap",
            Self::Source("appimage") => "AppImages",
            Self::Source(s) => s,
        }
    }

    fn matches(self, p: &InstalledPkg, system: &str) -> bool {
        match self {
            Self::All => true,
            Self::Explicit => p.reason == InstallReason::Explicit && p.source == system,
            Self::Dependency => p.reason == InstallReason::Dependency,
            Self::Foreign => p.foreign,
            Self::Source(s) => p.source == s,
        }
    }
}

impl std::fmt::Display for InstalledView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::All => "Show everything",
            v => v.label(),
        })
    }
}

/// List or size chart on the Installed page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstalledLayout {
    List,
    Sizes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    Name,
    Size,
    Newest,
    Oldest,
}

impl SortBy {
    pub const ALL: [SortBy; 4] = [Self::Name, Self::Size, Self::Newest, Self::Oldest];
}

impl std::fmt::Display for SortBy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Name => "Sort by name",
            Self::Size => "Largest first",
            Self::Newest => "Recently installed",
            Self::Oldest => "Oldest installed",
        })
    }
}

pub const ALL_REPOS: &str = "All sources";

/// A package, identified by the source it belongs to and its name.
pub type Key2 = (&'static str, String);

/// What a job is, so we know what to refresh when it finishes.
#[derive(Debug, Clone)]
pub enum JobKind {
    Upgrade(Vec<Update>),
    Packages,
    Orphans(u64),
    Cache(u64),
    Mirrors,
    Conf,
    /// Checking every package's files; output is parsed as it arrives.
    Verify,
    /// Changed config files (.pacnew etc.).
    Configs,
    /// Theming tools installed from the Appearance page.
    Look,
    Other,
}

/// A running job: one or more commands run one after another.
#[derive(Debug, Clone)]
pub struct Job {
    pub title: String,
    pub kind: JobKind,
    pub pid: Option<u32>,
    pub progress: Progress,
    /// Current step (1-based) and number of steps.
    pub step: (usize, usize),
    pub step_title: String,
    pub failed: bool,
}

/// Something waiting for the user to confirm.
#[derive(Debug, Clone)]
pub struct Pending {
    pub title: String,
    pub explain: String,
    pub steps: Vec<Prepared>,
    pub kind: JobKind,
    /// Extra warning, e.g. unread Arch News before an update.
    pub warning: Option<String>,
    pub destructive: bool,
}

#[derive(Debug, Clone)]
pub struct LogLine {
    pub text: String,
    pub kind: LogKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogKind {
    Command,
    Out,
    Err,
    Info,
}

#[derive(Debug, Clone)]
pub struct MirrorInfo {
    pub servers: Vec<String>,
    /// Unix time the mirror list was last written.
    pub modified: Option<i64>,
    pub reflector: bool,
}

pub type Loaded<T> = Option<Result<T, String>>;

/// Results that arrive from several sources and are shown merged.
#[derive(Debug)]
pub struct Multi<T> {
    pub by: BTreeMap<&'static str, Result<Vec<T>, String>>,
    pub pending: usize,
    /// Source order for merged lists (system manager first).
    pub order: Vec<&'static str>,
}

impl<T> Default for Multi<T> {
    fn default() -> Self {
        Self {
            by: BTreeMap::new(),
            pending: 0,
            order: vec![],
        }
    }
}

impl<T: Clone> Multi<T> {
    fn start(&mut self, srcs: &[Arc<dyn Backend>]) {
        self.by.clear();
        self.pending = srcs.len();
        self.order = srcs.iter().map(|b| b.name()).collect();
    }
    fn arrive(&mut self, src: &'static str, r: Result<Vec<T>, String>) {
        self.by.insert(src, r);
        self.pending = self.pending.saturating_sub(1);
    }
    pub fn loading(&self) -> bool {
        self.pending > 0
    }
    /// All successful results, in source order.
    pub fn all(&self) -> Vec<&T> {
        self.order
            .iter()
            .filter_map(|k| self.by.get(k))
            .filter_map(|r| r.as_ref().ok())
            .flatten()
            .collect()
    }
    pub fn error(&self, src: &str) -> Option<&String> {
        self.by.get(src).and_then(|r| r.as_ref().err())
    }
    pub fn errors(&self) -> Vec<(&'static str, &String)> {
        self.by
            .iter()
            .filter_map(|(k, r)| r.as_ref().err().map(|e| (*k, e)))
            .collect()
    }
    pub fn loaded(&self) -> bool {
        !self.by.is_empty() || self.pending == 0
    }
}

// ------------------------------------------------------------------ state

pub struct App {
    pub config: Config,
    pub theme: Theme,
    pub backends: Vec<Arc<dyn Backend>>,
    /// Index (in `backends`) of the active system package manager.
    pub current: usize,
    pub page: Page,
    pub settings_tab: SettingsTab,
    pub notice: Option<String>,

    // updates
    pub updates: Multi<Update>,
    pub updates_checked: bool,
    pub last_upgrade: Option<Vec<Update>>,
    pub notified_updates: usize,
    pub background_check: bool,
    pub restart_needed: Vec<String>,

    // search
    pub query: String,
    pub results: Multi<Package>,
    pub searched: bool,
    pub repo_filter: String,
    pub install_filter: InstallFilter,
    pub search_sel: BTreeSet<Key2>,
    /// Repo of each search result, to route installs (AUR vs repo).
    pub result_repo: BTreeMap<Key2, String>,

    // details
    pub selected_key: Option<Key2>,
    pub selected: Loaded<Details>,
    pub cached_versions: Vec<CachedVersion>,

    // installed
    pub installed: Multi<InstalledPkg>,
    pub installed_filter: String,
    pub installed_view: InstalledView,
    pub sort: SortBy,
    pub installed_sel: BTreeSet<Key2>,
    pub installed_layout: InstalledLayout,
    /// Path typed in when no file picker is available.
    pub appimage_path: Option<String>,

    // feature areas
    pub inspect: features::inspect::State,
    pub files: features::filesearch::State,
    pub maint: features::maint::State,
    pub port: Option<features::port::State>,
    pub discover: features::discover::State,
    pub look: features::look::State,

    // cleanup
    pub orphans: Loaded<Vec<Orphan>>,
    pub cache: Loaded<CacheInfo>,
    pub cleanup_note: Option<String>,

    // history
    pub history: Multi<Transaction>,
    pub history_source: &'static str,
    pub history_filter: String,
    pub history_open: HashSet<(&'static str, usize)>,

    // news
    pub news: Loaded<Vec<NewsItem>>,

    // system
    pub conf: Loaded<(String, PacmanOptions)>,
    pub conf_draft: Option<PacmanOptions>,
    pub mirrors: Option<MirrorInfo>,

    // jobs & log
    pub pending: Option<Pending>,
    pub queue: VecDeque<Prepared>,
    pub job: Option<Job>,
    pub log: Vec<LogLine>,
    pub log_open: bool,
    /// The sidebar package-manager list is open.
    pub pm_menu: bool,
    pub status: Option<(bool, String)>,
    pub tick: u64,

    // window & tray
    pub tray: Option<TrayHandle>,
    pub window: Option<window::Id>,
    pub hidden: bool,
    /// The "Minimise to tray or quit?" dialog is open.
    pub close_ask: bool,
    /// "Remember my choice" in that dialog.
    pub close_remember: bool,
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum Message {
    Noop,
    Navigate(Page),
    SelectBackend(String),
    TogglePmMenu,
    RefreshAll,
    DismissNotice,
    OpenLink(String),
    Tick,

    // updates
    RefreshUpdates,
    BackgroundCheck,
    UpdatesLoaded(&'static str, Result<Vec<Update>, String>),
    UpgradeAll,
    DismissRestart,

    // search
    QueryChanged(String),
    SearchFor(String),
    Search,
    SearchDone(&'static str, Result<Vec<Package>, String>),
    RepoFilter(String),
    InstallFilter(InstallFilter),
    ToggleSearchSel(Key2),
    ClearSearchSel,
    InstallSelected,

    // details
    Select(&'static str, String),
    DetailsLoaded(Key2, Result<Details, String>),
    CachedLoaded(Key2, Result<Vec<CachedVersion>, String>),
    CloseDetails,
    PackageAction(&'static str, &'static str, Vec<String>),

    // installed
    InstalledLoaded(&'static str, Result<Vec<InstalledPkg>, String>),
    InstalledFilter(String),
    InstalledView(InstalledView),
    Sort(SortBy),
    ToggleInstalledSel(Key2),
    SelectAllShown,
    ClearInstalledSel,
    RemoveSelected,
    InstalledLayout(InstalledLayout),
    AddAppImage,
    AppImagePicked(Result<String, String>),
    AppImagePath(String),
    SetSnap(bool),
    SetAppImage(bool),
    SetAppImageDir(String),
    SetPreferFlatpak(bool),

    // feature areas
    Inspect(features::inspect::Msg),
    Files(features::filesearch::Msg),
    Maint(features::maint::Msg),
    Port(features::port::Msg),
    Discover(features::discover::Msg),
    Look(features::look::Msg),
    OpenFolder(String),

    // cleanup
    RefreshCleanup,
    OrphansLoaded(Result<Vec<Orphan>, String>),
    CacheLoaded(Result<CacheInfo, String>),
    CacheAfterClean(u64, Result<CacheInfo, String>),
    KeepVersions(u32),
    RemoveOrphans,
    CleanCache,
    CleanUninstalledCache,
    RemoveUnusedFlatpak,

    // history
    HistoryLoaded(&'static str, Result<Vec<Transaction>, String>),
    HistorySource(&'static str),
    HistoryFilter(String),
    ToggleTxn(&'static str, usize),

    // news
    RefreshNews,
    NewsLoaded(Result<Vec<NewsItem>, String>),
    MarkNewsRead,

    // system
    RefreshSystem,
    ConfLoaded(Result<(String, PacmanOptions), String>),
    MirrorsLoaded(MirrorInfo),
    ConfParallel(u32),
    ConfColor(bool),
    ConfVerbose(bool),
    ConfCandy(bool),
    ConfMultilib(bool),
    ConfIgnore(String),
    ConfRevert,
    ConfSave,
    MirrorCountry(String),
    MirrorCount(u32),
    RankMirrors,
    FixKeyring,

    // custom buttons
    RunCustom(usize, Option<String>),

    // settings
    SettingsTab(SettingsTab),
    SetAdvanced(bool),
    SetDark(bool),
    SetAccent(Accent),
    SetConfirm(bool),
    SetCheckOnStart(bool),
    SetInterval(u32),
    SetFlatpak(bool),
    SetAur(bool),
    SetTray(bool),
    SetOnClose(CloseAction),
    SetNotify(bool),
    SetNewsCheck(bool),
    OverrideCommand(&'static str, String),
    OverrideRoot(&'static str, bool),
    ResetOverride(&'static str),
    CustomName(usize, String),
    CustomCommand(usize, String),
    CustomRoot(usize, bool),
    CustomPerPackage(usize, bool),
    CustomAdd,
    CustomDelete(usize),
    CustomMove(usize, bool),
    OpenConfigFolder,

    // confirm dialog
    PendingEdit(usize, String),
    Confirm,
    Dismiss,

    // jobs & log
    Run(RunEvent),
    Cancel,
    ToggleLog,
    ClearLog,
    CopyLog,

    // window & tray
    FocusSearch,
    WindowOpened(Option<window::Id>),
    CloseRequested(window::Id),
    /// Ctrl+W: same as the window's close button.
    CloseWindow,
    /// Ctrl+Q or Quit in the tray.
    Quit,
    /// An answer in the close dialog.
    CloseChoice(CloseAction),
    CloseRemember(bool),
    TrayReady(TrayHandle),
    TrayFailed(String),
    Tray(TrayEvent),
}

/// Run a blocking backend query on a worker thread.
pub(crate) fn query<T, F, M>(backend: &Arc<dyn Backend>, f: F, msg: M) -> Task<Message>
where
    T: Send + 'static,
    F: FnOnce(&dyn Backend) -> T + Send + 'static,
    M: Fn(T) -> Message + Send + 'static,
{
    let b = backend.clone();
    blocking(move || f(b.as_ref()), msg)
}

/// Run any blocking function on a worker thread.
pub(crate) fn blocking<T, F, M>(f: F, msg: M) -> Task<Message>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
    M: Fn(T) -> Message + Send + 'static,
{
    Task::perform(
        async move {
            tokio::task::spawn_blocking(f)
                .await
                .expect("background task panicked")
        },
        msg,
    )
}

pub fn search_input_id() -> text_input::Id {
    text_input::Id::new("search")
}

pub fn make_theme(config: &Config) -> Theme {
    use iced::Color;
    use iced::theme::Palette;
    let (r, g, b) = config.accent.rgb();
    let accent = Color::from_rgb8(r, g, b);
    let palette = if config.dark {
        Palette {
            background: Color::from_rgb8(0x14, 0x15, 0x1b),
            text: Color::from_rgb8(0xe7, 0xe8, 0xee),
            primary: accent,
            success: Color::from_rgb8(0x4a, 0xde, 0x80),
            danger: Color::from_rgb8(0xf8, 0x71, 0x71),
        }
    } else {
        Palette {
            background: Color::from_rgb8(0xf6, 0xf7, 0xfb),
            text: Color::from_rgb8(0x1c, 0x1e, 0x26),
            primary: accent,
            success: Color::from_rgb8(0x16, 0xa3, 0x4a),
            danger: Color::from_rgb8(0xdc, 0x26, 0x26),
        }
    };
    Theme::custom("Pakt".into(), palette)
}

/// Packages whose update means a restart is a good idea.
fn needs_restart(name: &str) -> bool {
    name.starts_with("linux")
        && !name.starts_with("linux-api")
        && !name.starts_with("linux-firmware-")
        || matches!(
            name,
            "systemd"
                | "glibc"
                | "mesa"
                | "nvidia"
                | "nvidia-dkms"
                | "nvidia-open"
                | "dbus"
                | "amd-ucode"
                | "intel-ucode"
                | "linux-firmware"
        )
}

impl App {
    fn new() -> (Self, Task<Message>) {
        let (config, notice) = Config::load();
        let mut backends: Vec<_> = backend::all_backends(&config.appimage_dir)
            .into_iter()
            .filter(|b| b.available())
            .collect();
        // Extra sources only make sense next to a system package manager.
        if !backends.iter().any(|b| b.kind() == SourceKind::System) {
            backends.clear();
        }
        let current = backends
            .iter()
            .position(|b| b.kind() == SourceKind::System)
            .unwrap_or(0);
        let app = Self {
            theme: make_theme(&config),
            backends,
            current,
            page: Page::Home,
            settings_tab: SettingsTab::General,
            notice,
            updates: Multi::default(),
            updates_checked: false,
            last_upgrade: None,
            notified_updates: 0,
            background_check: false,
            restart_needed: vec![],
            query: String::new(),
            results: Multi::default(),
            searched: false,
            repo_filter: ALL_REPOS.into(),
            install_filter: InstallFilter::All,
            search_sel: BTreeSet::new(),
            result_repo: BTreeMap::new(),
            selected_key: None,
            selected: None,
            cached_versions: vec![],
            installed: Multi::default(),
            installed_filter: String::new(),
            installed_view: InstalledView::All,
            sort: SortBy::Name,
            installed_sel: BTreeSet::new(),
            installed_layout: InstalledLayout::List,
            appimage_path: None,
            inspect: Default::default(),
            files: Default::default(),
            maint: Default::default(),
            port: None,
            discover: Default::default(),
            look: Default::default(),
            orphans: None,
            cache: None,
            cleanup_note: None,
            history: Multi::default(),
            history_source: "pacman",
            history_filter: String::new(),
            history_open: HashSet::new(),
            news: None,
            conf: None,
            conf_draft: None,
            mirrors: None,
            pending: None,
            queue: VecDeque::new(),
            job: None,
            log: vec![],
            log_open: false,
            pm_menu: false,
            status: None,
            tick: 0,
            tray: None,
            window: None,
            hidden: false,
            close_ask: false,
            close_remember: false,
            config,
        };
        let (id, open) = window::open(window_settings());
        let mut app = app;
        app.window = Some(id);
        let mut t = vec![open.map(|id| Message::WindowOpened(Some(id)))];
        if !app.backends.is_empty() {
            t.push(Task::done(Message::RefreshAll));
            if app.config.check_on_start {
                t.push(Task::done(Message::RefreshUpdates));
            }
        }
        (app, Task::batch(t))
    }

    fn view_window(&self, _id: window::Id) -> iced::Element<'_, Message> {
        self.view()
    }

    fn theme(&self, _id: window::Id) -> Theme {
        self.theme.clone()
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            keyboard::on_key_press(|key: Key, mods: Modifiers| match key.as_ref() {
                Key::Character("f") if mods.command() => Some(Message::FocusSearch),
                Key::Character("l") if mods.command() => Some(Message::ToggleLog),
                Key::Named(key::Named::F5) => Some(Message::RefreshAll),
                Key::Character("w") if mods.command() => Some(Message::CloseWindow),
                Key::Character("q") if mods.command() => Some(Message::Quit),
                Key::Named(key::Named::Escape) => Some(Message::Dismiss),
                _ => None,
            }),
            window::close_requests().map(Message::CloseRequested),
        ];
        if self.job.is_some() {
            subs.push(iced::time::every(Duration::from_millis(80)).map(|_| Message::Tick));
        }
        if self.config.check_interval_hours > 0 {
            subs.push(
                iced::time::every(Duration::from_secs(
                    self.config.check_interval_hours as u64 * 3600,
                ))
                .map(|_| Message::BackgroundCheck),
            );
        }
        if self.config.tray {
            subs.push(Subscription::run(tray::worker));
        }
        Subscription::batch(subs)
    }

    // ---------------------------------------------------------- helpers

    pub fn backend(&self) -> Option<&Arc<dyn Backend>> {
        self.backends.get(self.current)
    }

    pub fn backend_named(&self, name: &str) -> Option<&Arc<dyn Backend>> {
        self.backends.iter().find(|b| b.name() == name)
    }

    /// The system manager plus enabled extra sources (Flatpak).
    pub fn sources(&self) -> Vec<Arc<dyn Backend>> {
        let mut v: Vec<Arc<dyn Backend>> = self.backend().cloned().into_iter().collect();
        for b in &self.backends {
            if b.kind() == SourceKind::Extra && self.source_enabled(b.name()) {
                v.push(b.clone());
            }
        }
        v
    }

    /// Is this extra source switched on in Settings?
    pub fn source_enabled(&self, name: &str) -> bool {
        match name {
            "flatpak" => self.config.flatpak,
            "snap" => self.config.snap,
            "appimage" => self.config.appimage,
            _ => true,
        }
    }

    /// Is this extra source installed and switched on?
    pub fn source_on(&self, name: &str) -> bool {
        self.source_enabled(name) && self.backend_named(name).is_some()
    }

    pub fn system_backends(&self) -> Vec<&Arc<dyn Backend>> {
        self.backends
            .iter()
            .filter(|b| b.kind() == SourceKind::System)
            .collect()
    }

    pub fn is_pacman(&self) -> bool {
        self.backend().map(|b| b.name()) == Some("pacman")
    }

    pub fn flatpak_on(&self) -> bool {
        self.source_on("flatpak")
    }

    pub fn aur_helper(&self) -> Option<&'static str> {
        if !self.config.aur {
            return None;
        }
        self.backend().and_then(|b| b.helper())
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    pub fn all_updates(&self) -> Vec<&Update> {
        self.updates
            .all()
            .into_iter()
            .filter(|u| u.origin != "aur" || self.aur_helper().is_some())
            .collect()
    }

    pub fn update_count(&self) -> usize {
        self.all_updates().len()
    }

    /// Arch News newer than what you've read and newer than your last
    /// system update.
    pub fn unread_news(&self) -> Vec<&NewsItem> {
        if !self.config.news_check || !self.is_pacman() {
            return vec![];
        }
        let Some(Ok(items)) = &self.news else {
            return vec![];
        };
        let since_upgrade = self.last_upgrade_time().unwrap_or(0) - 86_400;
        let threshold = since_upgrade.max(self.config.news_read_until);
        let month_ago = items.first().map(|i| i.date).unwrap_or(0) - 45 * 86_400;
        items
            .iter()
            .filter(|i| i.date > threshold && i.date > month_ago)
            .collect()
    }

    pub fn last_upgrade_time(&self) -> Option<i64> {
        let h = self.history.by.get("pacman")?.as_ref().ok()?;
        h.iter()
            .find(|t| {
                t.changes
                    .iter()
                    .any(|c| c.kind == backend::ChangeKind::Upgraded)
            })
            .and_then(|t| news::parse_log_time(&t.time))
    }

    /// Search results after the repo / install filters.
    pub fn filtered_results(&self) -> Vec<&Package> {
        self.results
            .all()
            .into_iter()
            .filter(|p| self.repo_filter == ALL_REPOS || p.repo == self.repo_filter)
            .filter(|p| self.install_filter.matches(p.reason))
            .collect()
    }

    pub fn repos(&self) -> Vec<String> {
        let mut repos = vec![ALL_REPOS.to_string()];
        for p in self.results.all() {
            if !repos.contains(&p.repo) {
                repos.push(p.repo.clone());
            }
        }
        repos
    }

    pub fn installed_views(&self) -> Vec<InstalledView> {
        let mut v = vec![
            InstalledView::All,
            InstalledView::Explicit,
            InstalledView::Dependency,
        ];
        if self.is_pacman() {
            v.push(InstalledView::Foreign);
        }
        for s in ["flatpak", "snap", "appimage"] {
            if self.source_on(s) {
                v.push(InstalledView::Source(s));
            }
        }
        v
    }

    /// Installed packages after the text filter, view and sort order.
    pub fn filtered_installed(&self) -> Vec<&InstalledPkg> {
        let needle = self.installed_filter.trim().to_lowercase();
        let system = self.backend().map(|b| b.name()).unwrap_or("");
        let mut v: Vec<&InstalledPkg> = self
            .installed
            .all()
            .into_iter()
            .filter(|p| self.installed_view.matches(p, system))
            .filter(|p| {
                needle.is_empty()
                    || p.name.to_lowercase().contains(&needle)
                    || p.description.to_lowercase().contains(&needle)
            })
            .collect();
        match self.sort {
            SortBy::Name => v.sort_by_key(|a| a.name.to_lowercase()),
            SortBy::Size => v.sort_by_key(|p| std::cmp::Reverse(p.size_bytes)),
            SortBy::Newest => v.sort_by_key(|p| std::cmp::Reverse(p.install_date)),
            SortBy::Oldest => v.sort_by_key(|p| p.install_date),
        }
        v
    }

    pub fn history_list(&self) -> Option<&Result<Vec<Transaction>, String>> {
        self.history.by.get(self.history_source)
    }

    pub fn filtered_history(&self) -> Vec<(usize, &Transaction)> {
        let Some(Ok(all)) = self.history_list() else {
            return vec![];
        };
        let needle = self.history_filter.trim().to_lowercase();
        all.iter()
            .enumerate()
            .filter(|(_, t)| {
                needle.is_empty()
                    || t.changes
                        .iter()
                        .any(|c| c.name.to_lowercase().contains(&needle))
                    || t.command.to_lowercase().contains(&needle)
            })
            .collect()
    }

    pub fn custom_global(&self) -> impl Iterator<Item = (usize, &CustomAction)> {
        self.config
            .custom
            .iter()
            .enumerate()
            .filter(|(_, c)| !c.per_package && !c.name.trim().is_empty())
    }

    pub fn custom_per_package(&self) -> impl Iterator<Item = (usize, &CustomAction)> {
        self.config
            .custom
            .iter()
            .enumerate()
            .filter(|(_, c)| c.per_package && !c.name.trim().is_empty())
    }

    pub(crate) fn vars(&self, packages: Vec<String>) -> Vars {
        Vars {
            packages,
            keep: self.config.keep_versions,
            ..Default::default()
        }
    }

    pub(crate) fn prepare(&self, b: &Arc<dyn Backend>, id: &str, vars: Vars) -> Option<Prepared> {
        commands::prepare(b.as_ref(), &self.config, id, &vars)
    }

    /// Confirm (if needed) and run one or more commands as one job.
    pub(crate) fn request(
        &mut self,
        title: String,
        explain: String,
        steps: Vec<Prepared>,
        kind: JobKind,
        warning: Option<String>,
    ) -> Task<Message> {
        if self.busy() || steps.is_empty() {
            return Task::none();
        }
        let destructive = title.starts_with("Remove");
        let needs_confirm =
            self.config.confirm && steps.iter().any(|s| s.root) || warning.is_some() || destructive;
        if needs_confirm {
            self.pending = Some(Pending {
                title,
                explain,
                steps,
                kind,
                warning,
                destructive,
            });
            Task::none()
        } else {
            self.start_job(title, steps, kind)
        }
    }

    pub(crate) fn request_one(&mut self, prep: Prepared, kind: JobKind) -> Task<Message> {
        let (title, explain) = (prep.title.clone(), prep.explain.clone());
        self.request(title, explain, vec![prep], kind, None)
    }

    pub(crate) fn start_job(
        &mut self,
        title: String,
        steps: Vec<Prepared>,
        kind: JobKind,
    ) -> Task<Message> {
        if self.busy() || steps.is_empty() {
            return Task::none();
        }
        self.log_open = true;
        self.status = None;
        let total = steps.len();
        self.queue = steps.into();
        self.job = Some(Job {
            title,
            kind,
            pid: None,
            progress: Progress::default(),
            step: (0, total),
            step_title: String::new(),
            failed: false,
        });
        self.set_tray_busy();
        self.next_step()
    }

    /// Start the next queued command of the current job.
    fn next_step(&mut self) -> Task<Message> {
        let Some(prep) = self.queue.pop_front() else {
            return Task::none();
        };
        let prefix = if prep.root { "# " } else { "$ " };
        self.push_log(format!("{prefix}{}", prep.command), LogKind::Command);
        if let Some(j) = &mut self.job {
            j.step.0 += 1;
            j.step_title = prep.title.clone();
            j.progress = Progress::default();
            j.pid = None;
        }
        Task::run(runner::run(prep.command, prep.root), Message::Run)
    }

    pub(crate) fn push_log(&mut self, text: String, kind: LogKind) {
        self.log.push(LogLine { text, kind });
        const MAX: usize = 5000;
        if self.log.len() > MAX {
            self.log.drain(..self.log.len() - MAX);
        }
    }

    pub(crate) fn save_config(&mut self) {
        self.theme = make_theme(&self.config);
        if let Err(e) = self.config.save() {
            self.notice = Some(format!("Couldn't save settings: {e}"));
        }
    }

    fn set_override(&mut self, id: &'static str, f: impl FnOnce(&mut CommandOverride)) {
        let Some(b) = self.backend().cloned() else {
            return;
        };
        let Some((command, root, def)) = commands::template(b.as_ref(), &self.config, id) else {
            return;
        };
        let mut o = CommandOverride { command, root };
        f(&mut o);
        let key = format!("{}.{id}", b.name());
        if o.command == def.command && o.root == def.root {
            self.config.overrides.remove(&key);
        } else {
            self.config.overrides.insert(key, o);
        }
        self.save_config();
    }

    fn tray_update(&self) -> Task<Message> {
        let Some(TrayHandle(h)) = self.tray.clone() else {
            return Task::none();
        };
        let n = self.update_count();
        let busy = self.job.as_ref().map(|j| j.title.clone());
        Task::perform(
            async move {
                h.update(move |t| {
                    t.updates = n;
                    t.busy = busy;
                })
                .await;
            },
            |_| Message::Noop,
        )
    }

    fn set_tray_busy(&self) {
        // Fire and forget; the next tray_update corrects it anyway.
        if let Some(TrayHandle(h)) = self.tray.clone() {
            let busy = self.job.as_ref().map(|j| j.title.clone());
            tokio::spawn(async move {
                h.update(move |t| t.busy = busy).await;
            });
        }
    }

    fn show_window(&mut self) -> Task<Message> {
        self.hidden = false;
        match self.window {
            Some(id) => Task::batch([
                window::change_mode(id, window::Mode::Windowed),
                window::gain_focus(id),
            ]),
            None => {
                let (id, open) = window::open(window_settings());
                self.window = Some(id);
                open.map(|id| Message::WindowOpened(Some(id)))
            }
        }
    }

    /// The tray icon is there to bring the window back.
    pub(crate) fn can_hide(&self) -> bool {
        self.config.tray && self.tray.is_some()
    }

    /// Close the window but keep running in the tray.
    fn hide_to_tray(&mut self) -> Task<Message> {
        self.close_ask = false;
        self.hidden = true;
        match self.window.take() {
            Some(id) => window::close(id),
            None => Task::none(),
        }
    }

    /// What closing the window does, following the setting.
    fn on_close(&mut self) -> Task<Message> {
        if !self.can_hide() {
            return iced::exit();
        }
        match self.config.on_close {
            CloseAction::Ask => {
                self.close_ask = true;
                self.close_remember = false;
                Task::none()
            }
            CloseAction::Tray => self.hide_to_tray(),
            CloseAction::Quit => iced::exit(),
        }
    }

    pub(crate) fn refresh_installed(&mut self) -> Task<Message> {
        let srcs = self.sources();
        self.installed.start(&srcs);
        Task::batch(srcs.iter().map(|b| {
            let n = b.name();
            query(
                b,
                |b| b.installed(),
                move |r| Message::InstalledLoaded(n, r),
            )
        }))
    }

    fn refresh_history(&mut self) -> Task<Message> {
        let srcs = self.sources();
        self.history.start(&srcs);
        Task::batch(srcs.iter().map(|b| {
            let n = b.name();
            query(b, |b| b.history(), move |r| Message::HistoryLoaded(n, r))
        }))
    }

    /// Which install action fits a package: AUR packages use the helper.
    fn install_action_for(&self, key: &Key2) -> &'static str {
        let from_search = self.result_repo.get(key).map(String::as_str) == Some("aur");
        let from_details = matches!(&self.selected, Some(Ok(d)) if d.aur && d.name == key.1);
        if key.0 == "pacman" && (from_search || from_details) {
            "aur_install"
        } else {
            "install"
        }
    }

    // ---------------------------------------------------------- update

    fn update(&mut self, message: Message) -> Task<Message> {
        let Some(b) = self.backend().cloned() else {
            return Task::none();
        };
        match message {
            Message::Noop => {}
            Message::Tick => self.tick = self.tick.wrapping_add(1),
            Message::Navigate(p) => {
                self.page = p;
                match p {
                    Page::Search => return text_input::focus(search_input_id()),
                    Page::System if self.conf.is_none() => {
                        return Task::done(Message::RefreshSystem);
                    }
                    Page::Appearance if self.look.data.is_none() => {
                        return Task::done(Message::Look(features::look::Msg::Refresh));
                    }
                    Page::Maintenance if self.maint.configs.is_none() => {
                        return Task::done(Message::Maint(features::maint::Msg::RefreshConfigs));
                    }
                    _ => {}
                }
            }
            Message::FocusSearch => {
                self.page = Page::Search;
                return text_input::focus(search_input_id());
            }
            Message::TogglePmMenu => self.pm_menu = !self.pm_menu,
            Message::SelectBackend(name) => {
                self.pm_menu = false;
                if let Some(i) = self.backends.iter().position(|b| b.name() == name)
                    && i != self.current
                    && !self.busy()
                {
                    self.current = i;
                    self.results = Multi::default();
                    self.selected = None;
                    self.selected_key = None;
                    return Task::batch([
                        Task::done(Message::RefreshAll),
                        Task::done(Message::RefreshUpdates),
                    ]);
                }
            }
            Message::RefreshAll => {
                let mut tasks = vec![
                    Task::done(Message::RefreshCleanup),
                    self.refresh_installed(),
                    self.refresh_history(),
                ];
                if self.updates_checked {
                    tasks.push(Task::done(Message::RefreshUpdates));
                }
                if self.is_pacman() && self.config.news_check {
                    tasks.push(Task::done(Message::RefreshNews));
                }
                if self.page == Page::System {
                    tasks.push(Task::done(Message::RefreshSystem));
                }
                tasks.push(Task::done(Message::Maint(
                    features::maint::Msg::RefreshConfigs,
                )));
                if self.maint.health.is_none() {
                    tasks.push(Task::done(Message::Maint(features::maint::Msg::RunHealth)));
                }
                return Task::batch(tasks);
            }
            Message::DismissNotice => self.notice = None,
            Message::OpenLink(url) => {
                let _ = std::process::Command::new("xdg-open").arg(url).spawn();
            }

            // ------------------------------------------------ updates
            Message::RefreshUpdates => {
                if self.updates.loading() {
                    return Task::none();
                }
                let srcs = self.sources();
                self.updates.start(&srcs);
                return Task::batch(srcs.iter().map(|b| {
                    let n = b.name();
                    query(
                        b,
                        |b| b.check_updates(),
                        move |r| Message::UpdatesLoaded(n, r),
                    )
                }));
            }
            Message::BackgroundCheck => {
                if !self.busy() {
                    self.background_check = true;
                    let mut t = vec![Task::done(Message::RefreshUpdates)];
                    if self.is_pacman() && self.config.news_check {
                        t.push(Task::done(Message::RefreshNews));
                    }
                    return Task::batch(t);
                }
            }
            Message::UpdatesLoaded(src, r) => {
                self.updates.arrive(src, r);
                if !self.updates.loading() {
                    self.updates_checked = true;
                    let n = self.update_count();
                    if self.background_check && self.config.notify && n > self.notified_updates {
                        tray::notify(
                            &format!("{n} update{} available", if n == 1 { "" } else { "s" }),
                            "Open Pakt to see what's new and install them.",
                        );
                    }
                    self.notified_updates = n;
                    self.background_check = false;
                    return self.tray_update();
                }
            }
            Message::UpgradeAll => {
                let pending: Vec<Update> = self.all_updates().into_iter().cloned().collect();
                let mut steps = Vec::new();
                let has = |src: &str, origin: Option<&str>| {
                    pending
                        .iter()
                        .any(|u| u.source == src && origin.is_none_or(|o| u.origin == o))
                };
                let repo_updates = pending
                    .iter()
                    .any(|u| u.source == b.name() && u.origin != "aur");
                if repo_updates || pending.is_empty() {
                    steps.extend(self.prepare(&b, "upgrade", Vars::default()));
                }
                if self.aur_helper().is_some() && has("pacman", Some("aur")) {
                    steps.extend(self.prepare(&b, "aur_upgrade", Vars::default()));
                }
                for xb in self.sources().into_iter().skip(1) {
                    if has(xb.name(), None) {
                        steps.extend(self.prepare(&xb, "upgrade", Vars::default()));
                    }
                }
                let n = pending.len();
                let explain = if n > 0 {
                    format!(
                        "{n} package{} will be downloaded and installed{}.",
                        if n == 1 { "" } else { "s" },
                        if steps.len() > 1 {
                            format!(", in {} steps", steps.len())
                        } else {
                            String::new()
                        }
                    )
                } else {
                    "Downloads and installs every available update.".into()
                };
                let news = self.unread_news();
                let warning = (!news.is_empty()).then(|| {
                    format!(
                        "Arch News you haven't read: \"{}\". It may need manual steps. Read it first.",
                        news[0].title
                    )
                });
                return self.request(
                    "Update everything".into(),
                    explain,
                    steps,
                    JobKind::Upgrade(pending),
                    warning,
                );
            }
            Message::DismissRestart => self.restart_needed.clear(),

            // ------------------------------------------------ search
            Message::QueryChanged(q) => self.query = q,
            Message::SearchFor(q) => {
                self.query = q;
                return Task::done(Message::Search);
            }
            Message::Search => {
                let q = self.query.trim().to_string();
                if !q.is_empty() {
                    let srcs = self.sources();
                    self.results.start(&srcs);
                    return Task::batch(srcs.iter().map(|b| {
                        let n = b.name();
                        let q = q.clone();
                        query(b, move |b| b.search(&q), move |r| Message::SearchDone(n, r))
                    }));
                }
            }
            Message::SearchDone(src, r) => {
                let r = r.map(|mut v| {
                    if self.aur_helper().is_none() {
                        v.retain(|p| p.repo != "aur");
                    }
                    v
                });
                if let Ok(v) = &r {
                    for p in v {
                        self.result_repo
                            .insert((p.source, p.name.clone()), p.repo.clone());
                    }
                }
                self.results.arrive(src, r);
                if !self.results.loading() {
                    self.searched = true;
                    if !self.repos().contains(&self.repo_filter) {
                        self.repo_filter = ALL_REPOS.into();
                    }
                }
            }
            Message::RepoFilter(r) => self.repo_filter = r,
            Message::InstallFilter(f) => self.install_filter = f,
            Message::ToggleSearchSel(k) => {
                if !self.search_sel.remove(&k) {
                    self.search_sel.insert(k);
                }
            }
            Message::ClearSearchSel => self.search_sel.clear(),
            Message::InstallSelected => {
                // Group by how they're installed: repo, AUR, Flatpak.
                let mut groups: BTreeMap<(&'static str, &'static str), Vec<String>> =
                    BTreeMap::new();
                for k in &self.search_sel {
                    groups
                        .entry((k.0, self.install_action_for(k)))
                        .or_default()
                        .push(k.1.clone());
                }
                let mut steps = Vec::new();
                for ((src, action), names) in groups {
                    if let Some(sb) = self.backend_named(src).cloned() {
                        steps.extend(self.prepare(&sb, action, self.vars(names)));
                    }
                }
                let n = self.search_sel.len();
                return self.request(
                    format!("Install {n} package{}", if n == 1 { "" } else { "s" }),
                    "Installs the selected packages and anything they need.".into(),
                    steps,
                    JobKind::Packages,
                    None,
                );
            }

            // ------------------------------------------------ details
            Message::Select(src, name) => {
                let key: Key2 = (src, name.clone());
                self.selected_key = Some(key.clone());
                self.selected = None;
                self.cached_versions.clear();
                let tab_task = self.inspect_selected();
                let Some(sb) = self.backend_named(src).cloned() else {
                    return Task::none();
                };
                let (k1, k2, n1) = (key.clone(), key, name.clone());
                return Task::batch([
                    tab_task,
                    query(
                        &sb,
                        move |b| b.details(&name),
                        move |r| Message::DetailsLoaded(k1.clone(), r),
                    ),
                    query(
                        &sb,
                        move |b| b.cached_versions(&n1),
                        move |r| Message::CachedLoaded(k2.clone(), r),
                    ),
                ]);
            }
            Message::DetailsLoaded(key, r) => {
                if self.selected_key.as_ref() == Some(&key) {
                    self.selected = Some(r);
                }
            }
            Message::CachedLoaded(key, r) => {
                if self.selected_key.as_ref() == Some(&key) {
                    self.cached_versions = r.unwrap_or_default();
                }
            }
            Message::CloseDetails => {
                self.selected = None;
                self.selected_key = None;
            }
            Message::PackageAction(id, src, names) => {
                let Some(sb) = self.backend_named(src).cloned() else {
                    return Task::none();
                };
                let id = if id == "install" && names.len() == 1 {
                    self.install_action_for(&(src, names[0].clone()))
                } else {
                    id
                };
                let Some(prep) = self.prepare(&sb, id, self.vars(names)) else {
                    return Task::none();
                };
                let kind = if prep.root || id.contains("install") || id == "remove" {
                    JobKind::Packages
                } else {
                    JobKind::Other
                };
                return self.request_one(prep, kind);
            }
            // ------------------------------------------------ installed
            Message::InstalledLoaded(src, r) => self.installed.arrive(src, r),
            Message::InstalledFilter(s) => self.installed_filter = s,
            Message::InstalledView(v) => self.installed_view = v,
            Message::Sort(s) => self.sort = s,
            Message::ToggleInstalledSel(k) => {
                if !self.installed_sel.remove(&k) {
                    self.installed_sel.insert(k);
                }
            }
            Message::SelectAllShown => {
                let keys: Vec<Key2> = self
                    .filtered_installed()
                    .iter()
                    .map(|p| (p.source, p.name.clone()))
                    .collect();
                self.installed_sel.extend(keys);
            }
            Message::ClearInstalledSel => self.installed_sel.clear(),
            Message::InstalledLayout(l) => self.installed_layout = l,
            Message::AddAppImage => {
                return blocking(
                    || features::pick_file("Choose an AppImage", Some("*.AppImage *.appimage")),
                    Message::AppImagePicked,
                );
            }
            Message::AppImagePicked(r) => match r {
                Ok(path) => {
                    self.appimage_path = None;
                    if let Some(ab) = self.backend_named("appimage").cloned() {
                        let vars = Vars {
                            file: Some(path),
                            ..Default::default()
                        };
                        if let Some(prep) = self.prepare(&ab, "install", vars) {
                            return self.request_one(prep, JobKind::Packages);
                        }
                    }
                }
                Err(e) if e == features::NO_PICKER => {
                    self.appimage_path = Some(self.appimage_path.clone().unwrap_or_default());
                }
                Err(_) => {} // cancelled
            },
            Message::AppImagePath(s) => self.appimage_path = Some(s),
            Message::SetSnap(v) => {
                self.config.snap = v;
                self.save_config();
                return Task::batch([
                    Task::done(Message::RefreshAll),
                    Task::done(Message::RefreshUpdates),
                ]);
            }
            Message::SetAppImage(v) => {
                self.config.appimage = v;
                self.save_config();
                return Task::done(Message::RefreshAll);
            }
            Message::SetAppImageDir(d) => {
                self.config.appimage_dir = d;
                self.save_config();
                let dir = self.config.appimage_dir.clone();
                if let Some(i) = self.backends.iter().position(|b| b.name() == "appimage") {
                    self.backends[i] = Arc::new(backend::appimage::AppImage::new(&dir));
                }
                return self.refresh_installed();
            }
            Message::SetPreferFlatpak(v) => {
                self.config.prefer_flatpak = v;
                self.save_config();
            }
            Message::Inspect(m) => return self.on_inspect(m),
            Message::Files(m) => return self.on_files(m),
            Message::Maint(m) => return self.on_maint(m),
            Message::Port(m) => return self.on_port(m),
            Message::Discover(m) => return self.on_discover(m),
            Message::Look(m) => return self.on_look(m),
            Message::OpenFolder(path) => {
                let p = std::path::Path::new(&path);
                let dir = if p.is_dir() {
                    p.to_path_buf()
                } else {
                    p.parent().map(|d| d.to_path_buf()).unwrap_or_default()
                };
                let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
            }
            Message::RemoveSelected => {
                let mut groups: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
                for k in &self.installed_sel {
                    groups.entry(k.0).or_default().push(k.1.clone());
                }
                let mut steps = Vec::new();
                for (src, names) in groups {
                    if let Some(sb) = self.backend_named(src).cloned() {
                        steps.extend(self.prepare(&sb, "remove", self.vars(names)));
                    }
                }
                let n = self.installed_sel.len();
                let names: Vec<&str> = self
                    .installed_sel
                    .iter()
                    .take(3)
                    .map(|k| k.1.as_str())
                    .collect();
                return self.request(
                    if n <= 3 {
                        format!("Remove {}", names.join(", "))
                    } else {
                        format!("Remove {n} packages")
                    },
                    "Uninstalls the selected packages and dependencies nothing else needs.".into(),
                    steps,
                    JobKind::Packages,
                    None,
                );
            }

            // ------------------------------------------------ cleanup
            Message::RefreshCleanup => {
                return Task::batch([
                    query(&b, |b| b.orphans(), Message::OrphansLoaded),
                    query(&b, |b| b.cache_info(), Message::CacheLoaded),
                ]);
            }
            Message::OrphansLoaded(r) => self.orphans = Some(r),
            Message::CacheLoaded(r) => self.cache = Some(r),
            Message::CacheAfterClean(before, r) => {
                if let Ok(info) = &r {
                    let saved = before.saturating_sub(info.size_bytes);
                    self.cleanup_note = Some(format!(
                        "Cache cleaned: {} freed.",
                        backend::human_size(saved)
                    ));
                }
                self.cache = Some(r);
            }
            Message::KeepVersions(k) => {
                self.config.keep_versions = k;
                self.save_config();
            }
            Message::RemoveOrphans => {
                let Some(Ok(orphans)) = &self.orphans else {
                    return Task::none();
                };
                if orphans.is_empty() {
                    return Task::none();
                }
                let names: Vec<String> = orphans.iter().map(|o| o.name.clone()).collect();
                let size = orphans.iter().map(|o| o.size_bytes).sum();
                if let Some(mut prep) = self.prepare(&b, "remove_orphans", self.vars(names)) {
                    prep.explain
                        .push_str(&format!(" This frees about {}.", backend::human_size(size)));
                    return self.request_one(prep, JobKind::Orphans(size));
                }
            }
            Message::CleanCache | Message::CleanUninstalledCache => {
                let before = match &self.cache {
                    Some(Ok(c)) => c.size_bytes,
                    _ => 0,
                };
                let id = if matches!(message, Message::CleanCache) {
                    "clean_cache"
                } else {
                    "clean_uninstalled"
                };
                if let Some(prep) = self.prepare(&b, id, Vars::default()) {
                    return self.request_one(prep, JobKind::Cache(before));
                }
            }
            Message::RemoveUnusedFlatpak => {
                if let Some(fb) = self.backend_named("flatpak").cloned()
                    && let Some(prep) = self.prepare(&fb, "remove_unused", Vars::default())
                {
                    return self.request_one(prep, JobKind::Packages);
                }
            }

            // ------------------------------------------------ history
            Message::HistoryLoaded(src, r) => self.history.arrive(src, r),
            Message::HistorySource(s) => self.history_source = s,
            Message::HistoryFilter(s) => self.history_filter = s,
            Message::ToggleTxn(src, i) => {
                if !self.history_open.remove(&(src, i)) {
                    self.history_open.insert((src, i));
                }
            }

            // ------------------------------------------------ news
            Message::RefreshNews => return blocking(news::fetch, Message::NewsLoaded),
            Message::NewsLoaded(r) => {
                let was = self.unread_news().len();
                self.news = Some(r);
                let now = self.unread_news();
                if self.config.notify && now.len() > was && self.hidden {
                    tray::notify("Arch News", &now[0].title);
                }
            }
            Message::MarkNewsRead => {
                if let Some(Ok(items)) = &self.news
                    && let Some(first) = items.first()
                {
                    self.config.news_read_until = first.date;
                    self.save_config();
                }
            }

            // ------------------------------------------------ system
            Message::RefreshSystem => {
                return Task::batch([
                    blocking(
                        || {
                            std::fs::read_to_string(pacman_conf::PATH)
                                .map(|raw| {
                                    let o = pacman_conf::parse(&raw);
                                    (raw, o)
                                })
                                .map_err(|e| format!("can't read {}: {e}", pacman_conf::PATH))
                        },
                        Message::ConfLoaded,
                    ),
                    blocking(read_mirrors, Message::MirrorsLoaded),
                ]);
            }
            Message::ConfLoaded(r) => {
                self.conf_draft = r.as_ref().ok().map(|(_, o)| o.clone());
                self.conf = Some(r);
            }
            Message::MirrorsLoaded(m) => self.mirrors = Some(m),
            Message::ConfParallel(n) => {
                if let Some(d) = &mut self.conf_draft {
                    d.parallel_downloads = n;
                }
            }
            Message::ConfColor(v) => {
                if let Some(d) = &mut self.conf_draft {
                    d.color = v;
                }
            }
            Message::ConfVerbose(v) => {
                if let Some(d) = &mut self.conf_draft {
                    d.verbose_pkg_lists = v;
                }
            }
            Message::ConfCandy(v) => {
                if let Some(d) = &mut self.conf_draft {
                    d.i_love_candy = v;
                }
            }
            Message::ConfMultilib(v) => {
                if let Some(d) = &mut self.conf_draft {
                    d.multilib = v;
                }
            }
            Message::ConfIgnore(s) => {
                if let Some(d) = &mut self.conf_draft {
                    d.ignore_pkg = s;
                }
            }
            Message::ConfRevert => {
                self.conf_draft = match &self.conf {
                    Some(Ok((_, o))) => Some(o.clone()),
                    _ => None,
                };
            }
            Message::ConfSave => {
                let (Some(Ok((raw, old))), Some(new)) = (&self.conf, &self.conf_draft) else {
                    return Task::none();
                };
                if old == new {
                    return Task::none();
                }
                let text = pacman_conf::apply(raw, new);
                let path = match write_temp("pacman.conf", &text) {
                    Ok(p) => p,
                    Err(e) => {
                        self.notice = Some(format!("Couldn't prepare pacman.conf: {e}"));
                        return Task::none();
                    }
                };
                let mut changes = Vec::new();
                if old.parallel_downloads != new.parallel_downloads {
                    changes.push(format!("parallel downloads: {}", new.parallel_downloads));
                }
                if old.color != new.color {
                    changes.push(format!("colour {}", on_off(new.color)));
                }
                if old.verbose_pkg_lists != new.verbose_pkg_lists {
                    changes.push(format!(
                        "detailed package lists {}",
                        on_off(new.verbose_pkg_lists)
                    ));
                }
                if old.i_love_candy != new.i_love_candy {
                    changes.push(format!("Pac-Man progress bar {}", on_off(new.i_love_candy)));
                }
                if old.multilib != new.multilib {
                    changes.push(format!("multilib (32-bit) repo {}", on_off(new.multilib)));
                }
                if old.ignore_pkg != new.ignore_pkg {
                    changes.push(if new.ignore_pkg.trim().is_empty() {
                        "no packages held back".to_string()
                    } else {
                        format!("never update: {}", new.ignore_pkg.trim())
                    });
                }
                let vars = Vars {
                    file: Some(path),
                    ..Default::default()
                };
                if let Some(mut prep) = self.prepare(&b, "write_conf", vars) {
                    prep.explain = format!("{} Changes: {}.", prep.explain, changes.join(", "));
                    if new.multilib && !old.multilib {
                        prep.explain.push_str(
                            " Run Update everything afterwards to download the multilib package list.",
                        );
                    }
                    return self.request_one(prep, JobKind::Conf);
                }
            }
            Message::MirrorCountry(s) => {
                self.config.mirror_country = s;
                self.save_config();
            }
            Message::MirrorCount(n) => {
                self.config.mirror_count = n;
                self.save_config();
            }
            Message::RankMirrors => {
                let country = self.config.mirror_country.trim();
                let vars = Vars {
                    extra: vec![
                        ("count".into(), self.config.mirror_count.to_string()),
                        (
                            "country".into(),
                            if country.is_empty() {
                                String::new()
                            } else {
                                format!("--country {}", commands::quote(country))
                            },
                        ),
                    ],
                    ..Default::default()
                };
                let mut steps = Vec::new();
                let has_reflector = self.mirrors.as_ref().map(|m| m.reflector).unwrap_or(false);
                if !has_reflector {
                    steps.extend(self.prepare(&b, "install", self.vars(vec!["reflector".into()])));
                }
                steps.extend(self.prepare(&b, "rank_mirrors", vars));
                let explain = if has_reflector {
                    "Tests recent mirrors and saves the fastest ones, so downloads are quicker. The old list is kept as mirrorlist.bak.".to_string()
                } else {
                    "reflector isn't installed yet, so it will be installed first. Then it tests recent mirrors and saves the fastest ones. The old list is kept as mirrorlist.bak.".to_string()
                };
                return self.request(
                    if has_reflector {
                        "Rank mirrors".into()
                    } else {
                        "Install reflector and rank mirrors".into()
                    },
                    explain,
                    steps,
                    JobKind::Mirrors,
                    None,
                );
            }
            Message::FixKeyring => {
                if let Some(prep) = self.prepare(&b, "refresh_keys", Vars::default()) {
                    return self.request_one(prep, JobKind::Other);
                }
            }

            // ------------------------------------------------ custom buttons
            Message::RunCustom(i, package) => {
                let Some(c) = self.config.custom.get(i).cloned() else {
                    return Task::none();
                };
                let mut vars = self.vars(package.into_iter().collect());
                for (k, v) in b.vars() {
                    vars.extra.push((k.to_string(), v));
                }
                let prep = Prepared {
                    title: c.name.clone(),
                    explain: "One of your custom buttons.".into(),
                    command: commands::expand(&c.command, &vars),
                    root: c.root,
                };
                let kind = if c.root {
                    JobKind::Packages
                } else {
                    JobKind::Other
                };
                return self.request_one(prep, kind);
            }

            // ------------------------------------------------ settings
            Message::SettingsTab(t) => {
                self.settings_tab = t;
                self.page = Page::Settings;
            }
            Message::SetAdvanced(v) => {
                self.config.advanced = v;
                if !v {
                    self.settings_tab = SettingsTab::General;
                }
                self.save_config();
            }
            Message::SetDark(v) => {
                self.config.dark = v;
                self.save_config();
            }
            Message::SetAccent(a) => {
                self.config.accent = a;
                self.save_config();
            }
            Message::SetConfirm(v) => {
                self.config.confirm = v;
                self.save_config();
            }
            Message::SetCheckOnStart(v) => {
                self.config.check_on_start = v;
                self.save_config();
            }
            Message::SetInterval(h) => {
                self.config.check_interval_hours = h;
                self.save_config();
            }
            Message::SetFlatpak(v) => {
                self.config.flatpak = v;
                self.save_config();
                return Task::batch([
                    Task::done(Message::RefreshAll),
                    Task::done(Message::RefreshUpdates),
                ]);
            }
            Message::SetAur(v) => {
                self.config.aur = v;
                self.save_config();
                return self.tray_update();
            }
            Message::SetTray(v) => {
                self.config.tray = v;
                if !v {
                    self.tray = None;
                }
                self.save_config();
            }
            Message::SetOnClose(v) => {
                self.config.on_close = v;
                self.save_config();
            }
            Message::SetNotify(v) => {
                self.config.notify = v;
                self.save_config();
            }
            Message::SetNewsCheck(v) => {
                self.config.news_check = v;
                self.save_config();
                if v && self.news.is_none() {
                    return Task::done(Message::RefreshNews);
                }
            }
            Message::OverrideCommand(id, s) => self.set_override(id, |o| o.command = s),
            Message::OverrideRoot(id, r) => self.set_override(id, |o| o.root = r),
            Message::ResetOverride(id) => {
                self.config.overrides.remove(&format!("{}.{id}", b.name()));
                self.save_config();
            }
            Message::CustomName(i, s) => {
                if let Some(c) = self.config.custom.get_mut(i) {
                    c.name = s;
                    self.save_config();
                }
            }
            Message::CustomCommand(i, s) => {
                if let Some(c) = self.config.custom.get_mut(i) {
                    c.command = s;
                    self.save_config();
                }
            }
            Message::CustomRoot(i, v) => {
                if let Some(c) = self.config.custom.get_mut(i) {
                    c.root = v;
                    self.save_config();
                }
            }
            Message::CustomPerPackage(i, v) => {
                if let Some(c) = self.config.custom.get_mut(i) {
                    c.per_package = v;
                    self.save_config();
                }
            }
            Message::CustomAdd => {
                self.config.custom.push(CustomAction {
                    name: "New button".into(),
                    command: String::new(),
                    root: false,
                    per_package: false,
                });
                self.save_config();
            }
            Message::CustomDelete(i) => {
                if i < self.config.custom.len() {
                    self.config.custom.remove(i);
                    self.save_config();
                }
            }
            Message::CustomMove(i, up) => {
                let j = if up { i.checked_sub(1) } else { Some(i + 1) };
                if let Some(j) = j.filter(|j| *j < self.config.custom.len()) {
                    self.config.custom.swap(i, j);
                    self.save_config();
                }
            }
            Message::OpenConfigFolder => {
                let _ = self.config.save();
                if let Some(dir) = config::path().parent() {
                    let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
                }
            }

            // ------------------------------------------------ confirm dialog
            Message::PendingEdit(i, s) => {
                if let Some(step) = self.pending.as_mut().and_then(|p| p.steps.get_mut(i)) {
                    step.command = s;
                }
            }
            Message::Confirm => {
                if let Some(p) = self.pending.take() {
                    return self.start_job(p.title, p.steps, p.kind);
                }
            }
            Message::Dismiss => {
                self.pending = None;
                self.close_ask = false;
            }

            // ------------------------------------------------ jobs & log
            Message::Run(ev) => return self.on_run_event(ev, &b),
            Message::Cancel => {
                if let Some(pid) = self.job.as_ref().and_then(|j| j.pid) {
                    self.queue.clear();
                    match runner::cancel(pid) {
                        Ok(()) => self.push_log("Cancel requested…".into(), LogKind::Info),
                        Err(e) => self.push_log(format!("Couldn't cancel: {e}"), LogKind::Err),
                    }
                }
            }
            Message::ToggleLog => self.log_open = !self.log_open,
            Message::ClearLog => {
                self.log.clear();
                self.status = None;
            }
            Message::CopyLog => {
                let text: Vec<&str> = self.log.iter().map(|l| l.text.as_str()).collect();
                return iced::clipboard::write(text.join("\n"));
            }

            // ------------------------------------------------ window & tray
            Message::WindowOpened(id) => self.window = id,
            Message::CloseRequested(id) => {
                self.window = Some(id);
                return self.on_close();
            }
            Message::CloseWindow => return self.on_close(),
            Message::Quit => return iced::exit(),
            Message::CloseRemember(v) => self.close_remember = v,
            Message::CloseChoice(a) => {
                self.close_ask = false;
                if self.close_remember {
                    self.config.on_close = a;
                    self.save_config();
                }
                return match a {
                    CloseAction::Tray => self.hide_to_tray(),
                    CloseAction::Quit => iced::exit(),
                    CloseAction::Ask => Task::none(),
                };
            }
            Message::TrayReady(h) => {
                self.tray = Some(h);
                return self.tray_update();
            }
            Message::TrayFailed(e) => {
                self.tray = None;
                if self.config.advanced {
                    self.notice = Some(format!("Tray icon unavailable: {e}"));
                }
            }
            Message::Tray(ev) => match ev {
                TrayEvent::Show => return self.show_window(),
                TrayEvent::CheckUpdates => {
                    self.background_check = true;
                    self.notified_updates = 0;
                    return Task::done(Message::RefreshUpdates);
                }
                TrayEvent::UpdateAll => {
                    let show = self.show_window();
                    return Task::batch([show, Task::done(Message::UpgradeAll)]);
                }
                TrayEvent::Quit => return iced::exit(),
            },
        }
        Task::none()
    }

    fn on_run_event(&mut self, ev: RunEvent, b: &Arc<dyn Backend>) -> Task<Message> {
        match ev {
            RunEvent::Started(pid) => {
                if let Some(j) = &mut self.job {
                    j.pid = Some(pid);
                }
                Task::none()
            }
            RunEvent::Line { text, stderr } => {
                let verifying = matches!(self.job.as_ref().map(|j| &j.kind), Some(JobKind::Verify));
                if verifying {
                    if !self.feed_verify(&text, b) {
                        return Task::none(); // per-package summaries would flood the log
                    }
                } else if let Some(j) = &mut self.job {
                    j.progress.feed(&text);
                }
                self.push_log(text, if stderr { LogKind::Err } else { LogKind::Out });
                Task::none()
            }
            RunEvent::Failed(e) => {
                self.push_log(e.clone(), LogKind::Err);
                self.queue.clear();
                self.finish_job(false, e, b)
            }
            RunEvent::Finished(code) => {
                let Some(job) = &mut self.job else {
                    return Task::none();
                };
                // A file check exits 1 when it finds problems; that's a result, not a failure.
                let ok =
                    code == Some(0) || (code == Some(1) && matches!(job.kind, JobKind::Verify));
                job.progress.finish();
                if ok && !self.queue.is_empty() {
                    let msg = format!("{}: done", job.step_title);
                    self.push_log(msg, LogKind::Info);
                    return self.next_step();
                }
                let title = job.title.clone();
                let text = match code {
                    _ if ok => format!("{title}: done"),
                    // pkexec: 126 = password dialog dismissed, 127 = not authorized
                    Some(126) | Some(127) => format!("{title}: not authorized"),
                    Some(c) => format!("{title}: failed (exit code {c})"),
                    None => format!("{title}: stopped"),
                };
                if !self.queue.is_empty() {
                    self.push_log("Skipping the remaining steps.".into(), LogKind::Err);
                    self.queue.clear();
                }
                self.finish_job(ok, text, b)
            }
        }
    }

    fn finish_job(&mut self, ok: bool, text: String, b: &Arc<dyn Backend>) -> Task<Message> {
        let Some(job) = self.job.take() else {
            return Task::none();
        };
        self.push_log(text.clone(), if ok { LogKind::Info } else { LogKind::Err });
        self.status = Some((ok, text.clone()));
        if self.hidden && self.config.notify {
            tray::notify(if ok { "Done" } else { "Something went wrong" }, &text);
        }

        let mut tasks = vec![self.refresh_history(), self.tray_update()];
        match job.kind {
            JobKind::Upgrade(pending) => {
                if ok {
                    let restart: Vec<String> = pending
                        .iter()
                        .filter(|u| needs_restart(&u.name))
                        .map(|u| u.name.clone())
                        .collect();
                    self.restart_needed = restart;
                    self.last_upgrade = Some(pending);
                    self.maint.after_update = true;
                    tasks.push(Task::done(Message::Maint(features::maint::Msg::RunHealth)));
                }
                tasks.push(Task::done(Message::Maint(
                    features::maint::Msg::RefreshConfigs,
                )));
                tasks.push(Task::done(Message::RefreshUpdates));
                tasks.push(Task::done(Message::RefreshCleanup));
                tasks.push(self.refresh_installed());
            }
            JobKind::Packages => {
                if ok {
                    self.search_sel.clear();
                    self.installed_sel.clear();
                }
                if let Some((src, name)) = self.selected_key.clone() {
                    tasks.push(Task::done(Message::Select(src, name)));
                }
                if !self.query.trim().is_empty() && self.searched {
                    tasks.push(Task::done(Message::Search));
                }
                tasks.push(Task::done(Message::RefreshCleanup));
                tasks.push(self.refresh_installed());
            }
            JobKind::Orphans(size) => {
                if ok {
                    self.cleanup_note = Some(format!(
                        "Unused packages removed: {} freed.",
                        backend::human_size(size)
                    ));
                }
                tasks.push(Task::done(Message::RefreshCleanup));
                tasks.push(self.refresh_installed());
            }
            JobKind::Cache(before) => {
                tasks.push(query(
                    b,
                    |b| b.cache_info(),
                    move |r| Message::CacheAfterClean(before, r),
                ));
            }
            JobKind::Mirrors | JobKind::Conf => {
                tasks.push(Task::done(Message::RefreshSystem));
            }
            JobKind::Verify => self.finish_verify(ok),
            JobKind::Configs => {
                tasks.push(Task::done(Message::Maint(
                    features::maint::Msg::RefreshConfigs,
                )));
            }
            JobKind::Look => {
                tasks.push(Task::done(Message::Look(features::look::Msg::Refresh)));
                tasks.push(self.refresh_installed());
            }
            JobKind::Other => {}
        }
        Task::batch(tasks)
    }
}

fn on_off(v: bool) -> &'static str {
    if v { "on" } else { "off" }
}

/// Write `text` to a private temp file and return its path.
pub(crate) fn write_temp(name: &str, text: &str) -> Result<String, String> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join(format!("pakt-{}", std::process::id()));
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)
        .map_err(|e| e.to_string())?;
    let path = dir.join(name);
    let _ = std::fs::remove_file(&path);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .map_err(|e| e.to_string())?;
    use std::io::Write;
    f.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

fn read_mirrors() -> MirrorInfo {
    let path = "/etc/pacman.d/mirrorlist";
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let servers = text
        .lines()
        .filter_map(|l| l.trim().strip_prefix("Server"))
        .filter_map(|l| l.split_once('=').map(|(_, v)| v.trim().to_string()))
        .collect();
    let modified = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64);
    MirrorInfo {
        servers,
        modified,
        reflector: backend::has_program("reflector"),
    }
}
