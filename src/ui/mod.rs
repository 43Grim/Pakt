//! Everything you see. The window is: sidebar | page, with the activity
//! panel (progress + log) at the bottom and the confirmation dialog on top
//! when one is open.

mod details;
mod extra;
mod pages;
pub mod style;

use crate::backend::InstallReason;
use crate::progress::Stage;
use crate::{App, LogKind, Message, Page};
use iced::widget::{
    Column, Space, button, center, column, container, horizontal_space, mouse_area, opaque,
    progress_bar, row, stack, text, text_input, toggler, vertical_space,
};
use iced::{Alignment, Color, Element, Length, Theme};
use style::*;

impl App {
    pub fn view(&self) -> Element<'_, Message> {
        let Some(backend) = self.backend() else {
            return center(
                column![
                    icon(Icon::Package).size(40).style(muted),
                    text("No supported package manager found").size(22),
                    text("Pakt works with pacman, apt, dnf and zypper. Install one of them to get started.")
                        .style(muted),
                ]
                .spacing(10)
                .align_x(Alignment::Center),
            )
            .into();
        };

        let page = match self.page {
            Page::Home => self.home_page(),
            Page::Updates => self.updates_page(),
            Page::Search => self.search_page(),
            Page::Installed => self.installed_page(),
            Page::Discover => self.discover_page(),
            Page::Maintenance => self.maintenance_page(),
            Page::Appearance => self.appearance_page(),
            Page::History => self.history_page(),
            Page::System => self.system_page(),
            Page::Settings => self.settings_page(),
        };

        let mut main = Column::new();
        if let Some(n) = &self.notice {
            main = main.push(banner(
                Icon::Alert,
                n.clone(),
                warn_color,
                Some(Message::DismissNotice),
            ));
        }
        if !self.restart_needed.is_empty() {
            main = main.push(banner(
                Icon::Refresh,
                format!(
                    "Restart your computer when convenient: {} {} updated.",
                    self.restart_needed.join(", "),
                    if self.restart_needed.len() == 1 {
                        "was"
                    } else {
                        "were"
                    }
                ),
                accent_of,
                Some(Message::DismissRestart),
            ));
        }
        main = main
            .push(
                container(page)
                    .padding([26, 30])
                    .height(Length::Fill)
                    .width(Length::Fill),
            )
            .push(self.activity_panel());

        let base: Element<_> = row![self.sidebar(backend.name()), main].into();

        let mut layers = stack![base];
        if self.port.is_some() {
            layers = layers.push(self.port_dialog());
        }
        if self.pending.is_some() {
            layers = layers.push(self.confirm_dialog());
        }
        if self.close_ask {
            layers = layers.push(self.close_dialog());
        }
        layers.into()
    }

    // ------------------------------------------------------------ sidebar

    fn sidebar(&self, current: &'static str) -> Element<'_, Message> {
        let nav = |i: Icon, label: &'static str, page: Page, badge_n: usize| {
            let mut content = row![icon(i), text(label).size(14)]
                .spacing(12)
                .align_y(Alignment::Center);
            if badge_n > 0 {
                content = content.push(horizontal_space()).push(badge(badge_n));
            }
            button(content)
                .width(Length::Fill)
                .padding([9, 12])
                .style(nav(self.page == page))
                .on_press(Message::Navigate(page))
        };

        let section = |label: &'static str| {
            container(text(label).size(11).font(BOLD).style(muted)).padding(iced::Padding {
                top: 14.0,
                bottom: 4.0,
                left: 12.0,
                right: 0.0,
            })
        };
        let attention = self.pending_configs() + self.health_problems();
        let mut items = column![
            nav(Icon::Home, "Home", Page::Home, 0),
            nav(Icon::Compass, "Discover", Page::Discover, 0),
            nav(Icon::Updates, "Updates", Page::Updates, self.update_count()),
            nav(Icon::Search, "Find software", Page::Search, 0),
            nav(Icon::Package, "Installed", Page::Installed, 0),
            section("SYSTEM"),
            nav(Icon::Wrench, "Maintenance", Page::Maintenance, attention),
            nav(Icon::History, "History", Page::History, 0),
        ]
        .spacing(2);
        if self.is_pacman() {
            items = items.push(nav(Icon::Settings2, "Pacman & mirrors", Page::System, 0));
        }
        items = items.push(nav(Icon::Palette, "Appearance", Page::Appearance, 0));

        let mut bottom = column![nav(Icon::Settings, "Settings", Page::Settings, 0)].spacing(10);
        bottom = bottom.push(
            container(
                toggler(self.config.advanced)
                    .label("Advanced mode")
                    .text_size(13)
                    .size(18)
                    .style(switch)
                    .on_toggle(Message::SetAdvanced),
            )
            .padding([0, 12]),
        );
        let systems = self.system_backends();
        if self.config.advanced || systems.len() > 1 {
            bottom = bottom.push(
                column![
                    text("Package manager").size(11).style(muted),
                    self.pm_picker(current)
                ]
                .spacing(4)
                .padding([0, 12]),
            );
        }

        container(
            column![
                row![
                    iced::widget::svg(iced::widget::svg::Handle::from_memory(
                        include_bytes!("../../assets/logo/logo.svg").as_slice()
                    ))
                    .width(32)
                    .height(32),
                    text("Pakt").size(20).font(BOLD),
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .padding([0, 8]),
                vertical_space().height(18),
                items,
                vertical_space(),
                bottom,
            ]
            .spacing(2),
        )
        .padding([22, 12])
        .width(230)
        .height(Length::Fill)
        .style(|t: &Theme| container::Style {
            background: Some(sidebar_bg(t).into()),
            border: iced::Border {
                color: hairline(t),
                width: 0.0,
                radius: 0.0.into(),
            },
            ..Default::default()
        })
        .into()
    }

    // ------------------------------------------------------------ dialog

    fn confirm_dialog(&self) -> Element<'_, Message> {
        let p = self.pending.as_ref().unwrap();
        let destructive = p.destructive;

        let mut body = column![
            row![
                container(icon(if destructive { Icon::Alert } else { Icon::Info }).size(20))
                    .padding(10)
                    .style(if destructive {
                        tinted(danger_of)
                    } else {
                        tinted(accent_of)
                    }),
                column![
                    text(&p.title).size(19).font(BOLD),
                    text(&p.explain).size(14).style(muted),
                ]
                .spacing(4)
                .width(Length::Fill),
            ]
            .spacing(14),
        ]
        .spacing(14);

        if let Some(w) = &p.warning {
            let mut c = row![icon(Icon::Alert), text(w).size(13).width(Length::Fill)]
                .spacing(10)
                .align_y(Alignment::Center);
            if let Some(n) = self.unread_news().first() {
                c = c.push(
                    button(text("Read").size(12))
                        .style(secondary)
                        .on_press(Message::OpenLink(n.link.clone())),
                );
            }
            body = body.push(
                container(c)
                    .padding([10, 12])
                    .width(Length::Fill)
                    .style(tinted(warn_color)),
            );
        }

        let multi = p.steps.len() > 1;
        for (i, step) in p.steps.iter().enumerate() {
            let label = if multi {
                format!("Step {}: {}", i + 1, step.title)
            } else {
                "Command".into()
            };
            let mut head = row![text(label).size(12).style(muted), horizontal_space()];
            if step.root {
                head = head.push(pill("admin", warn_color));
            }
            if self.config.advanced {
                body = body.push(
                    column![
                        head,
                        text_input("", &step.command)
                            .on_input(move |s| Message::PendingEdit(i, s))
                            .on_submit(Message::Confirm)
                            .style(input)
                            .font(MONO)
                            .size(13)
                            .padding(10),
                    ]
                    .spacing(6),
                );
            } else {
                body = body.push(
                    column![
                        head,
                        container(text(&step.command).font(MONO).size(12).style(muted))
                            .padding([8, 12])
                            .width(Length::Fill)
                            .style(mono_box),
                    ]
                    .spacing(6),
                );
            }
        }
        if p.steps.iter().any(|s| s.root) {
            body = body.push(
                row![
                    icon(Icon::Info).size(13).style(muted),
                    text("You'll be asked for your password, because this changes the system.")
                        .size(12)
                        .style(muted)
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
        body = body.push(
            row![
                horizontal_space(),
                button(text("Cancel").size(14))
                    .padding([9, 16])
                    .style(ghost)
                    .on_press(Message::Dismiss),
                icon_button(
                    if destructive { Icon::Trash } else { Icon::Play },
                    if destructive {
                        "Remove"
                    } else if p.warning.is_some() {
                        "Update anyway"
                    } else {
                        "Run"
                    }
                )
                .style(if destructive { danger } else { primary })
                .on_press(Message::Confirm),
            ]
            .spacing(8),
        );

        let dialog = container(body).padding(24).width(560).style(card_style);

        opaque(
            mouse_area(center(opaque(dialog)).style(|_t: &Theme| container::Style {
                background: Some(Color::from_rgba8(0, 0, 0, 0.55).into()),
                ..Default::default()
            }))
            .on_press(Message::Dismiss),
        )
    }

    fn close_dialog(&self) -> Element<'_, Message> {
        use crate::config::CloseAction;
        let busy = self.job.is_some();
        let mut body = column![
            row![
                container(icon(Icon::Info).size(20))
                    .padding(10)
                    .style(tinted(accent_of)),
                column![
                    text("Minimise to tray or quit?").size(19).font(BOLD),
                    text(
                        "In the tray, Pakt keeps checking for updates and can notify you. \
                         Click the tray icon to bring the window back."
                    )
                    .size(14)
                    .style(muted),
                ]
                .spacing(4)
                .width(Length::Fill),
            ]
            .spacing(14),
        ]
        .spacing(16);
        if busy {
            body = body.push(
                container(
                    row![
                        icon(Icon::Alert),
                        text("A task is still running. Minimise to let it finish.")
                            .size(13)
                            .width(Length::Fill)
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .padding([10, 12])
                .width(Length::Fill)
                .style(tinted(warn_color)),
            );
        }
        body = body.push(
            row![
                iced::widget::checkbox("Remember my choice", self.close_remember)
                    .text_size(13)
                    .style(tick)
                    .on_toggle(Message::CloseRemember),
                horizontal_space(),
                button(text("Cancel").size(14))
                    .padding([9, 16])
                    .style(ghost)
                    .on_press(Message::Dismiss),
                button(text("Quit").size(14))
                    .padding([9, 16])
                    .style(secondary)
                    .on_press(Message::CloseChoice(CloseAction::Quit)),
                button(text("Minimise to tray").size(14))
                    .padding([9, 16])
                    .style(primary)
                    .on_press(Message::CloseChoice(CloseAction::Tray)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
        body = body.push(
            text("You can change this later in Settings → General.")
                .size(12)
                .style(muted),
        );
        let dialog = container(body).padding(24).width(560).style(card_style);
        opaque(
            mouse_area(center(opaque(dialog)).style(|_t: &Theme| container::Style {
                background: Some(Color::from_rgba8(0, 0, 0, 0.55).into()),
                ..Default::default()
            }))
            .on_press(Message::Dismiss),
        )
    }

    // ------------------------------------------------------------ activity

    fn progress_card(&self) -> Option<Element<'_, Message>> {
        let job = self.job.as_ref()?;
        let p = &job.progress;

        let mut title_row = row![
            icon(Icon::Refresh).size(15).style(accent_text),
            text(&job.title).size(14).font(BOLD),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        if job.step.1 > 1 {
            title_row = title_row.push(
                text(format!(
                    "Step {} of {}: {}",
                    job.step.0, job.step.1, job.step_title
                ))
                .size(12)
                .style(muted),
            );
        }
        title_row = title_row
            .push(horizontal_space())
            .push(text(p.elapsed()).size(12).font(MONO).style(muted))
            .push(
                icon_button(Icon::Close, "Cancel")
                    .style(danger)
                    .padding([5, 10])
                    .on_press(Message::Cancel),
            );

        let bar: Element<_> = match p.fraction() {
            Some(f) => {
                // Within a multi-step job, show overall progress.
                let (i, n) = job.step;
                let overall = if n > 1 {
                    ((i.saturating_sub(1)) as f32 + f) / n as f32
                } else {
                    f
                };
                progress_bar(0.0..=1.0, overall)
                    .height(6)
                    .style(bar_style)
                    .into()
            }
            None => indeterminate(self.tick),
        };

        let mut stats = row![].spacing(18).align_y(Alignment::Center);
        let stage = if p.stage == Stage::Starting && p.lines > 0 {
            "Working"
        } else {
            p.stage.label()
        };
        stats = stats.push(text(stage).size(12).font(BOLD).style(accent_text));
        if !p.current.is_empty() {
            stats = stats.push(text(&p.current).size(12));
        }
        stats = stats.push(horizontal_space());
        if let Some(n) = p.total {
            let done = match p.stage {
                Stage::Downloading => p.downloaded,
                Stage::Hooks | Stage::Done => n,
                _ => p.installed,
            };
            stats = stats.push(stat("Packages", format!("{} / {n}", done.min(n))));
        } else if let Some((i, n)) = p.step {
            let label = if p.stage == Stage::Checking {
                "Packages"
            } else {
                "Step"
            };
            stats = stats.push(stat(label, format!("{i} / {n}")));
        }
        if let Some(d) = &p.download_size {
            stats = stats.push(stat("Download", d.clone()));
        }
        if let Some(s) = p.net_size.as_ref().or(p.installed_size.as_ref()) {
            stats = stats.push(stat(
                if p.net_size.is_some() {
                    "Size change"
                } else {
                    "Disk space"
                },
                s.clone(),
            ));
        }

        Some(
            container(column![title_row, bar, stats].spacing(10))
                .padding([12, 14])
                .width(Length::Fill)
                .style(card_style)
                .into(),
        )
    }

    /// The package-manager picker. Lists every manager Pakt supports; the
    /// ones not installed on this computer are greyed out.
    fn pm_picker(&self, current: &str) -> Element<'_, Message> {
        let installed: Vec<&str> = self.system_backends().iter().map(|b| b.name()).collect();
        let trigger = button(
            row![
                text(current.to_string()).size(13),
                horizontal_space(),
                icon(if self.pm_menu {
                    Icon::ChevronUp
                } else {
                    Icon::ChevronDown
                })
                .size(13)
                .style(muted),
            ]
            .align_y(Alignment::Center),
        )
        .padding([7, 10])
        .width(Length::Fill)
        .style(dropdown_button(self.pm_menu))
        .on_press(Message::TogglePmMenu);
        if !self.pm_menu {
            return trigger.into();
        }
        let mut list = column![].spacing(2);
        for name in crate::backend::SYSTEM_MANAGERS {
            let have = installed.contains(name);
            let active = *name == current;
            let mut label = row![text(*name).size(13)]
                .spacing(6)
                .align_y(Alignment::Center);
            if active {
                label = label
                    .push(horizontal_space())
                    .push(icon(Icon::Check).size(13).style(accent_text));
            } else if !have {
                label = label
                    .push(horizontal_space())
                    .push(text("not installed").size(11).style(muted));
            }
            let b = button(label)
                .padding([6, 8])
                .width(Length::Fill)
                .style(move |t: &Theme, s| {
                    let mut st = list_row(active)(t, s);
                    if !have {
                        st.text_color = muted_color(t).scale_alpha(0.7);
                    }
                    st
                })
                .on_press_maybe(
                    (have && !active).then(|| Message::SelectBackend(name.to_string())),
                );
            list = list.push(b);
        }
        column![
            container(list)
                .padding(4)
                .width(Length::Fill)
                .style(dropdown_panel),
            trigger
        ]
        .spacing(4)
        .into()
    }

    fn activity_panel(&self) -> Element<'_, Message> {
        let mut header = row![].spacing(8).align_y(Alignment::Center);
        if self.job.is_some() {
            header = header
                .push(icon(Icon::Console).size(14).style(muted))
                .push(text("Output").size(13).style(muted))
                .push(horizontal_space());
        } else if let Some((ok, s)) = &self.status {
            header = header
                .push(
                    icon(if *ok { Icon::Check } else { Icon::Alert })
                        .size(14)
                        .style(if *ok { success } else { error }),
                )
                .push(text(s).size(13).style(if *ok { success } else { error }))
                .push(horizontal_space());
        } else {
            header = header
                .push(icon(Icon::Console).size(14).style(muted))
                .push(text("Activity").size(13).style(muted))
                .push(horizontal_space());
        }
        if self.log_open {
            header = header
                .push(
                    button(row![icon(Icon::Copy).size(13), text("Copy").size(12)].spacing(6))
                        .style(ghost)
                        .on_press(Message::CopyLog),
                )
                .push(
                    button(row![icon(Icon::Trash).size(13), text("Clear").size(12)].spacing(6))
                        .style(ghost)
                        .on_press(Message::ClearLog),
                );
        }
        header = header.push(
            button(
                row![
                    text(if self.log_open {
                        "Hide output"
                    } else {
                        "Show output"
                    })
                    .size(12),
                    icon(if self.log_open {
                        Icon::ChevronDown
                    } else {
                        Icon::ArrowUp
                    })
                    .size(13)
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .style(ghost)
            .on_press(Message::ToggleLog),
        );

        let mut col = Column::new().spacing(10);
        if let Some(card) = self.progress_card() {
            col = col.push(card);
        }
        col = col.push(header);
        if self.log_open {
            let lines = Column::with_children(self.log.iter().map(|l| {
                text(&l.text)
                    .font(MONO)
                    .size(12)
                    .style(match l.kind {
                        LogKind::Command => accent_text,
                        LogKind::Out => text::default,
                        LogKind::Err => warn,
                        LogKind::Info => success,
                    })
                    .into()
            }));
            let body: Element<_> = if self.log.is_empty() {
                text("Output from actions shows up here.")
                    .size(12)
                    .style(muted)
                    .into()
            } else {
                scroll(lines.padding([0, 8]))
                    .anchor_bottom()
                    .width(Length::Fill)
                    .into()
            };
            col = col.push(
                container(body)
                    .padding(10)
                    .width(Length::Fill)
                    .height(200)
                    .style(mono_box),
            );
        }

        container(col)
            .padding([10, 18])
            .width(Length::Fill)
            .style(|t: &Theme| container::Style {
                background: Some(sidebar_bg(t).into()),
                ..Default::default()
            })
            .into()
    }
}

pub fn stat<'a>(label: &'a str, value: String) -> Element<'a, Message> {
    row![
        text(label).size(11).style(muted),
        text(value).size(12).font(MONO)
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

/// A bar segment sliding back and forth, for work we can't measure.
fn indeterminate<'a>(tick: u64) -> Element<'a, Message> {
    let span = 60u64;
    let pos = (tick % (2 * span)) as u16;
    let pos = if pos as u64 > span {
        (2 * span) as u16 - pos
    } else {
        pos
    };
    let left = pos + 1;
    let right = span as u16 - pos + 1;
    container(
        row![
            Space::with_width(Length::FillPortion(left)),
            container(Space::new(Length::Fill, 6))
                .width(Length::FillPortion(18))
                .style(|t: &Theme| container::Style {
                    background: Some(t.palette().primary.into()),
                    border: iced::border::rounded(3),
                    ..Default::default()
                }),
            Space::with_width(Length::FillPortion(right)),
        ]
        .height(6),
    )
    .width(Length::Fill)
    .style(|t: &Theme| container::Style {
        background: Some(edge(t).into()),
        border: iced::border::rounded(3),
        ..Default::default()
    })
    .into()
}

pub fn banner<'a>(
    i: Icon,
    msg: String,
    color: fn(&Theme) -> Color,
    close: Option<Message>,
) -> Element<'a, Message> {
    let mut r = row![icon(i), text(msg).size(13), horizontal_space()]
        .spacing(10)
        .align_y(Alignment::Center);
    if let Some(m) = close {
        r = r.push(icon_only(Icon::Close).on_press(m));
    }
    container(r)
        .padding([6, 14])
        .width(Length::Fill)
        .style(tinted(color))
        .into()
}

/// Page title with an optional subtitle and right-hand buttons.
pub fn page_header<'a>(
    title: &'a str,
    subtitle: impl Into<String>,
    right: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut r = row![
        column![
            text(title).size(26).font(BOLD),
            text(subtitle.into()).size(14).style(muted),
        ]
        .spacing(4)
    ]
    .align_y(Alignment::Center);
    if let Some(right) = right {
        r = r.push(horizontal_space()).push(right);
    }
    r.into()
}

/// Segmented control: a row of options where one is active.
pub fn segmented<'a, T: Copy + PartialEq + 'a>(
    options: &[(T, &'a str)],
    active: T,
    on: impl Fn(T) -> Message,
) -> Element<'a, Message> {
    let mut r = row![].spacing(2);
    for (v, label) in options {
        r = r.push(
            button(text(*label).size(13))
                .padding([6, 12])
                .style(segment(*v == active))
                .on_press(on(*v)),
        );
    }
    container(r).padding(3).style(segment_track).into()
}

/// Like [`segmented`], with labels built at runtime.
pub fn segmented_owned<'a, T: Copy + PartialEq + 'a>(
    options: Vec<(T, String)>,
    active: T,
    on: impl Fn(T) -> Message,
) -> Element<'a, Message> {
    let mut r = row![].spacing(2);
    for (v, label) in options {
        r = r.push(
            button(text(label).size(13))
                .padding([6, 12])
                .style(segment(v == active))
                .on_press(on(v)),
        );
    }
    container(r).padding(3).style(segment_track).into()
}

pub fn reason_pill<'a>(r: InstallReason) -> Element<'a, Message> {
    match r {
        InstallReason::Explicit => pill("installed", success_of),
        InstallReason::Dependency => pill("dependency", accent_of),
        InstallReason::NotInstalled => horizontal_space().width(0).into(),
    }
}

/// Pill showing where a package comes from, when it's not the repos.
pub fn source_pill<'a>(src: &str, repo: &str) -> Option<Element<'a, Message>> {
    if src == "flatpak" {
        Some(pill("Flatpak", accent_of))
    } else if src == "snap" {
        Some(pill("Snap", accent_of))
    } else if src == "appimage" {
        Some(pill("AppImage", accent_of))
    } else if repo == "aur" {
        Some(pill("AUR", warn_color))
    } else {
        None
    }
}
