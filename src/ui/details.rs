//! The package details panel (right side of Search and Installed), with
//! tabs: Overview, Dependencies, Files, Versions.

use super::style::*;
use crate::backend::{Deps, Details, human_size};
use crate::features::inspect::{DepsMode, Msg as IMsg, Tab};
use crate::{App, Message};
use iced::widget::{
    Column, button, checkbox, column, container, horizontal_rule, horizontal_space, row, text,
    text_input,
};
use iced::{Alignment, Element, Length};

const MAX_NODES: usize = 400;
const MAX_FILES: usize = 600;

impl App {
    pub fn details_panel(&self) -> Element<'_, Message> {
        let Some((src, name)) = &self.selected_key else {
            return container(
                column![
                    icon(Icon::Package).size(30).style(muted),
                    text("Select a package to see what it is and what you can do with it.")
                        .size(13)
                        .style(muted)
                        .align_x(Alignment::Center),
                ]
                .spacing(10)
                .align_x(Alignment::Center),
            )
            .center(Length::Fill)
            .width(Length::FillPortion(2))
            .style(card_style)
            .into();
        };
        let src: &'static str = src;

        let header = row![
            text(name).size(21).font(BOLD).width(Length::Fill),
            icon_only(Icon::Close).on_press(Message::CloseDetails),
        ]
        .align_y(Alignment::Center);

        let content: Element<_> = match &self.selected {
            None => text("Loading…").style(muted).into(),
            Some(Err(e)) => text(format!("Couldn't load details: {e}"))
                .style(error)
                .into(),
            Some(Ok(d)) => {
                let system = self.backend().map(|b| b.name()) == Some(src);
                let mut tabs = vec![(Tab::Overview, "Overview")];
                if system {
                    tabs.push((Tab::Deps, "Dependencies"));
                }
                if system && d.installed {
                    tabs.push((Tab::Files, "Files"));
                }
                if d.installed && (system || src == "snap") {
                    tabs.push((Tab::Versions, "Versions"));
                }
                let tab = if tabs.iter().any(|(t, _)| *t == self.inspect.tab) {
                    self.inspect.tab
                } else {
                    Tab::Overview
                };
                let body = match tab {
                    Tab::Overview => self.overview(d, src),
                    Tab::Deps => self.deps_tab(src, &d.name),
                    Tab::Files => self.files_tab(),
                    Tab::Versions => self.versions_tab(d),
                };
                let mut col = Column::new().spacing(14);
                if tabs.len() > 1 {
                    col = col.push(super::segmented(&tabs, tab, |t| {
                        Message::Inspect(IMsg::Tab(t))
                    }));
                }
                col.push(body).height(Length::Fill).into()
            }
        };

        container(column![header, content].spacing(14))
            .padding(20)
            .width(Length::FillPortion(2))
            .height(Length::Fill)
            .style(card_style)
            .into()
    }

    // -------------------------------------------------------- overview

    fn overview<'a>(&'a self, d: &'a Details, src: &'static str) -> Element<'a, Message> {
        let field = |k: &str| {
            d.fields
                .iter()
                .find(|(key, _)| key == k)
                .map(|(_, v)| v.as_str())
                .unwrap_or("")
        };
        let explicit = field("Install Reason").starts_with("Explicitly");
        let pkgs = vec![d.name.clone()];
        let idle = !self.busy();
        let act = |id: &'static str| idle.then(|| Message::PackageAction(id, src, pkgs.clone()));

        let mut tags = row![].spacing(6);
        tags = tags.push(pill(
            if d.installed {
                "Installed"
            } else {
                "Not installed"
            },
            if d.installed { success_of } else { muted_color },
        ));
        match src {
            "flatpak" => tags = tags.push(pill("Flatpak", accent_of)),
            "snap" => tags = tags.push(pill("Snap", accent_of)),
            "appimage" => tags = tags.push(pill("AppImage", accent_of)),
            _ if d.aur => tags = tags.push(pill("AUR", warn_color)),
            _ => {}
        }
        if d.installed && src == "pacman" {
            tags = tags.push(pill(
                if explicit {
                    "Installed by you"
                } else {
                    "Dependency"
                },
                accent_of,
            ));
        }
        let version = field("Version");

        let mut actions = row![].spacing(8);
        if d.installed {
            actions = actions.push(
                icon_button(Icon::Trash, "Remove")
                    .style(danger)
                    .on_press_maybe(act("remove")),
            );
            let reinstall = match src {
                "appimage" => "Add to app menu again",
                "snap" => "Refresh",
                _ => "Reinstall",
            };
            actions = actions.push(
                icon_button(Icon::Refresh, reinstall)
                    .style(secondary)
                    .on_press_maybe(if d.aur {
                        act("aur_install")
                    } else {
                        act("reinstall")
                    }),
            );
            if src == "appimage"
                && let Some(f) = d.fields.iter().find(|(k, _)| k == "File")
            {
                actions = actions.push(
                    icon_button(Icon::Folder, "Show file")
                        .style(ghost)
                        .on_press(Message::OpenFolder(f.1.clone())),
                );
            }
        } else {
            let can = !d.aur || self.aur_helper().is_some();
            actions = actions.push(
                icon_button(
                    Icon::Download,
                    if d.aur { "Install from AUR" } else { "Install" },
                )
                .style(primary)
                .on_press_maybe(if can { act("install") } else { None }),
            );
        }

        let mut col = column![
            row![
                tags,
                horizontal_space(),
                text(version).size(13).style(muted)
            ]
            .align_y(Alignment::Center),
            text(field("Description")).size(14),
            actions.wrap(),
        ]
        .spacing(12);

        if d.aur && !d.installed {
            col = col.push(
                text("AUR packages are made by the community and built on your computer. Check the package page before installing.")
                    .size(12)
                    .style(muted),
            );
        }

        // Power-user actions.
        if self.config.advanced && d.installed && src == "pacman" {
            col = col.push(
                row![
                    button(
                        text(if explicit {
                            "Mark as dependency"
                        } else {
                            "Mark as installed by me"
                        })
                        .size(12)
                    )
                    .style(secondary)
                    .on_press_maybe(act(if explicit {
                        "mark_dependency"
                    } else {
                        "mark_explicit"
                    })),
                    button(text("Check files").size(12))
                        .style(secondary)
                        .on_press_maybe(act("verify")),
                ]
                .spacing(6),
            );
        }

        // Custom per-package buttons.
        let custom: Vec<_> = self.custom_per_package().collect();
        if !custom.is_empty() && self.backend().map(|b| b.name()) == Some(src) {
            let mut r = row![].spacing(6);
            for (i, c) in custom {
                r = r.push(
                    button(
                        row![icon(Icon::Zap).size(12), text(&c.name).size(12)]
                            .spacing(6)
                            .align_y(Alignment::Center),
                    )
                    .style(secondary)
                    .on_press_maybe(idle.then(|| Message::RunCustom(i, Some(d.name.clone())))),
                );
            }
            col = col.push(r.wrap());
        }

        // Fields.
        let basic_keys = [
            "URL",
            "Repository",
            "Installed Size",
            "Download Size",
            "Install Date",
            "Build Date",
            "Votes",
            "Popularity",
            "Maintainer",
            "Origin",
            "Installed",
            "Download",
            "Runtime",
            "License",
            "Licenses",
            "File",
            "App menu",
            "Publisher",
        ];
        let mut fields = Column::new().spacing(8);
        for (k, v) in &d.fields {
            if v == "None" || matches!(k.as_str(), "Name" | "Description" | "Version") {
                continue;
            }
            if !self.config.advanced && !basic_keys.contains(&k.as_str()) {
                continue;
            }
            fields = fields.push(
                row![
                    text(k).size(12).style(muted).width(110),
                    text(v).size(13).width(Length::Fill),
                ]
                .spacing(10),
            );
        }
        col = col.push(horizontal_rule(1)).push(fields);
        scroll(col.padding(iced::Padding {
            right: 12.0,
            ..Default::default()
        }))
        .height(Length::Fill)
        .into()
    }

    // -------------------------------------------------------- dependencies

    fn deps_tab(&self, src: &'static str, name: &str) -> Element<'_, Message> {
        let mode = self.inspect.deps_mode;
        let top = row![super::segmented(
            &[
                (DepsMode::Needs, "What it needs"),
                (DepsMode::NeededBy, "What needs it"),
            ],
            mode,
            |m| Message::Inspect(IMsg::DepsMode(m)),
        ),];
        let root = self.inspect.deps.get(&(src, name.to_string()));
        let body: Element<_> = match root {
            None | Some(None) => text("Loading…").size(13).style(muted).into(),
            Some(Some(Err(e))) => text(format!("Couldn't load dependencies: {e}"))
                .size(13)
                .style(error)
                .into(),
            Some(Some(Ok(d))) => {
                let mut list = Column::new().spacing(1);
                let mut count = 0usize;
                let children = children(d, mode);
                if children.is_empty() {
                    list = list.push(
                        text(match mode {
                            DepsMode::Needs => "Needs nothing else.",
                            DepsMode::NeededBy => {
                                "Nothing installed needs it, so removing it won't break anything."
                            }
                        })
                        .size(13)
                        .style(muted),
                    );
                }
                let ancestors = vec![name.to_string()];
                for c in children {
                    list = self.dep_node(list, src, c, name.to_string(), &ancestors, 0, &mut count);
                }
                if count >= MAX_NODES {
                    list = list.push(
                        text("…and more. Collapse some branches.")
                            .size(12)
                            .style(muted),
                    );
                }
                if mode == DepsMode::Needs && !d.optional.is_empty() {
                    let mut opt = column![
                        text("Optional extras").size(13).font(BOLD),
                        text("Not needed, but they add features if installed.")
                            .size(12)
                            .style(muted),
                    ]
                    .spacing(4);
                    for (n, why) in &d.optional {
                        opt = opt.push(
                            row![
                                button(text(n).size(13))
                                    .padding([2, 6])
                                    .style(ghost)
                                    .on_press(Message::Select(src, n.clone())),
                                text(why).size(12).style(muted),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        );
                    }
                    list = list.push(container(opt).padding(iced::Padding {
                        top: 14.0,
                        ..Default::default()
                    }));
                }
                scroll(list.padding(iced::Padding {
                    right: 12.0,
                    ..Default::default()
                }))
                .height(Length::Fill)
                .into()
            }
        };
        column![
            top,
            text(match mode {
                DepsMode::Needs => "Click the arrow to see what each one needs in turn.",
                DepsMode::NeededBy => "Packages that would break without this one.",
            })
            .size(12)
            .style(muted),
            body
        ]
        .spacing(10)
        .height(Length::Fill)
        .into()
    }

    #[allow(clippy::too_many_arguments)]
    fn dep_node<'a>(
        &'a self,
        mut list: Column<'a, Message>,
        src: &'static str,
        name: &'a str,
        parent_path: String,
        ancestors: &[String],
        depth: usize,
        count: &mut usize,
    ) -> Column<'a, Message> {
        if *count >= MAX_NODES {
            return list;
        }
        *count += 1;
        let path = format!("{parent_path}/{name}");
        let cyclic = ancestors.iter().any(|a| a == name);
        let open = self.inspect.open.contains(&path);
        let loaded = self.inspect.deps.get(&(src, name.to_string()));
        let leaf =
            matches!(loaded, Some(Some(Ok(d))) if children(d, self.inspect.deps_mode).is_empty());
        let chevron: Element<_> = if cyclic || leaf || depth >= 12 {
            container(text("")).width(26).into()
        } else {
            button(
                icon(if open {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                })
                .size(13),
            )
            .padding([3, 6])
            .style(ghost)
            .on_press(Message::Inspect(IMsg::Toggle(
                path.clone(),
                name.to_string(),
            )))
            .into()
        };
        let mut r = row![
            container(text("")).width((depth * 18) as f32),
            chevron,
            button(text(name).size(13))
                .padding([3, 6])
                .style(ghost)
                .on_press(Message::Select(src, name.to_string())),
        ]
        .spacing(2)
        .align_y(Alignment::Center);
        if cyclic {
            r = r.push(text("(loop)").size(11).style(muted));
        }
        if let Some(Some(Err(_))) = loaded {
            r = r.push(text("provided by another package").size(11).style(muted));
        }
        list = list.push(r);
        if open && !cyclic {
            match loaded {
                None | Some(None) => {
                    list = list.push(row![
                        container(text("")).width(((depth + 1) * 18 + 28) as f32),
                        text("Loading…").size(12).style(muted)
                    ]);
                }
                Some(Some(Ok(d))) => {
                    let mut anc = ancestors.to_vec();
                    anc.push(name.to_string());
                    for c in children(d, self.inspect.deps_mode) {
                        list = self.dep_node(list, src, c, path.clone(), &anc, depth + 1, count);
                    }
                }
                Some(Some(Err(_))) => {}
            }
        }
        list
    }

    // -------------------------------------------------------- files

    fn files_tab(&self) -> Element<'_, Message> {
        let i = &self.inspect;
        let filter = row![
            container(
                row![
                    icon(Icon::Search).size(14).style(muted),
                    text_input("Filter files…", &i.files_filter)
                        .on_input(|s| Message::Inspect(IMsg::FilesFilter(s)))
                        .size(13)
                        .padding(5)
                        .style(bare_input),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
            )
            .padding([2, 10])
            .width(Length::Fill)
            .style(card_style),
            checkbox("Config files only", i.config_only)
                .size(16)
                .text_size(13)
                .style(tick)
                .on_toggle(|v| Message::Inspect(IMsg::ConfigOnly(v))),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        let body: Element<_> = match &i.files {
            None => text("Loading…").size(13).style(muted).into(),
            Some(Err(e)) => text(e).size(13).style(error).into(),
            Some(Ok(files)) => {
                let needle = i.files_filter.to_lowercase();
                let shown: Vec<_> = files
                    .iter()
                    .filter(|f| !i.config_only || f.config)
                    .filter(|f| needle.is_empty() || f.path.to_lowercase().contains(&needle))
                    .collect();
                let mut list = Column::new().spacing(1);
                for f in shown.iter().take(MAX_FILES) {
                    let mut r = row![text(&f.path).font(MONO).size(12).width(Length::Fill)]
                        .spacing(6)
                        .align_y(Alignment::Center);
                    if f.config {
                        r = r.push(pill("config", warn_color));
                    }
                    r = r.push(
                        button(icon(Icon::Folder).size(13))
                            .padding([3, 6])
                            .style(ghost)
                            .on_press(Message::OpenFolder(f.path.clone())),
                    );
                    list = list.push(r);
                }
                let count = if shown.len() > MAX_FILES {
                    format!("{} files, showing {MAX_FILES}", shown.len())
                } else {
                    format!("{} files", shown.len())
                };
                column![
                    text(count).size(12).style(muted),
                    scroll(list.padding(iced::Padding {
                        right: 12.0,
                        ..Default::default()
                    }))
                    .height(Length::Fill)
                ]
                .spacing(6)
                .into()
            }
        };
        column![filter, body]
            .spacing(10)
            .height(Length::Fill)
            .into()
    }

    // -------------------------------------------------------- versions

    fn versions_tab<'a>(&'a self, d: &'a Details) -> Element<'a, Message> {
        let idle = !self.busy();
        let current = d
            .fields
            .iter()
            .find(|(k, _)| k == "Version")
            .map(|(_, v)| v.as_str())
            .unwrap_or("");
        let mut col = column![
            row![
                text("Installed now").size(13).style(muted),
                text(current).size(14).font(BOLD)
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            text("Something broke after an update? Go back to a version that worked.")
                .size(13)
                .style(muted),
        ]
        .spacing(10);

        let use_btn = |path: String| {
            button(
                row![icon(Icon::Undo).size(12), text("Use this version").size(12)]
                    .spacing(6)
                    .align_y(Alignment::Center),
            )
            .style(secondary)
            .on_press_maybe(idle.then(|| Message::Inspect(IMsg::Downgrade(d.name.clone(), path))))
        };

        // Cache.
        let older: Vec<_> = self
            .cached_versions
            .iter()
            .filter(|c| c.version != current)
            .collect();
        let mut cache = column![text("On this computer").size(14).font(BOLD)].spacing(6);
        if older.is_empty() {
            cache = cache.push(
                text("No other versions in the package cache.")
                    .size(12)
                    .style(muted),
            );
        }
        for c in older.iter().take(8) {
            cache = cache.push(
                row![
                    text(&c.version).size(13),
                    text(human_size(c.size_bytes)).size(12).style(muted),
                    horizontal_space(),
                    use_btn(c.path.clone()),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }
        col = col.push(
            container(cache)
                .padding(12)
                .width(Length::Fill)
                .style(mono_box),
        );

        // Arch Linux Archive.
        if self.is_pacman() && !d.aur {
            let mut arch = column![
                row![
                    text("Arch Linux Archive").size(14).font(BOLD),
                    horizontal_space(),
                ]
                .align_y(Alignment::Center),
                text("Every version Arch ever shipped, downloaded when you pick one.")
                    .size(12)
                    .style(muted),
            ]
            .spacing(6);
            let mine = self.inspect.archive_key.as_ref() == self.selected_key.as_ref();
            match (&self.inspect.archive, mine) {
                (_, false) => {
                    arch = arch.push(
                        icon_button(Icon::Globe, "Show older versions")
                            .style(secondary)
                            .on_press(Message::Inspect(IMsg::LoadArchive)),
                    );
                }
                (None, true) => arch = arch.push(text("Loading…").size(12).style(muted)),
                (Some(Err(e)), true) => arch = arch.push(text(e).size(12).style(error)),
                (Some(Ok(v)), true) => {
                    let list: Vec<_> = v.iter().filter(|c| c.version != current).take(20).collect();
                    if list.is_empty() {
                        arch = arch.push(text("No older versions found.").size(12).style(muted));
                    }
                    let mut rows = Column::new().spacing(6);
                    for c in list {
                        rows = rows.push(
                            row![
                                text(&c.version).size(13),
                                horizontal_space(),
                                use_btn(c.path.clone())
                            ]
                            .align_y(Alignment::Center),
                        );
                    }
                    arch = arch.push(rows);
                }
            }
            col = col.push(
                container(arch)
                    .padding(12)
                    .width(Length::Fill)
                    .style(mono_box),
            );
            col = col.push(
                checkbox("Keep that version (don't update it)", self.inspect.hold)
                    .size(16)
                    .text_size(13)
                    .style(tick)
                    .on_toggle(|v| Message::Inspect(IMsg::Hold(v))),
            );
        }
        if d.source == "snap" {
            col =
                col.push(
                    icon_button(Icon::Undo, "Go back to the previous revision")
                        .style(secondary)
                        .on_press_maybe(idle.then(|| {
                            Message::PackageAction("revert", "snap", vec![d.name.clone()])
                        })),
                );
        }
        scroll(col.padding(iced::Padding {
            right: 12.0,
            ..Default::default()
        }))
        .height(Length::Fill)
        .into()
    }
}

fn children(d: &Deps, mode: DepsMode) -> Vec<&str> {
    match mode {
        DepsMode::Needs => d.depends.iter().map(String::as_str).collect(),
        DepsMode::NeededBy => d.required_by.iter().map(String::as_str).collect(),
    }
}
