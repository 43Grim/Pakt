//! System tray icon (StatusNotifierItem, works on KDE, most GNOME setups
//! with the AppIndicator extension, XFCE, Cinnamon, Sway/waybar, ...) and
//! desktop notifications.

use crate::Message;
use futures::channel::mpsc;
use futures::{SinkExt, Stream, StreamExt};
use ksni::TrayMethods;

#[derive(Debug, Clone, Copy)]
pub enum TrayEvent {
    Show,
    CheckUpdates,
    UpdateAll,
    Quit,
}

/// Lets the app update the tray (e.g. the update count).
#[derive(Clone)]
pub struct TrayHandle(pub ksni::Handle<PaktTray>);

impl std::fmt::Debug for TrayHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TrayHandle")
    }
}

pub struct PaktTray {
    tx: mpsc::Sender<TrayEvent>,
    pub updates: usize,
    pub busy: Option<String>,
}

impl PaktTray {
    fn send(&mut self, e: TrayEvent) {
        let _ = self.tx.try_send(e);
    }
}

const ICON: &[u8] = include_bytes!("../assets/logo/logo-64.argb");

impl ksni::Tray for PaktTray {
    fn id(&self) -> String {
        "pakt".into()
    }

    fn title(&self) -> String {
        "Pakt".into()
    }

    fn icon_name(&self) -> String {
        "pakt".into()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![ksni::Icon {
            width: 64,
            height: 64,
            data: ICON.to_vec(),
        }]
    }

    fn status(&self) -> ksni::Status {
        if self.updates > 0 || self.busy.is_some() {
            ksni::Status::Active
        } else {
            ksni::Status::Passive
        }
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        let description = if let Some(b) = &self.busy {
            format!("Working: {b}")
        } else if self.updates > 0 {
            format!("{} updates available", self.updates)
        } else {
            "Up to date".into()
        };
        ksni::ToolTip {
            title: "Pakt".into(),
            description,
            ..Default::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.send(TrayEvent::Show);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::*;
        let status = if self.updates > 0 {
            format!("Update now ({} available)", self.updates)
        } else {
            "Up to date".into()
        };
        vec![
            StandardItem {
                label: "Open Pakt".into(),
                activate: Box::new(|t: &mut Self| t.send(TrayEvent::Show)),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: status,
                enabled: self.updates > 0 && self.busy.is_none(),
                activate: Box::new(|t: &mut Self| t.send(TrayEvent::UpdateAll)),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Check for updates".into(),
                activate: Box::new(|t: &mut Self| t.send(TrayEvent::CheckUpdates)),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quit".into(),
                activate: Box::new(|t: &mut Self| t.send(TrayEvent::Quit)),
                ..Default::default()
            }
            .into(),
        ]
    }
}

/// Starts the tray and forwards its clicks to the app.
pub fn worker() -> impl Stream<Item = Message> {
    iced::stream::channel(16, |mut out| async move {
        let (tx, mut rx) = mpsc::channel(16);
        let tray = PaktTray {
            tx,
            updates: 0,
            busy: None,
        };
        match tray.spawn().await {
            Ok(handle) => {
                let _ = out.send(Message::TrayReady(TrayHandle(handle))).await;
                while let Some(ev) = rx.next().await {
                    let _ = out.send(Message::Tray(ev)).await;
                }
            }
            Err(e) => {
                let _ = out.send(Message::TrayFailed(e.to_string())).await;
            }
        }
        futures::future::pending::<()>().await;
    })
}

/// Show a desktop notification (via `notify-send`, part of libnotify).
pub fn notify(title: &str, body: &str) {
    let _ = std::process::Command::new("notify-send")
        .args(["--app-name=Pakt", "--icon=pakt", title, body])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}
