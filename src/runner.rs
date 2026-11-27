//! Runs a command line and streams its output line by line.

use crate::commands::split_simple;
use futures::{SinkExt, Stream};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

#[derive(Debug, Clone)]
pub enum RunEvent {
    /// The process started; the pid is used to cancel it.
    Started(u32),
    Line {
        text: String,
        stderr: bool,
    },
    /// Exit code (None when killed by a signal).
    Finished(Option<i32>),
    /// Could not start at all.
    Failed(String),
}

/// Run `command`. Root commands go through `pkexec` (your desktop's
/// password dialog). Simple commands run directly; ones that use shell
/// features (pipes, `&&`, ...) run through `sh -c`.
pub fn run(command: String, root: bool) -> impl Stream<Item = RunEvent> {
    iced::stream::channel(256, move |mut out| async move {
        let mut argv: Vec<String> = match split_simple(&command) {
            Some(mut args) => {
                if root {
                    // pkexec wants an absolute path to the program.
                    args[0] = resolve(&args[0]);
                }
                args
            }
            None => vec!["/bin/sh".into(), "-c".into(), command.clone()],
        };
        if root {
            argv.insert(0, "pkexec".into());
        }

        let child = Command::new(&argv[0])
            .args(&argv[1..])
            .env("LC_ALL", "C")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            // Own process group, so Cancel stops a whole pipeline.
            .process_group(0)
            .spawn();
        let mut child = match child {
            Ok(c) => c,
            Err(e) => {
                let _ = out
                    .send(RunEvent::Failed(format!(
                        "could not start {}: {e}",
                        argv[0]
                    )))
                    .await;
                return;
            }
        };
        if let Some(pid) = child.id() {
            let _ = out.send(RunEvent::Started(pid)).await;
        }

        let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut stderr = BufReader::new(child.stderr.take().unwrap()).lines();
        let (mut out_done, mut err_done) = (false, false);
        while !(out_done && err_done) {
            let (line, is_err) = tokio::select! {
                l = stdout.next_line(), if !out_done => (l, false),
                l = stderr.next_line(), if !err_done => (l, true),
            };
            match line {
                Ok(Some(text)) => {
                    let text = strip_ansi(&text);
                    let _ = out
                        .send(RunEvent::Line {
                            text,
                            stderr: is_err,
                        })
                        .await;
                }
                _ => {
                    if is_err {
                        err_done = true
                    } else {
                        out_done = true
                    }
                }
            }
        }
        let code = child.wait().await.ok().and_then(|s| s.code());
        let _ = out.send(RunEvent::Finished(code)).await;
    })
}

/// Ask a running command to stop (SIGINT, like pressing Ctrl+C).
/// Fails for privileged processes that already switched to root.
pub fn cancel(pid: u32) -> Result<(), String> {
    let status = std::process::Command::new("kill")
        .args(["-INT", "--", &format!("-{pid}")])
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(
            "it is running as administrator and can't be stopped from here. \
             pacman refuses to stop mid-transaction anyway, to keep your system consistent."
                .into(),
        )
    }
}

fn resolve(program: &str) -> String {
    if program.starts_with('/') {
        return program.to_string();
    }
    std::env::var_os("PATH")
        .and_then(|paths| {
            std::env::split_paths(&paths)
                .map(|p| p.join(program))
                .find(|p| p.is_file())
        })
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| program.to_string())
}

/// Remove terminal colour codes like `\x1b[1;32m`.
fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else if c != '\r' {
            out.push(c);
        }
    }
    out
}
