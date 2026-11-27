//! One function per page.

use super::style::*;
use super::{page_header, reason_pill, segmented};
use crate::backend::{ChangeKind, InstallReason, Transaction, format_date, human_size};
use crate::config::Accent;
use crate::config::CloseAction;
use crate::{App, InstallFilter, InstalledView, Message, Page, SettingsTab, SortBy, commands};
use iced::widget::{
    Column, Row, button, checkbox, column, container, horizontal_space, mouse_area, pick_list, row,
    text, text_input, toggler,
};
use iced::{Alignment, Color, Element, Length, Theme};

const MAX_ROWS: usize = 400;

impl App {
    // ============================================================ home

    pub fn home_page(&self) -> Element<'_, Message> {
        let all = self.installed.all();
        let installed = all.len();
        let explicit = all
            .iter()
            .filter(|p| p.reason == InstallReason::Explicit && p.source != "flatpak")
            .count();
        let foreign = all.iter().filter(|p| p.foreign).count();
        let flatpaks = all.iter().filter(|p| p.source == "flatpak").count();
        let name = self.backend().map(|b| b.name()).unwrap_or("");

        // Status hero.
        let n = self.update_count();
        let hero_content: Element<_> = if self.updates.loading() {
            row![
                icon(Icon::Refresh).size(26).style(accent_text),
                column![
                    text("Checking for updates…").size(20).font(BOLD),
                    text("This takes a few seconds.").size(13).style(muted)
                ]
                .spacing(4)
            ]
            .spacing(16)
            .align_y(Alignment::Center)
            .into()
        } else if !self.updates_checked {
            row![
                icon(Icon::Updates).size(26).style(accent_text),
                text("Updates haven't been checked yet").size(20).font(BOLD),
                horizontal_space(),
                icon_button(Icon::Refresh, "Check now")
                    .style(primary)
                    .on_press(Message::RefreshUpdates),
            ]
            .spacing(16)
            .align_y(Alignment::Center)
            .into()
        } else if let (0, Some(e)) = (n, self.updates.error(name)) {
            row![
                icon(Icon::Alert).size(26).style(error),
                column![
                    text("Couldn't check for updates").size(20).font(BOLD),
                    text(e.clone()).size(13).style(muted)
                ]
                .spacing(4),
                horizontal_space(),
                icon_button(Icon::Refresh, "Try again")
                    .style(secondary)
                    .on_press(Message::RefreshUpdates),
            ]
            .spacing(16)
            .align_y(Alignment::Center)
            .into()
        } else if n == 0 {
            row![
                icon(Icon::Check).size(26).style(success),
                column![
                    text("Everything is up to date").size(20).font(BOLD),
                    text("Nice. There's nothing to install right now.")
                        .size(13)
                        .style(muted)
                ]
                .spacing(4),
                horizontal_space(),
                button(text("Check again").size(13))
                    .style(ghost)
                    .on_press(Message::RefreshUpdates),
            ]
            .spacing(16)
            .align_y(Alignment::Center)
            .into()
        } else {
            row![
                icon(Icon::Updates).size(26).style(accent_text),
                column![
                    text(format!(
                        "{n} update{} available",
                        if n == 1 { "" } else { "s" }
                    ))
                    .size(20)
                    .font(BOLD),
                    text("Updates bring security fixes and new features.")
                        .size(13)
                        .style(muted)
                ]
                .spacing(4),
                horizontal_space(),
                button(text("See what's new").size(14))
                    .padding([8, 14])
                    .style(ghost)
                    .on_press(Message::Navigate(Page::Updates)),
                icon_button(Icon::Download, "Update now")
                    .style(primary)
                    .on_press_maybe((!self.busy()).then_some(Message::UpgradeAll)),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .into()
        };
        let hero = card(hero_content).padding(22);

        // Stat tiles.
        let (orphan_n, orphan_size) = match &self.orphans {
            Some(Ok(o)) => (o.len(), o.iter().map(|x| x.size_bytes).sum()),
            _ => (0, 0),
        };
        let cache_size = match &self.cache {
            Some(Ok(c)) => c.size_bytes,
            _ => 0,
        };
        let last_update = match self.history.by.get(name) {
            Some(Ok(h)) => h
                .iter()
                .find(|t| t.changes.iter().any(|c| c.kind == ChangeKind::Upgraded))
                .map(|t| t.time.clone())
                .unwrap_or_else(|| "never".into()),
            _ => "…".into(),
        };
        let tile = |i: Icon, label: &'static str, value: String, sub: String, page: Page| {
            mouse_area(
                card(
                    column![
                        row![
                            icon(i).size(14).style(muted),
                            text(label).size(12).style(muted)
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        text(value).size(24).font(BOLD),
                        text(sub).size(12).style(muted),
                    ]
                    .spacing(6),
                )
                .padding(16),
            )
            .on_press(Message::Navigate(page))
            .interaction(iced::mouse::Interaction::Pointer)
        };
        let mut sub = format!("{explicit} by you");
        if foreign > 0 {
            sub.push_str(&format!(", {foreign} AUR"));
        }
        if flatpaks > 0 {
            sub.push_str(&format!(", {flatpaks} Flatpak"));
        }
        let tiles = row![
            tile(
                Icon::Package,
                "Installed",
                installed.to_string(),
                sub,
                Page::Installed
            ),
            tile(
                Icon::Cleanup,
                "Unused packages",
                orphan_n.to_string(),
                if orphan_n > 0 {
                    format!("{} can be freed", human_size(orphan_size))
                } else {
                    "nothing to clean".into()
                },
                Page::Maintenance
            ),
            tile(
                Icon::Disk,
                "Download cache",
                human_size(cache_size),
                "old package files".into(),
                Page::Maintenance
            ),
            tile(
                Icon::History,
                "Last update",
                last_update.get(..10).unwrap_or(&last_update).to_string(),
                "see history".into(),
                Page::History
            ),
        ]
        .spacing(14);

        // Quick actions.
        let idle = !self.busy();
        let mut actions = Row::new().spacing(8);
        actions = actions
            .push(
                icon_button(Icon::Download, "Update everything")
                    .style(primary)
                    .on_press_maybe(idle.then_some(Message::UpgradeAll)),
            )
            .push(
                icon_button(Icon::Search, "Find software")
                    .style(secondary)
                    .on_press(Message::FocusSearch),
            )
            .push(
                icon_button(Icon::Sparkles, "Free up space")
                    .style(secondary)
                    .on_press(Message::Navigate(Page::Maintenance)),
            );
        if self.is_pacman() {
            actions = actions.push(
                icon_button(Icon::Globe, "Faster downloads")
                    .style(secondary)
                    .on_press(Message::Navigate(Page::System)),
            );
        }
        for (i, c) in self.custom_global() {
            actions = actions.push(
                icon_button(Icon::Zap, &c.name)
                    .style(secondary)
                    .on_press_maybe(idle.then_some(Message::RunCustom(i, None))),
            );
        }
        actions = actions.push(
            icon_button(Icon::Plus, "Add a button")
                .style(ghost)
                .on_press(Message::SettingsTab(SettingsTab::Buttons)),
        );
        let quick =
            card(column![text("Quick actions").size(15).font(BOLD), actions.wrap()].spacing(12));

        // Recent activity.
        let mut recent = column![
            row![
                text("Recent activity").size(15).font(BOLD),
                horizontal_space(),
                button(text("See all").size(13))
                    .style(ghost)
                    .on_press(Message::Navigate(Page::History)),
            ]
            .align_y(Alignment::Center)
        ]
        .spacing(6);
        match self.history.by.get(name) {
            Some(Ok(h)) if !h.is_empty() => {
                for t in h.iter().take(5) {
                    recent = recent.push(
                        row![
                            text(t.time.clone()).size(12).style(muted).width(130),
                            text(summarize(t)).size(13),
                        ]
                        .spacing(10),
                    );
                }
            }
            Some(Err(e)) => recent = recent.push(text(e.clone()).size(12).style(muted)),
            _ => recent = recent.push(text("Nothing yet.").size(12).style(muted)),
        }

        // Things that need a look (after updates, leftover configs, failed services).
        let mut attention = Column::new().spacing(8);
        use crate::features::maint::{Msg as MMsg, Tab as MTab};
        if self.maint.after_update {
            let problems = self.health_problems();
            attention = attention.push(
                row![
                    icon(if problems > 0 {
                        Icon::Alert
                    } else {
                        Icon::Check
                    })
                    .style(if problems > 0 { warn } else { success }),
                    text(if self.maint.health_running {
                        "After-update check running…".to_string()
                    } else if problems > 0 {
                        format!(
                            "After-update check: {problems} thing{} need attention.",
                            if problems == 1 { "" } else { "s" }
                        )
                    } else {
                        "After-update check: all good.".to_string()
                    })
                    .size(14),
                    horizontal_space(),
                    button(text("Details").size(12))
                        .style(ghost)
                        .on_press(Message::Maint(MMsg::Tab(MTab::Health))),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            );
        }
        let nc = self.pending_configs();
        if nc > 0 {
            attention = attention.push(
                row![
                    icon(Icon::FileText).style(warn),
                    text(format!(
                        "{nc} config file{} changed by updates. Review them.",
                        if nc == 1 { "" } else { "s" }
                    ))
                    .size(14),
                    horizontal_space(),
                    button(text("Review").size(12))
                        .style(ghost)
                        .on_press(Message::Maint(MMsg::Tab(MTab::Configs))),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            );
        }
        let attention: Option<Element<_>> =
            (self.maint.after_update || nc > 0).then(|| card(attention).into());

        let mut lower = row![card(recent).width(Length::FillPortion(1))].spacing(14);
        if self.is_pacman() && self.config.news_check {
            lower = lower.push(self.news_card().width(Length::FillPortion(1)));
        }

        scroll(
            column![
                page_header(
                    "Home",
                    format!("Your system at a glance · {name}, {installed} packages"),
                    None
                ),
                hero,
            ]
            .push_maybe(attention)
            .push(tiles)
            .push(quick)
            .push(lower)
            .spacing(18)
            .padding(iced::Padding {
                right: 12.0,
                ..Default::default()
            }),
        )
        .into()
    }

    fn news_card(&self) -> iced::widget::Container<'_, Message> {
        let unread: Vec<&str> = self.unread_news().iter().map(|n| n.link.as_str()).collect();
        let mut col = column![
            row![
                icon(Icon::Newspaper).size(15).style(accent_text),
                text("Arch News").size(15).font(BOLD),
                horizontal_space(),
                button(text("Mark all read").size(12))
                    .style(ghost)
                    .on_press_maybe((!unread.is_empty()).then_some(Message::MarkNewsRead)),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
        ]
        .spacing(6);
        match &self.news {
            None => col = col.push(text("Loading…").size(12).style(muted)),
            Some(Err(e)) => col = col.push(text(e.clone()).size(12).style(muted)),
            Some(Ok(items)) => {
                for n in items.iter().take(4) {
                    let is_new = unread.contains(&n.link.as_str());
                    let mut r = row![text(format_date(n.date)).size(12).style(muted).width(90)]
                        .spacing(8)
                        .align_y(Alignment::Center);
                    if is_new {
                        r = r.push(pill("new", warn_color));
                    }
                    r = r.push(text(&n.title).size(13));
                    col = col.push(
                        button(r)
                            .width(Length::Fill)
                            .padding([4, 6])
                            .style(list_row(false))
                            .on_press(Message::OpenLink(n.link.clone())),
                    );
                }
            }
        }
        card(col)
    }

    // ============================================================ updates

    pub fn updates_page(&self) -> Element<'_, Message> {
        let idle = !self.busy();
        let n = self.update_count();
        let loading = self.updates.loading();
        let header = page_header(
            "Updates",
            if self.updates_checked && n > 0 {
                format!("{n} packages have a newer version")
            } else if self.updates_checked {
                "You're on the latest versions".into()
            } else {
                "Newer versions of your installed software".into()
            },
            Some(
                row![
                    icon_button(
                        Icon::Refresh,
                        if loading {
                            "Checking…"
                        } else {
                            "Check again"
                        }
                    )
                    .style(secondary)
                    .on_press_maybe((!loading).then_some(Message::RefreshUpdates)),
                    icon_button(Icon::Download, "Update all")
                        .style(primary)
                        .on_press_maybe((idle && n > 0).then_some(Message::UpgradeAll)),
                ]
                .spacing(8)
                .into(),
            ),
        );

        let mut body = Column::new().spacing(14);

        // Unread Arch News comes first: it may need action before updating.
        let news = self.unread_news();
        if let Some(first) = news.first() {
            body = body.push(
                container(
                    row![
                        icon(Icon::Newspaper).size(18),
                        column![
                            text(format!("Read before updating: {}", first.title))
                                .size(14)
                                .font(BOLD),
                            text(first.summary.chars().take(220).collect::<String>()).size(12),
                        ]
                        .spacing(4)
                        .width(Length::Fill),
                        button(text("Read").size(13))
                            .style(secondary)
                            .on_press(Message::OpenLink(first.link.clone())),
                        button(text("Mark as read").size(13))
                            .style(ghost)
                            .on_press(Message::MarkNewsRead),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .padding([12, 16])
                .width(Length::Fill)
                .style(tinted(warn_color)),
            );
        }

        if let Some(done) = &self.last_upgrade {
            let majors: Vec<&str> = done
                .iter()
                .filter(|u| is_major(&u.old_version, &u.new_version))
                .map(|u| u.name.as_str())
                .collect();
            let mut c = column![
                row![
                    icon(Icon::Check).style(success),
                    text(format!(
                        "Last update installed {} new version{}",
                        done.len(),
                        if done.len() == 1 { "" } else { "s" }
                    ))
                    .size(15)
                    .font(BOLD)
                ]
                .spacing(10)
            ]
            .spacing(6);
            let names: Vec<&str> = done.iter().take(12).map(|u| u.name.as_str()).collect();
            let more = done.len().saturating_sub(12);
            c = c.push(
                text(format!(
                    "{}{}",
                    names.join(", "),
                    if more > 0 {
                        format!(" and {more} more")
                    } else {
                        String::new()
                    }
                ))
                .size(13)
                .style(muted),
            );
            if !majors.is_empty() {
                c = c.push(
                    text(format!(
                        "Big version jumps (check these work as expected): {}",
                        majors.join(", ")
                    ))
                    .size(13)
                    .style(warn),
                );
            }
            body = body.push(card(c));
        }

        for (src, e) in self.updates.errors() {
            let label = self.backend_named(src).map(|b| b.label()).unwrap_or(src);
            body = body.push(
                text(format!("Couldn't check {label}: {e}"))
                    .size(12)
                    .style(error),
            );
        }

        let updates = self.all_updates();
        if !self.updates_checked || (loading && updates.is_empty()) {
            body = body.push(text("Checking for updates…").style(muted));
        } else if updates.is_empty() {
            body = body.push(
                card(
                    column![
                        icon(Icon::Check).size(32).style(success),
                        text("Your system is up to date").size(18).font(BOLD),
                    ]
                    .spacing(10)
                    .align_x(Alignment::Center)
                    .width(Length::Fill),
                )
                .padding(40),
            );
        } else {
            let majors = updates
                .iter()
                .filter(|x| is_major(&x.old_version, &x.new_version))
                .count();
            if majors > 0 {
                body = body.push(
                    container(
                        row![
                            icon(Icon::Info),
                            text(format!(
                                "{majors} of these {} a big version jump, marked below. Usually fine, but worth knowing if something behaves differently afterwards.",
                                if majors == 1 { "is" } else { "are" }
                            ))
                            .size(13)
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .padding([10, 14])
                    .width(Length::Fill)
                    .style(tinted(warn_color)),
                );
            }
            let mut list = Column::new().spacing(0);
            list = list.push(
                row![
                    text("Package")
                        .width(Length::FillPortion(4))
                        .style(muted)
                        .size(12),
                    text("Current")
                        .width(Length::FillPortion(3))
                        .style(muted)
                        .size(12),
                    text("New")
                        .width(Length::FillPortion(3))
                        .style(muted)
                        .size(12),
                ]
                .padding([6, 16]),
            );
            for up in updates {
                let major = is_major(&up.old_version, &up.new_version);
                let mut name_cell = row![text(&up.name).size(14)]
                    .spacing(8)
                    .align_y(Alignment::Center);
                if let Some(p) = super::source_pill(up.source, &up.origin) {
                    name_cell = name_cell.push(p);
                }
                if major {
                    name_cell = name_cell.push(pill("big jump", warn_color));
                }
                list = list.push(
                    button(
                        row![
                            name_cell.width(Length::FillPortion(4)),
                            text(&up.old_version)
                                .width(Length::FillPortion(3))
                                .size(13)
                                .style(muted),
                            row![
                                icon(Icon::ArrowUp).size(12).style(if major {
                                    warn
                                } else {
                                    success
                                }),
                                text(&up.new_version).size(13).style(if major {
                                    warn
                                } else {
                                    success
                                })
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center)
                            .width(Length::FillPortion(3)),
                        ]
                        .align_y(Alignment::Center),
                    )
                    .padding([9, 16])
                    .width(Length::Fill)
                    .style(list_row(false))
                    .on_press(Message::Select(up.source, up.name.clone())),
                );
            }
            body = body.push(card(scroll(list).height(Length::Fill)).padding(6));
        }

        let left = column![header, body].spacing(20);
        if self.selected_key.is_some() {
            row![left.width(Length::FillPortion(3)), self.details_panel()]
                .spacing(20)
                .into()
        } else {
            left.into()
        }
    }

    // ============================================================ search

    pub fn search_page(&self) -> Element<'_, Message> {
        let loading = self.results.loading();
        let mut sources: Vec<&str> = vec!["your repositories"];
        if self.aur_helper().is_some() {
            sources.push("the AUR");
        }
        if self.flatpak_on() {
            sources.push("Flatpak");
        }
        let subtitle = format!("Search {}", join_and(&sources));
        use crate::features::filesearch::{Mode as SMode, Msg as FMsg};
        let files_mode = self.files.mode == SMode::Files;
        let mode = segmented(
            &[(SMode::Packages, "Packages"), (SMode::Files, "Files")],
            self.files.mode,
            |m| Message::Files(FMsg::Mode(m)),
        );
        if files_mode {
            let searching = self.files.searching;
            let bar = row![
                container(
                    row![
                        icon(Icon::FileSearch).style(muted),
                        text_input(
                            "File name or path, e.g. pacman.conf or /usr/bin/python3",
                            &self.files.query
                        )
                        .id(crate::search_input_id())
                        .on_input(|q| Message::Files(FMsg::Query(q)))
                        .on_submit(Message::Files(FMsg::Search))
                        .padding(6)
                        .size(15)
                        .style(bare_input),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                )
                .padding([4, 12])
                .width(Length::Fill)
                .style(card_style),
                button(text(if searching { "Searching…" } else { "Search" }))
                    .padding([11, 20])
                    .style(primary)
                    .on_press_maybe((!searching).then_some(Message::Files(FMsg::Search))),
            ]
            .spacing(10);
            let left = column![
                page_header(
                    "Find software",
                    "Find which package a file belongs to",
                    Some(mode)
                ),
                bar,
                self.files_filters(),
                self.files_results(),
            ]
            .spacing(14)
            .width(Length::FillPortion(3));
            return row![left, self.details_panel()].spacing(20).into();
        }

        let search_bar = row![
            container(
                row![
                    icon(Icon::Search).style(muted),
                    text_input("Search for apps, tools, libraries…", &self.query)
                        .id(crate::search_input_id())
                        .on_input(Message::QueryChanged)
                        .on_submit(Message::Search)
                        .padding(6)
                        .size(15)
                        .style(bare_input),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
            )
            .padding([4, 12])
            .width(Length::Fill)
            .style(card_style),
            button(text(if loading { "Searching…" } else { "Search" }))
                .padding([11, 20])
                .style(primary)
                .on_press_maybe((!loading).then_some(Message::Search)),
        ]
        .spacing(10);

        let filters = row![
            pick_list(
                self.repos(),
                Some(self.repo_filter.clone()),
                Message::RepoFilter
            )
            .text_size(13)
            .style(dropdown)
            .menu_style(dropdown_menu)
            .handle(chevron()),
            pick_list(
                InstallFilter::ALL,
                Some(self.install_filter),
                Message::InstallFilter
            )
            .text_size(13)
            .style(dropdown)
            .menu_style(dropdown_menu)
            .handle(chevron()),
        ]
        .spacing(8);

        let shown = self.filtered_results();
        let idle = !self.busy();

        let list: Element<_> = if !self.searched && !loading {
            let ideas = ["firefox", "vlc", "gimp", "steam", "obs-studio", "neovim"];
            let mut r = Row::new().spacing(8);
            for i in ideas {
                r = r.push(
                    button(text(i).size(13))
                        .style(secondary)
                        .on_press(Message::SearchFor(i.into())),
                );
            }
            container(
                column![
                    icon(Icon::Search).size(34).style(muted),
                    text("What are you looking for?").size(18).font(BOLD),
                    text("Search by name or by what it does, e.g. \"video editor\".")
                        .size(13)
                        .style(muted),
                    r.wrap(),
                ]
                .spacing(12)
                .align_x(Alignment::Center),
            )
            .center_x(Length::Fill)
            .padding(40)
            .into()
        } else {
            let mut list = Column::new().spacing(2);
            for p in shown.iter().take(MAX_ROWS) {
                let key = (p.source, p.name.clone());
                let checked = self.search_sel.contains(&key);
                let k2 = key.clone();
                let mut tags = row![].spacing(6).align_y(Alignment::Center);
                if let Some(sp) = super::source_pill(p.source, &p.repo) {
                    tags = tags.push(sp);
                }
                tags = tags.push(reason_pill(p.reason));
                let content = row![
                    checkbox("", checked)
                        .style(tick)
                        .on_toggle(move |_| Message::ToggleSearchSel(k2.clone())),
                    column![
                        row![
                            text(&p.name).size(14).font(BOLD),
                            text(&p.version).size(12).style(muted),
                            horizontal_space(),
                            tags,
                            text(&p.repo).size(11).style(muted),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        text(&p.description).size(13).style(muted),
                    ]
                    .spacing(3),
                ]
                .spacing(6)
                .align_y(Alignment::Center);
                let is_sel = self.selected_key.as_ref() == Some(&key);
                list = list.push(
                    button(content)
                        .width(Length::Fill)
                        .padding([9, 12])
                        .style(list_row(is_sel))
                        .on_press(Message::Select(p.source, p.name.clone())),
                );
            }
            scroll(list.padding(iced::Padding {
                right: 12.0,
                ..Default::default()
            }))
            .height(Length::Fill)
            .into()
        };

        let status = if loading {
            text("Searching…").style(muted)
        } else if !self.results.errors().is_empty() && shown.is_empty() {
            text(format!("Search failed: {}", self.results.errors()[0].1)).style(error)
        } else if !self.searched {
            text("")
        } else if shown.len() > MAX_ROWS {
            text(format!(
                "{} matches, showing the first {MAX_ROWS}. Try more specific words or a filter.",
                shown.len()
            ))
            .style(muted)
        } else if shown.is_empty() {
            text("No matches. Check the spelling or try a broader word.").style(muted)
        } else {
            text(format!("{} matches", shown.len())).style(muted)
        }
        .size(12);

        let mut left = column![
            page_header("Find software", subtitle, Some(mode)),
            search_bar,
            row![filters, horizontal_space(), status].align_y(Alignment::Center),
        ]
        .spacing(14)
        .width(Length::FillPortion(3));

        if !self.search_sel.is_empty() {
            left = left.push(selection_bar(
                self.search_sel.len(),
                icon_button(Icon::Download, "Install selected")
                    .style(primary)
                    .on_press_maybe(idle.then_some(Message::InstallSelected)),
                Message::ClearSearchSel,
            ));
        }
        left = left.push(list);

        row![left, self.details_panel()].spacing(20).into()
    }

    // ============================================================ installed

    pub fn installed_page(&self) -> Element<'_, Message> {
        let shown = self.filtered_installed();
        let total = self.installed.all().len();
        let idle = !self.busy();

        let filter_bar = row![
            container(
                row![
                    icon(Icon::Search).style(muted),
                    text_input("Search installed packages…", &self.installed_filter)
                        .on_input(Message::InstalledFilter)
                        .padding(6)
                        .size(14)
                        .style(bare_input),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
            )
            .padding([2, 12])
            .width(Length::Fill)
            .style(card_style),
            segmented(
                &[
                    (crate::InstalledLayout::List, "List"),
                    (crate::InstalledLayout::Sizes, "Sizes"),
                ],
                self.installed_layout,
                Message::InstalledLayout,
            ),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let mut view_row = row![
            pick_list(
                self.installed_views(),
                Some(self.installed_view),
                Message::InstalledView
            )
            .text_size(13)
            .style(dropdown)
            .menu_style(dropdown_menu)
            .handle(chevron()),
            pick_list(SortBy::ALL, Some(self.sort), Message::Sort)
                .text_size(13)
                .style(dropdown)
                .menu_style(dropdown_menu)
                .handle(chevron()),
            horizontal_space(),
            text(format!("{} of {total}", shown.len()))
                .size(12)
                .style(muted),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        if self.installed_view == InstalledView::Source("appimage") {
            view_row = view_row.push(
                icon_button(Icon::Plus, "Add AppImage")
                    .style(secondary)
                    .on_press_maybe(idle.then_some(Message::AddAppImage)),
            );
        } else if self.installed_layout == crate::InstalledLayout::List {
            view_row = view_row.push(
                button(text("Select all").size(13))
                    .padding([6, 10])
                    .style(ghost)
                    .on_press(Message::SelectAllShown),
            );
        }

        let list: Element<_> =
            if self.installed_layout == crate::InstalledLayout::Sizes && self.installed.loaded() {
                self.sizes_view()
            } else if !self.installed.loaded() || (self.installed.loading() && total == 0) {
                text("Loading…").style(muted).into()
            } else if let (0, Some((_, e))) = (total, self.installed.errors().first()) {
                text(format!("Couldn't list installed packages: {e}"))
                    .style(error)
                    .into()
            } else {
                let mut list = Column::new().spacing(2);
                for p in shown.iter().take(MAX_ROWS) {
                    let key = (p.source, p.name.clone());
                    let checked = self.installed_sel.contains(&key);
                    let k2 = key.clone();
                    let mut tags = row![].spacing(6);
                    if p.foreign {
                        tags = tags.push(pill("AUR", warn_color));
                    }
                    if p.source == "flatpak" {
                        tags = tags.push(pill("Flatpak", accent_of));
                    } else {
                        tags = tags.push(reason_pill(p.reason));
                    }
                    let date = if p.install_date > 0 {
                        format_date(p.install_date)
                    } else {
                        String::new()
                    };
                    let content = row![
                        checkbox("", checked)
                            .style(tick)
                            .on_toggle(move |_| Message::ToggleInstalledSel(k2.clone())),
                        column![
                            row![
                                text(&p.name).size(14).font(BOLD),
                                text(&p.version).size(12).style(muted),
                                horizontal_space(),
                                tags,
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                            row![
                                text(&p.description)
                                    .size(12)
                                    .style(muted)
                                    .width(Length::Fill),
                                text(human_size(p.size_bytes)).size(12).style(muted),
                                text(date).size(12).style(muted),
                            ]
                            .spacing(12),
                        ]
                        .spacing(3),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center);
                    let is_sel = self.selected_key.as_ref() == Some(&key);
                    list = list.push(
                        button(content)
                            .width(Length::Fill)
                            .padding([8, 12])
                            .style(list_row(is_sel))
                            .on_press(Message::Select(p.source, p.name.clone())),
                    );
                }
                if shown.len() > MAX_ROWS {
                    list = list.push(
                        text(format!(
                            "Showing the first {MAX_ROWS}. Type to narrow it down."
                        ))
                        .size(12)
                        .style(muted),
                    );
                }
                if shown.is_empty() {
                    list = list.push(text("Nothing matches.").size(13).style(muted));
                }
                scroll(list.padding(iced::Padding {
                    right: 12.0,
                    ..Default::default()
                }))
                .height(Length::Fill)
                .into()
            };

        let head_buttons = icon_button(Icon::Upload, "Export / import")
            .style(secondary)
            .on_press(Message::Port(crate::features::port::Msg::Open));
        let mut left = column![
            page_header(
                "Installed",
                "Everything on your system. Click a package for details.",
                Some(head_buttons.into())
            ),
            filter_bar,
            view_row,
        ]
        .spacing(14)
        .width(Length::FillPortion(3));
        if let Some(path) = &self.appimage_path {
            left = left.push(
                container(
                    row![
                        text("No file picker found. Type the AppImage's path:").size(13),
                        text_input("~/Downloads/App.AppImage", path)
                            .on_input(Message::AppImagePath)
                            .on_submit(Message::AppImagePicked(Ok(
                                crate::backend::appimage::expand_home(path.trim())
                                    .to_string_lossy()
                                    .into_owned()
                            )))
                            .size(13)
                            .padding(6)
                            .style(input),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .padding([8, 12])
                .style(tinted(accent_of)),
            );
        }
        if !self.installed_sel.is_empty() {
            left = left.push(selection_bar(
                self.installed_sel.len(),
                icon_button(Icon::Trash, "Remove selected")
                    .style(danger)
                    .on_press_maybe(idle.then_some(Message::RemoveSelected)),
                Message::ClearInstalledSel,
            ));
        }
        left = left.push(list);

        row![left, self.details_panel()].spacing(20).into()
    }

    // ============================================================ cleanup

    pub fn cleanup_page(&self) -> Element<'_, Message> {
        let idle = !self.busy();
        let (orphan_size, orphan_n) = match &self.orphans {
            Some(Ok(o)) => (o.iter().map(|x| x.size_bytes).sum::<u64>(), o.len()),
            _ => (0, 0),
        };

        let orphans: Element<_> = match &self.orphans {
            None => text("Scanning…").style(muted).into(),
            Some(Err(e)) => text(format!("Couldn't list unused packages: {e}"))
                .style(error)
                .into(),
            Some(Ok(o)) if o.is_empty() => row![
                icon(Icon::Check).style(success),
                text("No unused packages.").size(14)
            ]
            .spacing(8)
            .into(),
            Some(Ok(o)) => {
                let mut list = Column::new().spacing(4);
                for x in o {
                    list = list.push(
                        row![
                            text(&x.name).size(13),
                            horizontal_space(),
                            text(human_size(x.size_bytes)).size(12).style(muted)
                        ]
                        .padding([2, 4]),
                    );
                }
                column![
                    row![
                        text(format!(
                            "{orphan_n} package{}, {}",
                            if orphan_n == 1 { "" } else { "s" },
                            human_size(orphan_size)
                        ))
                        .size(15),
                        horizontal_space(),
                        icon_button(Icon::Trash, "Remove unused packages")
                            .style(danger)
                            .on_press_maybe(idle.then_some(Message::RemoveOrphans)),
                    ]
                    .align_y(Alignment::Center),
                    container(scroll(list)).max_height(170),
                ]
                .spacing(10)
                .into()
            }
        };
        let orphan_card = card(
            column![
                row![
                    icon(Icon::Package).style(accent_text),
                    text("Unused packages").size(16).font(BOLD)
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                text("These were installed only because something else needed them, and nothing needs them any more.")
                    .size(13)
                    .style(muted),
                orphans,
            ]
            .spacing(10),
        );

        let cache: Element<_> = match &self.cache {
            None => text("Measuring…").style(muted).into(),
            Some(Err(e)) => text(format!("Couldn't read cache: {e}"))
                .style(error)
                .into(),
            Some(Ok(c)) => {
                let keep_opts: Vec<u32> = vec![0, 1, 2, 3, 5];
                let mut col = column![
                    row![
                        text(human_size(c.size_bytes)).size(22).font(BOLD),
                        text(format!("in {} files", c.file_count))
                            .size(13)
                            .style(muted),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                ]
                .spacing(10);
                if self.config.advanced {
                    col = col.push(text(&c.path).size(12).font(MONO).style(muted));
                }
                if c.cleaner_available {
                    col = col.push(
                        row![
                            text("Keep the newest").size(13),
                            pick_list(
                                keep_opts,
                                Some(self.config.keep_versions),
                                Message::KeepVersions
                            )
                            .text_size(13)
                            .style(dropdown)
                            .menu_style(dropdown_menu)
                            .handle(chevron()),
                            text("versions of each package").size(13),
                            horizontal_space(),
                            button(text("Only removed packages").size(13))
                                .padding([8, 12])
                                .style(secondary)
                                .on_press_maybe(idle.then_some(Message::CleanUninstalledCache)),
                            icon_button(Icon::Sparkles, "Clean cache")
                                .style(primary)
                                .on_press_maybe(idle.then_some(Message::CleanCache)),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    );
                } else {
                    col = col.push(
                        text("Install pacman-contrib to enable this (it provides paccache).")
                            .size(13)
                            .style(warn),
                    );
                }
                col.into()
            }
        };
        let cache_card = card(
            column![
                row![
                    icon(Icon::Disk).style(accent_text),
                    text("Download cache").size(16).font(BOLD)
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                text("Copies of every package version you've downloaded. Keeping a couple lets you go back if an update breaks something.")
                    .size(13)
                    .style(muted),
                cache,
            ]
            .spacing(10),
        );

        let mut col = Column::new().spacing(18);
        if let Some(note) = &self.cleanup_note {
            col = col.push(
                container(
                    row![icon(Icon::Check), text(note).size(14)]
                        .spacing(10)
                        .align_y(Alignment::Center),
                )
                .padding([12, 16])
                .width(Length::Fill)
                .style(tinted(success_of)),
            );
        }
        col = col.push(orphan_card).push(cache_card);
        if self.flatpak_on() {
            col = col.push(card(
                row![
                    column![
                        row![
                            icon(Icon::Package).style(accent_text),
                            text("Flatpak runtimes").size(16).font(BOLD)
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                        text("Shared libraries Flatpak apps used to need. Removes the ones no installed app uses any more.")
                            .size(13)
                            .style(muted),
                    ]
                    .spacing(8)
                    .width(Length::Fill),
                    icon_button(Icon::Trash, "Remove unused runtimes")
                        .style(secondary)
                        .on_press_maybe(idle.then_some(Message::RemoveUnusedFlatpak)),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            ));
        }
        scroll(col.padding(iced::Padding {
            right: 12.0,
            ..Default::default()
        }))
        .into()
    }

    // ============================================================ history

    pub fn history_page(&self) -> Element<'_, Message> {
        let header = page_header(
            "History",
            "Everything that was installed, updated or removed",
            None,
        );
        let filter = container(
            row![
                icon(Icon::Search).style(muted),
                text_input("Find a package in the history…", &self.history_filter)
                    .on_input(Message::HistoryFilter)
                    .padding(6)
                    .size(14)
                    .style(bare_input),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([2, 12])
        .width(Length::Fill)
        .style(card_style);

        let mut top = row![filter].spacing(10).align_y(Alignment::Center);
        if self.flatpak_on() {
            let sys = self.backend().map(|b| (b.name(), b.label()));
            if let Some((n, l)) = sys {
                top = top.push(segmented(
                    &[(n, l), ("flatpak", "Flatpak")],
                    self.history_source,
                    Message::HistorySource,
                ));
            }
        }

        let src = self.history_source;
        let body: Element<_> = match self.history_list() {
            None => text("Reading the log…").style(muted).into(),
            Some(Err(e)) => text(format!("Couldn't read history: {e}"))
                .style(error)
                .into(),
            Some(Ok(_)) => {
                let txns = self.filtered_history();
                let mut list = Column::new().spacing(8);
                if txns.is_empty() {
                    list = list.push(text("Nothing here yet.").size(13).style(muted));
                }
                for (i, t) in txns.into_iter().take(200) {
                    let open = self.history_open.contains(&(src, i));
                    let mut head = row![
                        icon(if open {
                            Icon::ChevronDown
                        } else {
                            Icon::ChevronRight
                        })
                        .size(14)
                        .style(muted),
                        text(t.time.clone()).size(12).style(muted).width(130),
                        text(summarize(t)).size(14),
                        horizontal_space(),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center);
                    if self.config.advanced && !t.command.is_empty() {
                        head = head.push(text(&t.command).size(11).font(MONO).style(muted));
                    }
                    let mut c = column![
                        button(head)
                            .width(Length::Fill)
                            .padding([8, 10])
                            .style(list_row(false))
                            .on_press(Message::ToggleTxn(src, i))
                    ]
                    .spacing(4);
                    if open {
                        let mut changes = Column::new().spacing(3);
                        for ch in &t.changes {
                            let (label, color): (&str, fn(&Theme) -> Color) = match ch.kind {
                                ChangeKind::Installed => ("installed", success_of),
                                ChangeKind::Upgraded => ("updated", accent_of),
                                ChangeKind::Downgraded => ("downgraded", warn_color),
                                ChangeKind::Reinstalled => ("reinstalled", muted_color),
                                ChangeKind::Removed => ("removed", danger_of),
                            };
                            changes = changes.push(
                                row![
                                    container(pill(label, color)).width(90),
                                    text(&ch.name).size(13).width(260),
                                    text(&ch.detail).size(12).style(muted),
                                ]
                                .spacing(8)
                                .align_y(Alignment::Center),
                            );
                        }
                        c = c.push(changes.padding(iced::Padding {
                            bottom: 8.0,
                            left: 36.0,
                            ..Default::default()
                        }));
                    }
                    list = list.push(c);
                }
                card(
                    scroll(list.padding(iced::Padding {
                        right: 12.0,
                        ..Default::default()
                    }))
                    .height(Length::Fill),
                )
                .padding(8)
                .into()
            }
        };

        column![header, top, body].spacing(16).into()
    }

    // ============================================================ system

    pub fn system_page(&self) -> Element<'_, Message> {
        let idle = !self.busy();
        let header = page_header(
            "Pacman & mirrors",
            "Mirrors and pacman options",
            Some(
                icon_button(Icon::Refresh, "Reload")
                    .style(secondary)
                    .on_press(Message::RefreshSystem)
                    .into(),
            ),
        );

        // ---- mirrors
        let mut mirror = column![
            row![
                icon(Icon::Globe).style(accent_text),
                text("Mirrors").size(16).font(BOLD)
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            text("Mirrors are the servers you download packages from. Ranking them picks the fastest recently updated ones near you.")
                .size(13)
                .style(muted),
        ]
        .spacing(10);
        match &self.mirrors {
            None => mirror = mirror.push(text("Reading mirror list…").size(13).style(muted)),
            Some(m) => {
                let when = m
                    .modified
                    .map(|t| format!("Last changed {}", format_date(t)))
                    .unwrap_or_default();
                mirror = mirror
                    .push(text(format!("{} mirrors in use. {when}", m.servers.len())).size(13));
                let mut list = Column::new().spacing(2);
                for s in m.servers.iter().take(5) {
                    list = list.push(text(s).size(12).font(MONO).style(muted));
                }
                if !m.servers.is_empty() {
                    mirror = mirror.push(
                        container(list)
                            .padding([8, 12])
                            .width(Length::Fill)
                            .style(mono_box),
                    );
                }
                let counts: Vec<u32> = vec![10, 20, 50, 100];
                mirror = mirror.push(
                    row![
                        text("Country").size(13),
                        text_input(
                            "Any (e.g. Australia, or Australia,New Zealand)",
                            &self.config.mirror_country
                        )
                        .on_input(Message::MirrorCountry)
                        .style(input)
                        .size(13)
                        .padding(8)
                        .width(Length::Fill),
                        text("Test").size(13),
                        pick_list(counts, Some(self.config.mirror_count), Message::MirrorCount)
                            .text_size(13)
                            .style(dropdown)
                            .menu_style(dropdown_menu)
                            .handle(chevron()),
                        text("recent mirrors").size(13),
                        icon_button(
                            Icon::Zap,
                            if m.reflector {
                                "Rank mirrors"
                            } else {
                                "Install reflector & rank"
                            }
                        )
                        .style(primary)
                        .on_press_maybe(idle.then_some(Message::RankMirrors)),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                );
                if !m.reflector {
                    mirror = mirror.push(
                        text("reflector isn't installed. Pakt will install it first (it's in the official repos).")
                            .size(12)
                            .style(muted),
                    );
                }
            }
        }

        // ---- pacman.conf
        let mut opts = column![
            row![
                icon(Icon::Settings2).style(accent_text),
                text("pacman options").size(16).font(BOLD),
                horizontal_space(),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        ]
        .spacing(14);
        match (&self.conf, &self.conf_draft) {
            (None, _) => opts = opts.push(text("Reading /etc/pacman.conf…").size(13).style(muted)),
            (Some(Err(e)), _) => opts = opts.push(text(e.clone()).size(13).style(error)),
            (Some(Ok((_, saved))), Some(d)) => {
                let changed = saved != d;
                let parallel: Vec<u32> = (1..=10).collect();
                opts = opts
                    .push(setting(
                        "Parallel downloads",
                        "Download several packages at once. 5 is a good choice; 1 turns it off.",
                        pick_list(parallel, Some(d.parallel_downloads), Message::ConfParallel)
                            .text_size(13)
                            .style(dropdown)
.menu_style(dropdown_menu)
.handle(chevron())
                            .into(),
                    ))
                    .push(setting(
                        "32-bit software (multilib)",
                        "Needed for Steam, Wine and some games. Run Update everything after turning it on.",
                        toggler(d.multilib).style(switch).on_toggle(Message::ConfMultilib).into(),
                    ))
                    .push(setting(
                        "Colour in the terminal",
                        "Coloured pacman output when you use it in a terminal.",
                        toggler(d.color).style(switch).on_toggle(Message::ConfColor).into(),
                    ))
                    .push(setting(
                        "Detailed package lists",
                        "Shows old and new versions in a table when pacman lists packages.",
                        toggler(d.verbose_pkg_lists)
                            .style(switch)
                            .on_toggle(Message::ConfVerbose)
                            .into(),
                    ))
                    .push(setting(
                        "Pac-Man progress bar",
                        "Just for fun: pacman eats dots in the terminal while downloading.",
                        toggler(d.i_love_candy).style(switch).on_toggle(Message::ConfCandy).into(),
                    ))
                    .push(
                        column![
                            text("Never update these packages").size(14),
                            text("Space-separated names (IgnorePkg). Use with care: holding back packages can break things on Arch.")
                                .size(12)
                                .style(muted),
                            text_input("e.g. linux nvidia", &d.ignore_pkg)
                                .on_input(Message::ConfIgnore)
                                .style(input)
                                .font(MONO)
                                .size(13)
                                .padding(8),
                        ]
                        .spacing(6),
                    )
                    .push(
                        row![
                            text(if changed { "You have unsaved changes." } else { "" })
                                .size(12)
                                .style(warn),
                            horizontal_space(),
                            button(text("Revert").size(13))
                                .style(ghost)
                                .on_press_maybe(changed.then_some(Message::ConfRevert)),
                            icon_button(Icon::Check, "Save changes")
                                .style(primary)
                                .on_press_maybe((changed && idle).then_some(Message::ConfSave)),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    );
            }
            _ => {}
        }

        // ---- maintenance
        let maint = card(
            row![
                column![
                    row![
                        icon(Icon::Key).style(accent_text),
                        text("Signing keys").size(16).font(BOLD)
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                    text("Updates failing with \"invalid or corrupted package (PGP signature)\"? Refreshing the keyring usually fixes it.")
                        .size(13)
                        .style(muted),
                ]
                .spacing(8)
                .width(Length::Fill),
                icon_button(Icon::Key, "Fix keyring")
                    .style(secondary)
                    .on_press_maybe(idle.then_some(Message::FixKeyring)),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        );

        scroll(
            column![header, card(mirror), card(opts), maint]
                .spacing(18)
                .padding(iced::Padding {
                    right: 12.0,
                    ..Default::default()
                }),
        )
        .into()
    }

    // ============================================================ settings

    pub fn settings_page(&self) -> Element<'_, Message> {
        let mut tabs = vec![(SettingsTab::General, "General")];
        if self.config.advanced {
            tabs.push((SettingsTab::Commands, "Commands"));
        }
        tabs.push((SettingsTab::Buttons, "My buttons"));
        let tab = if !self.config.advanced && self.settings_tab == SettingsTab::Commands {
            SettingsTab::General
        } else {
            self.settings_tab
        };

        let body = match tab {
            SettingsTab::General => self.settings_general(),
            SettingsTab::Commands => self.settings_commands(),
            SettingsTab::Buttons => self.settings_buttons(),
        };

        column![
            page_header("Settings", "Make Pakt work the way you like", None),
            segmented(&tabs, tab, Message::SettingsTab),
            scroll(body).height(Length::Fill),
        ]
        .spacing(18)
        .into()
    }

    fn settings_general(&self) -> Element<'_, Message> {
        let c = &self.config;

        let mut swatches = row![].spacing(8);
        for a in Accent::ALL {
            let (r, g, b) = a.rgb();
            swatches = swatches.push(
                button(text(""))
                    .width(26)
                    .height(26)
                    .style(swatch(Color::from_rgb8(r, g, b), a == c.accent))
                    .on_press(Message::SetAccent(a)),
            );
        }

        let appearance = card(
            column![
                text("Pakt's look").size(16).font(BOLD),
                setting(
                    "Theme",
                    "Light or dark windows.",
                    segmented(
                        &[(true, "Dark"), (false, "Light")],
                        c.dark,
                        Message::SetDark
                    )
                ),
                setting(
                    "Accent colour",
                    "Used for buttons and highlights.",
                    swatches.into()
                ),
            ]
            .spacing(16),
        );

        let behaviour = card(
            column![
                text("Behaviour").size(16).font(BOLD),
                setting(
                    "Advanced mode",
                    "Shows exact commands, command editing and extra package actions.",
                    toggler(c.advanced).style(switch).on_toggle(Message::SetAdvanced).into()
                ),
                setting(
                    "Ask before changing the system",
                    "Shows what will happen and the command before anything is installed or removed.",
                    toggler(c.confirm).style(switch).on_toggle(Message::SetConfirm).into()
                ),
                setting(
                    "Check for updates on start",
                    "Looks for updates every time Pakt opens.",
                    toggler(c.check_on_start).style(switch).on_toggle(Message::SetCheckOnStart).into()
                ),
            ]
            .spacing(16),
        );

        // Sources
        let helper = self.backend().and_then(|b| b.helper());
        let has_flatpak = self.backend_named("flatpak").is_some();
        let has_snap = self.backend_named("snap").is_some();
        let sources = card(
            column![
                text("Software sources").size(16).font(BOLD),
                setting(
                    "AUR",
                    match helper {
                        Some("paru") => "Search, install and update AUR packages using paru.",
                        Some(_) => "Search, install and update AUR packages using yay.",
                        None => "Install paru or yay to search and install AUR packages here.",
                    },
                    toggler(c.aur && helper.is_some())
                        .style(switch)
                        .on_toggle_maybe(helper.is_some().then_some(Message::SetAur))
                        .into()
                ),
                setting(
                    "Flatpak",
                    if has_flatpak {
                        "Show Flatpak apps in search, updates and Installed."
                    } else {
                        "Install flatpak to get apps from Flathub here too."
                    },
                    toggler(c.flatpak && has_flatpak)
                        .style(switch)
                        .on_toggle_maybe(has_flatpak.then_some(Message::SetFlatpak))
                        .into()
                ),
                setting(
                    "Prefer Flatpak in Discover",
                    "When an app is available both ways, install the Flatpak version.",
                    toggler(c.prefer_flatpak && has_flatpak)
                        .style(switch)
                        .on_toggle_maybe(has_flatpak.then_some(Message::SetPreferFlatpak))
                        .into()
                ),
                setting(
                    "Snap",
                    if has_snap {
                        "Show Snap apps in search, updates and Installed."
                    } else {
                        "Install snapd to get apps from the Snap Store here too."
                    },
                    toggler(c.snap && has_snap)
                        .style(switch)
                        .on_toggle_maybe(has_snap.then_some(Message::SetSnap))
                        .into()
                ),
                setting(
                    "AppImages",
                    "Keep AppImages in one folder, add them to your app menu, and remove them cleanly.",
                    toggler(c.appimage).style(switch).on_toggle(Message::SetAppImage).into()
                ),
                setting(
                    "AppImage folder",
                    "Where Pakt keeps your AppImages.",
                    text_input("~/Applications", &c.appimage_dir)
                        .on_input(Message::SetAppImageDir)
                        .size(13)
                        .padding(8)
                        .width(220)
                        .style(input)
                        .into()
                ),
            ]
            .spacing(16),
        );

        // Background & tray
        let intervals = [
            (0u32, "Never"),
            (1, "1 h"),
            (3, "3 h"),
            (6, "6 h"),
            (24, "Daily"),
        ];
        let background = card(
            column![
                text("Background and notifications").size(16).font(BOLD),
                setting(
                    "Tray icon",
                    "Shows Pakt in the system tray with the number of updates.",
                    toggler(c.tray).style(switch).on_toggle(Message::SetTray).into()
                ),
                setting(
                    "When closing the window",
                    if c.tray {
                        "Minimise to tray keeps Pakt running, so update checks and notifications continue."
                    } else {
                        "Turn on the tray icon to be able to minimise to the tray."
                    },
                    segmented(
                        &[
                            (CloseAction::Ask, "Ask"),
                            (CloseAction::Tray, "Minimise to tray"),
                            (CloseAction::Quit, "Quit"),
                        ],
                        if c.tray { c.on_close } else { CloseAction::Quit },
                        Message::SetOnClose
                    )
                ),
                setting(
                    "Check for updates",
                    "How often to look for updates while Pakt is running.",
                    segmented(&intervals, c.check_interval_hours, Message::SetInterval)
                ),
                setting(
                    "Notifications",
                    "A desktop notification when updates are found or a job finishes in the background.",
                    toggler(c.notify).style(switch).on_toggle(Message::SetNotify).into()
                ),
                setting(
                    "Check Arch News before updating",
                    "Warns you about news that may need manual steps before you update.",
                    toggler(c.news_check).style(switch).on_toggle(Message::SetNewsCheck).into()
                ),
            ]
            .spacing(16),
        );

        let shortcuts = card(
            column![
                text("Keyboard shortcuts").size(16).font(BOLD),
                shortcut("Ctrl + F", "Find software"),
                shortcut("Ctrl + L", "Show or hide the activity panel"),
                shortcut("F5", "Refresh everything"),
                shortcut("Esc", "Close a dialog"),
            ]
            .spacing(8),
        );

        let file = card(
            column![
                text("Settings file").size(16).font(BOLD),
                row![
                    text(crate::config::path().display().to_string())
                        .size(12)
                        .font(MONO)
                        .style(muted)
                        .width(Length::Fill),
                    icon_button(Icon::Folder, "Open folder")
                        .style(secondary)
                        .on_press(Message::OpenConfigFolder),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                text("It's plain text (TOML), so you can also edit or back it up by hand.")
                    .size(12)
                    .style(muted),
            ]
            .spacing(10),
        );

        column![appearance, behaviour, sources, background, shortcuts, file]
            .spacing(16)
            .padding(iced::Padding {
                right: 12.0,
                ..Default::default()
            })
            .into()
    }

    fn settings_commands(&self) -> Element<'_, Message> {
        let Some(b) = self.backend() else {
            return text("").into();
        };
        let mut col = column![container(
            column![
                text("Change the command behind any button.").size(14),
                text("Placeholders: {packages} the selected packages, {package} the first one, {keep} versions to keep, {file} a package file. Pipes and && work too. Changes save as you type.")
                    .size(12),
            ]
            .spacing(4)
        )
        .padding([12, 16])
        .width(Length::Fill)
        .style(tinted(accent_of))]
        .spacing(10);

        for def in b.actions() {
            let Some((cmd, root, _)) = commands::template(b.as_ref(), &self.config, def.id) else {
                continue;
            };
            let changed = cmd != def.command || root != def.root;
            let id = def.id;
            let mut head = row![
                column![
                    text(def.label).size(14).font(BOLD),
                    text(def.help).size(12).style(muted)
                ]
                .spacing(2)
                .width(Length::Fill),
            ]
            .spacing(10)
            .align_y(Alignment::Center);
            if changed {
                head = head.push(pill("customised", accent_of)).push(
                    button(row![icon(Icon::Undo).size(12), text("Reset").size(12)].spacing(6))
                        .style(ghost)
                        .on_press(Message::ResetOverride(id)),
                );
            }
            col = col.push(
                card(
                    column![
                        head,
                        row![
                            text_input(def.command, &cmd)
                                .on_input(move |s| Message::OverrideCommand(id, s))
                                .style(input)
                                .font(MONO)
                                .size(13)
                                .padding(9),
                            toggler(root)
                                .style(switch)
                                .label("Admin")
                                .text_size(12)
                                .on_toggle(move |v| Message::OverrideRoot(id, v)),
                        ]
                        .spacing(12)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(10),
                )
                .padding(14),
            );
        }
        col.padding(iced::Padding {
            right: 12.0,
            ..Default::default()
        })
        .into()
    }

    fn settings_buttons(&self) -> Element<'_, Message> {
        let mut col = column![container(
            column![
                text("Make your own buttons for things you do often.").size(14),
                text("Home buttons appear under Quick actions. Package buttons appear on every package's details and can use {package}. Turn on Admin for commands that need sudo.")
                    .size(12),
            ]
            .spacing(4)
        )
        .padding([12, 16])
        .width(Length::Fill)
        .style(tinted(accent_of))]
        .spacing(10);

        let n = self.config.custom.len();
        for (i, c) in self.config.custom.iter().enumerate() {
            col = col.push(
                card(
                    column![
                        row![
                            icon(Icon::Zap).style(accent_text),
                            text_input("Button label", &c.name)
                                .on_input(move |s| Message::CustomName(i, s))
                                .style(input)
                                .size(14)
                                .padding(8)
                                .width(Length::Fill),
                            segmented(
                                &[(false, "Home"), (true, "Package")],
                                c.per_package,
                                move |v| Message::CustomPerPackage(i, v)
                            ),
                            icon_only(Icon::ArrowUp)
                                .on_press_maybe((i > 0).then_some(Message::CustomMove(i, true))),
                            icon_only(Icon::ArrowDown).on_press_maybe(
                                (i + 1 < n).then_some(Message::CustomMove(i, false))
                            ),
                            button(icon(Icon::Trash).size(15))
                                .padding(7)
                                .style(danger)
                                .on_press(Message::CustomDelete(i)),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        row![
                            text_input(
                                if c.per_package {
                                    "e.g. pactree {package}"
                                } else {
                                    "e.g. reflector --latest 10 --save /etc/pacman.d/mirrorlist"
                                },
                                &c.command
                            )
                            .on_input(move |s| Message::CustomCommand(i, s))
                            .style(input)
                            .font(MONO)
                            .size(13)
                            .padding(9),
                            toggler(c.root)
                                .style(switch)
                                .label("Admin")
                                .text_size(12)
                                .on_toggle(move |v| Message::CustomRoot(i, v)),
                            icon_button(Icon::Play, "Test")
                                .style(secondary)
                                .on_press_maybe(
                                    (!self.busy()
                                        && !c.command.trim().is_empty()
                                        && !c.per_package)
                                        .then_some(Message::RunCustom(i, None))
                                ),
                        ]
                        .spacing(12)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(10),
                )
                .padding(14),
            );
        }
        col = col.push(
            icon_button(Icon::Plus, "Add a button")
                .style(primary)
                .on_press(Message::CustomAdd),
        );
        col.padding(iced::Padding {
            right: 12.0,
            ..Default::default()
        })
        .into()
    }
}

// ---------------------------------------------------------------- helpers

fn setting<'a>(
    title: &'a str,
    help: &'a str,
    control: Element<'a, Message>,
) -> Element<'a, Message> {
    row![
        column![text(title).size(14), text(help).size(12).style(muted)]
            .spacing(3)
            .width(Length::Fill),
        control
    ]
    .spacing(20)
    .align_y(Alignment::Center)
    .into()
}

fn shortcut<'a>(keys: &'a str, what: &'a str) -> Element<'a, Message> {
    row![
        container(text(keys).size(12).font(MONO))
            .padding([3, 8])
            .width(90)
            .style(mono_box),
        text(what).size(13),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

fn selection_bar<'a>(
    n: usize,
    action: iced::widget::Button<'a, Message>,
    clear: Message,
) -> Element<'a, Message> {
    container(
        row![
            icon(Icon::SquareCheck).style(accent_text),
            text(format!("{n} selected")).size(13),
            horizontal_space(),
            button(text("Clear").size(13)).style(ghost).on_press(clear),
            action,
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([6, 12])
    .style(tinted(accent_of))
    .into()
}

/// "Updated 12 packages" / "Installed firefox" / "Removed 3 packages".
pub fn summarize(t: &Transaction) -> String {
    let count = |k: ChangeKind| t.changes.iter().filter(|c| c.kind == k).count();
    let mut parts = Vec::new();
    for (k, verb) in [
        (ChangeKind::Upgraded, "Updated"),
        (ChangeKind::Installed, "Installed"),
        (ChangeKind::Removed, "Removed"),
        (ChangeKind::Downgraded, "Downgraded"),
        (ChangeKind::Reinstalled, "Reinstalled"),
    ] {
        let n = count(k);
        if n == 1 {
            let name = &t.changes.iter().find(|c| c.kind == k).unwrap().name;
            parts.push(format!("{verb} {name}"));
        } else if n > 1 {
            parts.push(format!("{verb} {n} packages"));
        }
    }
    let s = parts.join(", ");
    // Lowercase every verb after the first.
    let mut out = String::new();
    for (i, p) in s.split(", ").enumerate() {
        if i > 0 {
            out.push_str(", ");
            let mut ch = p.chars();
            if let Some(f) = ch.next() {
                out.extend(f.to_lowercase());
                out.push_str(ch.as_str());
            }
        } else {
            out.push_str(p);
        }
    }
    out
}

/// "1.2.3-1" vs "2.0-1": a change in the first number is a big jump.
pub fn is_major(old: &str, new: &str) -> bool {
    let major = |v: &str| {
        let v = v.split_once(':').map(|(_, r)| r).unwrap_or(v); // drop epoch
        v.split(['.', '-', '+']).next().unwrap_or("").to_string()
    };
    major(old) != major(new)
}

/// "a", "a and b", "a, b and c".
fn join_and(items: &[&str]) -> String {
    match items {
        [] => String::new(),
        [a] => a.to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}
