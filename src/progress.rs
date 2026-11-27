//! Turns a command's output into a progress bar and stats.
//!
//! pacman doesn't draw progress bars when its output isn't a terminal, but
//! it still prints recognisable lines ("Packages (5) ...", "downloading
//! foo...", "upgrading foo...", "(1/12) hook name"). Those are enough for a
//! good estimate. Anything unknown just shows an animated "working" bar.

use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Starting,
    Preparing,
    Downloading,
    Installing,
    Hooks,
    /// Checking files (set by the caller, not parsed).
    Checking,
    Done,
}

impl Stage {
    pub fn label(self) -> &'static str {
        match self {
            Stage::Starting => "Starting",
            Stage::Preparing => "Preparing",
            Stage::Downloading => "Downloading",
            Stage::Installing => "Installing",
            Stage::Hooks => "Finishing up",
            Stage::Checking => "Checking files",
            Stage::Done => "Done",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Progress {
    pub started: Instant,
    pub stage: Stage,
    /// Packages in the transaction, if pacman said.
    pub total: Option<usize>,
    pub downloaded: usize,
    pub installed: usize,
    /// "(i/n)" counter of the current stage, if any.
    pub step: Option<(usize, usize)>,
    /// What's happening right now, e.g. "upgrading linux".
    pub current: String,
    pub download_size: Option<String>,
    pub installed_size: Option<String>,
    pub net_size: Option<String>,
    pub lines: usize,
}

impl Default for Progress {
    fn default() -> Self {
        Self {
            started: Instant::now(),
            stage: Stage::Starting,
            total: None,
            downloaded: 0,
            installed: 0,
            step: None,
            current: String::new(),
            download_size: None,
            installed_size: None,
            net_size: None,
            lines: 0,
        }
    }
}

impl Progress {
    pub fn feed(&mut self, line: &str) {
        self.lines += 1;
        let t = line.trim();
        if t.is_empty() {
            return;
        }

        // "Packages (5) a-1 b-2" or, with VerbosePkgLists, "Package (5) ..."
        for prefix in [
            "Packages (",
            "Package (",
            "Packages(",
            "Package(",
            "AUR Explicit (",
            "Aur (",
        ] {
            if let Some(rest) = t.strip_prefix(prefix) {
                if let Some(n) = rest.split(')').next().and_then(|n| n.trim().parse().ok()) {
                    self.total = Some(self.total.unwrap_or(0).max(n));
                }
                return;
            }
        }
        if let Some(v) = t.strip_prefix("Total Download Size:") {
            self.download_size = Some(v.trim().to_string());
            return;
        }
        if let Some(v) = t.strip_prefix("Total Installed Size:") {
            self.installed_size = Some(v.trim().to_string());
            return;
        }
        if let Some(v) = t.strip_prefix("Net Upgrade Size:") {
            self.net_size = Some(v.trim().to_string());
            return;
        }

        let lower = t.to_lowercase();
        if lower.starts_with(":: retrieving packages") || lower.starts_with(":: synchronizing") {
            self.stage = Stage::Downloading;
            self.step = None;
            self.current = "Downloading packages".into();
            return;
        }
        if lower.starts_with(":: processing package changes") {
            self.stage = Stage::Installing;
            self.step = None;
            self.current = "Applying changes".into();
            return;
        }
        if lower.starts_with(":: running post-transaction hooks") {
            self.stage = Stage::Hooks;
            self.step = None;
            self.current = "Running post-install tasks".into();
            return;
        }
        if lower.starts_with(":: running pre-transaction hooks")
            || lower.starts_with("checking keyring")
            || lower.starts_with("checking keys")
            || lower.starts_with("checking package integrity")
            || lower.starts_with("loading package files")
            || lower.starts_with("checking for file conflicts")
            || lower.starts_with("checking available disk space")
            || lower.starts_with("resolving dependencies")
            || lower.starts_with("looking for conflicting")
        {
            if self.stage != Stage::Downloading || lower.starts_with("checking") {
                self.stage = Stage::Preparing;
            }
            self.current = capitalise(t.trim_start_matches(':').trim().trim_end_matches('.'));
            return;
        }

        // "(3/12) something" - pacman hooks, progress-bar mode, AUR helpers.
        if let Some((i, n, rest)) = counter(t) {
            self.step = Some((i, n));
            let rest = rest.trim().trim_end_matches("...").trim();
            if self.stage != Stage::Hooks
                && let Some(what) = package_op(rest)
            {
                self.stage = Stage::Installing;
                self.installed = i;
                self.total = Some(self.total.unwrap_or(0).max(n));
                self.current = capitalise(what);
                return;
            }
            self.current = capitalise(rest);
            return;
        }

        // " foo-1.0-1-x86_64 downloading..."
        if lower.ends_with("downloading...") || lower.contains(" downloading") {
            self.stage = Stage::Downloading;
            self.downloaded += 1;
            let name = t.split_whitespace().next().unwrap_or("");
            self.current = format!("Downloading {name}");
            return;
        }

        // "upgrading foo..." / "installing foo..." / "removing foo..."
        if let Some(what) = package_op(t.trim_end_matches("...")) {
            self.stage = Stage::Installing;
            self.installed += 1;
            self.current = capitalise(what);
            return;
        }

        // Flatpak: "Installing 2/5…" / "Updating 1/3…"
        for verb in ["Installing", "Updating", "Uninstalling"] {
            if let Some(rest) = t.strip_prefix(verb) {
                let nums = rest.trim().trim_end_matches(['…', '.']);
                if let Some((a, b)) = nums.split_once('/')
                    && let (Ok(i), Ok(n)) = (a.trim().parse(), b.trim().parse())
                {
                    self.stage = Stage::Installing;
                    self.step = Some((i, n));
                    self.current = format!("{verb} {i} of {n}");
                    return;
                }
            }
        }
    }

    pub fn finish(&mut self) {
        self.stage = Stage::Done;
    }

    /// 0.0..=1.0, or `None` when there's nothing to measure.
    pub fn fraction(&self) -> Option<f32> {
        let ratio = |a: usize, b: usize| {
            if b == 0 {
                0.0
            } else {
                (a as f32 / b as f32).clamp(0.0, 1.0)
            }
        };
        match self.stage {
            Stage::Done => Some(1.0),
            Stage::Starting => None,
            Stage::Preparing => self.total.map(|_| 0.04),
            Stage::Downloading => self.total.map(|n| 0.05 + 0.40 * ratio(self.downloaded, n)),
            Stage::Installing => match (self.total, self.step) {
                (Some(n), _) if n > 0 => Some(0.45 + 0.45 * ratio(self.installed, n)),
                (None, Some((i, n))) => Some(ratio(i, n)),
                _ => None,
            },
            Stage::Checking => self.step.map(|(i, n)| ratio(i, n)),
            Stage::Hooks => match self.step {
                Some((i, n)) => Some(0.9 + 0.1 * ratio(i, n)),
                None => Some(0.9),
            },
        }
    }

    pub fn elapsed(&self) -> String {
        let s = self.started.elapsed().as_secs();
        if s >= 60 {
            format!("{}m {:02}s", s / 60, s % 60)
        } else {
            format!("{s}s")
        }
    }
}

/// "(3/12) rest" -> (3, 12, "rest").
fn counter(t: &str) -> Option<(usize, usize, &str)> {
    let rest = t.strip_prefix('(')?;
    let (inside, after) = rest.split_once(')')?;
    let (a, b) = inside.split_once('/')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?, after))
}

/// "upgrading linux" etc.
fn package_op(t: &str) -> Option<&str> {
    let t = t.trim();
    for verb in [
        "installing ",
        "upgrading ",
        "removing ",
        "reinstalling ",
        "downgrading ",
    ] {
        if t.starts_with(verb) && t.split_whitespace().count() == 2 {
            return Some(t);
        }
    }
    None
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pacman_upgrade() {
        let mut p = Progress::default();
        for l in [
            ":: Synchronizing package databases...",
            ":: Starting full system upgrade...",
            "resolving dependencies...",
            "looking for conflicting packages...",
            "",
            "Packages (4) linux-6.12-1  mesa-24.2.8-1  python-3.13-1  vim-9.1-1",
            "",
            "Total Download Size:   180.50 MiB",
            "Total Installed Size:  610.20 MiB",
            "Net Upgrade Size:       12.30 MiB",
            ":: Proceed with installation? [Y/n] ",
            ":: Retrieving packages...",
            " linux-6.12-1-x86_64 downloading...",
            " mesa-24.2.8-1-x86_64 downloading...",
        ] {
            p.feed(l);
        }
        assert_eq!(p.total, Some(4));
        assert_eq!(p.stage, Stage::Downloading);
        assert_eq!(p.download_size.as_deref(), Some("180.50 MiB"));
        assert!((p.fraction().unwrap() - 0.25).abs() < 0.01);

        for l in [
            "checking keyring...",
            "checking package integrity...",
            ":: Processing package changes...",
            "upgrading linux...",
            "upgrading mesa...",
        ] {
            p.feed(l);
        }
        assert_eq!(p.stage, Stage::Installing);
        assert_eq!(p.installed, 2);
        assert_eq!(p.current, "Upgrading mesa");
        assert!((p.fraction().unwrap() - 0.675).abs() < 0.01);

        p.feed(":: Running post-transaction hooks...");
        p.feed("(2/4) Updating linux initcpios...");
        assert_eq!(p.stage, Stage::Hooks);
        assert!((p.fraction().unwrap() - 0.95).abs() < 0.01);
    }

    #[test]
    fn progressbar_mode() {
        let mut p = Progress::default();
        p.feed("(1/3) installing foo");
        assert_eq!(p.stage, Stage::Installing);
        assert_eq!(p.step, Some((1, 3)));
        assert_eq!(p.total, Some(3));
    }

    #[test]
    fn unknown_output() {
        let mut p = Progress::default();
        p.feed("hello");
        assert_eq!(p.fraction(), None);
    }
}
