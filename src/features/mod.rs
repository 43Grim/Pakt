//! Feature areas that each keep their own state and messages, so `main.rs`
//! stays readable. Each module has a `State`, a `Msg` and an
//! `impl App { fn on_<area>(..) }` that handles its messages.

pub mod discover;
pub mod filesearch;
pub mod inspect;
pub mod look;
pub mod maint;
pub mod port;

use std::process::Command;

/// Error from [`pick_file`] when neither zenity nor kdialog is installed.
pub const NO_PICKER: &str = "no file picker";

/// Ask for a file with the desktop's file dialog (zenity or kdialog).
/// `Err("")` means the person cancelled.
pub fn pick_file(title: &str, pattern: Option<&str>) -> Result<String, String> {
    pick(title, pattern, false, None)
}

/// Ask where to save a file.
pub fn pick_save(title: &str, suggested: &str) -> Result<String, String> {
    pick(title, None, true, Some(suggested))
}

fn pick(
    title: &str,
    pattern: Option<&str>,
    save: bool,
    suggested: Option<&str>,
) -> Result<String, String> {
    let out = if crate::backend::has_program("zenity") {
        let mut c = Command::new("zenity");
        c.arg("--file-selection").arg(format!("--title={title}"));
        if save {
            c.arg("--save").arg("--confirm-overwrite");
        }
        if let Some(s) = suggested {
            c.arg(format!("--filename={s}"));
        }
        if let Some(p) = pattern {
            c.arg(format!("--file-filter={p}"));
        }
        c.output()
    } else if crate::backend::has_program("kdialog") {
        let mut c = Command::new("kdialog");
        c.arg("--title").arg(title);
        if save {
            c.arg("--getsavefilename");
        } else {
            c.arg("--getopenfilename");
        }
        c.arg(suggested.unwrap_or("."));
        if let Some(p) = pattern {
            c.arg(p);
        }
        c.output()
    } else {
        return Err(NO_PICKER.into());
    }
    .map_err(|e| e.to_string())?;
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() && !path.is_empty() {
        Ok(path)
    } else {
        Err(String::new())
    }
}

/// Start a program without waiting for it.
pub fn launch(program: &str, args: &[&str]) -> Result<(), String> {
    Command::new(program)
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("couldn't start {program}: {e}"))
}

/// Today's date as "2024-11-26".
pub fn today() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    crate::backend::format_date(now)
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
