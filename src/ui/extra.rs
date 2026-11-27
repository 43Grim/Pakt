//! Pages and views added in v4: Discover, Maintenance (config files and
//! health check), Appearance, the export/import dialog, file search
//! results and the size chart.

use super::style::*;
use super::{page_header, segmented, stat};
use crate::backend::{ConfigKind, InstallReason, IssueKind, human_size};
use crate::catalog::{Cat, CatApp};
use crate::features::discover::{Msg as DMsg, Via};
use crate::features::filesearch::{Kind as FKind, Msg as FMsg};
use crate::features::look::{Msg as LMsg, THEME_PACKAGES};
use crate::features::maint::{Msg as MMsg, Tab as MTab, merge_tool};
use crate::features::port::{Format, Msg as PMsg, Status, Tab as PTab};
use crate::{App, Message};
use iced::widget::{
    Column, Row, button, center, checkbox, column, container, horizontal_space, mouse_area, opaque,
    pick_list, progress_bar, row, text, text_editor, text_input, toggler,
};
use iced::{Alignment, Color, Element, Length, Theme};

fn padded<'a>(c: Column<'a, Message>) -> Element<'a, Message> {
    scroll(c.padding(iced::Padding {
        right: 12.0,
        ..Default::default()
    }))
    .height(Length::Fill)
    .into()
}

fn card_title<'a>(i: Icon, title: &'a str) -> Element<'a, Message> {
    row![icon(i).style(accent_text), text(title).size(16).font(BOLD)]
        .spacing(10)
        .align_y(Alignment::Center)
        .into()
}

fn ok_line<'a>(msg: String) -> Element<'a, Message> {
    row![icon(Icon::Check).style(success), text(msg).size(14)]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
}

fn warn_line<'a>(msg: String) -> Element<'a, Message> {
    row![icon(Icon::Alert).style(warn), text(msg).size(14)]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
}

fn cat_icon(c: Cat) -> Icon {
    match c {
        Cat::Web => Icon::Globe,
        Cat::Chat => Icon::Chat,
        Cat::Media => Icon::Film,
        Cat::Graphics => Icon::PenTool,
        Cat::Office => Icon::Briefcase,
        Cat::Develop => Icon::Code,
        Cat::Games => Icon::Gamepad,
        Cat::Utilities => Icon::Hammer,
        Cat::System => Icon::Cpu,
    }
}

fn cat_color(c: Cat) -> Color {
    match c {
        Cat::Web => Color::from_rgb8(0x3b, 0x82, 0xf6),
        Cat::Chat => Color::from_rgb8(0x8b, 0x5c, 0xf6),
        Cat::Media => Color::from_rgb8(0xec, 0x48, 0x99),
        Cat::Graphics => Color::from_rgb8(0xf9, 0x73, 0x16),
        Cat::Office => Color::from_rgb8(0x0e, 0xa5, 0xe9),
        Cat::Develop => Color::from_rgb8(0x10, 0xb9, 0x81),
        Cat::Games => Color::from_rgb8(0xef, 0x44, 0x44),
        Cat::Utilities => Color::from_rgb8(0x64, 0x74, 0x8b),
        Cat::System => Color::from_rgb8(0xea, 0xb3, 0x08),
    }
}

impl App {
    // ============================================================ discover

    pub fn discover_page(&self) -> Element<'_, Message> {
        let search = container(
            row![
                icon(Icon::Search).style(muted),
                text_input("Filter apps…", &self.discover.filter)
                    .on_input(|s| Message::Discover(DMsg::Filter(s)))
                    .padding(6)
                    .size(14)
                    .style(bare_input),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([2, 12])
        .width(260)
        .style(card_style);

        let mut chips = Row::new().spacing(6);
        let chip = |label: &'static str, active: bool, c: Option<Cat>| {
            button(text(label).size(13))
                .padding([6, 12])
                .style(segment(active))
                .on_press(Message::Discover(DMsg::Cat(c)))
        };
        chips = chips.push(chip("All", self.discover.cat.is_none(), None));
        for c in Cat::ALL {
            chips = chips.push(chip(c.label(), self.discover.cat == Some(c), Some(c)));
        }

        let shown = self.catalog_shown();
        let mut body = Column::new().spacing(22);
        let browsing = self.discover.cat.is_none() && self.discover.filter.trim().is_empty();
        if browsing {
            let featured: Vec<_> = shown.iter().filter(|(_, a)| a.featured).copied().collect();
            body = body.push(self.app_section("Popular", featured));
            for c in Cat::ALL {
                let apps: Vec<_> = shown.iter().filter(|(_, a)| a.cat == c).copied().collect();
                if !apps.is_empty() {
                    body = body.push(self.app_section(c.label(), apps));
                }
            }
        } else if shown.is_empty() {
            body = body.push(
                text("No apps match. Try Find software to search every package.")
                    .size(14)
                    .style(muted),
            );
        } else {
            body = body.push(self.app_grid(shown));
        }

        let mut sources = vec![];
        if let Some(b) = self.backend() {
            sources.push(b.label());
        }
        if self.flatpak_on() {
            sources.push("Flatpak");
        }
        column![
            page_header(
                "Discover",
                format!(
                    "Popular apps, ready to install from {}.",
                    sources.join(" or ")
                ),
                Some(search.into()),
            ),
            chips.wrap(),
            padded(body),
        ]
        .spacing(16)
        .into()
    }

    fn app_section<'a>(
        &'a self,
        title: &'a str,
        apps: Vec<(usize, &'static CatApp)>,
    ) -> Element<'a, Message> {
        column![text(title).size(17).font(BOLD), self.app_grid(apps)]
            .spacing(10)
            .into()
    }

    fn app_grid<'a>(&'a self, apps: Vec<(usize, &'static CatApp)>) -> Element<'a, Message> {
        let mut grid = Column::new().spacing(12);
        for chunk in apps.chunks(3) {
            let mut r = Row::new().spacing(12);
            for (i, a) in chunk {
                r = r.push(self.app_card(*i, a));
            }
            for _ in chunk.len()..3 {
                r = r.push(horizontal_space().width(Length::FillPortion(1)));
            }
            grid = grid.push(r);
        }
        grid.into()
    }

    fn app_card<'a>(&'a self, i: usize, a: &'static CatApp) -> Element<'a, Message> {
        let color = cat_color(a.cat);
        let avatar =
            container(icon(cat_icon(a.cat)).size(20))
                .center(42)
                .style(move |_t: &Theme| container::Style {
                    background: Some(color.scale_alpha(0.18).into()),
                    text_color: Some(color),
                    border: iced::border::rounded(10),
                    ..Default::default()
                });
        let idle = !self.busy();
        let opts = self.app_options(a);
        let installed = self.app_installed(a);
        let label = |v: Via| match v {
            Via::Native(_, true) => "AUR",
            Via::Native(..) => self.backend().map(|b| b.label()).unwrap_or("repos"),
            Via::Flatpak(_) => "Flatpak",
        };
        let mut bottom = row![].spacing(6).align_y(Alignment::Center);
        match installed {
            Some(v) => {
                bottom = bottom
                    .push(pill("Installed", success_of))
                    .push(text(label(v)).size(11).style(muted))
                    .push(horizontal_space())
                    .push(
                        button(text("Remove").size(12))
                            .padding([5, 10])
                            .style(ghost)
                            .on_press_maybe(idle.then_some(Message::Discover(DMsg::Remove(i)))),
                    );
            }
            None => {
                if let Some(first) = opts.first() {
                    bottom = bottom.push(text(label(*first)).size(11).style(muted));
                }
                bottom = bottom.push(horizontal_space());
                if let Some(second) = opts.get(1) {
                    let fp = matches!(second, Via::Flatpak(_));
                    bottom = bottom.push(
                        button(text(format!("or {}", label(*second))).size(12))
                            .padding([5, 8])
                            .style(ghost)
                            .on_press_maybe(
                                idle.then_some(Message::Discover(DMsg::Install(i, fp))),
                            ),
                    );
                }
                if let Some(first) = opts.first() {
                    let fp = matches!(first, Via::Flatpak(_));
                    bottom = bottom.push(
                        button(text("Install").size(12))
                            .padding([5, 12])
                            .style(primary)
                            .on_press_maybe(
                                idle.then_some(Message::Discover(DMsg::Install(i, fp))),
                            ),
                    );
                }
            }
        }
        container(
            column![
                row![
                    avatar,
                    column![
                        text(a.name).size(15).font(BOLD),
                        text(a.summary).size(12).style(muted).height(34),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                ]
                .spacing(12),
                bottom,
            ]
            .spacing(10),
        )
        .padding(14)
        .width(Length::FillPortion(1))
        .style(card_style)
        .into()
    }

    // ============================================================ maintenance

    pub fn maintenance_page(&self) -> Element<'_, Message> {
        let n = self.pending_configs();
        let configs_label = if n > 0 {
            format!("Config files ({n})")
        } else {
            "Config files".into()
        };
        let tabs = super::segmented_owned(
            vec![
                (MTab::Cleanup, "Clean up".into()),
                (MTab::Configs, configs_label),
                (MTab::Health, "Health check".into()),
            ],
            self.maint.tab,
            |t| Message::Maint(MMsg::Tab(t)),
        );
        let right: Element<_> = match self.maint.tab {
            MTab::Cleanup => icon_button(Icon::Refresh, "Rescan")
                .style(secondary)
                .on_press(Message::RefreshCleanup)
                .into(),
            MTab::Configs => icon_button(Icon::Refresh, "Rescan")
                .style(secondary)
                .on_press(Message::Maint(MMsg::RefreshConfigs))
                .into(),
            MTab::Health => icon_button(Icon::Refresh, "Check again")
                .style(secondary)
                .on_press_maybe(
                    (!self.maint.health_running).then_some(Message::Maint(MMsg::RunHealth)),
                )
                .into(),
        };
        let body = match self.maint.tab {
            MTab::Cleanup => self.cleanup_page(),
            MTab::Configs => self.configs_view(),
            MTab::Health => self.health_view(),
        };
        column![
            page_header(
                "Maintenance",
                "Keep your system tidy and healthy",
                Some(right)
            ),
            tabs,
            body
        ]
        .spacing(16)
        .into()
    }

    fn configs_view(&self) -> Element<'_, Message> {
        let list: Vec<_> = match &self.maint.configs {
            None => {
                return text("Looking for leftover config files…")
                    .style(muted)
                    .into();
            }
            Some(Err(e)) => return text(e).style(error).into(),
            Some(Ok(v)) => v.iter().collect(),
        };
        let suffix = self
            .backend()
            .and_then(|b| b.config_suffixes().first())
            .map(|s| s.0)
            .unwrap_or(".pacnew");
        let intro = text(format!(
            "When an update brings a new default config file and you've changed yours, your file is kept and the new one is saved next to it ({suffix}). Compare them and decide what to keep."
        ))
        .size(13)
        .style(muted);
        if list.is_empty() {
            return column![
                intro,
                card(ok_line(
                    "No leftover config files. Nothing to review.".into()
                ))
            ]
            .spacing(14)
            .into();
        }

        let mut left = Column::new().spacing(2);
        for c in &list {
            let sel = self.maint.selected.as_deref() == Some(c.path.as_str());
            let kind = match c.kind {
                ConfigKind::New => pill("new default", accent_of),
                ConfigKind::Saved => pill("saved settings", warn_color),
            };
            left = left.push(
                button(
                    column![
                        text(&c.original).size(13).font(BOLD),
                        row![
                            kind,
                            text(crate::backend::format_date(c.modified))
                                .size(11)
                                .style(muted)
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(4),
                )
                .width(Length::Fill)
                .padding([8, 10])
                .style(list_row(sel))
                .on_press(Message::Maint(MMsg::Select(c.path.clone()))),
            );
        }

        let right: Element<_> = match self
            .maint
            .selected
            .as_ref()
            .and_then(|s| list.iter().find(|c| &c.path == s))
        {
            None => text("Pick a file on the left.").style(muted).into(),
            Some(c) => {
                let idle = !self.busy();
                let mut actions = row![].spacing(8);
                match c.kind {
                    ConfigKind::New => {
                        actions = actions
                            .push(
                                button(text("Keep mine").size(13))
                                    .padding([8, 12])
                                    .style(secondary)
                                    .on_press_maybe(
                                        idle.then(|| {
                                            Message::Maint(MMsg::KeepMine(c.path.clone()))
                                        }),
                                    ),
                            )
                            .push(
                                button(text("Use new").size(13))
                                    .padding([8, 12])
                                    .style(secondary)
                                    .on_press_maybe(
                                        idle.then(|| Message::Maint(MMsg::UseNew(c.path.clone()))),
                                    ),
                            );
                        if c.original_exists {
                            let label = match merge_tool() {
                                Some(_) => "Merge…",
                                None => "Install Meld to merge",
                            };
                            actions = actions.push(
                                icon_button(Icon::Merge, label)
                                    .style(primary)
                                    .on_press_maybe(
                                        idle.then(|| Message::Maint(MMsg::Merge(c.path.clone()))),
                                    ),
                            );
                        }
                    }
                    ConfigKind::Saved => {
                        actions =
                            actions
                                .push(
                                    button(text("Delete it").size(13))
                                        .padding([8, 12])
                                        .style(secondary)
                                        .on_press_maybe(idle.then(|| {
                                            Message::Maint(MMsg::KeepMine(c.path.clone()))
                                        })),
                                )
                                .push(
                                    icon_button(Icon::Undo, "Restore it")
                                        .style(primary)
                                        .on_press_maybe(idle.then(|| {
                                            Message::Maint(MMsg::Restore(c.path.clone()))
                                        })),
                                );
                    }
                }
                let what = match c.kind {
                    ConfigKind::New => {
                        "Green lines are only in the new file, red lines only in yours."
                    }
                    ConfigKind::Saved if c.original_exists => {
                        "Green lines are only in your saved settings."
                    }
                    ConfigKind::Saved => {
                        "Your settings were saved when the package was removed. Restore them if you reinstalled it."
                    }
                };
                let mut col = column![
                    text(&c.original).size(16).font(BOLD),
                    text(what).size(12).style(muted),
                    actions.wrap(),
                ]
                .spacing(10);
                if let Some((p, _)) = &self.maint.merging
                    && p == &c.path
                {
                    col = col.push(
                        container(
                            row![
                                icon(Icon::Merge),
                                text(format!(
                                    "Merging in {}: copy what you want into the left side (your file), save, then apply.",
                                    merge_tool().unwrap_or("the merge tool")
                                ))
                                .size(13)
                                .width(Length::Fill),
                                button(text("Cancel").size(12))
                                    .style(ghost)
                                    .on_press(Message::Maint(MMsg::CancelMerge)),
                                button(text("Apply merged file").size(12))
                                    .style(primary)
                                    .on_press_maybe(idle.then_some(Message::Maint(MMsg::ApplyMerge))),
                            ]
                            .spacing(10)
                            .align_y(Alignment::Center),
                        )
                        .padding([8, 12])
                        .style(tinted(accent_of)),
                    );
                }
                let diff: Element<_> = match &self.maint.diff {
                    None => text("Comparing…").size(12).style(muted).into(),
                    Some(Err(e)) => text(format!("Can't show the difference: {e}"))
                        .size(12)
                        .style(warn)
                        .into(),
                    Some(Ok(d)) if d.is_empty() => {
                        text("The files are identical, so \"Keep mine\" is safe.")
                            .size(13)
                            .into()
                    }
                    Some(Ok(d)) => {
                        let mut lines = Column::new();
                        for l in d.lines().take(900) {
                            let style: fn(&Theme) -> iced::widget::text::Style =
                                if l.starts_with("+++") || l.starts_with("---") {
                                    muted
                                } else if l.starts_with('+') {
                                    success
                                } else if l.starts_with('-') {
                                    error
                                } else if l.starts_with("@@") {
                                    accent_text
                                } else {
                                    iced::widget::text::default
                                };
                            lines =
                                lines.push(text(l.to_string()).font(MONO).size(12).style(style));
                        }
                        scroll(lines.padding([4, 8])).height(Length::Fill).into()
                    }
                };
                col.push(
                    container(diff)
                        .padding(10)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .style(mono_box),
                )
                .into()
            }
        };
        column![
            intro,
            row![
                container(scroll(left))
                    .width(Length::FillPortion(2))
                    .height(Length::Fill),
                container(right)
                    .padding(16)
                    .width(Length::FillPortion(5))
                    .height(Length::Fill)
                    .style(card_style),
            ]
            .spacing(16)
            .height(Length::Fill)
        ]
        .spacing(14)
        .into()
    }

    fn health_view(&self) -> Element<'_, Message> {
        let idle = !self.busy();
        let mut col = Column::new().spacing(16);
        if self.maint.after_update {
            col = col.push(
                container(
                    row![
                        icon(Icon::Info),
                        text("You just updated. Here's what to check afterwards.")
                            .size(14)
                            .width(Length::Fill),
                        icon_only(Icon::Close).on_press(Message::Maint(MMsg::DismissAfterUpdate)),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .padding([8, 14])
                .style(tinted(accent_of)),
            );
        }
        match &self.maint.health {
            None => col = col.push(text("Checking…").style(muted)),
            Some(Err(e)) => col = col.push(text(e).style(error)),
            Some(Ok(h)) => {
                // Restart.
                let restart = match &h.kernel {
                    Some((k, true)) if self.restart_needed.is_empty() => {
                        ok_line(format!("No restart needed. Running kernel {k}."))
                    }
                    Some((k, false)) => warn_line(format!(
                        "The kernel was updated, but {k} is still running. Restart to use the new one; some devices may not work until you do."
                    )),
                    _ if !self.restart_needed.is_empty() => warn_line(format!(
                        "Restart when convenient: {} updated.",
                        self.restart_needed.join(", ")
                    )),
                    _ => ok_line("No restart needed.".into()),
                };
                col = col.push(card(
                    column![card_title(Icon::Refresh, "Restart"), restart].spacing(10),
                ));

                // Services.
                let mut svc = column![card_title(Icon::Cpu, "Services")].spacing(10);
                if h.failed.is_empty() {
                    svc = svc.push(ok_line("All services are running.".into()));
                } else {
                    svc = svc.push(warn_line(format!(
                        "{} service{} failed to start.",
                        h.failed.len(),
                        if h.failed.len() == 1 { "" } else { "s" }
                    )));
                    for u in &h.failed {
                        svc = svc.push(
                            row![
                                text(&u.name).size(13).font(MONO),
                                if u.user {
                                    pill("your session", accent_of)
                                } else {
                                    pill("system", muted_color)
                                },
                                horizontal_space(),
                                button(text("Show log").size(12))
                                    .style(ghost)
                                    .on_press_maybe(idle.then(|| Message::Maint(MMsg::UnitLog(
                                        u.name.clone(),
                                        u.user
                                    )))),
                                button(text("Restart").size(12))
                                    .style(secondary)
                                    .on_press_maybe(idle.then(|| Message::Maint(
                                        MMsg::RestartUnit(u.name.clone(), u.user)
                                    ))),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        );
                    }
                }
                col = col.push(card(svc));

                // Disk, errors, configs, orphans in one card.
                let mut misc = column![card_title(Icon::HeartPulse, "Everything else")].spacing(12);
                if let Some((free, total)) = h.disk {
                    let used = 1.0 - free as f32 / total.max(1) as f32;
                    let low = (free as f32) < total as f32 * 0.1;
                    misc = misc.push(
                        column![
                            row![
                                text("Disk space").size(14),
                                horizontal_space(),
                                text(format!(
                                    "{} free of {}",
                                    human_size(free),
                                    human_size(total)
                                ))
                                .size(13)
                                .style(if low {
                                    warn
                                } else {
                                    muted
                                }),
                            ],
                            progress_bar(0.0..=1.0, used).height(6).style(bar_style),
                        ]
                        .spacing(6),
                    );
                }
                if let Some(n) = h.journal_errors {
                    let mut r = row![
                        text("Errors logged since startup").size(14),
                        horizontal_space(),
                        text(if n >= 999 {
                            "999+".to_string()
                        } else {
                            n.to_string()
                        })
                        .size(13)
                        .style(if n > 0 { warn } else { muted }),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center);
                    if n > 0 {
                        r = r.push(
                            button(text("Show").size(12))
                                .style(ghost)
                                .on_press_maybe(idle.then_some(Message::Maint(MMsg::ShowErrors))),
                        );
                    }
                    misc = misc.push(r);
                }
                let nc = self.pending_configs();
                misc = misc.push(
                    row![
                        text("Config files to review").size(14),
                        horizontal_space(),
                        text(nc.to_string())
                            .size(13)
                            .style(if nc > 0 { warn } else { muted }),
                        button(text("Review").size(12))
                            .style(ghost)
                            .on_press(Message::Maint(MMsg::Tab(MTab::Configs))),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                );
                let no = match &self.orphans {
                    Some(Ok(o)) => o.len(),
                    _ => 0,
                };
                misc = misc.push(
                    row![
                        text("Unused packages").size(14),
                        horizontal_space(),
                        text(no.to_string()).size(13).style(muted),
                        button(text("Clean up").size(12))
                            .style(ghost)
                            .on_press(Message::Maint(MMsg::Tab(MTab::Cleanup))),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                );
                col = col.push(card(misc));
            }
        }
        col = col.push(self.integrity_card());
        padded(col)
    }

    fn integrity_card(&self) -> Element<'_, Message> {
        let idle = !self.busy();
        let has = self
            .backend()
            .is_some_and(|b| b.actions().iter().any(|a| a.id == "verify_all"));
        let mut col = column![
            card_title(Icon::ShieldCheck, "Package files"),
            text("Checks every installed file against what its package installed. Finds missing or damaged files, which reinstalling fixes. Takes a few minutes.")
                .size(13)
                .style(muted),
        ]
        .spacing(10);
        if !has {
            col = col.push(
                text("Not available for this package manager.")
                    .size(13)
                    .style(muted),
            );
            return card(col).into();
        }
        match &self.maint.integrity {
            None => {
                col = col.push(
                    icon_button(Icon::ShieldCheck, "Check all package files")
                        .style(primary)
                        .on_press_maybe(idle.then_some(Message::Maint(MMsg::StartVerify))),
                );
            }
            Some(i) if i.running => {
                col = col.push(
                    text(format!(
                        "Checking… {} of {} packages done. See the progress below.",
                        i.checked, i.total
                    ))
                    .size(13),
                );
            }
            Some(i) => {
                let count = |k: IssueKind| i.issues.iter().filter(|x| x.kind == k).count();
                let (missing, changed, meta, conf, unread) = (
                    count(IssueKind::Missing),
                    count(IssueKind::Changed),
                    count(IssueKind::Metadata),
                    count(IssueKind::Config),
                    count(IssueKind::Unreadable),
                );
                if missing + changed + meta == 0 {
                    col = col.push(ok_line(format!(
                        "All good: {} packages checked, no missing or damaged files.",
                        i.checked
                    )));
                } else {
                    col = col.push(
                        row![
                            stat("Missing", missing.to_string()),
                            stat("Changed", changed.to_string()),
                            stat("Permissions", meta.to_string()),
                        ]
                        .spacing(18),
                    );
                }
                // Problems, grouped by package.
                let mut by_pkg: Vec<(&str, Vec<&crate::backend::FileIssue>)> = Vec::new();
                for x in i.issues.iter().filter(|x| x.kind <= IssueKind::Metadata) {
                    match by_pkg.iter_mut().find(|g| g.0 == x.package) {
                        Some(g) => g.1.push(x),
                        None => by_pkg.push((&x.package, vec![x])),
                    }
                }
                let fixable: Vec<String> = by_pkg
                    .iter()
                    .filter(|(_, v)| v.iter().any(|x| x.kind != IssueKind::Metadata))
                    .map(|(p, _)| p.to_string())
                    .filter(|p| !p.is_empty())
                    .collect();
                if !fixable.is_empty() {
                    col = col.push(
                        icon_button(Icon::Refresh, "Reinstall damaged packages")
                            .style(primary)
                            .on_press_maybe(
                                idle.then(|| Message::Maint(MMsg::Reinstall(fixable.clone()))),
                            ),
                    );
                }
                let mut list = Column::new().spacing(8);
                for (pkg, issues) in by_pkg.iter().take(60) {
                    let mut c = column![
                        row![
                            text(*pkg).size(14).font(BOLD),
                            horizontal_space(),
                            button(text("Reinstall").size(12))
                                .style(ghost)
                                .on_press_maybe(idle.then(|| Message::Maint(MMsg::Reinstall(
                                    vec![pkg.to_string()]
                                )))),
                        ]
                        .align_y(Alignment::Center)
                    ]
                    .spacing(2);
                    for x in issues.iter().take(8) {
                        let kind = match x.kind {
                            IssueKind::Missing => pill("missing", danger_of),
                            IssueKind::Changed => pill("changed", warn_color),
                            _ => pill("permissions", muted_color),
                        };
                        c = c.push(
                            row![kind, text(&x.path).font(MONO).size(12)]
                                .spacing(8)
                                .align_y(Alignment::Center),
                        );
                    }
                    if issues.len() > 8 {
                        c = c.push(
                            text(format!("…and {} more", issues.len() - 8))
                                .size(12)
                                .style(muted),
                        );
                    }
                    list = list.push(c);
                }
                col = col.push(list);
                if conf > 0 {
                    col = col.push(
                        checkbox(
                            format!(
                                "Show {conf} config file{} you edited (normal)",
                                if conf == 1 { "" } else { "s" }
                            ),
                            self.maint.show_config_edits,
                        )
                        .size(16)
                        .text_size(13)
                        .style(tick)
                        .on_toggle(|v| Message::Maint(MMsg::ShowConfigEdits(v))),
                    );
                    if self.maint.show_config_edits {
                        let mut l = Column::new().spacing(2);
                        for x in i
                            .issues
                            .iter()
                            .filter(|x| x.kind == IssueKind::Config)
                            .take(100)
                        {
                            l = l.push(
                                row![
                                    text(&x.package).size(12).width(140),
                                    text(&x.path).font(MONO).size(12)
                                ]
                                .spacing(8),
                            );
                        }
                        col = col.push(l);
                    }
                }
                if unread > 0 {
                    col = col.push(
                        text(format!("{unread} files could only be read as administrator, so they weren't checked."))
                            .size(12)
                            .style(muted),
                    );
                }
                col = col.push(
                    button(text("Check again").size(13))
                        .style(secondary)
                        .on_press_maybe(idle.then_some(Message::Maint(MMsg::StartVerify))),
                );
            }
        }
        card(col).into()
    }

    // ============================================================ appearance

    pub fn appearance_page(&self) -> Element<'_, Message> {
        let header = page_header(
            "Appearance",
            "Themes, icons, cursor and fonts for all your apps, in one place",
            Some(
                icon_button(Icon::Refresh, "Rescan")
                    .style(secondary)
                    .on_press(Message::Look(LMsg::Refresh))
                    .into(),
            ),
        );
        let d = match &self.look.data {
            None => {
                return column![header, text("Looking at your themes…").style(muted)]
                    .spacing(18)
                    .into();
            }
            Some(Err(e)) => return column![header, text(e).style(error)].spacing(18).into(),
            Some(Ok(d)) => d,
        };
        let idle = !self.busy();
        let mut col = Column::new().spacing(16);
        if let Some((ok, n)) = &self.look.note {
            col = col.push(
                container(text(n).size(13))
                    .padding([10, 14])
                    .width(Length::Fill)
                    .style(if *ok {
                        tinted(success_of)
                    } else {
                        tinted(danger_of)
                    }),
            );
        }
        let kde = d.is("KDE");

        // ---- GTK
        let g = &self.look.gtk;
        let opt = |v: &str| {
            if v.is_empty() {
                None
            } else {
                Some(v.to_string())
            }
        };
        let sizes: Vec<u32> = vec![16, 24, 32, 48, 64];
        let font_sizes: Vec<u32> = (8..=16).collect();
        let mut gtk = column![
            card_title(Icon::AppWindow, "GTK apps"),
            text("Most apps on GNOME, Xfce, Cinnamon and tiling setups like Hyprland and Sway.")
                .size(13)
                .style(muted),
        ]
        .spacing(10);
        if kde {
            gtk = gtk.push(warn_line(
                "On Plasma, System Settings may overwrite these. Change them there instead.".into(),
            ));
        }
        gtk = gtk
            .push(field(
                "Theme",
                pick_list(d.gtk_themes.clone(), opt(&g.theme), |s| {
                    Message::Look(LMsg::GtkTheme(s))
                })
                .placeholder("Default")
                .text_size(13)
                .style(dropdown)
                .menu_style(dropdown_menu)
                .handle(chevron())
                .width(Length::Fill)
                .into(),
            ))
            .push(field(
                "Icons",
                pick_list(d.icon_themes.clone(), opt(&g.icons), |s| {
                    Message::Look(LMsg::Icons(s))
                })
                .placeholder("Default")
                .text_size(13)
                .style(dropdown)
                .menu_style(dropdown_menu)
                .handle(chevron())
                .width(Length::Fill)
                .into(),
            ))
            .push(field(
                "Cursor",
                row![
                    pick_list(d.cursor_themes.clone(), opt(&g.cursor), |s| Message::Look(
                        LMsg::Cursor(s)
                    ))
                    .placeholder("Default")
                    .text_size(13)
                    .style(dropdown)
                    .menu_style(dropdown_menu)
                    .handle(chevron())
                    .width(Length::Fill),
                    pick_list(sizes, Some(g.cursor_size), |n| Message::Look(
                        LMsg::CursorSize(n)
                    ))
                    .text_size(13)
                    .style(dropdown)
                    .menu_style(dropdown_menu)
                    .handle(chevron()),
                ]
                .spacing(8)
                .into(),
            ))
            .push(field(
                "Font",
                row![
                    pick_list(d.fonts.clone(), opt(&g.font), |s| Message::Look(
                        LMsg::Font(s)
                    ))
                    .placeholder("Default")
                    .text_size(13)
                    .style(dropdown)
                    .menu_style(dropdown_menu)
                    .handle(chevron())
                    .width(Length::Fill),
                    pick_list(font_sizes, Some(g.font_size), |n| Message::Look(
                        LMsg::FontSize(n)
                    ))
                    .text_size(13)
                    .style(dropdown)
                    .menu_style(dropdown_menu)
                    .handle(chevron()),
                ]
                .spacing(8)
                .into(),
            ))
            .push(field(
                "Dark mode",
                toggler(g.dark)
                    .size(18)
                    .style(switch)
                    .on_toggle(|v| Message::Look(LMsg::Dark(v)))
                    .into(),
            ));
        let changed = *g != d.gtk;
        gtk = gtk.push(
            row![
                horizontal_space(),
                button(text("Revert").size(13))
                    .padding([8, 14])
                    .style(ghost)
                    .on_press_maybe(changed.then_some(Message::Look(LMsg::RevertGtk))),
                icon_button(Icon::Check, "Apply")
                    .style(primary)
                    .on_press_maybe(changed.then_some(Message::Look(LMsg::ApplyGtk))),
            ]
            .spacing(8),
        );
        col = col.push(card(gtk));

        // ---- Qt
        let mut qt = column![
            card_title(Icon::Layers, "Qt apps"),
            text("KDE apps and others built with Qt (VLC, OBS, qBittorrent…).")
                .size(13)
                .style(muted),
        ]
        .spacing(10);
        if kde {
            qt = qt.push(ok_line(
                "Plasma styles Qt apps itself. Use System Settings for these.".into(),
            ));
        } else if let Some(q) = &d.qt {
            let cur = &self.look.qt;
            let tool = q.tools.first().copied().unwrap_or("qt6ct");
            if !q.tools.iter().any(|t| d.platform_theme == *t) {
                qt = qt.push(
                    container(
                        row![
                            icon(Icon::Alert),
                            text(format!("Qt apps aren't told to use {tool} yet, so these settings won't apply.")).size(13).width(Length::Fill),
                            button(text("Fix it").size(12)).style(primary).on_press(Message::Look(LMsg::FixPlatform)),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .padding([8, 12])
                    .style(tinted(warn_color)),
                );
            }
            let mut schemes: Vec<String> = vec!["Style's own colours".into()];
            schemes.extend(q.schemes.iter().map(|(n, _)| n.clone()));
            let cur_scheme = q
                .schemes
                .iter()
                .find(|(_, p)| *p == cur.scheme)
                .map(|(n, _)| n.clone())
                .unwrap_or_else(|| "Style's own colours".into());
            let schemes_paths = q.schemes.clone();
            qt = qt
                .push(field(
                    "Style",
                    pick_list(q.styles.clone(), opt(&cur.style), |s| {
                        Message::Look(LMsg::QtStyle(s))
                    })
                    .text_size(13)
                    .style(dropdown)
                    .menu_style(dropdown_menu)
                    .handle(chevron())
                    .width(Length::Fill)
                    .into(),
                ))
                .push(field(
                    "Colours",
                    pick_list(schemes, Some(cur_scheme), move |s| {
                        let path = schemes_paths
                            .iter()
                            .find(|(n, _)| *n == s)
                            .map(|(_, p)| p.clone())
                            .unwrap_or_default();
                        Message::Look(LMsg::QtScheme(path))
                    })
                    .text_size(13)
                    .style(dropdown)
                    .menu_style(dropdown_menu)
                    .handle(chevron())
                    .width(Length::Fill)
                    .into(),
                ))
                .push(field(
                    "Icons",
                    pick_list(d.icon_themes.clone(), opt(&cur.icons), |s| {
                        Message::Look(LMsg::QtIcons(s))
                    })
                    .placeholder("Same as GTK")
                    .text_size(13)
                    .style(dropdown)
                    .menu_style(dropdown_menu)
                    .handle(chevron())
                    .width(Length::Fill)
                    .into(),
                ));
            let changed = *cur != q.current;
            qt = qt.push(
                row![
                    text(format!("Saved for {}", q.tools.join(" and ")))
                        .size(12)
                        .style(muted),
                    horizontal_space(),
                    icon_button(Icon::Check, "Apply")
                        .style(primary)
                        .on_press_maybe(changed.then_some(Message::Look(LMsg::ApplyQt))),
                ]
                .align_y(Alignment::Center),
            );
        } else {
            qt = qt.push(
                row![
                    text("Install qt6ct to choose how Qt apps look outside Plasma.")
                        .size(13)
                        .width(Length::Fill),
                    icon_button(Icon::Download, "Install qt6ct")
                        .style(secondary)
                        .on_press_maybe(
                            idle.then(|| Message::Look(LMsg::Install(vec!["qt6ct".into()])))
                        ),
                ]
                .align_y(Alignment::Center),
            );
        }
        col = col.push(card(qt));

        // ---- Kvantum
        if let Some((themes, cur)) = &d.kvantum {
            let mut kv = column![
                card_title(Icon::Brush, "Kvantum"),
                text("Detailed SVG themes for Qt apps.")
                    .size(13)
                    .style(muted),
                field(
                    "Theme",
                    pick_list(themes.clone(), opt(&self.look.kvantum), |s| Message::Look(
                        LMsg::Kvantum(s)
                    ))
                    .placeholder("Default")
                    .text_size(13)
                    .style(dropdown)
                    .menu_style(dropdown_menu)
                    .handle(chevron())
                    .width(Length::Fill)
                    .into(),
                ),
            ]
            .spacing(10);
            let mut r = row![].spacing(8).align_y(Alignment::Center);
            if d.qt.as_ref().is_some_and(|q| q.current.style != "kvantum") && !kde {
                r = r.push(
                    button(text("Use Kvantum for Qt apps").size(12))
                        .style(ghost)
                        .on_press(Message::Look(LMsg::QtStyle("kvantum".into()))),
                );
            }
            r = r.push(horizontal_space()).push(
                icon_button(Icon::Check, "Apply")
                    .style(primary)
                    .on_press_maybe(
                        (self.look.kvantum != *cur).then_some(Message::Look(LMsg::ApplyKvantum)),
                    ),
            );
            kv = kv.push(r);
            col = col.push(card(kv));
        }

        // ---- Plasma
        if let Some((schemes, cur)) = &d.plasma {
            col = col.push(card(
                column![
                    card_title(Icon::Palette, "Plasma colours"),
                    field(
                        "Colour scheme",
                        pick_list(schemes.clone(), opt(cur), |s| Message::Look(
                            LMsg::PlasmaScheme(s)
                        ))
                        .text_size(13)
                        .style(dropdown)
                        .menu_style(dropdown_menu)
                        .handle(chevron())
                        .width(Length::Fill)
                        .into(),
                    ),
                ]
                .spacing(10),
            ));
        }

        // ---- Theming apps
        let mut apps = column![
            card_title(Icon::Wand, "Theming apps"),
            text("Open the full app when you need more than the basics above.")
                .size(13)
                .style(muted),
        ]
        .spacing(8);
        for (i, (t, installed)) in d.tools.iter().enumerate() {
            let relevant = t.desktop.is_empty() || d.is(t.desktop);
            if !installed && !relevant {
                continue;
            }
            let btn: Element<_> = if *installed {
                button(row![icon(Icon::ExternalLink).size(12), text("Open").size(12)].spacing(6))
                    .style(secondary)
                    .on_press(Message::Look(LMsg::Launch(i)))
                    .into()
            } else {
                button(row![icon(Icon::Download).size(12), text("Install").size(12)].spacing(6))
                    .style(ghost)
                    .on_press_maybe(idle.then(|| Message::Look(LMsg::Install(vec![t.pkg.into()]))))
                    .into()
            };
            apps = apps.push(
                row![
                    column![
                        row![
                            text(t.name).size(14).font(BOLD),
                            if *installed {
                                pill("installed", success_of)
                            } else {
                                horizontal_space().width(0).into()
                            }
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        text(t.what).size(12).style(muted),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    btn,
                ]
                .align_y(Alignment::Center),
            );
        }
        col = col.push(card(apps));

        // ---- Theme packages (Arch names)
        if self.is_pacman() {
            let have: std::collections::HashSet<&str> = self
                .installed
                .all()
                .into_iter()
                .filter(|p| p.source == "pacman")
                .map(|p| p.name.as_str())
                .collect();
            let mut r = Row::new().spacing(8);
            for (pkg, label) in THEME_PACKAGES {
                if have.contains(pkg) {
                    continue;
                }
                r = r.push(
                    button(
                        row![icon(Icon::Plus).size(12), text(*label).size(12)]
                            .spacing(6)
                            .align_y(Alignment::Center),
                    )
                    .style(secondary)
                    .on_press_maybe(
                        idle.then(|| Message::Look(LMsg::Install(vec![pkg.to_string()]))),
                    ),
                );
            }
            col = col.push(card(
                column![
                    card_title(Icon::Download, "Get more themes"),
                    text("Popular themes from the Arch repos. Find more under Find software.")
                        .size(13)
                        .style(muted),
                    r.wrap(),
                ]
                .spacing(10),
            ));
        }

        column![header, padded(col)].spacing(18).into()
    }

    // ============================================================ export / import

    pub fn port_dialog(&self) -> Element<'_, Message> {
        let p = self.port.as_ref().unwrap();
        let head = row![
            column![
                text("Your package list").size(20).font(BOLD),
                text("Move your apps to another computer, or keep a backup of what you installed.")
                    .size(13)
                    .style(muted),
            ]
            .spacing(4)
            .width(Length::Fill),
            icon_only(Icon::Close).on_press(Message::Port(PMsg::Close)),
        ]
        .align_y(Alignment::Center);
        let tabs = segmented(
            &[(PTab::Export, "Export"), (PTab::Import, "Import")],
            p.tab,
            |t| Message::Port(PMsg::Tab(t)),
        );
        let body: Element<_> = match p.tab {
            PTab::Export => self.export_view(),
            PTab::Import => self.import_view(),
        };
        let mut col = column![head, tabs, body].spacing(14);
        if let Some(n) = &p.note {
            col = col.push(text(n).size(12).style(muted));
        }
        let dialog = container(col)
            .padding(24)
            .width(880)
            .height(620)
            .style(card_style);
        opaque(
            mouse_area(center(opaque(dialog)).style(|_t: &Theme| container::Style {
                background: Some(Color::from_rgba8(0, 0, 0, 0.55).into()),
                ..Default::default()
            }))
            .on_press(Message::Port(PMsg::Close)),
        )
    }

    fn export_view(&self) -> Element<'_, Message> {
        let p = self.port.as_ref().unwrap();
        let items = self.exportable();
        let mut list = Column::new().spacing(0);
        for it in &items {
            let key = (it.source, it.name.clone());
            let k2 = key.clone();
            let mut r = row![
                checkbox("", p.picks.contains(&key))
                    .size(16)
                    .style(tick)
                    .on_toggle(move |_| Message::Port(PMsg::Toggle(k2.clone()))),
                text(&it.name).size(13).width(Length::Fill),
            ]
            .spacing(4)
            .align_y(Alignment::Center);
            if let Some(sp) = super::source_pill(it.source, if it.foreign { "aur" } else { "" }) {
                r = r.push(sp);
            }
            list = list.push(r.padding([3, 4]));
        }
        let picked = items
            .iter()
            .filter(|i| p.picks.contains(&(i.source, i.name.clone())))
            .count();
        let left = column![
            container(
                text_input("Filter…", &p.filter)
                    .on_input(|s| Message::Port(PMsg::Filter(s)))
                    .size(13)
                    .padding(6)
                    .style(bare_input)
            )
            .padding([2, 10])
            .style(card_style),
            row![
                text(format!("{picked} of {} picked", items.len()))
                    .size(12)
                    .style(muted),
                horizontal_space(),
                button(text("All").size(12))
                    .style(ghost)
                    .on_press(Message::Port(PMsg::All)),
                button(text("None").size(12))
                    .style(ghost)
                    .on_press(Message::Port(PMsg::None)),
            ]
            .align_y(Alignment::Center),
            scroll(list.padding(iced::Padding {
                right: 12.0,
                ..Default::default()
            }))
            .height(Length::Fill),
        ]
        .spacing(8)
        .width(300);

        let out = self.export_text();
        let right = column![
            row![
                segmented(
                    &[
                        (Format::Commands, "Commands"),
                        (Format::List, "Package list")
                    ],
                    p.format,
                    |f| Message::Port(PMsg::Format(f)),
                ),
                horizontal_space(),
            ],
            text(match p.format {
                Format::Commands => "Paste these into a terminal on the other computer.",
                Format::List => "Import this file with Pakt on the other computer.",
            })
            .size(12)
            .style(muted),
            container(scroll(text(out).font(MONO).size(12)).height(Length::Fill))
                .padding(12)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(mono_box),
            row![
                horizontal_space(),
                icon_button(Icon::Folder, "Save to file…")
                    .style(secondary)
                    .on_press(Message::Port(PMsg::Save)),
                icon_button(Icon::Copy, "Copy")
                    .style(primary)
                    .on_press(Message::Port(PMsg::Copy)),
            ]
            .spacing(8),
        ]
        .spacing(10)
        .width(Length::Fill);
        row![left, right].spacing(18).height(Length::Fill).into()
    }

    fn import_view(&self) -> Element<'_, Message> {
        let p = self.port.as_ref().unwrap();
        let mut left = column![
            text("Paste a package list or install commands, or open a file you exported.")
                .size(13)
                .style(muted),
            text_editor(&p.text)
                .placeholder("sudo pacman -S firefox vlc\nflatpak install org.gimp.GIMP")
                .on_action(|a| Message::Port(PMsg::Edit(a)))
                .font(MONO)
                .size(12)
                .height(Length::Fill),
        ]
        .spacing(10)
        .width(Length::FillPortion(1));
        if let Some(path) = &p.path {
            left = left.push(
                text_input("Path to the file, e.g. ~/pakt-packages.txt", path)
                    .on_input(|s| Message::Port(PMsg::Path(s)))
                    .on_submit(Message::Port(PMsg::PathSubmit))
                    .size(13)
                    .padding(8)
                    .style(input),
            );
        }
        left = left.push(
            row![
                icon_button(Icon::Folder, "Open file…")
                    .style(secondary)
                    .on_press(Message::Port(PMsg::Load)),
                horizontal_space(),
                icon_button(Icon::Search, "Check list")
                    .style(primary)
                    .on_press(Message::Port(PMsg::Check)),
            ]
            .spacing(8),
        );

        let count = |s: Status| p.items.iter().filter(|i| i.status == s).count();
        let (ready, have, missing, checking) = (
            count(Status::Ready),
            count(Status::Installed),
            count(Status::NotFound),
            count(Status::Checking),
        );
        let mut list = Column::new().spacing(2);
        for it in &p.items {
            let status = match it.status {
                Status::Installed => pill("installed", success_of),
                Status::Ready => pill("will install", accent_of),
                Status::NotFound => pill("not found", danger_of),
                Status::Checking => pill("checking", muted_color),
            };
            let mut r = row![text(&it.name).size(13).width(Length::Fill)]
                .spacing(6)
                .align_y(Alignment::Center);
            if let Some(sp) = super::source_pill(it.source, if it.aur { "aur" } else { "" }) {
                r = r.push(sp);
            }
            list = list.push(r.push(status).padding([3, 4]));
        }
        let idle = !self.busy();
        let right = column![
            text(if p.items.is_empty() {
                "Click Check list to see what would be installed.".to_string()
            } else {
                format!(
                    "{ready} to install, {have} already here{}",
                    if missing > 0 {
                        format!(", {missing} not found")
                    } else {
                        String::new()
                    }
                )
            })
            .size(13),
            container(
                scroll(list.padding(iced::Padding {
                    right: 12.0,
                    ..Default::default()
                }))
                .height(Length::Fill)
            )
            .padding(8)
            .height(Length::Fill)
            .width(Length::Fill)
            .style(mono_box),
            row![
                horizontal_space(),
                icon_button(Icon::Download, "Install missing")
                    .style(primary)
                    .on_press_maybe(
                        (ready > 0 && checking == 0 && idle)
                            .then_some(Message::Port(PMsg::InstallMissing))
                    ),
            ],
        ]
        .spacing(10)
        .width(Length::FillPortion(1));
        row![left, right].spacing(18).height(Length::Fill).into()
    }

    // ============================================================ file search

    pub fn files_results(&self) -> Element<'_, Message> {
        let f = &self.files;
        let groups = self.file_groups();
        if f.searching {
            return text("Searching files…").style(muted).into();
        }
        if f.results.is_none() {
            let ideas = [
                "pacman.conf",
                "/usr/bin/python3",
                "libssl.so",
                "fonts.conf",
                "sshd_config",
            ];
            let mut r = Row::new().spacing(8);
            for i in ideas {
                r = r.push(
                    button(text(i).size(13).font(MONO))
                        .style(secondary)
                        .on_press(Message::Files(FMsg::Query(i.into()))),
                );
            }
            return container(
                column![
                    icon(Icon::FileSearch).size(34).style(muted),
                    text("Which package does this file belong to?").size(18).font(BOLD),
                    text("Type a file name or a full path. Useful for finding config files or a missing command.")
                        .size(13)
                        .style(muted),
                    r.wrap(),
                ]
                .spacing(12)
                .align_x(Alignment::Center),
            )
            .center_x(Length::Fill)
            .padding(40)
            .into();
        }
        if let Some(Err(e)) = &f.results {
            return text(format!("Search failed: {e}")).style(error).into();
        }
        if groups.is_empty() {
            return text(if f.remote {
                "No package has a file like that."
            } else {
                "No installed package has a file like that. Tick \"Include packages you don't have\" to search everything."
            })
            .size(13)
            .style(muted)
            .into();
        }
        let src = self.backend().map(|b| b.name()).unwrap_or("pacman");
        let idle = !self.busy();
        let mut list = Column::new().spacing(10);
        let mut rows = 0;
        for (pkg, installed, hits) in groups.iter().take(150) {
            let mut head = row![
                button(text(*pkg).size(14).font(BOLD))
                    .padding([2, 6])
                    .style(ghost)
                    .on_press(Message::Select(src, pkg.to_string())),
                if *installed {
                    pill("installed", success_of)
                } else {
                    pill("not installed", muted_color)
                },
                horizontal_space(),
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            if !installed {
                head = head.push(
                    button(text("Install").size(12))
                        .style(secondary)
                        .on_press_maybe(
                            idle.then(|| Message::Files(FMsg::Install(pkg.to_string()))),
                        ),
                );
            }
            let mut c = column![head].spacing(2);
            for h in hits.iter().take(12) {
                rows += 1;
                let mut r = row![text(&h.path).font(MONO).size(12).width(Length::Fill)]
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .padding([0, 8]);
                if h.config {
                    r = r.push(pill("config", warn_color));
                }
                if h.installed {
                    r = r.push(
                        button(icon(Icon::Folder).size(13))
                            .padding([2, 6])
                            .style(ghost)
                            .on_press(Message::OpenFolder(h.path.clone())),
                    );
                }
                c = c.push(r);
            }
            if hits.len() > 12 {
                c = c.push(
                    text(format!("   …and {} more files", hits.len() - 12))
                        .size(12)
                        .style(muted),
                );
            }
            list = list.push(
                container(c)
                    .padding([8, 8])
                    .width(Length::Fill)
                    .style(card_style),
            );
            if rows > 1200 {
                break;
            }
        }
        padded(list)
    }

    pub fn files_filters(&self) -> Element<'_, Message> {
        let f = &self.files;
        let mut r = row![segmented(
            &[
                (FKind::All, "All files"),
                (FKind::Config, "Config files"),
                (FKind::Programs, "Programs"),
                (FKind::Libraries, "Libraries"),
            ],
            f.kind,
            |k| Message::Files(FMsg::Kind(k)),
        )]
        .spacing(14)
        .align_y(Alignment::Center);
        let n: usize = self.file_groups().iter().map(|g| g.2.len()).sum();
        if f.results.is_some() && !f.searching {
            r = r
                .push(horizontal_space())
                .push(text(format!("{n} files")).size(12).style(muted));
        }
        let mut col = column![r].spacing(10);
        if self
            .backend()
            .is_some_and(|b| b.files_db_action().is_some())
        {
            col = col.push(
                checkbox("Also search packages you don't have", f.remote)
                    .size(16)
                    .text_size(13)
                    .style(tick)
                    .on_toggle(|v| Message::Files(FMsg::Remote(v))),
            );
        }
        if f.needs_db {
            col = col.push(
                container(
                    row![
                        icon(Icon::Info),
                        text("To search packages you don't have, download the file lists once (about 50 MB).")
                            .size(13)
                            .width(Length::Fill),
                        button(text("Download").size(12))
                            .style(primary)
                            .on_press_maybe((!self.busy()).then_some(Message::Files(FMsg::SyncDb))),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .padding([8, 12])
                .style(tinted(accent_of)),
            );
        }
        col.into()
    }

    // ============================================================ size chart

    pub fn sizes_view(&self) -> Element<'_, Message> {
        let shown = self.filtered_installed();
        let total: u64 = shown.iter().map(|p| p.size_bytes).sum();
        let system = self.backend().map(|b| b.name()).unwrap_or("");

        // Where the space goes.
        let mut parts: Vec<(&str, u64, Color)> = vec![
            ("Installed by you", 0, Color::from_rgb8(0x5b, 0x8d, 0xef)),
            ("Dependencies", 0, Color::from_rgb8(0x8b, 0x6c, 0xf6)),
            ("AUR / foreign", 0, Color::from_rgb8(0xf5, 0x9e, 0x0b)),
            ("Flatpak", 0, Color::from_rgb8(0x14, 0xb8, 0xa6)),
            ("Snap", 0, Color::from_rgb8(0xec, 0x48, 0x99)),
            ("AppImages", 0, Color::from_rgb8(0x34, 0xc7, 0x59)),
        ];
        for p in &shown {
            let i = match p.source {
                "flatpak" => 3,
                "snap" => 4,
                "appimage" => 5,
                s if s == system && p.foreign => 2,
                _ if p.reason == InstallReason::Dependency => 1,
                _ => 0,
            };
            parts[i].1 += p.size_bytes;
        }
        parts.retain(|p| p.1 > 0);
        let mut bar = Row::new().height(14);
        let mut legend = Row::new().spacing(16);
        for (label, size, color) in &parts {
            let portion = ((*size as f64 / total.max(1) as f64) * 1000.0).max(4.0) as u16;
            let c = *color;
            bar = bar.push(
                container(text(""))
                    .width(Length::FillPortion(portion))
                    .height(14)
                    .style(move |_t: &Theme| container::Style {
                        background: Some(c.into()),
                        ..Default::default()
                    }),
            );
            legend = legend.push(
                row![
                    container(text(""))
                        .width(10)
                        .height(10)
                        .style(move |_t: &Theme| container::Style {
                            background: Some(c.into()),
                            border: iced::border::rounded(3),
                            ..Default::default()
                        }),
                    text(format!("{label} {}", human_size(*size))).size(12),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
        let summary = card(
            column![
                row![
                    text(human_size(total)).size(24).font(BOLD),
                    text(format!("used by {} packages", shown.len()))
                        .size(13)
                        .style(muted),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                container(bar).style(|_t: &Theme| container::Style {
                    border: iced::border::rounded(7),
                    ..Default::default()
                }),
                legend.wrap(),
            ]
            .spacing(12),
        );

        let mut biggest: Vec<_> = shown.clone();
        biggest.sort_by_key(|p| std::cmp::Reverse(p.size_bytes));
        let max = biggest.first().map(|p| p.size_bytes).unwrap_or(1).max(1);
        let mut list = Column::new().spacing(4);
        for p in biggest.iter().take(80) {
            let frac = p.size_bytes as f32 / max as f32;
            let sel = self.selected_key.as_ref() == Some(&(p.source, p.name.clone()));
            list = list.push(
                button(
                    row![
                        text(&p.name).size(13).width(Length::FillPortion(3)),
                        container(progress_bar(0.0..=1.0, frac).height(8).style(bar_style))
                            .width(Length::FillPortion(5)),
                        text(human_size(p.size_bytes))
                            .size(12)
                            .font(MONO)
                            .width(80)
                            .align_x(Alignment::End),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([5, 10])
                .style(list_row(sel))
                .on_press(Message::Select(p.source, p.name.clone())),
            );
        }
        column![
            summary,
            text("Biggest packages").size(15).font(BOLD),
            padded(list),
        ]
        .spacing(12)
        .into()
    }
}

fn field<'a>(label: &'a str, w: Element<'a, Message>) -> Element<'a, Message> {
    row![text(label).size(13).width(120), w]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
}
