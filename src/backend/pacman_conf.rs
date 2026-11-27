//! Reading and editing the few `/etc/pacman.conf` options Pakt exposes.
//!
//! Edits are made line by line, so comments and everything else in the
//! file stay exactly as they were.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PacmanOptions {
    /// 1 = off (one download at a time).
    pub parallel_downloads: u32,
    pub color: bool,
    pub verbose_pkg_lists: bool,
    /// Pac-Man progress bars in the terminal. Just for fun.
    pub i_love_candy: bool,
    pub multilib: bool,
    pub ignore_pkg: String,
}

pub const PATH: &str = "/etc/pacman.conf";

/// `#Key = value` or `Key = value` -> (enabled, key, value).
fn option_line(line: &str) -> Option<(bool, String, Option<String>)> {
    let t = line.trim();
    let (enabled, body) = match t.strip_prefix('#') {
        Some(rest) => (false, rest.trim()),
        None => (true, t),
    };
    if body.is_empty() || body.starts_with('[') || body.starts_with('#') {
        return None;
    }
    let (key, value) = match body.split_once('=') {
        Some((k, v)) => (k.trim(), Some(v.trim().to_string())),
        None => (body, None),
    };
    if key.is_empty() || key.contains(' ') {
        return None;
    }
    Some((enabled, key.to_string(), value))
}

pub fn parse(conf: &str) -> PacmanOptions {
    let mut o = PacmanOptions {
        parallel_downloads: 1,
        color: false,
        verbose_pkg_lists: false,
        i_love_candy: false,
        multilib: false,
        ignore_pkg: String::new(),
    };
    let mut section = String::new();
    for line in conf.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            section = t.trim_matches(['[', ']']).to_string();
            if section == "multilib" {
                o.multilib = true;
            }
            continue;
        }
        if t.trim_start_matches('#').trim() == "[multilib]" {
            section = "#multilib".into();
            continue;
        }
        let Some((enabled, key, value)) = option_line(line) else {
            continue;
        };
        if section == "options" && enabled {
            match key.as_str() {
                "ParallelDownloads" => {
                    o.parallel_downloads = value.and_then(|v| v.parse().ok()).unwrap_or(1)
                }
                "Color" => o.color = true,
                "VerbosePkgLists" => o.verbose_pkg_lists = true,
                "ILoveCandy" => o.i_love_candy = true,
                "IgnorePkg" => {
                    let v = value.unwrap_or_default();
                    if !o.ignore_pkg.is_empty() && !v.is_empty() {
                        o.ignore_pkg.push(' ');
                    }
                    o.ignore_pkg.push_str(&v);
                }
                _ => {}
            }
        }
    }
    o
}

/// Return `conf` with `want` applied.
pub fn apply(conf: &str, want: &PacmanOptions) -> String {
    let mut lines: Vec<String> = conf.lines().map(String::from).collect();
    let mut section = String::new();
    let mut options_end: Option<usize> = None;
    let mut seen = std::collections::HashSet::new();
    let mut i = 0;
    while i < lines.len() {
        let t = lines[i].trim().to_string();
        if t.starts_with('[') {
            if section == "options" && options_end.is_none() {
                options_end = Some(i);
            }
            section = t.trim_matches(['[', ']']).to_string();
            if section == "multilib" && !want.multilib {
                // Comment out the section header and its lines.
                lines[i] = "#[multilib]".into();
                let mut j = i + 1;
                while j < lines.len() && !lines[j].trim().starts_with('[') {
                    let l = lines[j].trim();
                    if !l.is_empty() && !l.starts_with('#') {
                        lines[j] = format!("#{}", lines[j]);
                    }
                    j += 1;
                }
            }
            i += 1;
            continue;
        }
        if t == "#[multilib]" && want.multilib {
            lines[i] = "[multilib]".into();
            section = "multilib".into();
            let mut j = i + 1;
            while j < lines.len() {
                let l = lines[j].trim();
                if l.starts_with("#Include") || l.starts_with("# Include") {
                    lines[j] = l.trim_start_matches('#').trim().to_string();
                    break;
                }
                if l.is_empty() || l.starts_with('[') || l.trim_start_matches('#').starts_with('[')
                {
                    break;
                }
                j += 1;
            }
            i += 1;
            continue;
        }
        if section == "options"
            && let Some((_, key, _)) = option_line(&lines[i])
        {
            let new = match key.as_str() {
                "ParallelDownloads" => Some(if want.parallel_downloads > 1 {
                    format!("ParallelDownloads = {}", want.parallel_downloads)
                } else {
                    "#ParallelDownloads = 5".into()
                }),
                "Color" => Some(flag("Color", want.color)),
                "VerbosePkgLists" => Some(flag("VerbosePkgLists", want.verbose_pkg_lists)),
                "ILoveCandy" => Some(flag("ILoveCandy", want.i_love_candy)),
                "IgnorePkg" => Some(if want.ignore_pkg.trim().is_empty() {
                    "#IgnorePkg   =".into()
                } else {
                    format!("IgnorePkg   = {}", want.ignore_pkg.trim())
                }),
                _ => None,
            };
            if let Some(new) = new {
                if seen.insert(key.clone()) {
                    lines[i] = new;
                } else if !lines[i].trim_start().starts_with('#') {
                    // A duplicate active line: comment it out.
                    lines[i] = format!("#{}", lines[i]);
                }
            }
        }
        i += 1;
    }
    if section == "options" && options_end.is_none() {
        options_end = Some(lines.len());
    }

    // Options that weren't in the file at all go at the end of [options].
    let mut missing = Vec::new();
    if !seen.contains("ParallelDownloads") && want.parallel_downloads > 1 {
        missing.push(format!("ParallelDownloads = {}", want.parallel_downloads));
    }
    if !seen.contains("Color") && want.color {
        missing.push("Color".into());
    }
    if !seen.contains("VerbosePkgLists") && want.verbose_pkg_lists {
        missing.push("VerbosePkgLists".into());
    }
    if !seen.contains("ILoveCandy") && want.i_love_candy {
        missing.push("ILoveCandy".into());
    }
    if !seen.contains("IgnorePkg") && !want.ignore_pkg.trim().is_empty() {
        missing.push(format!("IgnorePkg   = {}", want.ignore_pkg.trim()));
    }
    if let Some(mut at) = options_end {
        // Insert before trailing blank lines of the section.
        while at > 0 && lines[at - 1].trim().is_empty() {
            at -= 1;
        }
        for (k, l) in missing.into_iter().enumerate() {
            lines.insert(at + k, l);
        }
    }

    // Enabling multilib when the file has no multilib section at all.
    if want.multilib && !lines.iter().any(|l| l.trim() == "[multilib]") {
        lines.push(String::new());
        lines.push("[multilib]".into());
        lines.push("Include = /etc/pacman.d/mirrorlist".into());
    }

    let mut out = lines.join("\n");
    out.push('\n');
    out
}

fn flag(key: &str, on: bool) -> String {
    if on {
        key.to_string()
    } else {
        format!("#{key}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
# General options
[options]
HoldPkg     = pacman glibc
#IgnorePkg   =
#Color
#VerbosePkgLists
ParallelDownloads = 5

[core]
Include = /etc/pacman.d/mirrorlist

#[multilib]
#Include = /etc/pacman.d/mirrorlist
";

    #[test]
    fn reads() {
        let o = parse(SAMPLE);
        assert_eq!(o.parallel_downloads, 5);
        assert!(!o.color);
        assert!(!o.multilib);
        assert_eq!(o.ignore_pkg, "");
    }

    #[test]
    fn round_trip() {
        let mut o = parse(SAMPLE);
        o.color = true;
        o.multilib = true;
        o.parallel_downloads = 8;
        o.ignore_pkg = "linux nvidia".into();
        o.i_love_candy = true;
        let out = apply(SAMPLE, &o);
        assert_eq!(parse(&out), o);
        assert!(out.contains("HoldPkg     = pacman glibc"));
        assert!(out.contains("[multilib]\nInclude = /etc/pacman.d/mirrorlist"));
        assert!(out.contains("ILoveCandy\n\n[core]"));

        // And back off again.
        let off = PacmanOptions {
            parallel_downloads: 1,
            color: false,
            verbose_pkg_lists: false,
            i_love_candy: false,
            multilib: false,
            ignore_pkg: String::new(),
        };
        let out2 = apply(&out, &off);
        assert_eq!(parse(&out2), off);
        assert!(out2.contains("#[multilib]\n#Include"));
    }
}
