// SPDX-License-Identifier: GPL-3.0-only
//! Pure-Rust iced views for `prismfork-native` (Slice N1).

use crate::app_state::{
    fmt_bytes, fmt_downloads, fmt_mib, fmt_playtime, truncate, ActiveModal, App, CreateSource,
    CurseForgeSortOption, EditTab, EditionFilter, IconCategory, Message, ModProvider,
    ModrinthSortOption, NavTab, SettingsTab, SortMode,
};
use crate::builtin_icons::BUILTIN_INSTANCE_KEYS;
use crate::icons::builtin_icon_category;
use crate::n2_views;
use crate::theme::{self, Palette, UiMode, PRESET_ACCENTS};
use crate::ui_icons::{self, ui_icon};
use iced::widget::{
    button, checkbox, column, container, image, mouse_area, pick_list, row, scrollable, stack,
    text, text_editor, text_input, Space,
};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Length};
use prismfork_core::db::InstanceRecord;

pub fn view_root(app: &App) -> Element<'_, Message> {
    let p = app.palette;

    let body: Element<'_, Message> = if app.editing_instance_id.is_some() {
        view_edit_instance(app, p)
    } else {
        let main_page: Element<'_, Message> = match app.active_nav {
            NavTab::Instances => view_instances(app, p),
            NavTab::PlayHub => view_play_hub(app, p),
            NavTab::Servers => n2_views::view_servers_hub(app, p),
            NavTab::Create => view_create(app, p),
            NavTab::Settings => view_settings(app, p),
        };
        if app.active_nav == NavTab::Instances {
            row![main_page, view_right_dock(app, p)]
                .height(Length::Fill)
                .into()
        } else {
            main_page
        }
    };

    let center_col = if let Some((msg, is_err)) = &app.status_banner {
        let bg = if *is_err { p.danger_soft } else { p.accent_soft };
        let fg = if *is_err { p.danger } else { p.accent_text };
        let br = if *is_err { p.danger } else { p.accent_border };
        let banner = container(
            row![
                text(msg.clone()).size(13).color(fg).width(Length::Fill),
                button(ui_icon(ui_icons::UI_CLOSE, 12.0, p.text_soft))
                    .on_press(Message::DismissBanner)
                    .padding([4, 6])
                    .style(theme::ghost_btn(p, false)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .padding([8, 14])
        .width(Length::Fill)
        .style(theme::badge_style(bg, br, fg));

        column![
            container(banner).padding([8, 14]),
            container(body).width(Length::Fill).height(Length::Fill),
        ]
    } else {
        column![container(body).width(Length::Fill).height(Length::Fill)]
    };

    let shell = column![
        view_top_bar(app, p),
        row![view_left_rail(app, p), center_col]
            .width(Length::Fill)
            .height(Length::Fill),
    ]
    .width(Length::Fill)
    .height(Length::Fill);

    let shell_bg = if app.wallpaper_handle.is_some() {
        Color {
            a: app.wallpaper_opacity.clamp(0.15, 0.95),
            ..p.bg
        }
    } else {
        p.bg
    };
    let fg_shell = container(shell)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(shell_bg)),
            text_color: Some(p.text),
            ..Default::default()
        });

    let base: Element<'_, Message> = if let Some(wp) = &app.wallpaper_handle {
        stack![
            image(wp.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Cover),
            fg_shell
        ]
        .into()
    } else {
        fg_shell.into()
    };

    let with_modal: Element<'_, Message> = match &app.modal {
        ActiveModal::None => base,
        _ => stack![base, view_modal_overlay(app, p)].into(),
    };

    if app.creating {
        stack![with_modal, view_wait_progress_modal(app, p)].into()
    } else {
        with_modal
    }
}

fn view_top_bar(app: &App, p: Palette) -> Element<'_, Message> {
    let brand_badge = container(text("UNIFIED EDITION").size(10).color(p.accent_text))
        .padding([3, 8])
        .style(theme::badge_style(p.accent_soft, p.accent_border, p.accent_text));

    let acc = app.default_account();
    let acc_label = acc
        .map(|a| truncate(&a.username, 16))
        .unwrap_or_else(|| app.tr("No Account", "Chưa đăng nhập").to_string());
    let avatar_bg = match acc {
        Some(a) if a.account_type == "msa" => Color::from_rgb8(0x10, 0xB9, 0x81),
        Some(_) => Color::from_rgb8(0xE1, 0x1D, 0x48),
        None => p.surface_hover,
    };
    let avatar_char = acc
        .and_then(|a| a.username.chars().next())
        .map(|c| c.to_ascii_uppercase().to_string())
        .unwrap_or_else(|| "?".to_string());
    let avatar = container(
        text(avatar_char)
            .size(11)
            .color(if acc.is_some() { Color::WHITE } else { p.text_muted }),
    )
    .width(20)
    .height(20)
    .center_x(20)
    .center_y(20)
    .style(move |_| container::Style {
        background: Some(Background::Color(avatar_bg)),
        border: Border {
            radius: 4.0.into(),
            ..Default::default()
        },
        ..Default::default()
    });

    let bar = row![
        ui_icons::brand_logo(22.0),
        text("PrismFork").size(14).color(p.text),
        brand_badge,
        Space::with_width(Length::Fill),
        button(text(app.tr("+ Create / Download", "+ Tạo / Tải về")).size(12))
            .on_press(Message::NavTo(NavTab::Create))
            .padding([6, 12])
            .style(theme::dock_action_btn(p)),
        button(
            row![
                avatar,
                text(acc_label).size(12),
                ui_icon(ui_icons::UI_CHEVRON_DOWN, 11.0, p.text_muted),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .on_press(Message::SettingsTabChanged(SettingsTab::Accounts))
        .padding([4, 10])
        .style(theme::dock_action_btn(p)),
        button(text(if app.lang_vi { "EN" } else { "VI" }).size(11))
            .on_press(Message::ToggleLanguage)
            .padding([6, 9])
            .style(theme::dock_action_btn(p)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    container(bar)
        .padding([0, 14])
        .height(48)
        .width(Length::Fill)
        .center_y(48)
        .style(theme::header_style(p))
        .into()
}

fn rail_btn<'a>(
    p: Palette,
    icon_bytes: &'static [u8],
    icon_size: f32,
    active: bool,
    msg: Message,
) -> Element<'a, Message> {
    let icon_color = if active { p.accent_text } else { p.text_muted };
    let btn = button(
        container(ui_icon(icon_bytes, icon_size, icon_color))
            .width(40)
            .height(40)
            .center_x(40)
            .center_y(40),
    )
    .on_press(msg)
    .width(40)
    .height(40)
    .padding(0)
    .style(theme::rail_icon_btn(p, active));

    if active {
        let bar = container(Space::new(3, 20)).style(move |_| container::Style {
            background: Some(Background::Color(p.accent_text)),
            border: Border {
                radius: 2.0.into(),
                ..Default::default()
            },
            ..Default::default()
        });
        stack![
            btn,
            container(bar)
                .width(40)
                .height(40)
                .center_y(40)
                .align_x(iced::alignment::Horizontal::Left)
        ]
        .into()
    } else {
        btn.into()
    }
}

fn view_left_rail(app: &App, p: Palette) -> Element<'_, Message> {
    let on_edit = app.editing_instance_id.is_some();
    let is_instances = !on_edit && app.active_nav == NavTab::Instances;
    let is_play = !on_edit && app.active_nav == NavTab::PlayHub;
    let is_servers = !on_edit && app.active_nav == NavTab::Servers;
    let is_create = !on_edit && app.active_nav == NavTab::Create;
    let is_settings = !on_edit
        && app.active_nav == NavTab::Settings
        && app.settings_tab != SettingsTab::Accounts;
    let is_accounts = !on_edit
        && app.active_nav == NavTab::Settings
        && app.settings_tab == SettingsTab::Accounts;

    let rail = column![
        rail_btn(p, ui_icons::NAV_GRID, 18.0, is_instances, Message::NavTo(NavTab::Instances)),
        rail_btn(p, ui_icons::NAV_PLAY, 16.0, is_play, Message::NavTo(NavTab::PlayHub)),
        rail_btn(p, ui_icons::NAV_FOLDER, 18.0, is_servers, Message::NavTo(NavTab::Servers)),
        rail_btn(p, ui_icons::NAV_PLUS, 18.0, is_create, Message::NavTo(NavTab::Create)),
        rail_btn(
            p,
            ui_icons::UI_FOLDER,
            17.0,
            matches!(app.modal, ActiveModal::FoldersMenu),
            Message::OpenFoldersMenu,
        ),
        rail_btn(p, ui_icons::NAV_GEAR, 18.0, is_settings, Message::NavTo(NavTab::Settings)),
        Space::with_height(Length::Fill),
        rail_btn(
            p,
            ui_icons::NAV_HELP,
            18.0,
            false,
            Message::SettingsTabChanged(SettingsTab::About),
        ),
        rail_btn(
            p,
            ui_icons::NAV_ACCOUNT,
            18.0,
            is_accounts,
            Message::SettingsTabChanged(SettingsTab::Accounts),
        ),
    ]
    .spacing(6)
    .padding([12, 8])
    .align_x(Alignment::Center)
    .height(Length::Fill)
    .width(56);

    container(rail)
        .width(56)
        .height(Length::Fill)
        .style(theme::rail_style(p))
        .into()
}

fn view_instances(app: &App, p: Palette) -> Element<'_, Message> {
    let hero: Element<'_, Message> = if let Some(inst) = app.selected_instance() {
        let is_running = app.running_ids.contains(&inst.id);
        let is_bedrock = inst.edition == "bedrock";
        let ed_label = if is_bedrock {
            "BEDROCK EDITION"
        } else {
            "JAVA EDITION"
        };
        let (ed_bg, ed_br, ed_fg) = if is_bedrock {
            (p.accent_soft, p.accent_border, p.accent_text)
        } else {
            (p.info_soft, p.info_border, p.info)
        };
        let ed_badge = container(text(ed_label).size(10).color(ed_fg))
            .padding([3, 9])
            .style(theme::badge_style(ed_bg, ed_br, ed_fg));
        let status_label = if is_running {
            app.tr("Running", "Đang chạy")
        } else {
            app.tr("Ready", "Sẵn sàng")
        };
        let (st_bg, st_br, st_fg) = if is_running {
            (p.info_soft, p.info_border, p.info)
        } else {
            (p.accent_soft, p.accent_border, p.accent_text)
        };
        let status_badge = container(text(status_label).size(10).color(st_fg))
            .padding([3, 9])
            .style(theme::badge_style(st_bg, st_br, st_fg));

        let subtitle = format!(
            "Minecraft {}, {}, {} {}",
            inst.game_version,
            inst.loader,
            app.tr("total played for", "đã chơi"),
            fmt_playtime(inst.total_playtime_secs)
        );

        let icon_box = container(app.icons.render_icon(&inst.icon_key, 42.0))
            .width(56)
            .height(56)
            .center_x(56)
            .center_y(56)
            .style(move |_| container::Style {
                background: Some(Background::Color(ed_bg)),
                border: Border {
                    color: ed_br,
                    width: 1.0,
                    radius: 12.0.into(),
                },
                ..Default::default()
            });

        let launch_btn: Element<'_, Message> = if is_running {
            button(
                container(text(app.tr("Kill", "Dừng")).size(14))
                    .height(Length::Fill)
                    .center_y(Length::Fill),
            )
            .on_press(Message::KillInstance(inst.id.clone()))
            .height(42)
            .padding([0, 22])
            .style(theme::danger_btn(p))
            .into()
        } else {
            button(
                container(
                    row![
                        ui_icon(ui_icons::NAV_PLAY, 12.0, Color::WHITE),
                        text(app.tr("Launch", "Chơi ngay"))
                            .size(14)
                            .color(Color::WHITE),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .height(Length::Fill)
                .center_y(Length::Fill),
            )
            .on_press(Message::LaunchInstance {
                id: inst.id.clone(),
                quick_play_world: None,
                quick_play_server: None,
            })
            .height(42)
            .padding([0, 22])
            .style(theme::primary_btn(p))
            .into()
        };

        container(
            row![
                icon_box,
                column![
                    row![
                        ed_badge,
                        status_badge,
                        button(text(app.tr("Stats", "Thống kê")).size(11).color(p.text_soft))
                            .on_press(Message::SettingsTabChanged(SettingsTab::Tools))
                            .padding([2, 6])
                            .style(theme::rail_icon_btn(p, false)),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                    text(inst.name.clone()).size(21).color(p.text),
                    text(subtitle).size(12).color(p.text_muted),
                ]
                .spacing(5)
                .width(Length::Fill),
                row![
                    launch_btn,
                    button(
                        container(ui_icon(ui_icons::UI_CHEVRON_DOWN, 12.0, Color::WHITE))
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .center_x(Length::Fill)
                            .center_y(Length::Fill),
                    )
                    .on_press(Message::OpenContextMenu(inst.id.clone()))
                    .width(34)
                    .height(42)
                    .padding(0)
                    .style(theme::split_accent_btn(p)),
                    button(
                        container(text(app.tr("Co-op", "Co-op")).size(12))
                            .height(Length::Fill)
                            .center_y(Length::Fill),
                    )
                    .on_press(Message::OpenCoopModal)
                    .height(42)
                    .padding([0, 14])
                    .style(theme::dock_action_btn(p)),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
        )
        .padding([18, 20])
        .width(Length::Fill)
        .style(theme::hero_style(p))
        .into()
    } else {
        container(
            row![
                container(app.icons.render_icon("grass", 40.0))
                    .width(56)
                    .height(56)
                    .center_x(56)
                    .center_y(56)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(p.info_soft)),
                        border: Border {
                            color: p.info_border,
                            width: 1.0,
                            radius: 12.0.into(),
                        },
                        ..Default::default()
                    }),
                column![
                    text(app.tr("Select or Create an Instance", "Chọn hoặc tạo bản chơi"))
                        .size(20)
                        .color(p.text),
                    text(app.tr(
                        "Pure Rust single-process launcher. Zero WebView2 overhead.",
                        "Launcher thuần Rust 1 tiến trình. Siêu nhẹ, không WebView2."
                    ))
                    .size(13)
                    .color(p.text_muted),
                ]
                .spacing(4)
                .width(Length::Fill),
                button(
                    container(
                        text(app.tr("+ Create Instance", "+ Tạo bản chơi"))
                            .size(13)
                            .color(Color::WHITE),
                    )
                    .height(Length::Fill)
                    .center_y(Length::Fill),
                )
                .on_press(Message::NavTo(NavTab::Create))
                .height(42)
                .padding([0, 18])
                .style(theme::primary_btn(p)),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
        )
        .padding([18, 20])
        .width(Length::Fill)
        .style(theme::hero_style(p))
        .into()
    };

    let filters = row![
        button(text(app.tr("All", "Tất cả")).size(13))
            .on_press(Message::EditionFilterChanged(EditionFilter::All))
            .padding([7, 14])
            .style(theme::ghost_btn(p, app.edition_filter == EditionFilter::All)),
        button(text("Java Edition").size(13))
            .on_press(Message::EditionFilterChanged(EditionFilter::Java))
            .padding([7, 14])
            .style(theme::ghost_btn(p, app.edition_filter == EditionFilter::Java)),
        button(text("Bedrock Edition").size(13))
            .on_press(Message::EditionFilterChanged(EditionFilter::Bedrock))
            .padding([7, 14])
            .style(theme::ghost_btn(p, app.edition_filter == EditionFilter::Bedrock)),
        Space::with_width(Length::Fill),
        pick_list(SortMode::ALL, Some(app.sort_mode), Message::SortModeChanged)
            .text_size(13)
            .padding([7, 12])
            .style(theme::pick_style(p)),
        text_input(
            app.tr("Search instances...", "Tìm bản chơi..."),
            &app.search_query,
        )
        .on_input(Message::SearchChanged)
        .size(13)
        .padding([7, 12])
        .width(220)
        .style(theme::input_style(p)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let groups = app.grouped_instances();
    let grid: Element<'_, Message> = if groups.is_empty() {
        container(
            column![
                text(app.tr("No instances found.", "Chưa có bản chơi nào."))
                    .size(15)
                    .color(p.text_muted),
                button(
                    text(app.tr("+ Create First Instance", "+ Tạo bản chơi đầu tiên"))
                        .size(13)
                        .color(Color::WHITE),
                )
                .on_press(Message::NavTo(NavTab::Create))
                .padding([9, 16])
                .style(theme::primary_btn(p)),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(40)
        .center_x(Length::Fill)
        .into()
    } else {
        let mut all_groups = column![].spacing(14);
        for (group_name, group_list) in groups {
            let is_collapsed = app.collapsed_groups.contains(&group_name);
            let arrow = ui_icon(
                if is_collapsed {
                    ui_icons::UI_CHEVRON_RIGHT
                } else {
                    ui_icons::UI_CHEVRON_DOWN
                },
                12.0,
                p.text_muted,
            );
            let divider = container(Space::new(Length::Fill, 1)).style(move |_| container::Style {
                background: Some(Background::Color(p.rail_border)),
                ..Default::default()
            });
            let header = button(
                row![
                    arrow,
                    text(group_name.clone()).size(13).color(p.text_soft),
                    text(format!("({})", group_list.len()))
                        .size(11)
                        .color(p.text_muted),
                    divider,
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .on_press(Message::ToggleGroup(group_name))
            .width(Length::Fill)
            .padding([2, 0])
            .style(theme::rail_icon_btn(p, false));
            all_groups = all_groups.push(header);

            if !is_collapsed {
                let mut grid_col = column![].spacing(12);
                for chunk in group_list.chunks(4) {
                    let mut r = row![].spacing(12).width(Length::Fill);
                    for inst in chunk {
                        r = r.push(view_instance_card(app, inst, p));
                    }
                    for _ in chunk.len()..4 {
                        r = r.push(Space::with_width(Length::Fill));
                    }
                    grid_col = grid_col.push(r);
                }
                all_groups = all_groups.push(grid_col);
            }
        }
        scrollable(all_groups).height(Length::Fill).into()
    };

    container(
        column![hero, filters, grid]
            .spacing(16)
            .height(Length::Fill),
    )
    .padding(20)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn view_instance_card<'a>(
    app: &'a App,
    inst: &'a InstanceRecord,
    p: Palette,
) -> Element<'a, Message> {
    let selected = app.selected_instance_id.as_deref() == Some(inst.id.as_str());
    let running = app.running_ids.contains(&inst.id);
    let is_bedrock = inst.edition == "bedrock";
    let tag_txt = if is_bedrock { "BE" } else { "JE" };
    let version_label = if running {
        format!(
            "{} · {}",
            truncate(&inst.game_version, 12),
            app.tr("Running", "Đang chạy")
        )
    } else {
        truncate(&inst.game_version, 18)
    };
    let (tag_bg, tag_col) = if is_bedrock {
        (p.accent_soft, p.accent_text)
    } else {
        (p.info_soft, p.info)
    };

    let icon_box = container(app.icons.render_icon(&inst.icon_key, 30.0))
        .width(40)
        .height(40)
        .center_x(40)
        .center_y(40)
        .style(move |_| container::Style {
            background: Some(Background::Color(tag_bg)),
            border: Border {
                radius: 8.0.into(),
                ..Default::default()
            },
            ..Default::default()
        });

    let card = container(
        row![
            icon_box,
            column![
                text(truncate(&inst.name, 22)).size(13).color(p.text),
                row![
                    container(text(tag_txt).size(10).color(tag_col))
                        .padding([1, 6])
                        .style(move |_| container::Style {
                            background: Some(Background::Color(tag_bg)),
                            border: Border {
                                radius: 4.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                    text(version_label)
                        .size(11)
                        .color(if running { p.accent_text } else { p.text_muted }),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            ]
            .spacing(4)
            .width(Length::Fill),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .padding([12, 14])
    .width(Length::Fill)
    .style(theme::card_style(p, selected));

    mouse_area(card)
        .on_press(Message::SelectInstance(inst.id.clone()))
        .on_right_press(Message::OpenContextMenu(inst.id.clone()))
        .into()
}

fn view_right_dock(app: &App, p: Palette) -> Element<'_, Message> {
    let grip = container(ui_icon(ui_icons::UI_GRIP, 16.0, p.text_muted))
        .width(Length::Fill)
        .center_x(Length::Fill);

    let content: Element<'_, Message> = if let Some(inst) = app.selected_instance() {
        let dock_btn = |icon_bytes: &'static [u8], label: &'static str, msg: Message| {
            button(
                row![
                    ui_icon(icon_bytes, 14.0, p.text_soft),
                    text(label).size(12).color(p.text_soft),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .on_press(msg)
            .width(Length::Fill)
            .padding([7, 10])
            .style(theme::dock_action_btn(p))
        };

        let mini_icon = container(app.icons.render_icon(&inst.icon_key, 22.0))
            .width(32)
            .height(32)
            .center_x(32)
            .center_y(32)
            .style(move |_| container::Style {
                background: Some(Background::Color(p.surface_hover)),
                border: Border {
                    color: p.border,
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..Default::default()
            });

        let mini_card = container(
            row![
                mini_icon,
                column![
                    text(truncate(&inst.name, 18)).size(12).color(p.text),
                    text(format!(
                        "{} · {}",
                        if inst.edition == "bedrock" {
                            "BEDROCK"
                        } else {
                            "JAVA"
                        },
                        truncate(&inst.game_version, 14)
                    ))
                    .size(10)
                    .color(p.accent_text),
                ]
                .spacing(1),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .padding(8)
        .width(Length::Fill)
        .style(theme::card_style(p, false));

        column![
            grip,
            mini_card,
            text(app.tr("INSTANCE ACTIONS", "THAO TÁC BẢN CHƠI"))
                .size(10)
                .color(p.text_muted),
            dock_btn(
                ui_icons::UI_EDIT,
                app.tr("Edit", "Chỉnh sửa"),
                Message::OpenEditInstance(inst.id.clone()),
            ),
            dock_btn(
                ui_icons::UI_TAG,
                app.tr("Change Group", "Đổi nhóm"),
                Message::PromptChangeGroup(inst.id.clone()),
            ),
            dock_btn(
                ui_icons::UI_FOLDER,
                app.tr("Folder", "Thư mục"),
                Message::OpenInstanceFolder(inst.id.clone()),
            ),
            dock_btn(
                ui_icons::UI_EXPORT,
                app.tr("Export", "Xuất ZIP"),
                Message::ExportInstance(inst.id.clone()),
            ),
            dock_btn(
                ui_icons::UI_COPY,
                app.tr("Copy", "Sao chép"),
                Message::CopyInstance(inst.id.clone()),
            ),
            button(
                row![
                    ui_icon(ui_icons::UI_DELETE, 14.0, p.danger),
                    text(app.tr("Delete", "Xoá")).size(12),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .on_press(Message::PromptDeleteInstance(inst.id.clone()))
            .width(Length::Fill)
            .padding([7, 10])
            .style(theme::danger_btn(p)),
            dock_btn(
                ui_icons::UI_SHORTCUT,
                app.tr("Create Shortcut", "Tạo lối tắt"),
                Message::CreateShortcut(inst.id.clone()),
            ),
            Space::with_height(Length::Fill),
            row![
                text(app.tr("Playtime", "Thời gian chơi"))
                    .size(11)
                    .color(p.text_muted)
                    .width(Length::Fill),
                text(fmt_playtime(inst.total_playtime_secs))
                    .size(11)
                    .color(p.text),
            ],
        ]
        .spacing(6)
        .height(Length::Fill)
        .into()
    } else {
        column![
            grip,
            container(
                text(app.tr("Select an instance", "Chọn 1 bản chơi"))
                    .size(12)
                    .color(p.text_muted),
            )
            .padding(12)
            .width(Length::Fill)
            .style(theme::card_style(p, false)),
            Space::with_height(Length::Fill),
            text(format!(
                "{}: {}",
                app.tr("Total", "Tổng"),
                fmt_playtime(app.stats.total_secs)
            ))
            .size(11)
            .color(p.text_muted),
        ]
        .spacing(8)
        .height(Length::Fill)
        .into()
    };

    container(content)
        .padding(10)
        .width(228)
        .height(Length::Fill)
        .style(theme::dock_style(p))
        .into()
}

fn render_remote_icon<'a>(
    app: &'a App,
    url_opt: Option<&str>,
    fallback_source: &'static str,
    size: f32,
) -> Element<'a, Message> {
    if let Some(url) = url_opt
        && let Some(handle) = app.remote_icons.get(url)
    {
        return container(
            image(handle.clone())
                .width(size)
                .height(size)
                .content_fit(ContentFit::Contain),
        )
        .width(size)
        .height(size)
        .center_x(size)
        .center_y(size)
        .into();
    }
    container(app.icons.render_source(fallback_source, size * 0.78))
        .width(size)
        .height(size)
        .center_x(size)
        .center_y(size)
        .into()
}

fn view_create(app: &App, p: Palette) -> Element<'_, Message> {
    let sources: &[(CreateSource, &'static str, &'static str)] = &[
        (CreateSource::Custom, "custom", app.tr("Custom", "Tuỳ chỉnh")),
        (CreateSource::Bedrock, "bedrock", "Minecraft Bedrock"),
        (CreateSource::Import, "import", app.tr("Import", "Nhập file")),
        (CreateSource::ATLauncher, "atlauncher", "ATLauncher"),
        (CreateSource::CurseForge, "curseforge", "CurseForge"),
        (CreateSource::Ftb, "ftb", "FTB"),
        (CreateSource::Modrinth, "modrinth", "Modrinth"),
        (CreateSource::Technic, "technic", "Technic"),
    ];

    let mut side_col = column![].spacing(4).width(180);
    for &(src, icon_key, label) in sources {
        let active = app.create_source == src;
        side_col = side_col.push(
            button(
                row![
                    app.icons.render_source(icon_key, 18.0),
                    text(label).size(13),
                ]
                .spacing(9)
                .align_y(Alignment::Center),
            )
            .on_press(Message::CreateSourceChanged(src))
            .width(Length::Fill)
            .padding([8, 12])
            .style(theme::nav_btn(p, active)),
        );
    }

    let create_icon_el: Element<'_, Message> = if let Some(url) = app.selected_pack_icon_url() {
        let fb = if app.create_source == CreateSource::Modrinth {
            "modrinth"
        } else {
            "curseforge"
        };
        render_remote_icon(app, Some(url), fb, 48.0)
    } else {
        app.icons.render_icon(&app.create_icon_key, 48.0)
    };

    let top_header = container(
        row![
            button(create_icon_el)
                .on_press(Message::OpenIconPicker {
                    target_create: true,
                })
                .width(64)
                .height(64)
                .padding(4)
                .style(theme::dock_action_btn(p)),
            column![
                row![
                    text(app.tr("Name:", "Tên:")).size(12).color(p.text_muted).width(64),
                    text_input(
                        if app.create_version.is_empty() {
                            "My Instance"
                        } else {
                            &app.create_version
                        },
                        &app.create_name,
                    )
                    .on_input(Message::CreateNameChanged)
                    .size(13)
                    .padding([6, 10])
                    .width(Length::Fill)
                    .style(theme::input_style(p)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                row![
                    text(app.tr("Group:", "Nhóm:")).size(12).color(p.text_muted).width(64),
                    text_input(app.tr("No group", "Chưa phân nhóm"), &app.create_group)
                        .on_input(Message::CreateGroupChanged)
                        .size(13)
                        .padding([6, 10])
                        .width(Length::Fill)
                        .style(theme::input_style(p)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                row![
                    text(app.tr("Location:", "Vị trí:")).size(12).color(p.text_muted).width(64),
                    text("Default (instances)").size(12).color(p.text_soft),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(6)
            .width(Length::Fill),
        ]
        .spacing(14)
        .align_y(Alignment::Center),
    )
    .padding([12, 16])
    .width(Length::Fill)
    .style(theme::header_style(p));

    let body: Element<'_, Message> = match app.create_source {
        CreateSource::Custom => view_create_custom(app, p),
        CreateSource::Bedrock => view_create_bedrock(app, p),
        CreateSource::Modrinth | CreateSource::CurseForge => view_create_modpacks(app, p),
        CreateSource::ATLauncher | CreateSource::Ftb | CreateSource::Technic => {
            view_create_external(app, p)
        }
        CreateSource::Import => view_create_import(app, p),
    };

    let ok_msg: Option<Message> = if app.creating {
        None
    } else {
        match app.create_source {
            CreateSource::Custom => Some(Message::CreateJavaInstance),
            CreateSource::Modrinth if app.pack_selected_mr_id.is_some() => {
                Some(Message::InstallSelectedModpack)
            }
            CreateSource::CurseForge if app.pack_selected_cf_id.is_some() => {
                Some(Message::InstallSelectedModpack)
            }
            _ => None,
        }
    };

    let footer = container(
        row![
            Space::with_width(Length::Fill),
            button(
                text(if app.creating {
                    app.tr("Creating...", "Đang tạo...")
                } else {
                    "OK"
                })
                .size(13)
                .color(Color::WHITE),
            )
            .on_press_maybe(ok_msg)
            .padding([7, 22])
            .style(theme::primary_btn(p)),
            button(text(app.tr("Cancel", "Huỷ")).size(13))
                .on_press(Message::NavTo(NavTab::Instances))
                .padding([7, 16])
                .style(theme::dock_action_btn(p)),
            button(text(app.tr("Help", "Trợ giúp")).size(13))
                .on_press(Message::SettingsTabChanged(SettingsTab::About))
                .padding([7, 16])
                .style(theme::dock_action_btn(p)),
        ]
        .spacing(8),
    )
    .padding([10, 16])
    .width(Length::Fill)
    .style(theme::header_style(p));

    column![
        top_header,
        row![
            container(side_col)
                .padding(10)
                .height(Length::Fill)
                .style(theme::rail_style(p)),
            container(body)
                .padding(16)
                .width(Length::Fill)
                .height(Length::Fill),
        ]
        .height(Length::Fill),
        footer,
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Exact PrismFork 1.0.2 Custom tab layout (MC version table + filters, Loader table + radios).
fn view_create_custom(app: &App, p: Palette) -> Element<'_, Message> {
    let vq = app.create_version_search.trim().to_ascii_lowercase();
    let latest_release = app
        .mojang_versions
        .iter()
        .find(|v| v.version_type == "release")
        .map(|v| v.id.as_str());

    let mut ver_rows = column![].spacing(2);
    for v in &app.mojang_versions {
        let keep_type = match v.version_type.as_str() {
            "release" => app.create_releases,
            "snapshot" => app.create_snapshots,
            "old_beta" => app.create_betas,
            "old_alpha" => app.create_alphas,
            _ => app.create_snapshots,
        };
        if !keep_type {
            continue;
        }
        if !vq.is_empty() && !v.id.to_ascii_lowercase().contains(&vq) {
            continue;
        }
        let selected = app.create_version == v.id;
        let date_short = v.release_time.split('T').next().unwrap_or(&v.release_time);
        let label: Element<'_, Message> = if latest_release == Some(v.id.as_str()) {
            row![
                ui_icon(ui_icons::UI_STAR, 11.0, p.accent_text),
                text(v.id.clone()).size(12),
            ]
            .spacing(5)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into()
        } else {
            text(v.id.clone()).size(12).width(Length::Fill).into()
        };
        ver_rows = ver_rows.push(
            button(
                row![
                    label,
                    text(date_short.to_string()).size(12).width(120).color(p.text_muted),
                    text(v.version_type.clone()).size(12).width(86).color(p.text_muted),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .on_press(Message::CreateVersionChanged(v.id.clone()))
            .width(Length::Fill)
            .padding([6, 10])
            .style(theme::nav_btn(p, selected)),
        );
    }

    let ver_table_head = container(
        row![
            text(app.tr("Version", "Phiên bản")).size(12).width(Length::Fill).color(p.text_muted),
            text(app.tr("Released", "Ngày ra mắt")).size(12).width(120).color(p.text_muted),
            text(app.tr("Type", "Loại")).size(12).width(86).color(p.text_muted),
        ]
        .spacing(8),
    )
    .padding([6, 10])
    .width(Length::Fill)
    .style(theme::header_style(p));

    let ver_filters = column![
        text(app.tr("Filter", "Bộ lọc")).size(12).color(p.text_muted),
        checkbox("Releases", app.create_releases)
            .on_toggle(Message::CreateReleasesToggled)
            .text_size(12),
        checkbox("Snapshots", app.create_snapshots)
            .on_toggle(Message::CreateSnapshotsToggled)
            .text_size(12),
        checkbox("Betas", app.create_betas)
            .on_toggle(Message::CreateBetasToggled)
            .text_size(12),
        checkbox("Alphas", app.create_alphas)
            .on_toggle(Message::CreateAlphasToggled)
            .text_size(12),
    ]
    .spacing(8)
    .width(120);

    let mc_section = column![
        row![
            container(
                column![
                    ver_table_head,
                    scrollable(ver_rows).height(Length::Fill),
                ]
                .height(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::panel_style(p)),
            ver_filters,
        ]
        .spacing(12)
        .height(Length::Fill),
        row![
            text_input(app.tr("Search versions...", "Tìm phiên bản..."), &app.create_version_search)
                .on_input(Message::CreateVersionSearchChanged)
                .size(12)
                .padding([6, 10])
                .width(Length::Fill)
                .style(theme::input_style(p)),
            button(text(app.tr("Refresh", "Làm mới")).size(12))
                .on_press(Message::RefreshMojangVersions)
                .padding([6, 14])
                .style(theme::dock_action_btn(p)),
        ]
        .spacing(8),
    ]
    .spacing(8)
    .height(Length::FillPortion(3));

    // Bottom section: Mod Loader Versions table + Loader selector list
    let lq = app.create_loader_search.trim().to_ascii_lowercase();
    let loader_table: Element<'_, Message> = if app.create_loader == "vanilla" {
        container(
            container(
                text(app.tr("No mod loader is selected.", "Chưa chọn Mod Loader."))
                    .size(16)
                    .color(p.text),
            )
            .padding([10, 18])
            .style(theme::card_style(p, false)),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(theme::panel_style(p))
        .into()
    } else if app.loader_versions.is_empty() {
        container(
            text(app.tr(
                "No loader versions available yet (select Fabric/Quilt/Forge/NeoForge or click Refresh).",
                "Chưa có phiên bản loader (chọn Fabric/Quilt/Forge/NeoForge hoặc nhấn Làm mới)."
            ))
            .size(13)
            .color(p.text_muted),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(theme::panel_style(p))
        .into()
    } else {
        let mut lrows = column![].spacing(2);
        for lv in &app.loader_versions {
            if !lq.is_empty() && !lv.version.to_ascii_lowercase().contains(&lq) {
                continue;
            }
            let sel = app.create_loader_version == lv.version;
            lrows = lrows.push(
                button(
                    row![
                        text(lv.version.clone()).size(12).width(Length::Fill),
                        text(if lv.stable { "Stable" } else { "Beta" })
                            .size(12)
                            .color(if lv.stable { p.accent_text } else { p.text_muted }),
                    ]
                    .spacing(8),
                )
                .on_press(Message::CreateLoaderVersionChanged(lv.version.clone()))
                .width(Length::Fill)
                .padding([6, 10])
                .style(theme::nav_btn(p, sel)),
            );
        }
        container(scrollable(lrows).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::panel_style(p))
            .into()
    };

    let loader_options = [
        ("vanilla", "None"),
        ("neoforge", "NeoForge"),
        ("forge", "Forge"),
        ("fabric", "Fabric"),
        ("quilt", "Quilt"),
        ("liteloader", "LiteLoader"),
    ];
    let mut loader_col = column![text("Mod Loader").size(12).color(p.text_muted)].spacing(4).width(120);
    for (id, label) in loader_options {
        let active = app.create_loader == id;
        loader_col = loader_col.push(
            button(text(label).size(12))
                .on_press(Message::CreateLoaderChanged(id.to_string()))
                .width(Length::Fill)
                .padding([5, 10])
                .style(theme::nav_btn(p, active)),
        );
    }

    let loader_section = column![
        row![loader_table, loader_col]
            .spacing(12)
            .height(Length::Fill),
        row![
            text_input(app.tr("Search loader...", "Tìm loader..."), &app.create_loader_search)
                .on_input(Message::CreateLoaderSearchChanged)
                .size(12)
                .padding([6, 10])
                .width(Length::Fill)
                .style(theme::input_style(p)),
            button(text(app.tr("Refresh", "Làm mới")).size(12))
                .on_press(Message::RefreshLoaderVersions)
                .padding([6, 14])
                .style(theme::dock_action_btn(p)),
        ]
        .spacing(8),
    ]
    .spacing(8)
    .height(Length::FillPortion(2));

    column![
        text(app.tr("Custom", "Tuỳ chỉnh")).size(16).color(p.text),
        mc_section,
        loader_section,
    ]
    .spacing(10)
    .height(Length::Fill)
    .into()
}

fn view_create_external(app: &App, p: Palette) -> Element<'_, Message> {
    let fallback = match app.create_source {
        CreateSource::ATLauncher => "atlauncher",
        CreateSource::Ftb => "ftb",
        _ => "technic",
    };
    let search_bar = row![
        text_input(
            app.tr("Search modpacks...", "Tìm modpack..."),
            &app.pack_query,
        )
        .on_input(Message::PackQueryChanged)
        .on_submit(Message::PackSearchSubmit)
        .size(13)
        .padding([7, 12])
        .width(Length::Fill)
        .style(theme::input_style(p)),
        button(text(app.tr("Search", "Tìm")).size(13).color(Color::WHITE))
            .on_press(Message::PackSearchSubmit)
            .padding([7, 16])
            .style(theme::primary_btn(p)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let mut list = column![].spacing(8);
    if app.pack_loading {
        list = list.push(text(app.tr("Searching...", "Đang tìm...")).size(13).color(p.accent_text));
    } else if app.ext_pack_hits.is_empty() {
        list = list.push(
            text(app.tr("No modpacks found. Try another search.", "Không tìm thấy modpack phù hợp."))
                .size(13)
                .color(p.text_muted),
        );
    } else {
        for hit in &app.ext_pack_hits {
            list = list.push(
                container(
                    row![
                        app.icons.render_source(fallback, 36.0),
                        column![
                            text(hit.name.clone()).size(14).color(p.text),
                            text(truncate(&hit.description, 120)).size(12).color(p.text_muted),
                        ]
                        .spacing(3)
                        .width(Length::Fill),
                        button(text(app.tr("Install", "Cài đặt")).size(12).color(Color::WHITE))
                            .on_press_maybe((!app.creating).then_some(Message::InstallExternalPack {
                                source: app.create_source,
                                pack_id: hit.id.clone(),
                                name: hit.name.clone(),
                            }))
                            .padding([7, 12])
                            .style(theme::primary_btn(p)),
                        button(text(app.tr("Open Page", "Mở trang")).size(12))
                            .on_press_maybe(hit.url.clone().map(Message::OpenExternalUrl))
                            .padding([7, 12])
                            .style(theme::dock_action_btn(p)),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .padding(10)
                .width(Length::Fill)
                .style(theme::card_style(p, false)),
            );
        }
    }

    column![search_bar, scrollable(list).height(Length::Fill)]
        .spacing(12)
        .height(Length::Fill)
        .into()
}

fn view_create_bedrock(app: &App, p: Palette) -> Element<'_, Message> {
    let channels = vec![
        "All".to_string(),
        "Release".to_string(),
        "Preview".to_string(),
    ];
    let statuses = vec![
        "All".to_string(),
        "Installed".to_string(),
        "Downloadable".to_string(),
    ];

    let toolbar = row![
        pick_list(
            channels,
            Some(app.bedrock_channel.clone()),
            Message::BedrockChannelChanged,
        )
        .text_size(13)
        .padding([7, 12])
        .style(theme::pick_style(p)),
        pick_list(
            statuses,
            Some(app.bedrock_status.clone()),
            Message::BedrockStatusChanged,
        )
        .text_size(13)
        .padding([7, 12])
        .style(theme::pick_style(p)),
        text_input(
            app.tr("Filter Bedrock version...", "Lọc phiên bản Bedrock..."),
            &app.bedrock_search,
        )
        .on_input(Message::BedrockSearchChanged)
        .size(13)
        .padding([7, 12])
        .width(Length::Fill)
        .style(theme::input_style(p)),
        button(
            text(if app.bedrock_loading {
                app.tr("Loading...", "Đang tải...")
            } else {
                app.tr("Refresh", "Làm mới")
            })
            .size(13),
        )
        .on_press(Message::RefreshBedrockCatalog(true))
        .padding([7, 14])
        .style(theme::ghost_btn(p, false)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let q = app.bedrock_search.trim().to_ascii_lowercase();
    let mut rows = column![].spacing(8);
    let mut shown = 0usize;
    for (idx, entry) in app.bedrock_versions.iter().enumerate() {
        if app.bedrock_channel != "All" && !entry.channel.eq_ignore_ascii_case(&app.bedrock_channel) {
            continue;
        }
        if app.bedrock_status == "Installed" && !entry.is_installed {
            continue;
        }
        if app.bedrock_status == "Downloadable" && entry.is_installed {
            continue;
        }
        if !q.is_empty() && !entry.version.to_ascii_lowercase().contains(&q) {
            continue;
        }
        shown += 1;
        if shown > 80 {
            break;
        }
        let kind = if entry.is_installed {
            app.tr("Installed", "Đã cài")
        } else if entry.is_gdk {
            "GDK"
        } else {
            "UWP"
        };
        let label = if entry.is_installed {
            app.tr("Create Instance", "Tạo bản chơi")
        } else {
            app.tr("Install & Create", "Cài & Tạo")
        };
        let card = container(
            row![
                app.icons.render_icon("bedrock", 34.0),
                column![
                    text(format!("Minecraft Bedrock {}", entry.version))
                        .size(14)
                        .color(p.text),
                    text(format!("{} · {}", entry.channel, kind))
                        .size(12)
                        .color(p.text_muted),
                ]
                .spacing(2)
                .width(Length::Fill),
                button(text(label).size(13).color(Color::WHITE))
                    .on_press_maybe((!app.creating).then_some(Message::CreateBedrockInstance(idx)))
                    .padding([7, 14])
                    .style(theme::primary_btn(p)),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .padding(12)
        .width(Length::Fill)
        .style(theme::card_style(p, false));
        rows = rows.push(card);
    }

    if shown == 0 {
        rows = rows.push(
            text(if app.bedrock_loading {
                app.tr("Loading Bedrock catalog...", "Đang tải danh sách Bedrock...")
            } else {
                app.tr("No Bedrock versions match filters.", "Không có phiên bản phù hợp.")
            })
            .size(14)
            .color(p.text_muted),
        );
    }

    column![toolbar, scrollable(rows).height(Length::Fill)]
        .spacing(12)
        .height(Length::Fill)
        .into()
}

fn clean_pack_body(raw: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("![") || trimmed.starts_with("[![") {
            continue;
        }
        let mut clean_line = String::new();
        for ch in trimmed.chars() {
            match ch {
                '<' => in_tag = true,
                '>' => in_tag = false,
                _ if !in_tag => clean_line.push(ch),
                _ => {}
            }
        }
        let clean_line = clean_line.trim().trim_start_matches('#').trim();
        if !clean_line.is_empty() {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(clean_line);
            if out.chars().count() >= 520 {
                break;
            }
        }
    }
    truncate(&out, 520)
}

fn view_create_modpacks(app: &App, p: Palette) -> Element<'_, Message> {
    let is_mr = app.create_source == CreateSource::Modrinth;
    let source_title = if is_mr { "Modrinth" } else { "CurseForge" };
    let active_filters = app.pack_active_filter_count();
    let filter_label = if active_filters > 0 {
        format!(
            "{} ({active_filters})",
            app.tr("Filter options", "Bộ lọc")
        )
    } else {
        app.tr("Filter options", "Bộ lọc").to_string()
    };

    let search_bar = row![
        button(text(filter_label).size(12))
            .on_press(Message::PackToggleFilters)
            .padding([7, 12])
            .style(theme::ghost_btn(p, app.pack_show_filters || active_filters > 0)),
        text_input(
            app.tr("Search and filter...", "Tìm và lọc modpack..."),
            &app.pack_query,
        )
        .on_input(Message::PackQueryChanged)
        .on_submit(Message::PackSearchSubmit)
        .size(13)
        .padding([7, 12])
        .width(Length::Fill)
        .style(theme::input_style(p)),
        button(text(app.tr("Search", "Tìm")).size(12).color(Color::WHITE))
            .on_press(Message::PackSearchSubmit)
            .padding([7, 14])
            .style(theme::primary_btn(p)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut top_col = column![
        text(source_title).size(16).color(p.text),
        search_bar,
    ]
    .spacing(8);

    if app.pack_show_filters {
        let loaders = vec![
            "All".to_string(),
            "fabric".to_string(),
            "forge".to_string(),
            "neoforge".to_string(),
            "quilt".to_string(),
        ];
        let mut versions = vec!["All".to_string()];
        for v in app
            .mojang_versions
            .iter()
            .filter(|v| v.version_type == "release")
            .take(40)
        {
            versions.push(v.id.clone());
        }
        if app.pack_filter_version != "All" && !versions.contains(&app.pack_filter_version) {
            versions.push(app.pack_filter_version.clone());
        }
        let mut categories = vec!["All".to_string()];
        if is_mr {
            for c in &app.pack_mr_cats {
                categories.push(c.name.clone());
            }
        } else {
            for c in &app.pack_cf_cats {
                categories.push(format!("{} ({})", c.name, c.id));
            }
        }
        if app.pack_filter_category != "All" && !categories.contains(&app.pack_filter_category) {
            categories.push(app.pack_filter_category.clone());
        }

        let filter_panel = container(
            row![
                text(app.tr("MC Version:", "Phiên bản MC:")).size(12).color(p.text_muted),
                pick_list(
                    versions,
                    Some(app.pack_filter_version.clone()),
                    Message::PackFilterVersionChanged,
                )
                .text_size(12)
                .padding([5, 10])
                .style(theme::pick_style(p)),
                text(app.tr("Loader:", "Loader:")).size(12).color(p.text_muted),
                pick_list(
                    loaders,
                    Some(app.pack_filter_loader.clone()),
                    Message::PackFilterLoaderChanged,
                )
                .text_size(12)
                .padding([5, 10])
                .style(theme::pick_style(p)),
                text(app.tr("Category:", "Thể loại:")).size(12).color(p.text_muted),
                pick_list(
                    categories,
                    Some(app.pack_filter_category.clone()),
                    Message::PackFilterCategoryChanged,
                )
                .text_size(12)
                .padding([5, 10])
                .style(theme::pick_style(p)),
                Space::with_width(Length::Fill),
                button(text(app.tr("Reset", "Đặt lại")).size(12))
                    .on_press(Message::PackResetFilters)
                    .padding([5, 10])
                    .style(theme::dock_action_btn(p)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .width(Length::Fill)
        .style(theme::panel_style(p));

        top_col = top_col.push(filter_panel);
    }

    // Left column: selectable modpack list + bottom Sort dropdown
    let mut left_list = column![].spacing(4);
    if is_mr {
        for hit in &app.pack_mr_hits {
            let selected = app.pack_selected_mr_id.as_deref() == Some(hit.project_id.as_str());
            let card = container(
                row![
                    render_remote_icon(app, hit.icon_url.as_deref(), "modrinth", 38.0),
                    column![
                        text(hit.title.clone())
                            .size(13)
                            .color(if selected { Color::WHITE } else { p.text }),
                        text(truncate(&hit.description, 88))
                            .size(11)
                            .color(if selected {
                                Color { a: 0.9, ..Color::WHITE }
                            } else {
                                p.text_muted
                            }),
                        text(format!(
                            "{} downloads · {}",
                            fmt_downloads(hit.downloads),
                            hit.author.as_deref().unwrap_or("Unknown")
                        ))
                        .size(11)
                        .color(if selected {
                            Color { a: 0.82, ..Color::WHITE }
                        } else {
                            p.text_muted
                        }),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding([8, 10])
            .width(Length::Fill)
            .style(move |_| {
                if selected {
                    container::Style {
                        background: Some(Background::Color(p.accent)),
                        border: Border {
                            color: p.accent_text,
                            width: 1.0,
                            radius: 8.0.into(),
                        },
                        ..Default::default()
                    }
                } else {
                    container::Style {
                        background: Some(Background::Color(p.surface)),
                        border: Border {
                            color: p.border,
                            width: 1.0,
                            radius: 8.0.into(),
                        },
                        ..Default::default()
                    }
                }
            });
            left_list = left_list.push(
                mouse_area(card).on_press(Message::SelectMrModpack(hit.project_id.clone())),
            );
        }
    } else if !app.cf_key_configured {
        left_list = left_list.push(
            container(
                column![
                    text(app.tr(
                        "CurseForge API key is not configured yet. Add it in Settings -> Services.",
                        "Chưa có CurseForge API key. Hãy thêm tại Cài đặt -> Dịch vụ."
                    ))
                    .size(13)
                    .color(p.warning),
                    button(text(app.tr("Open Settings -> Services", "Mở Cài đặt -> Dịch vụ")).size(12))
                        .on_press(Message::SettingsTabChanged(SettingsTab::Services))
                        .padding([7, 12])
                        .style(theme::ghost_btn(p, false)),
                ]
                .spacing(8),
            )
            .padding(12),
        );
    } else {
        for hit in &app.pack_cf_hits {
            let selected = app.pack_selected_cf_id == Some(hit.id);
            let card = container(
                row![
                    render_remote_icon(app, hit.logo_url.as_deref(), "curseforge", 38.0),
                    column![
                        text(hit.name.clone())
                            .size(13)
                            .color(if selected { Color::WHITE } else { p.text }),
                        text(truncate(&hit.summary, 88))
                            .size(11)
                            .color(if selected {
                                Color { a: 0.9, ..Color::WHITE }
                            } else {
                                p.text_muted
                            }),
                        text(format!(
                            "{} downloads · {}",
                            fmt_downloads(hit.download_count),
                            hit.author.as_deref().unwrap_or("Unknown")
                        ))
                        .size(11)
                        .color(if selected {
                            Color { a: 0.82, ..Color::WHITE }
                        } else {
                            p.text_muted
                        }),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding([8, 10])
            .width(Length::Fill)
            .style(move |_| {
                if selected {
                    container::Style {
                        background: Some(Background::Color(p.accent)),
                        border: Border {
                            color: p.accent_text,
                            width: 1.0,
                            radius: 8.0.into(),
                        },
                        ..Default::default()
                    }
                } else {
                    container::Style {
                        background: Some(Background::Color(p.surface)),
                        border: Border {
                            color: p.border,
                            width: 1.0,
                            radius: 8.0.into(),
                        },
                        ..Default::default()
                    }
                }
            });
            left_list =
                left_list.push(mouse_area(card).on_press(Message::SelectCfModpack(hit.id)));
        }
    }

    if app.pack_loading {
        left_list = left_list.push(
            text(app.tr("Loading more results...", "Đang tải thêm kết quả..."))
                .size(12)
                .color(p.accent_text),
        );
    }

    let sort_widget: Element<'_, Message> = if is_mr {
        pick_list(
            ModrinthSortOption::ALL,
            Some(app.pack_mr_sort),
            Message::PackSortMrChanged,
        )
        .text_size(12)
        .padding([6, 12])
        .width(210)
        .style(theme::pick_style(p))
        .into()
    } else {
        pick_list(
            CurseForgeSortOption::ALL,
            Some(app.pack_cf_sort),
            Message::PackSortCfChanged,
        )
        .text_size(12)
        .padding([6, 12])
        .width(210)
        .style(theme::pick_style(p))
        .into()
    };

    let left_pane = column![
        container(
            scrollable(left_list)
                .on_scroll(Message::PackScrolled)
                .height(Length::Fill),
        )
        .padding(6)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::panel_style(p)),
        row![
            text(app.tr("Sort:", "Sắp xếp:")).size(12).color(p.text_muted),
            sort_widget,
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(8)
    .width(Length::FillPortion(5))
    .height(Length::Fill);

    // Right column: details + Release/Beta/Alpha filter + clickable versions list
    let type_badge = |kind: &str| -> Element<'_, Message> {
        let (lbl, bg, fg) = match kind {
            "beta" => ("BETA", p.info_soft, p.warning),
            "alpha" => ("ALPHA", p.danger_soft, p.danger),
            _ => ("RELEASE", p.accent_soft, p.accent_text),
        };
        container(text(lbl).size(10).color(fg))
            .padding([2, 6])
            .style(theme::badge_style(bg, fg, fg))
            .into()
    };

    let mut version_selected_label = app.tr("None", "Chưa chọn").to_string();
    let right_pane: Element<'_, Message> = if is_mr {
        if let Some(pid) = app.pack_selected_mr_id.as_deref()
            && let Some(hit) = app.pack_mr_hits.iter().find(|h| h.project_id == pid)
        {
            let mut links = row![
                button(text(app.tr("Modrinth Page", "Trang Modrinth")).size(11))
                    .on_press(Message::OpenExternalUrl(format!(
                        "https://modrinth.com/modpack/{}",
                        hit.slug
                    )))
                    .padding([4, 9])
                    .style(theme::dock_action_btn(p)),
            ]
            .spacing(6);
            if let Some(d) = &app.pack_selected_details {
                if let Some(u) = d.source_url.as_deref().filter(|s| s.starts_with("https://")) {
                    links = links.push(
                        button(text("Source").size(11))
                            .on_press(Message::OpenExternalUrl(u.to_string()))
                            .padding([4, 9])
                            .style(theme::dock_action_btn(p)),
                    );
                }
                if let Some(u) = d.wiki_url.as_deref().filter(|s| s.starts_with("https://")) {
                    links = links.push(
                        button(text("Wiki").size(11))
                            .on_press(Message::OpenExternalUrl(u.to_string()))
                            .padding([4, 9])
                            .style(theme::dock_action_btn(p)),
                    );
                }
                if let Some(u) = d.issues_url.as_deref().filter(|s| s.starts_with("https://")) {
                    links = links.push(
                        button(text("Issues").size(11))
                            .on_press(Message::OpenExternalUrl(u.to_string()))
                            .padding([4, 9])
                            .style(theme::dock_action_btn(p)),
                    );
                }
            }

            let desc = app
                .pack_selected_details
                .as_ref()
                .map(|d| clean_pack_body(&d.body))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| hit.description.clone());

            let filtered_vers = app.filtered_mr_pack_versions();
            let mut ver_list = column![].spacing(4);
            if app.pack_versions_loading {
                ver_list = ver_list.push(
                    text(app.tr("Loading versions...", "Đang tải phiên bản..."))
                        .size(12)
                        .color(p.accent_text),
                );
            } else if filtered_vers.is_empty() {
                ver_list = ver_list.push(
                    text(app.tr(
                        "No versions match selected type filter.",
                        "Không có phiên bản khớp bộ lọc Release/Beta/Alpha."
                    ))
                    .size(12)
                    .color(p.text_muted),
                );
            } else {
                for v in filtered_vers {
                    let vtype = v.version_type.to_ascii_lowercase();
                    let selected = app.pack_selected_version_id.as_deref() == Some(v.id.as_str());
                    let mc_ver = v.game_versions.first().map(String::as_str).unwrap_or("-");
                    let loader_txt = v.loaders.join(", ");
                    if selected {
                        version_selected_label =
                            format!("{} for {} - [{}]", v.version_number, mc_ver, vtype);
                    }
                    let vrow = button(
                        row![
                            column![
                                text(truncate(&v.name, 42)).size(12).color(p.text),
                                text(format!(
                                    "{} · MC {} · {}",
                                    v.version_number,
                                    mc_ver,
                                    if loader_txt.is_empty() { "-" } else { &loader_txt }
                                ))
                                .size(11)
                                .color(p.text_muted),
                            ]
                            .spacing(2)
                            .width(Length::Fill),
                            type_badge(&vtype),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::PackSelectVersion(v.id.clone()))
                    .width(Length::Fill)
                    .padding([6, 10])
                    .style(theme::nav_btn(p, selected));
                    ver_list = ver_list.push(vrow);
                }
            }

            let header = row![
                render_remote_icon(app, hit.icon_url.as_deref(), "modrinth", 42.0),
                column![
                    text(hit.title.clone()).size(15).color(p.text),
                    text(format!(
                        "by {} · {} downloads",
                        hit.author.as_deref().unwrap_or("Unknown"),
                        fmt_downloads(hit.downloads)
                    ))
                    .size(11)
                    .color(p.text_muted),
                ]
                .spacing(2)
                .width(Length::Fill),
                button(text(app.tr("Install", "Cài đặt")).size(12).color(Color::WHITE))
                    .on_press_maybe((!app.creating).then_some(Message::InstallSelectedModpack))
                    .padding([7, 14])
                    .style(theme::primary_btn(p)),
            ]
            .spacing(10)
            .align_y(Alignment::Center);

            let type_row = row![
                text(app.tr("Version type:", "Loại phiên bản:")).size(12).color(p.text_muted),
                checkbox("Release", app.pack_type_release)
                    .on_toggle(Message::PackTypeReleaseToggled)
                    .text_size(12),
                checkbox("Beta", app.pack_type_beta)
                    .on_toggle(Message::PackTypeBetaToggled)
                    .text_size(12),
                checkbox("Alpha", app.pack_type_alpha)
                    .on_toggle(Message::PackTypeAlphaToggled)
                    .text_size(12),
            ]
            .spacing(12)
            .align_y(Alignment::Center);

            container(
                column![
                    header,
                    links,
                    scrollable(text(desc).size(12).color(p.text_soft))
                        .height(Length::Fixed(86.0)),
                    container(Space::new(Length::Fill, 1)).style(move |_| container::Style {
                        background: Some(Background::Color(p.rail_border)),
                        ..Default::default()
                    }),
                    type_row,
                    scrollable(ver_list).height(Length::Fill),
                ]
                .spacing(8)
                .height(Length::Fill),
            )
            .padding(12)
            .width(Length::FillPortion(5))
            .height(Length::Fill)
            .style(theme::panel_style(p))
            .into()
        } else {
            container(
                text(app.tr(
                    "Select a Modrinth modpack on the left to view details & versions.",
                    "Chọn modpack Modrinth bên trái để xem mô tả và chọn phiên bản."
                ))
                .size(13)
                .color(p.text_muted),
            )
            .padding(20)
            .width(Length::FillPortion(5))
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(theme::panel_style(p))
            .into()
        }
    } else if let Some(mid) = app.pack_selected_cf_id
        && let Some(hit) = app.pack_cf_hits.iter().find(|h| h.id == mid)
    {
        let mut links = row![].spacing(6);
        if let Some(u) = hit.homepage_url.as_deref().filter(|s| s.starts_with("https://")) {
            links = links.push(
                button(text(app.tr("CurseForge Page", "Trang CurseForge")).size(11))
                    .on_press(Message::OpenExternalUrl(u.to_string()))
                    .padding([4, 9])
                    .style(theme::dock_action_btn(p)),
            );
        }

        let filtered_files = app.filtered_cf_pack_files();
        let mut ver_list = column![].spacing(4);
        if app.pack_versions_loading {
            ver_list = ver_list.push(
                text(app.tr("Loading versions...", "Đang tải phiên bản..."))
                    .size(12)
                    .color(p.accent_text),
            );
        } else if filtered_files.is_empty() {
            ver_list = ver_list.push(
                text(app.tr(
                    "No versions match selected type filter.",
                    "Không có phiên bản khớp bộ lọc Release/Beta/Alpha."
                ))
                .size(12)
                .color(p.text_muted),
            );
        } else {
            for f in filtered_files {
                let kind = match f.release_type {
                    2 => "beta",
                    3 => "alpha",
                    _ => "release",
                };
                let fid_str = f.id.to_string();
                let selected = app.pack_selected_version_id.as_deref() == Some(fid_str.as_str());
                let mc_ver = f
                    .game_versions
                    .iter()
                    .find(|g| g.chars().next().is_some_and(|c| c.is_ascii_digit()))
                    .map(String::as_str)
                    .unwrap_or("-");
                if selected {
                    version_selected_label =
                        format!("{} for {} - [{}]", f.display_name, mc_ver, kind);
                }
                let vrow = button(
                    row![
                        column![
                            text(truncate(&f.display_name, 42)).size(12).color(p.text),
                            text(format!("{} · MC {}", truncate(&f.file_name, 34), mc_ver))
                                .size(11)
                                .color(p.text_muted),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        type_badge(kind),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::PackSelectVersion(fid_str))
                .width(Length::Fill)
                .padding([6, 10])
                .style(theme::nav_btn(p, selected));
                ver_list = ver_list.push(vrow);
            }
        }

        let header = row![
            render_remote_icon(app, hit.logo_url.as_deref(), "curseforge", 42.0),
            column![
                text(hit.name.clone()).size(15).color(p.text),
                text(format!(
                    "by {} · {} downloads",
                    hit.author.as_deref().unwrap_or("Unknown"),
                    fmt_downloads(hit.download_count)
                ))
                .size(11)
                .color(p.text_muted),
            ]
            .spacing(2)
            .width(Length::Fill),
            button(text(app.tr("Install", "Cài đặt")).size(12).color(Color::WHITE))
                .on_press_maybe((!app.creating).then_some(Message::InstallSelectedModpack))
                .padding([7, 14])
                .style(theme::primary_btn(p)),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let type_row = row![
            text(app.tr("Version type:", "Loại phiên bản:")).size(12).color(p.text_muted),
            checkbox("Release", app.pack_type_release)
                .on_toggle(Message::PackTypeReleaseToggled)
                .text_size(12),
            checkbox("Beta", app.pack_type_beta)
                .on_toggle(Message::PackTypeBetaToggled)
                .text_size(12),
            checkbox("Alpha", app.pack_type_alpha)
                .on_toggle(Message::PackTypeAlphaToggled)
                .text_size(12),
        ]
        .spacing(12)
        .align_y(Alignment::Center);

        container(
            column![
                header,
                links,
                scrollable(text(hit.summary.clone()).size(12).color(p.text_soft))
                    .height(Length::Fixed(72.0)),
                container(Space::new(Length::Fill, 1)).style(move |_| container::Style {
                    background: Some(Background::Color(p.rail_border)),
                    ..Default::default()
                }),
                type_row,
                scrollable(ver_list).height(Length::Fill),
            ]
            .spacing(8)
            .height(Length::Fill),
        )
        .padding(12)
        .width(Length::FillPortion(5))
        .height(Length::Fill)
        .style(theme::panel_style(p))
        .into()
    } else {
        container(
            text(app.tr(
                "Select a CurseForge modpack on the left to view details & versions.",
                "Chọn modpack CurseForge bên trái để xem mô tả và chọn phiên bản."
            ))
            .size(13)
            .color(p.text_muted),
        )
        .padding(20)
        .width(Length::FillPortion(5))
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(theme::panel_style(p))
        .into()
    };

    let selected_bar = row![
        Space::with_width(Length::Fill),
        text(format!(
            "{}  {}",
            app.tr("Version selected:", "Phiên bản đã chọn:"),
            version_selected_label
        ))
        .size(12)
        .color(p.text_soft),
    ];

    column![
        top_col,
        row![left_pane, right_pane]
            .spacing(10)
            .height(Length::Fill),
        selected_bar,
    ]
    .spacing(8)
    .height(Length::Fill)
    .into()
}

fn view_create_import(app: &App, p: Palette) -> Element<'_, Message> {
    column![
        text(app.tr(
            "Import a local .mrpack (Modrinth) or .zip modpack.",
            "Nhập gói modpack cục bộ (.mrpack hoặc .zip)."
        ))
        .size(14)
        .color(p.text_muted),
        row![
            text_input(
                app.tr("Path to .mrpack or .zip...", "Đường dẫn tới .mrpack hoặc .zip..."),
                &app.import_path,
            )
            .on_input(Message::ImportPathChanged)
            .size(13)
            .padding([8, 12])
            .width(Length::Fill)
            .style(theme::input_style(p)),
            button(text(app.tr("Browse...", "Chọn file...")).size(13))
                .on_press(Message::BrowseImportFile)
                .padding([8, 14])
                .style(theme::ghost_btn(p, false)),
        ]
        .spacing(10),
        button(text(app.tr("Import Modpack", "Nhập Modpack")).size(14).color(Color::WHITE))
            .on_press_maybe((!app.creating && !app.import_path.trim().is_empty()).then_some(Message::RunImportModpack))
            .padding([10, 20])
            .style(theme::primary_btn(p)),
    ]
    .spacing(14)
    .into()
}

fn view_edit_instance(app: &App, p: Palette) -> Element<'_, Message> {
    let Some(inst) = app.editing_instance() else {
        return Space::new(0, 0).into();
    };
    if inst.edition == "bedrock" {
        return n2_views::view_bedrock_edit_instance(app, p, inst);
    }
    let is_running = app.running_ids.contains(&inst.id);

    let header = container(
        row![
            button(app.icons.render_icon(&app.edit_icon_key, 42.0))
                .on_press(Message::OpenIconPicker {
                    target_create: false,
                })
                .padding(4)
                .style(theme::ghost_btn(p, false)),
            column![
                text(format!("{} — {}", inst.name, app.tr("Edit Instance", "Chỉnh sửa")))
                    .size(18)
                    .color(p.text),
                text(format!(
                    "{} · Minecraft {} · {}",
                    inst.edition.to_ascii_uppercase(),
                    inst.game_version,
                    inst.loader
                ))
                .size(13)
                .color(p.text_muted),
            ]
            .spacing(2)
            .width(Length::Fill),
            button(text(app.tr("Save Changes", "Lưu thay đổi")).size(13).color(Color::WHITE))
                .on_press(Message::SaveEditInstance)
                .padding([8, 16])
                .style(theme::primary_btn(p)),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .padding([12, 18])
    .width(Length::Fill)
    .style(theme::panel_style(p));

    let tabs = [
        (EditTab::Logs, ui_icons::UI_LOG),
        (EditTab::Version, ui_icons::UI_EDIT),
        (EditTab::Mods, ui_icons::UI_MODS),
        (EditTab::ResourcePacks, ui_icons::UI_RESOURCEPACKS),
        (EditTab::ShaderPacks, ui_icons::UI_SHADERPACKS),
        (EditTab::DataPacks, ui_icons::UI_DATAPACKS),
        (EditTab::Notes, ui_icons::UI_NOTES),
        (EditTab::Worlds, ui_icons::UI_WORLDS),
        (EditTab::Servers, ui_icons::UI_SERVER),
        (EditTab::Screenshots, ui_icons::UI_SCREENSHOTS),
        (EditTab::Settings, ui_icons::UI_EDIT),
        (EditTab::OtherLogs, ui_icons::UI_LOG),
    ];
    let mut tab_col = column![].spacing(4).width(185);
    for (t, icon_bytes) in tabs {
        let active = app.edit_tab == t;
        let icon_col = if active { p.accent_text } else { p.text_muted };
        tab_col = tab_col.push(
            button(
                row![
                    ui_icon(icon_bytes, 14.0, icon_col),
                    text(t.label(app.lang_vi)).size(13),
                ]
                .spacing(9)
                .align_y(Alignment::Center),
            )
            .on_press(Message::EditTabChanged(t))
            .width(Length::Fill)
            .padding([8, 12])
            .style(theme::nav_btn(p, active)),
        );
    }

    let center: Element<'_, Message> = match app.edit_tab {
        EditTab::Version => view_edit_version_tab(app, p, inst),
        EditTab::Mods | EditTab::ResourcePacks | EditTab::ShaderPacks | EditTab::DataPacks => {
            let mut list = column![].spacing(6);
            if app.edit_tab == EditTab::Mods && !app.edit_mod_updates.is_empty() {
                for cand in &app.edit_mod_updates {
                    list = list.push(
                        container(
                            row![
                                text(format!("{} -> {}", cand.file_name, cand.version_number))
                                    .size(12)
                                    .color(p.accent_text)
                                    .width(Length::Fill),
                                button(text(app.tr("Update", "Cập nhật")).size(12).color(Color::WHITE))
                                    .on_press(Message::ApplyModUpdate {
                                        old_file_name: cand.file_name.clone(),
                                        version_id: cand.version_id.clone(),
                                    })
                                    .padding([4, 10])
                                    .style(theme::primary_btn(p)),
                            ]
                            .align_y(Alignment::Center),
                        )
                        .padding(8)
                        .width(Length::Fill)
                        .style(theme::badge_style(p.accent_soft, p.accent_border, p.accent_text)),
                    );
                }
            }
            if app.edit_content.is_empty() {
                list = list.push(
                    text(app.tr("No items installed yet.", "Chưa có mục nào được cài."))
                        .size(14)
                        .color(p.text_muted),
                );
            } else {
                let fallback_svg = match app.edit_tab {
                    EditTab::ResourcePacks => ui_icons::UI_RESOURCEPACKS,
                    EditTab::ShaderPacks => ui_icons::UI_SHADERPACKS,
                    EditTab::DataPacks => ui_icons::UI_DATAPACKS,
                    _ => ui_icons::UI_MODS,
                };
                for item in &app.edit_content {
                    let selected = app.edit_selected_file.as_deref() == Some(item.file_name.as_str());
                    let label = item
                        .title
                        .as_deref()
                        .unwrap_or(&item.display_name)
                        .to_string();
                    let status = if item.enabled {
                        app.tr("ON", "BẬT")
                    } else {
                        app.tr("OFF", "TẮT")
                    };
                    let icon_el: Element<'_, Message> =
                        if let Some(handle) = app.edit_content_icons.get(&item.file_name) {
                            image(handle.clone())
                                .width(30)
                                .height(30)
                                .content_fit(ContentFit::Contain)
                                .into()
                        } else {
                            ui_icon(fallback_svg, 20.0, p.text_muted)
                        };
                    let icon_box = container(icon_el)
                        .width(34)
                        .height(34)
                        .center_x(34)
                        .center_y(34)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(p.surface_hover)),
                            border: Border {
                                color: p.border,
                                width: 1.0,
                                radius: 6.0.into(),
                            },
                            ..Default::default()
                        });
                    let mut action_row = row![
                        icon_box,
                        text(status)
                            .size(12)
                            .color(if item.enabled { p.accent_text } else { p.text_muted }),
                        column![
                            text(label).size(14).color(p.text),
                            text(format!(
                                "{}{} · {}",
                                item.file_name,
                                if item.locked { " [Locked]" } else { "" },
                                fmt_bytes(item.size_bytes)
                            ))
                            .size(12)
                            .color(p.text_muted),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center);

                    if app.edit_tab == EditTab::Mods {
                        action_row = action_row.push(
                            button(
                                text(if item.locked {
                                    app.tr("Unlock", "Mở khoá")
                                } else {
                                    app.tr("Lock", "Khoá")
                                })
                                .size(12),
                            )
                            .on_press(Message::ToggleModLock {
                                file_name: item.file_name.clone(),
                                locked: !item.locked,
                            })
                            .padding([5, 9])
                            .style(theme::ghost_btn(p, item.locked)),
                        );
                        if let Some(hp) = &item.homepage {
                            action_row = action_row.push(
                                button(text("Web").size(12))
                                    .on_press(Message::OpenModHomepage(hp.clone()))
                                    .padding([5, 9])
                                    .style(theme::ghost_btn(p, false)),
                            );
                        }
                    }

                    action_row = action_row
                        .push(
                            button(
                                text(if item.enabled {
                                    app.tr("Disable", "Tắt")
                                } else {
                                    app.tr("Enable", "Bật")
                                })
                                .size(12),
                            )
                            .on_press(Message::ToggleContentItem(item.file_name.clone()))
                            .padding([5, 10])
                            .style(theme::ghost_btn(p, item.enabled)),
                        )
                        .push(
                            button(text(app.tr("Remove", "Xoá")).size(12))
                                .on_press(Message::DeleteContentItem(item.file_name.clone()))
                                .padding([5, 10])
                                .style(theme::danger_btn(p)),
                        );

                    let row_card = container(action_row)
                        .padding(10)
                        .width(Length::Fill)
                        .style(theme::card_style(p, selected));
                    list = list.push(row_card);
                }
            }
            scrollable(list).height(Length::Fill).into()
        }
        EditTab::Worlds | EditTab::Servers | EditTab::Screenshots | EditTab::OtherLogs => {
            n2_views::view_edit_extra_tabs(app, p, app.edit_tab)
        }
        EditTab::Notes => column![
            text(app.tr("Instance Notes", "Ghi chú bản chơi")).size(15).color(p.text),
            text_editor(&app.edit_notes_content)
                .on_action(Message::EditNotesAction)
                .size(13)
                .height(Length::Fill),
        ]
        .spacing(10)
        .height(Length::Fill)
        .into(),
        EditTab::Settings => column![
            text(app.tr("Instance Name", "Tên bản chơi")).size(13).color(p.text_muted),
            text_input("Name", &app.edit_name)
                .on_input(Message::EditNameChanged)
                .size(14)
                .padding([8, 12])
                .style(theme::input_style(p)),
            text(app.tr("Group", "Nhóm")).size(13).color(p.text_muted),
            text_input("Group", &app.edit_group)
                .on_input(Message::EditGroupChanged)
                .size(14)
                .padding([8, 12])
                .style(theme::input_style(p)),
            text("Memory (MB)").size(13).color(p.text_muted),
            text_input("2048", &app.edit_memory)
                .on_input(Message::EditMemoryChanged)
                .size(14)
                .padding([8, 12])
                .width(180)
                .style(theme::input_style(p)),
            text(app.tr("Java Executable Override (optional)", "Đường dẫn Java tuỳ chọn"))
                .size(13)
                .color(p.text_muted),
            text_input("Auto", &app.edit_java_path)
                .on_input(Message::EditJavaPathChanged)
                .size(13)
                .padding([8, 12])
                .style(theme::input_style(p)),
        ]
        .spacing(8)
        .into(),
        EditTab::Logs => column![
            row![
                text(app.tr("Latest Game Log", "Nhật ký gần nhất"))
                    .size(15)
                    .color(p.text)
                    .width(Length::Fill),
                button(text(app.tr("Refresh Log", "Làm mới log")).size(13))
                    .on_press(Message::LoadEditLog)
                    .padding([6, 12])
                    .style(theme::ghost_btn(p, false)),
            ]
            .align_y(Alignment::Center),
            scrollable(
                container(text(app.edit_log_text.clone()).size(12).color(p.text_soft))
                    .padding(12)
                    .width(Length::Fill)
                    .style(theme::card_style(p, false)),
            )
            .height(Length::Fill),
        ]
        .spacing(10)
        .height(Length::Fill)
        .into(),
    };

    let right_col: Element<'_, Message> = if app.edit_tab.content_category().is_some() {
        let mut rcol = column![
            button(text(app.tr("Download Mods", "Tải Mods / Pack")).size(13).color(Color::WHITE))
                .on_press(Message::OpenDownloadMods)
                .width(Length::Fill)
                .padding([9, 12])
                .style(theme::primary_btn(p)),
            button(text(app.tr("Add Local File", "Thêm file local")).size(13))
                .on_press(Message::AddLocalContentFile)
                .width(Length::Fill)
                .padding([8, 12])
                .style(theme::ghost_btn(p, false)),
            button(text(app.tr("Open Folder", "Mở thư mục")).size(13))
                .on_press(Message::OpenEditCategoryFolder)
                .width(Length::Fill)
                .padding([8, 12])
                .style(theme::ghost_btn(p, false)),
        ]
        .spacing(8)
        .width(195);

        if app.edit_tab == EditTab::Mods {
            rcol = rcol
                .push(
                    button(
                        text(if app.edit_checking_updates {
                            app.tr("Checking...", "Đang kiểm tra...")
                        } else {
                            app.tr("Check Updates", "Kiểm tra cập nhật")
                        })
                        .size(13),
                    )
                    .on_press_maybe((!app.edit_checking_updates).then_some(Message::CheckModUpdates))
                    .width(Length::Fill)
                    .padding([8, 12])
                    .style(theme::ghost_btn(p, false)),
                )
                .push(
                    button(text(app.tr("Find Crashing Mod", "Tìm mod gây crash")).size(13))
                        .on_press(Message::OpenModBisect)
                        .width(Length::Fill)
                        .padding([8, 12])
                        .style(theme::ghost_btn(p, false)),
                )
                .push(
                    button(
                        text(if app.cf_identifying {
                            app.tr("Identifying...", "Đang nhận diện...")
                        } else {
                            app.tr("Identify (CF)", "Nhận diện (CF)")
                        })
                        .size(13),
                    )
                    .on_press_maybe((!app.cf_identifying).then_some(Message::IdentifyCfMods))
                    .width(Length::Fill)
                    .padding([8, 12])
                    .style(theme::ghost_btn(p, false)),
                )
                .push(
                    button(text(app.tr("Snapshot Mods", "Lưu bản sao mod")).size(13))
                        .on_press(Message::SnapshotMods)
                        .width(Length::Fill)
                        .padding([8, 12])
                        .style(theme::ghost_btn(p, false)),
                );
            if app.edit_has_rollback {
                rcol = rcol.push(
                    button(text(app.tr("Restore Rollback", "Khôi phục mod cũ")).size(13))
                        .on_press(Message::RestoreModsRollback)
                        .width(Length::Fill)
                        .padding([8, 12])
                        .style(theme::danger_btn(p)),
                );
            }
        }
        rcol.push(Space::with_height(Length::Fill)).into()
    } else {
        Space::new(0, 0).into()
    };

    let footer = container(
        row![
            Space::with_width(Length::Fill),
            {
                let btn: Element<'_, Message> = if is_running {
                    button(text(app.tr("Kill", "Dừng")).size(13))
                        .on_press(Message::KillInstance(inst.id.clone()))
                        .padding([8, 18])
                        .style(theme::danger_btn(p))
                        .into()
                } else {
                    button(text(app.tr("Launch", "Chơi ngay")).size(13).color(Color::WHITE))
                        .on_press(Message::LaunchInstance {
                            id: inst.id.clone(),
                            quick_play_world: None,
                            quick_play_server: None,
                        })
                        .padding([8, 18])
                        .style(theme::primary_btn(p))
                        .into()
                };
                btn
            },
            button(text(app.tr("Close", "Đóng")).size(13))
                .on_press(Message::CloseEditInstance)
                .padding([8, 18])
                .style(theme::ghost_btn(p, false)),
        ]
        .spacing(10),
    )
    .padding([10, 18])
    .width(Length::Fill)
    .style(theme::panel_style(p));

    column![
        header,
        row![
            container(tab_col)
                .padding(10)
                .height(Length::Fill)
                .style(theme::panel_style(p)),
            container(center)
                .padding(16)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(theme::panel_style(p)),
            right_col,
        ]
        .spacing(12)
        .height(Length::Fill),
        footer,
    ]
    .spacing(12)
    .padding(16)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn view_play_hub(app: &App, p: Palette) -> Element<'_, Message> {
    let q = app.play_hub_search.trim().to_ascii_lowercase();
    let bar = row![
        text(app.tr("Play Hub — Jump Back In", "Play Hub — Chơi tiếp ngay"))
            .size(20)
            .color(p.text)
            .width(Length::Fill),
        button(text(format!("Worlds ({})", app.play_hub.worlds.len())).size(13))
            .on_press(Message::PlayHubShowServers(false))
            .padding([7, 14])
            .style(theme::ghost_btn(p, !app.play_hub_servers)),
        button(text(format!("Servers ({})", app.play_hub.servers.len())).size(13))
            .on_press(Message::PlayHubShowServers(true))
            .padding([7, 14])
            .style(theme::ghost_btn(p, app.play_hub_servers)),
        text_input(app.tr("Search...", "Tìm kiếm..."), &app.play_hub_search)
            .on_input(Message::PlayHubSearchChanged)
            .size(13)
            .padding([7, 12])
            .width(200)
            .style(theme::input_style(p)),
        button(text(app.tr("Refresh", "Làm mới")).size(13))
            .on_press(Message::RefreshPlayHub)
            .padding([7, 14])
            .style(theme::ghost_btn(p, false)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut list = column![].spacing(8);
    if !app.play_hub_servers {
        let mut any = false;
        for w in &app.play_hub.worlds {
            if !q.is_empty()
                && !w.folder_name.to_ascii_lowercase().contains(&q)
                && !w.instance_name.to_ascii_lowercase().contains(&q)
            {
                continue;
            }
            any = true;
            list = list.push(
                container(
                    row![
                        column![
                            text(w.folder_name.clone()).size(15).color(p.text),
                            text(w.instance_name.clone()).size(12).color(p.text_muted),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        button(text(app.tr("Quick Play", "Chơi ngay")).size(13).color(Color::WHITE))
                            .on_press(Message::LaunchInstance {
                                id: w.instance_id.clone(),
                                quick_play_world: Some(w.folder_name.clone()),
                                quick_play_server: None,
                            })
                            .padding([7, 14])
                            .style(theme::primary_btn(p)),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding(12)
                .width(Length::Fill)
                .style(theme::card_style(p, false)),
            );
        }
        if !any {
            list = list.push(
                text(app.tr(
                    "No singleplayer worlds found across your Java instances.",
                    "Không tìm thấy thế giới đơn nào trong các bản chơi Java.",
                ))
                .size(14)
                .color(p.text_muted),
            );
        }
    } else {
        let mut any = false;
        for s in &app.play_hub.servers {
            if !q.is_empty()
                && !s.name.to_ascii_lowercase().contains(&q)
                && !s.ip.to_ascii_lowercase().contains(&q)
            {
                continue;
            }
            any = true;
            list = list.push(
                container(
                    row![
                        column![
                            text(s.name.clone()).size(15).color(p.text),
                            text(format!("{} · {}", s.ip, s.instance_name))
                                .size(12)
                                .color(p.text_muted),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        button(text(app.tr("Join", "Vào server")).size(13).color(Color::WHITE))
                            .on_press(Message::LaunchInstance {
                                id: s.instance_id.clone(),
                                quick_play_world: None,
                                quick_play_server: Some(s.ip.clone()),
                            })
                            .padding([7, 14])
                            .style(theme::primary_btn(p)),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding(12)
                .width(Length::Fill)
                .style(theme::card_style(p, false)),
            );
        }
        if !any {
            list = list.push(
                text(app.tr(
                    "No saved multiplayer servers found.",
                    "Không tìm thấy máy chủ đã lưu nào.",
                ))
                .size(14)
                .color(p.text_muted),
            );
        }
    }

    container(
        column![
            bar,
            container(scrollable(list).height(Length::Fill))
                .padding(16)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(theme::panel_style(p)),
        ]
        .spacing(14)
        .height(Length::Fill),
    )
    .padding(18)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn settings_tab_matches(tab: SettingsTab, query: &str, vi: bool) -> bool {
    if query.is_empty() {
        return true;
    }
    let keywords = match tab {
        SettingsTab::General => "general paths folder launch downloads chung thu muc",
        SettingsTab::Language => "language english vietnamese ngon ngu tieng viet",
        SettingsTab::Appearance => "appearance theme dark light accent color wallpaper radius personalization giao dien hinh nen mau",
        SettingsTab::Minecraft => "minecraft memory ram window jvm",
        SettingsTab::Java => "java temurin runtime scan path",
        SettingsTab::Accounts => "accounts microsoft msa offline skin cape tai khoan",
        SettingsTab::Services => "services curseforge api key keyring dich vu",
        SettingsTab::Tools => "tools diagnostics playtime folders cong cu",
        SettingsTab::Proxy => "proxy http socks5 host port",
        SettingsTab::About => "about news updates release github version tin cap nhat phien ban",
    };
    tab.label(vi).to_ascii_lowercase().contains(query) || keywords.contains(query)
}

fn view_settings(app: &App, p: Palette) -> Element<'_, Message> {
    // LeviLauncher horizontal pill bar (filtered by Search settings)
    let sq = app.settings_search.trim().to_ascii_lowercase();
    let mut pills = row![].spacing(6).align_y(Alignment::Center);
    for &t in SettingsTab::ALL {
        if !settings_tab_matches(t, &sq, app.lang_vi) && app.settings_tab != t {
            continue;
        }
        let lbl = t.label(app.lang_vi);
        pills = pills.push(
            button(text(lbl).size(13))
                .on_press(Message::SettingsTabChanged(t))
                .padding([8, 18])
                .style(theme::pill_tab_btn(p, app.settings_tab == t)),
        );
    }

    let body: Element<'_, Message> = match app.settings_tab {
        SettingsTab::General => view_settings_general(app, p),
        SettingsTab::Language => column![
            text(app.tr("Display Language", "Ngôn ngữ hiển thị")).size(16).color(p.text),
            row![
                button(text("English (US)").size(13))
                    .on_press_maybe(app.lang_vi.then_some(Message::ToggleLanguage))
                    .padding([8, 16])
                    .style(theme::ghost_btn(p, !app.lang_vi)),
                button(text("Tiếng Việt").size(13))
                    .on_press_maybe((!app.lang_vi).then_some(Message::ToggleLanguage))
                    .padding([8, 16])
                    .style(theme::ghost_btn(p, app.lang_vi)),
            ]
            .spacing(10),
        ]
        .spacing(12)
        .into(),
        SettingsTab::Appearance => view_settings_appearance(app, p),
        SettingsTab::Minecraft => view_settings_kv(
            app,
            p,
            &[
                ("default_memory_mb", "Default Memory (MB)", "2048"),
                ("window_width", "Window Width", "854"),
                ("window_height", "Window Height", "480"),
                ("extra_jvm_args", "Default JVM Args", ""),
            ],
        ),
        SettingsTab::Java => view_settings_java(app, p),
        SettingsTab::Accounts => view_settings_accounts(app, p),
        SettingsTab::Services => view_settings_services(app, p),
        SettingsTab::Tools => view_settings_tools(app, p),
        SettingsTab::Proxy => view_settings_proxy(app, p),
        SettingsTab::About => n2_views::view_settings_about(app, p),
    };

    container(
        column![
            row![
                column![
                    text(app.tr("Settings", "Cài đặt")).size(24).color(p.accent_text),
                    text(app.tr(
                        "Configure PrismFork Native preferences.",
                        "Cấu hình tuỳ chọn PrismFork Native."
                    ))
                    .size(13)
                    .color(p.text_muted),
                ]
                .spacing(2)
                .width(Length::Fill),
                text_input(
                    app.tr("Search settings...", "Tìm cài đặt..."),
                    &app.settings_search,
                )
                .on_input(Message::SettingsSearchChanged)
                .size(13)
                .padding([7, 12])
                .width(220)
                .style(theme::input_style(p)),
                button(text(app.tr("Reset", "Đặt lại")).size(13))
                    .on_press(Message::ResetAppearance)
                    .padding([7, 14])
                    .style(theme::ghost_btn(p, false)),
                button(text(app.tr("Apply", "Áp dụng")).size(13).color(Color::WHITE))
                    .on_press(Message::SaveAllSettings)
                    .padding([7, 18])
                    .style(theme::primary_btn(p)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            container(scrollable(pills).direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::default(),
            )))
            .padding(5)
            .width(Length::Fill)
            .style(theme::pill_track_style(p)),
            container(scrollable(body).height(Length::Fill))
                .padding(20)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(theme::panel_style(p)),
        ]
        .spacing(14)
        .height(Length::Fill),
    )
    .padding(18)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn view_settings_general(app: &App, p: Palette) -> Element<'_, Message> {
    column![
        text(app.tr("Content Paths", "Đường dẫn dữ liệu")).size(16).color(p.text),
        text(format!("Data: {}", app.core.data_dir.display())).size(13).color(p.text_soft),
        text(format!("Instances: {}", app.core.instances_root.display()))
            .size(13)
            .color(p.text_soft),
        text(format!("Servers: {}", app.core.servers_root.display()))
            .size(13)
            .color(p.text_soft),
        row![
            button(text(app.tr("Open Data Folder", "Mở thư mục dữ liệu")).size(13))
                .on_press(Message::OpenDataFolder)
                .padding([7, 14])
                .style(theme::ghost_btn(p, false)),
            button(text(app.tr("Open Instances Folder", "Mở thư mục Instances")).size(13))
                .on_press(Message::OpenInstancesFolder)
                .padding([7, 14])
                .style(theme::ghost_btn(p, false)),
        ]
        .spacing(10),
        Space::with_height(8),
        view_settings_kv(
            app,
            p,
            &[
                ("close_after_launch", "On Game Launch (stay / hide)", "stay"),
                ("max_concurrent_downloads", "Max Concurrent Downloads", "8"),
            ],
        ),
    ]
    .spacing(10)
    .into()
}

fn view_settings_appearance(app: &App, p: Palette) -> Element<'_, Message> {
    let mut swatches_row = row![].spacing(8);
    for &(name, hex) in PRESET_ACCENTS {
        let col = theme::parse_hex_color(hex);
        let active = app.accent_hex.eq_ignore_ascii_case(hex);
        swatches_row = swatches_row.push(
            button(Space::new(26, 26))
                .on_press(Message::SetAccentHex(hex.to_string()))
                .padding(0)
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(col)),
                    border: Border {
                        color: if active { Color::WHITE } else { Color::TRANSPARENT },
                        width: if active { 2.5 } else { 0.0 },
                        radius: 13.0.into(),
                    },
                    ..Default::default()
                }),
        );
        let _ = name;
    }

    column![
        text(app.tr("Personalization & Theme", "Cá nhân hoá & Giao diện"))
            .size(17)
            .color(p.text),
        text(app.tr("Theme Mode", "Chế độ màu")).size(13).color(p.text_muted),
        row![
            button(text(app.tr("Dark Mode", "Chế độ tối")).size(13))
                .on_press(Message::SetUiMode(UiMode::Dark))
                .padding([9, 18])
                .style(theme::ghost_btn(p, app.ui_mode == UiMode::Dark)),
            button(text(app.tr("Light Mode", "Chế độ sáng")).size(13))
                .on_press(Message::SetUiMode(UiMode::Light))
                .padding([9, 18])
                .style(theme::ghost_btn(p, app.ui_mode == UiMode::Light)),
        ]
        .spacing(10),
        Space::with_height(8),
        text(app.tr("Accent Color", "Màu nhấn")).size(13).color(p.text_muted),
        swatches_row,
        row![
            text_input("#10B981", &app.accent_hex_draft)
                .on_input(Message::AccentHexDraftChanged)
                .size(13)
                .padding([7, 12])
                .width(130)
                .style(theme::input_style(p)),
            button(text(app.tr("Apply Color", "Áp dụng màu")).size(13).color(Color::WHITE))
                .on_press(Message::ApplyAccentHexDraft)
                .padding([7, 14])
                .style(theme::primary_btn(p)),
        ]
        .spacing(10),
        Space::with_height(8),
        text(app.tr("Corner Radius", "Bo góc")).size(13).color(p.text_muted),
        row![
            button(text("Sharp (6px)").size(13))
                .on_press(Message::SetRadius(6.0))
                .padding([7, 14])
                .style(theme::ghost_btn(p, (app.radius - 6.0).abs() < 0.5)),
            button(text("Balanced (12px)").size(13))
                .on_press(Message::SetRadius(12.0))
                .padding([7, 14])
                .style(theme::ghost_btn(p, (app.radius - 12.0).abs() < 0.5)),
            button(text("Rounded (18px)").size(13))
                .on_press(Message::SetRadius(18.0))
                .padding([7, 14])
                .style(theme::ghost_btn(p, (app.radius - 18.0).abs() < 0.5)),
        ]
        .spacing(10),
        Space::with_height(8),
        text(app.tr("Custom Wallpaper", "Hình nền tuỳ chỉnh")).size(13).color(p.text_muted),
        row![
            button(text(app.tr("Pick Wallpaper...", "Chọn ảnh nền...")).size(13).color(Color::WHITE))
                .on_press(Message::PickWallpaper)
                .padding([8, 16])
                .style(theme::primary_btn(p)),
            button(text(app.tr("Clear Wallpaper", "Xoá ảnh nền")).size(13))
                .on_press(Message::ClearWallpaper)
                .padding([8, 14])
                .style(theme::ghost_btn(p, false)),
            text(if app.wallpaper_path.is_empty() {
                app.tr("No wallpaper selected", "Chưa chọn ảnh nền").to_string()
            } else {
                truncate(&app.wallpaper_path, 40)
            })
            .size(12)
            .color(p.text_muted),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        row![
            text(app.tr("Overlay Dim", "Độ mờ nền:")).size(13).color(p.text_muted),
            button(text("35%").size(12))
                .on_press(Message::SetWallpaperOpacity(0.35))
                .padding([6, 12])
                .style(theme::ghost_btn(p, (app.wallpaper_opacity - 0.35).abs() < 0.05)),
            button(text("55%").size(12))
                .on_press(Message::SetWallpaperOpacity(0.55))
                .padding([6, 12])
                .style(theme::ghost_btn(p, (app.wallpaper_opacity - 0.55).abs() < 0.05)),
            button(text("75%").size(12))
                .on_press(Message::SetWallpaperOpacity(0.75))
                .padding([6, 12])
                .style(theme::ghost_btn(p, (app.wallpaper_opacity - 0.75).abs() < 0.05)),
            button(text("90%").size(12))
                .on_press(Message::SetWallpaperOpacity(0.90))
                .padding([6, 12])
                .style(theme::ghost_btn(p, (app.wallpaper_opacity - 0.90).abs() < 0.05)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(12)
    .into()
}

fn view_settings_kv<'a>(
    app: &'a App,
    p: Palette,
    fields: &[(&'static str, &'static str, &'static str)],
) -> Element<'a, Message> {
    let mut col = column![].spacing(10);
    for &(key, label, default_val) in fields {
        let val = app
            .settings
            .get(key)
            .map(String::as_str)
            .unwrap_or(default_val);
        let k = key.to_string();
        col = col.push(
            column![
                text(label).size(13).color(p.text_muted),
                text_input(default_val, val)
                    .on_input(move |v| Message::SettingDraftChanged(k.clone(), v))
                    .size(13)
                    .padding([8, 12])
                    .width(420)
                    .style(theme::input_style(p)),
            ]
            .spacing(4),
        );
    }
    col.into()
}

fn view_settings_java(app: &App, p: Palette) -> Element<'_, Message> {
    let mut col = column![
        row![
            text(app.tr("Java Runtimes", "Các bản Java đã cài"))
                .size(16)
                .color(p.text)
                .width(Length::Fill),
            button(text(app.tr("Scan System Java", "Quét Java máy")).size(13).color(Color::WHITE))
                .on_press(Message::ScanJava)
                .padding([7, 14])
                .style(theme::primary_btn(p)),
            button(text("Install Temurin 8").size(13))
                .on_press(Message::InstallTemurin(8))
                .padding([7, 12])
                .style(theme::ghost_btn(p, false)),
            button(text("Install Temurin 17").size(13))
                .on_press(Message::InstallTemurin(17))
                .padding([7, 12])
                .style(theme::ghost_btn(p, false)),
            button(text("Install Temurin 21").size(13))
                .on_press(Message::InstallTemurin(21))
                .padding([7, 12])
                .style(theme::ghost_btn(p, false)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(10);

    if app.java_installs.is_empty() {
        col = col.push(
            text(app.tr(
                "No Java runtimes discovered yet. Click Scan or Install Temurin 21.",
                "Chưa tìm thấy Java. Nhấn Quét Java hoặc Cài Temurin 21.",
            ))
            .size(14)
            .color(p.text_muted),
        );
    } else {
        for j in &app.java_installs {
            col = col.push(
                container(
                    column![
                        text(format!("Java {} ({})", j.version, j.arch))
                            .size(14)
                            .color(p.text),
                        text(j.path.clone()).size(12).color(p.text_muted),
                    ]
                    .spacing(2),
                )
                .padding(12)
                .width(Length::Fill)
                .style(theme::card_style(p, false)),
            );
        }
    }
    col.into()
}

fn view_settings_accounts(app: &App, p: Palette) -> Element<'_, Message> {
    let mut col = column![
        text(app.tr("Accounts", "Tài khoản Minecraft")).size(16).color(p.text),
        row![
            text_input(
                app.tr("Offline username...", "Tên người chơi Offline..."),
                &app.offline_username,
            )
            .on_input(Message::OfflineUsernameChanged)
            .on_submit(Message::AddOfflineAccount)
            .size(13)
            .padding([8, 12])
            .width(260)
            .style(theme::input_style(p)),
            button(text(app.tr("Add Offline", "Thêm Offline")).size(13).color(Color::WHITE))
                .on_press(Message::AddOfflineAccount)
                .padding([8, 16])
                .style(theme::primary_btn(p)),
            button(text(app.tr("Microsoft Sign In", "Đăng nhập Microsoft")).size(13))
                .on_press(Message::StartMsaLogin)
                .padding([8, 16])
                .style(theme::ghost_btn(p, false)),
        ]
        .spacing(10),
    ]
    .spacing(12);

    if let Some(dev) = &app.msa_device {
        col = col.push(
            container(
                column![
                    text(format!(
                        "Open {} and enter code: {}",
                        dev.verification_uri, dev.user_code
                    ))
                    .size(14)
                    .color(p.accent_text),
                    button(text(app.tr("Cancel Sign In", "Huỷ đăng nhập")).size(12))
                        .on_press(Message::CancelMsaLogin)
                        .padding([6, 12])
                        .style(theme::ghost_btn(p, false)),
                ]
                .spacing(8),
            )
            .padding(12)
            .width(Length::Fill)
            .style(theme::badge_style(p.accent_soft, p.accent_border, p.accent_text)),
        );
    }

    for acc in &app.accounts {
        let name_el: Element<'_, Message> = if acc.is_default {
            row![
                text(acc.username.clone()).size(15).color(p.text),
                ui_icon(ui_icons::UI_STAR, 12.0, p.accent_text),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into()
        } else {
            text(acc.username.clone()).size(15).color(p.text).into()
        };
        let mut r = row![
            column![
                name_el,
                text(acc.account_type.to_ascii_uppercase())
                    .size(12)
                    .color(p.text_muted),
            ]
            .spacing(2)
            .width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if acc.account_type == "msa" {
            r = r.push(
                button(text(app.tr("Skins & Capes", "Skin & Áo")).size(12))
                    .on_press(Message::OpenSkinsCapes {
                        account_id: acc.id.clone(),
                        username: acc.username.clone(),
                    })
                    .padding([6, 12])
                    .style(theme::ghost_btn(p, false)),
            );
        }
        r = r
            .push(
                button(text(app.tr("Set Default", "Mặc định")).size(12))
                    .on_press(Message::SetDefaultAccount(acc.id.clone()))
                    .padding([6, 12])
                    .style(theme::ghost_btn(p, acc.is_default)),
            )
            .push(
                button(text(app.tr("Remove", "Xoá")).size(12))
                    .on_press(Message::DeleteAccount(acc.id.clone()))
                    .padding([6, 12])
                    .style(theme::danger_btn(p)),
            );

        col = col.push(
            container(r)
                .padding(12)
                .width(Length::Fill)
                .style(theme::card_style(p, acc.is_default)),
        );
    }

    col.into()
}

fn view_settings_services(app: &App, p: Palette) -> Element<'_, Message> {
    let badge_txt = if app.cf_key_configured {
        app.tr("CurseForge API Key: Configured", "CurseForge API Key: Đã cấu hình")
    } else {
        app.tr("CurseForge API Key: Not set", "CurseForge API Key: Chưa cấu hình")
    };
    column![
        text(app.tr("External Services & API Keys", "Dịch vụ & API Key")).size(16).color(p.text),
        container(text(badge_txt).size(13).color(if app.cf_key_configured {
            p.accent_text
        } else {
            p.warning
        }))
        .padding([6, 12])
        .style(theme::badge_style(
            if app.cf_key_configured { p.accent_soft } else { p.danger_soft },
            if app.cf_key_configured { p.accent_border } else { p.danger },
            if app.cf_key_configured { p.accent_text } else { p.warning },
        )),
        text_input(
            app.tr("Paste CurseForge API key (stored in OS keyring)...", "Dán CurseForge API key..."),
            &app.cf_key_draft,
        )
        .on_input(Message::CfKeyDraftChanged)
        .secure(true)
        .size(13)
        .padding([8, 12])
        .width(460)
        .style(theme::input_style(p)),
        row![
            button(text(app.tr("Save Key", "Lưu Key")).size(13).color(Color::WHITE))
                .on_press(Message::SaveCfKey)
                .padding([8, 16])
                .style(theme::primary_btn(p)),
            button(text(app.tr("Clear Key", "Xoá Key")).size(13))
                .on_press(Message::ClearCfKey)
                .padding([8, 14])
                .style(theme::danger_btn(p)),
        ]
        .spacing(10),
    ]
    .spacing(12)
    .into()
}

fn view_settings_tools(app: &App, p: Palette) -> Element<'_, Message> {
    column![
        text(app.tr("Tools & Diagnostics", "Công cụ & Chẩn đoán")).size(16).color(p.text),
        text(format!(
            "Instances: {} · Total Playtime: {} (Java: {}, Bedrock: {})",
            app.stats.instance_count,
            fmt_playtime(app.stats.total_secs),
            fmt_playtime(app.stats.java_secs),
            fmt_playtime(app.stats.bedrock_secs)
        ))
        .size(13)
        .color(p.text_soft),
        row![
            button(text(app.tr("Open Data Folder", "Mở Data Folder")).size(13))
                .on_press(Message::OpenDataFolder)
                .padding([8, 14])
                .style(theme::ghost_btn(p, false)),
            button(text(app.tr("Open Instances Folder", "Mở Instances")).size(13))
                .on_press(Message::OpenInstancesFolder)
                .padding([8, 14])
                .style(theme::ghost_btn(p, false)),
            button(text(app.tr("Open Icons Folder", "Mở Icons")).size(13))
                .on_press(Message::OpenIconsFolder)
                .padding([8, 14])
                .style(theme::ghost_btn(p, false)),
            button(text(app.tr("Open Servers Folder", "Mở Servers")).size(13))
                .on_press(Message::OpenServersFolder)
                .padding([8, 14])
                .style(theme::ghost_btn(p, false)),
        ]
        .spacing(10),
    ]
    .spacing(12)
    .into()
}

fn view_modal_overlay(app: &App, p: Palette) -> Element<'_, Message> {
    let dialog: Element<'_, Message> = match &app.modal {
        ActiveModal::None => Space::new(0, 0).into(),
        ActiveModal::ContextMenu { instance_id } => view_context_menu(app, p, instance_id),
        ActiveModal::ChangeGroup { draft, .. } => view_change_group_modal(app, p, draft),
        ActiveModal::ConfirmDelete { name, .. } => view_delete_modal(app, p, name),
        ActiveModal::PickIcon { selected_key, .. } => view_pick_icon_modal(app, p, selected_key),
        ActiveModal::DownloadMods => view_download_mods_modal(app, p),
        ActiveModal::ModBisect => n2_views::view_mod_bisect_modal(app, p),
        ActiveModal::ServerProps { server_name, .. } => {
            n2_views::view_server_props_modal(app, p, server_name)
        }
        ActiveModal::SkinsCapes { username, .. } => {
            n2_views::view_skins_capes_modal(app, p, username)
        }
        ActiveModal::FoldersMenu => view_folders_menu_modal(app, p),
        ActiveModal::CoopInfo => view_coop_modal(app, p),
        ActiveModal::NewServer => n2_views::view_new_server_modal(app, p),
        ActiveModal::RenameInstance { draft, .. } => n2_views::view_rename_modal(app, p, draft),
        ActiveModal::ExportOptions { name, .. } => view_export_modal(app, p, name),
        ActiveModal::CfBlockedSummary {
            pack_name,
            downloaded,
            blocked_files,
        } => view_cf_blocked_modal(app, p, pack_name, *downloaded, blocked_files),
    };

    let backdrop = mouse_area(
        container(Space::new(Length::Fill, Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.56))),
                ..Default::default()
            }),
    )
    .on_press(Message::CloseModal);

    let centered = container(dialog)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill);

    stack![backdrop, centered].into()
}

fn view_progress_bar<'a>(p: Palette, pct: f32, height: f32) -> Element<'a, Message> {
    let clamped = pct.clamp(0.0, 1.0);
    let pct_int = (clamped * 100.0).round() as u32;
    let fill_units = (clamped * 1000.0).round() as u16;
    let rest_units = 1000u16.saturating_sub(fill_units);

    let mut bar_row = row![].height(Length::Fill).width(Length::Fill);
    if fill_units > 0 {
        bar_row = bar_row.push(
            container(Space::new(Length::Fill, Length::Fill))
                .width(Length::FillPortion(fill_units))
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(p.accent)),
                    border: Border {
                        radius: 4.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
        );
    }
    if rest_units > 0 {
        bar_row = bar_row.push(Space::new(Length::FillPortion(rest_units), Length::Fill));
    }

    let track = container(bar_row)
        .width(Length::Fill)
        .height(height)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.surface_hover)),
            border: Border {
                color: p.border,
                width: 1.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        });

    let label = container(text(format!("{pct_int}%")).size(12).color(Color::WHITE))
        .width(Length::Fill)
        .height(height)
        .center_x(Length::Fill)
        .center_y(height);

    stack![track, label].into()
}

fn view_wait_progress_modal(app: &App, p: Palette) -> Element<'_, Message> {
    let prog = &app.create_progress;
    let stage = if prog.stage_label.is_empty() {
        app.tr("Please wait...", "Vui lòng đợi...").to_string()
    } else {
        prog.stage_label.clone()
    };
    let sub = if prog.sub_label.is_empty() {
        app.tr("Working...", "Đang xử lý...").to_string()
    } else {
        prog.sub_label.clone()
    };

    let bytes_txt = if prog.bytes_total > 0 {
        format!("{} / {}", fmt_mib(prog.bytes_done), fmt_mib(prog.bytes_total))
    } else if prog.bytes_done > 0 {
        fmt_mib(prog.bytes_done)
    } else {
        String::new()
    };
    let speed_txt = if prog.speed_bps > 0 {
        match prog.eta_secs {
            Some(eta) => format!("{} /s ( {} s )", fmt_mib(prog.speed_bps), eta),
            None => format!("{} /s", fmt_mib(prog.speed_bps)),
        }
    } else {
        String::new()
    };

    let header = row![
        ui_icons::brand_logo(18.0),
        text(app.tr("Please wait... - PrismFork", "Vui lòng đợi... - PrismFork"))
            .size(13)
            .color(p.text)
            .width(Length::Fill),
        button(ui_icon(ui_icons::UI_CLOSE, 12.0, p.text_soft))
            .on_press(Message::AbortCreate)
            .padding([4, 6])
            .style(theme::ghost_btn(p, false)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let sub_metrics = column![
        text(bytes_txt).size(11).color(p.text_soft),
        text(speed_txt).size(11).color(p.text_muted),
    ]
    .spacing(2)
    .align_x(Alignment::End);

    let sub_box = container(
        column![
            row![
                text(truncate(&sub, 56))
                    .size(12)
                    .color(p.text)
                    .width(Length::Fill),
                sub_metrics,
            ]
            .spacing(12)
            .align_y(Alignment::Start),
            view_progress_bar(p, prog.sub_pct, 22.0),
        ]
        .spacing(10),
    )
    .padding(14)
    .width(Length::Fill)
    .style(theme::card_style(p, false));

    let dialog = container(
        column![
            header,
            text(stage).size(12).color(p.text_soft),
            view_progress_bar(p, prog.overall_pct, 24.0),
            sub_box,
            button(
                container(text(app.tr("Abort", "Huỷ")).size(13).color(p.text))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill),
            )
            .on_press(Message::AbortCreate)
            .width(Length::Fill)
            .height(34)
            .padding(0)
            .style(theme::dock_action_btn(p)),
        ]
        .spacing(12),
    )
    .padding(16)
    .width(500)
    .style(theme::panel_style(p));

    let backdrop = container(Space::new(Length::Fill, Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.58))),
            ..Default::default()
        });

    let centered = container(dialog)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill);

    stack![backdrop, centered].into()
}

fn view_context_menu<'a>(app: &'a App, p: Palette, instance_id: &str) -> Element<'a, Message> {
    let id = instance_id.to_string();
    let inst = app.instances.iter().find(|i| i.id == instance_id);
    let title = inst
        .map(|i| truncate(&i.name, 26))
        .unwrap_or_else(|| "Instance".to_string());
    let icon_key = inst.map(|i| i.icon_key.as_str()).unwrap_or("grass");
    let running = app.running_ids.contains(instance_id);

    let sep = || -> Element<'a, Message> {
        container(Space::new(Length::Fill, 1))
            .padding([3, 0])
            .style(move |_| container::Style {
                background: Some(Background::Color(p.rail_border)),
                ..Default::default()
            })
            .into()
    };

    let item = |icon_bytes: &'static [u8],
                label: &'static str,
                hint: &'static str,
                has_sub: bool,
                msg: Message,
                color: Color|
     -> Element<'a, Message> {
        let trailing: Element<'a, Message> = if has_sub {
            ui_icon(ui_icons::UI_CHEVRON_RIGHT, 11.0, p.text_muted)
        } else {
            text(hint).size(11).color(p.text_muted).into()
        };
        button(
            row![
                ui_icon(icon_bytes, 14.0, color),
                text(label).size(13).color(color).width(Length::Fill),
                trailing,
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .on_press(msg)
        .width(Length::Fill)
        .padding([7, 10])
        .style(theme::rail_icon_btn(p, false))
        .into()
    };

    container(
        column![
            container(text(title).size(13).color(p.text)).padding([6, 10]),
            sep(),
            item(
                ui_icons::UI_EDIT,
                app.tr("Rename", "Đổi tên"),
                "",
                false,
                Message::PromptRenameInstance(id.clone()),
                p.text_soft,
            ),
            button(
                row![
                    app.icons.render_icon(icon_key, 15.0),
                    text(app.tr("Change Icon", "Đổi biểu tượng")).size(13).color(p.text_soft),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .on_press(Message::OpenIconPickerForInstance(id.clone()))
            .width(Length::Fill)
            .padding([7, 10])
            .style(theme::rail_icon_btn(p, false)),
            sep(),
            item(
                ui_icons::NAV_PLAY,
                app.tr("Launch", "Chơi ngay"),
                "",
                true,
                Message::LaunchInstance {
                    id: id.clone(),
                    quick_play_world: None,
                    quick_play_server: None,
                },
                if running { p.text_muted } else { p.text },
            ),
            button(
                row![
                    ui_icon(
                        ui_icons::UI_STOP_CIRCLE,
                        14.0,
                        if running { p.danger } else { p.text_muted }
                    ),
                    text(app.tr("Kill", "Dừng"))
                        .size(13)
                        .color(if running { p.danger } else { p.text_muted })
                        .width(Length::Fill),
                    text("Ctrl+K").size(11).color(p.text_muted),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .on_press_maybe(running.then_some(Message::KillInstance(id.clone())))
            .width(Length::Fill)
            .padding([7, 10])
            .style(theme::rail_icon_btn(p, false)),
            sep(),
            item(
                ui_icons::UI_EDIT,
                app.tr("Edit...", "Chỉnh sửa..."),
                "Ctrl+I",
                false,
                Message::OpenEditInstance(id.clone()),
                p.text_soft,
            ),
            item(
                ui_icons::UI_TAG,
                app.tr("Change Group...", "Đổi nhóm..."),
                "Ctrl+G",
                false,
                Message::PromptChangeGroup(id.clone()),
                p.text_soft,
            ),
            item(
                ui_icons::UI_FOLDER,
                app.tr("Folder", "Thư mục"),
                "",
                false,
                Message::OpenInstanceFolder(id.clone()),
                p.text_soft,
            ),
            item(
                ui_icons::UI_EXPORT,
                app.tr("Export...", "Xuất ZIP..."),
                "",
                true,
                Message::ExportInstance(id.clone()),
                p.text_soft,
            ),
            item(
                ui_icons::UI_COPY,
                app.tr("Copy...", "Sao chép..."),
                "Ctrl+D",
                false,
                Message::CopyInstance(id.clone()),
                p.text_soft,
            ),
            item(
                ui_icons::UI_DELETE,
                app.tr("Delete", "Xoá"),
                "Backspace",
                false,
                Message::PromptDeleteInstance(id.clone()),
                p.danger,
            ),
            item(
                ui_icons::UI_SHORTCUT,
                app.tr("Create Shortcut", "Tạo lối tắt"),
                "",
                false,
                Message::CreateShortcut(id),
                p.text_soft,
            ),
        ]
        .spacing(2),
    )
    .padding(6)
    .width(236)
    .style(theme::panel_style(p))
    .into()
}

fn view_change_group_modal<'a>(app: &'a App, p: Palette, draft: &str) -> Element<'a, Message> {
    let mut chips = row![].spacing(6);
    for g in app.unique_groups() {
        chips = chips.push(
            button(text(g.clone()).size(12))
                .on_press(Message::PickGroupChip(g))
                .padding([5, 10])
                .style(theme::ghost_btn(p, false)),
        );
    }

    container(
        column![
            text(app.tr("Change Group", "Đổi nhóm bản chơi")).size(17).color(p.text),
            text_input(
                app.tr("Leave blank for Ungrouped", "Để trống để bỏ nhóm"),
                draft,
            )
            .on_input(Message::ChangeGroupDraft)
            .on_submit(Message::ConfirmChangeGroup)
            .size(13)
            .padding([8, 12])
            .style(theme::input_style(p)),
            chips,
            row![
                Space::with_width(Length::Fill),
                button(text(app.tr("Cancel", "Huỷ")).size(13))
                    .on_press(Message::CloseModal)
                    .padding([8, 16])
                    .style(theme::ghost_btn(p, false)),
                button(text(app.tr("Apply", "Áp dụng")).size(13).color(Color::WHITE))
                    .on_press(Message::ConfirmChangeGroup)
                    .padding([8, 16])
                    .style(theme::primary_btn(p)),
            ]
            .spacing(8),
        ]
        .spacing(12),
    )
    .padding(20)
    .width(420)
    .style(theme::panel_style(p))
    .into()
}

fn view_delete_modal<'a>(app: &'a App, p: Palette, name: &str) -> Element<'a, Message> {
    container(
        column![
            text(app.tr("Delete Instance?", "Xoá bản chơi này?")).size(18).color(p.danger),
            text(format!(
                "{} \"{}\" {}",
                app.tr("This removes", "Thao tác này sẽ xoá"),
                name,
                app.tr("and its folder safely.", "và thư mục của nó.")
            ))
            .size(14)
            .color(p.text_soft),
            row![
                Space::with_width(Length::Fill),
                button(text(app.tr("Cancel", "Huỷ")).size(13))
                    .on_press(Message::CloseModal)
                    .padding([8, 16])
                    .style(theme::ghost_btn(p, false)),
                button(text(app.tr("Delete", "Xoá")).size(13).color(Color::WHITE))
                    .on_press(Message::ConfirmDeleteInstance)
                    .padding([8, 16])
                    .style(move |_, _| button::Style {
                        background: Some(Background::Color(p.danger)),
                        text_color: Color::WHITE,
                        border: Border {
                            radius: 9.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
            ]
            .spacing(10),
        ]
        .spacing(14),
    )
    .padding(20)
    .width(440)
    .style(theme::panel_style(p))
    .into()
}

fn view_pick_icon_modal<'a>(
    app: &'a App,
    p: Palette,
    selected_key: &str,
) -> Element<'a, Message> {
    let q = app.icon_search.trim().to_ascii_lowercase();
    let mut keys: Vec<String> = Vec::new();
    for (k, cat) in app.icons.custom_keys() {
        let keep = match app.icon_filter {
            IconCategory::All => true,
            IconCategory::Custom => cat == "custom",
            IconCategory::Modpacks => cat == "modpacks",
            _ => false,
        };
        if keep && (q.is_empty() || k.contains(&q)) {
            keys.push(k);
        }
    }
    for &k in BUILTIN_INSTANCE_KEYS {
        let cat = builtin_icon_category(k);
        let keep = match app.icon_filter {
            IconCategory::All => true,
            IconCategory::Modern => cat == "modern",
            IconCategory::Legacy => cat == "legacy",
            IconCategory::Modpacks => cat == "modpacks",
            IconCategory::Custom => false,
        };
        if keep && (q.is_empty() || k.contains(&q)) && !keys.iter().any(|x| x == k) {
            keys.push(k.to_string());
        }
    }

    let mut grid = column![].spacing(8);
    for chunk in keys.chunks(7) {
        let mut r = row![].spacing(8);
        for k in chunk {
            let active = selected_key.eq_ignore_ascii_case(k);
            r = r.push(
                button(
                    column![
                        app.icons.render_icon(k, 40.0),
                        text(truncate(k, 10)).size(11).color(p.text_muted),
                    ]
                    .spacing(4)
                    .align_x(Alignment::Center),
                )
                .on_press(Message::SelectPickerIcon(k.clone()))
                .width(84)
                .padding(8)
                .style(theme::ghost_btn(p, active)),
            );
        }
        grid = grid.push(r);
    }

    let cat_btn = |cat: IconCategory, label: &'static str| {
        button(text(label).size(12))
            .on_press(Message::IconFilterChanged(cat))
            .padding([6, 12])
            .style(theme::ghost_btn(p, app.icon_filter == cat))
    };

    let selected_is_custom = app.icons.is_custom(selected_key);

    container(
        column![
            row![
                text(app.tr("Pick Icon", "Chọn biểu tượng")).size(18).color(p.text).width(Length::Fill),
                text(format!("{} icons", keys.len())).size(13).color(p.text_muted),
            ]
            .align_y(Alignment::Center),
            row![
                cat_btn(IconCategory::All, app.tr("All", "Tất cả")),
                cat_btn(IconCategory::Modern, "Modern"),
                cat_btn(IconCategory::Legacy, "Legacy"),
                cat_btn(IconCategory::Modpacks, "Modpacks"),
                cat_btn(IconCategory::Custom, "Custom"),
                text_input(app.tr("Search icon...", "Tìm icon..."), &app.icon_search)
                    .on_input(Message::IconSearchChanged)
                    .size(13)
                    .padding([6, 10])
                    .width(Length::Fill)
                    .style(theme::input_style(p)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            scrollable(grid).height(340),
            row![
                button(text(app.tr("Add Icon...", "Thêm Icon...")).size(13))
                    .on_press(Message::AddCustomIcon)
                    .padding([8, 12])
                    .style(theme::ghost_btn(p, false)),
                button(text(app.tr("Remove Icon", "Xoá Icon")).size(13))
                    .on_press_maybe(selected_is_custom.then_some(Message::DeleteSelectedCustomIcon))
                    .padding([8, 12])
                    .style(theme::danger_btn(p)),
                button(text(app.tr("Open Folder", "Mở thư mục")).size(13))
                    .on_press(Message::OpenIconsFolder)
                    .padding([8, 12])
                    .style(theme::ghost_btn(p, false)),
                Space::with_width(Length::Fill),
                button(text(app.tr("Cancel", "Huỷ")).size(13))
                    .on_press(Message::CloseModal)
                    .padding([8, 16])
                    .style(theme::ghost_btn(p, false)),
                button(text("OK").size(13).color(Color::WHITE))
                    .on_press(Message::ApplyPickerIcon)
                    .padding([8, 20])
                    .style(theme::primary_btn(p)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(12),
    )
    .padding(20)
    .width(700)
    .style(theme::panel_style(p))
    .into()
}

fn view_download_mods_modal(app: &App, p: Palette) -> Element<'_, Message> {
    let is_mr = app.dl_provider == ModProvider::Modrinth;

    let provider_col = column![
        button(
            row![app.icons.render_source("modrinth", 18.0), text("Modrinth").size(13)]
                .spacing(6)
                .align_y(Alignment::Center),
        )
        .on_press(Message::DownloadProviderChanged(ModProvider::Modrinth))
        .width(Length::Fill)
        .padding([9, 12])
        .style(theme::ghost_btn(p, is_mr)),
        button(
            row![app.icons.render_source("curseforge", 18.0), text("CurseForge").size(13)]
                .spacing(6)
                .align_y(Alignment::Center),
        )
        .on_press(Message::DownloadProviderChanged(ModProvider::CurseForge))
        .width(Length::Fill)
        .padding([9, 12])
        .style(theme::ghost_btn(p, !is_mr)),
    ]
    .spacing(6)
    .width(150);

    let mut categories = vec!["All Categories".to_string()];
    if is_mr {
        for c in &app.dl_mr_cats {
            categories.push(c.name.clone());
        }
    } else {
        for c in &app.dl_cf_cats {
            categories.push(c.name.clone());
        }
    }

    let sort_picker: Element<'_, Message> = if is_mr {
        pick_list(
            ModrinthSortOption::ALL,
            Some(app.dl_mr_sort),
            Message::DownloadMrSortChanged,
        )
        .text_size(13)
        .padding([7, 10])
        .style(theme::pick_style(p))
        .into()
    } else {
        pick_list(
            CurseForgeSortOption::ALL,
            Some(app.dl_cf_sort),
            Message::DownloadCfSortChanged,
        )
        .text_size(13)
        .padding([7, 10])
        .style(theme::pick_style(p))
        .into()
    };

    let search_row = row![
        text_input(app.tr("Search mods/packs...", "Tìm mods/pack..."), &app.dl_query)
            .on_input(Message::DownloadQueryChanged)
            .on_submit(Message::DownloadSearchSubmit)
            .size(13)
            .padding([7, 12])
            .width(Length::Fill)
            .style(theme::input_style(p)),
        pick_list(
            categories,
            Some(if app.dl_category.is_empty() {
                "All Categories".to_string()
            } else {
                app.dl_category.clone()
            }),
            Message::DownloadCategoryChanged,
        )
        .text_size(13)
        .padding([7, 10])
        .width(160)
        .style(theme::pick_style(p)),
        sort_picker,
        button(text(app.tr("Search", "Tìm")).size(13).color(Color::WHITE))
            .on_press(Message::DownloadSearchSubmit)
            .padding([7, 14])
            .style(theme::primary_btn(p)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut list = column![].spacing(8);
    if is_mr {
        for hit in &app.dl_mr_hits {
            let sel = app.dl_selected_mr.as_deref() == Some(hit.project_id.as_str());
            let card = container(
                row![
                    render_remote_icon(app, hit.icon_url.as_deref(), "modrinth", 38.0),
                    column![
                        text(hit.title.clone()).size(14).color(p.text),
                        text(truncate(&hit.description, 85)).size(12).color(p.text_muted),
                        text(format!("{} downloads", fmt_downloads(hit.downloads)))
                            .size(11)
                            .color(p.accent_text),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding(10)
            .width(Length::Fill)
            .style(theme::card_style(p, sel));
            list = list.push(mouse_area(card).on_press(Message::SelectMrProject(hit.project_id.clone())));
        }
    } else if !app.cf_key_configured {
        list = list.push(
            text(app.tr(
                "Add CurseForge API key in Settings → Services.",
                "Thêm CurseForge API key trong Cài đặt → Dịch vụ.",
            ))
            .size(13)
            .color(p.warning),
        );
    } else {
        for hit in &app.dl_cf_hits {
            let sel = app.dl_selected_cf == Some(hit.id);
            let card = container(
                row![
                    render_remote_icon(app, hit.logo_url.as_deref(), "curseforge", 38.0),
                    column![
                        text(hit.name.clone()).size(14).color(p.text),
                        text(truncate(&hit.summary, 85)).size(12).color(p.text_muted),
                        text(format!("{} downloads", fmt_downloads(hit.download_count)))
                            .size(11)
                            .color(p.accent_text),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding(10)
            .width(Length::Fill)
            .style(theme::card_style(p, sel));
            list = list.push(mouse_area(card).on_press(Message::SelectCfProject(hit.id)));
        }
    }
    if app.dl_loading {
        list = list.push(
            text(app.tr("Loading more...", "Đang tải thêm..."))
                .size(12)
                .color(p.accent_text),
        );
    }

    let version_options: Vec<String> = if is_mr {
        app.dl_mr_versions
            .iter()
            .map(|v| format!("{} ({})", v.version_number, v.id))
            .collect()
    } else {
        app.dl_cf_files
            .iter()
            .map(|f| format!("{} ({})", f.display_name, f.id))
            .collect()
    };

    let side_panel = container(
        column![
            text(app.tr("Select Version", "Chọn phiên bản")).size(14).color(p.text),
            pick_list(
                version_options,
                app.dl_selected_version.clone(),
                if is_mr {
                    Message::DownloadMrVersionPicked as fn(String) -> Message
                } else {
                    Message::DownloadCfFilePicked as fn(String) -> Message
                },
            )
            .placeholder(app.tr("Select a project first", "Chọn project bên trái"))
            .text_size(12)
            .padding([7, 10])
            .width(Length::Fill)
            .style(theme::pick_style(p)),
            Space::with_height(Length::Fill),
            button(
                text(if app.dl_installing {
                    app.tr("Installing...", "Đang cài...")
                } else {
                    app.tr("Install", "Cài đặt")
                })
                .size(13)
                .color(Color::WHITE),
            )
            .on_press_maybe(
                (!app.dl_installing && app.dl_selected_version.is_some())
                    .then_some(Message::InstallSelectedDownload),
            )
            .width(Length::Fill)
            .padding([9, 14])
            .style(theme::primary_btn(p)),
        ]
        .spacing(10),
    )
    .padding(12)
    .width(240)
    .height(Length::Fill)
    .style(theme::card_style(p, false));

    container(
        column![
            row![
                text(app.tr("Download Content", "Tải nội dung")).size(18).color(p.text).width(Length::Fill),
                button(text(app.tr("Close", "Đóng")).size(13))
                    .on_press(Message::CloseModal)
                    .padding([6, 14])
                    .style(theme::ghost_btn(p, false)),
            ]
            .align_y(Alignment::Center),
            search_row,
            row![
                provider_col,
                scrollable(list)
                    .on_scroll(Message::DownloadScrolled)
                    .width(Length::Fill)
                    .height(Length::Fill),
                side_panel,
            ]
            .spacing(12)
            .height(Length::Fill),
        ]
        .spacing(12)
        .height(Length::Fill),
    )
    .padding(18)
    .width(960)
    .height(600)
    .style(theme::panel_style(p))
    .into()
}

fn view_folders_menu_modal(app: &App, p: Palette) -> Element<'_, Message> {
    let fbtn = |label: &'static str, msg: Message| {
        button(
            row![
                ui_icon(ui_icons::UI_FOLDER, 14.0, p.text_soft),
                text(label).size(13).color(p.text_soft),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .on_press(msg)
        .width(Length::Fill)
        .padding([8, 12])
        .style(theme::dock_action_btn(p))
    };

    let mut col = column![
        text(app.tr("Launcher Folders", "Thư mục Launcher"))
            .size(16)
            .color(p.text),
    ]
    .spacing(6);

    if let Some(inst) = app.selected_instance() {
        col = col.push(
            button(
                row![
                    ui_icon(ui_icons::UI_FOLDER, 14.0, p.accent_text),
                    text(format!("Selected: {}", truncate(&inst.name, 24)))
                        .size(13)
                        .color(p.accent_text),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .on_press(Message::OpenInstanceFolder(inst.id.clone()))
            .width(Length::Fill)
            .padding([8, 12])
            .style(theme::ghost_btn(p, true)),
        );
    }

    col = col
        .push(fbtn(app.tr("Data Root", "Thư mục gốc dữ liệu"), Message::OpenDataFolder))
        .push(fbtn(app.tr("Instances", "Bản chơi (Instances)"), Message::OpenInstancesFolder))
        .push(fbtn(app.tr("Servers", "Máy chủ cục bộ"), Message::OpenServersFolder))
        .push(fbtn(app.tr("Custom Icons", "Biểu tượng tuỳ chỉnh"), Message::OpenIconsFolder))
        .push(fbtn(app.tr("Metadata Cache", "Bộ nhớ tạm Meta"), Message::OpenMetaFolder))
        .push(fbtn(app.tr("Java Runtimes", "Java đã cài"), Message::OpenJavaFolder));

    container(col)
        .padding(16)
        .width(290)
        .style(theme::panel_style(p))
        .into()
}

fn view_coop_modal(app: &App, p: Palette) -> Element<'_, Message> {
    let lan_ip = prismfork_core::servers::local_lan_ip();
    container(
        column![
            row![
                text(app.tr("Co-op & LAN Multiplayer", "Chơi Co-op & LAN"))
                    .size(18)
                    .color(p.text)
                    .width(Length::Fill),
                button(text(app.tr("Close", "Đóng")).size(13))
                    .on_press(Message::CloseModal)
                    .padding([6, 12])
                    .style(theme::ghost_btn(p, false)),
            ]
            .align_y(Alignment::Center),
            text(app.tr(
                "Host a local server or share your LAN address with friends on the same network:",
                "Tạo máy chủ cục bộ hoặc chia sẻ IP LAN cho bạn bè cùng mạng:"
            ))
            .size(13)
            .color(p.text_soft),
            container(
                text(format!("LAN IP: {lan_ip}"))
                    .size(14)
                    .color(p.accent_text),
            )
            .padding([8, 12])
            .width(Length::Fill)
            .style(theme::badge_style(p.accent_soft, p.accent_border, p.accent_text)),
            row![
                Space::with_width(Length::Fill),
                button(text(app.tr("Open Servers Hub", "Mở quản lý Server")).size(13).color(Color::WHITE))
                    .on_press(Message::NavTo(NavTab::Servers))
                    .padding([8, 16])
                    .style(theme::primary_btn(p)),
            ],
        ]
        .spacing(12),
    )
    .padding(20)
    .width(460)
    .style(theme::panel_style(p))
    .into()
}

fn view_edit_version_tab<'a>(
    app: &'a App,
    p: Palette,
    inst: &'a InstanceRecord,
) -> Element<'a, Message> {
    let mut mc_options: Vec<String> = Vec::new();
    if !app.edit_game_version.is_empty() {
        mc_options.push(app.edit_game_version.clone());
    }
    for v in &app.mojang_versions {
        if v.version_type == "release" && !mc_options.iter().any(|x| x == &v.id) {
            mc_options.push(v.id.clone());
        }
    }

    let loader_options = [
        ("vanilla", "Vanilla"),
        ("fabric", "Fabric"),
        ("quilt", "Quilt"),
        ("forge", "Forge"),
        ("neoforge", "NeoForge"),
    ];
    let mut loader_row = row![].spacing(6);
    for (id, label) in loader_options {
        let active = app.edit_loader.eq_ignore_ascii_case(id);
        loader_row = loader_row.push(
            button(text(label).size(12))
                .on_press(Message::EditLoaderChanged(id.to_string()))
                .padding([6, 12])
                .style(theme::ghost_btn(p, active)),
        );
    }

    let mut loader_ver_options: Vec<String> = Vec::new();
    if !app.edit_loader_version.is_empty() {
        loader_ver_options.push(app.edit_loader_version.clone());
    }
    for lv in &app.edit_loader_versions {
        if !loader_ver_options.iter().any(|x| x == &lv.version) {
            loader_ver_options.push(lv.version.clone());
        }
    }

    let loader_ver_section: Element<'_, Message> = if app.edit_loader == "vanilla" {
        text(app.tr(
            "Vanilla uses no mod loader.",
            "Vanilla không sử dụng mod loader.",
        ))
        .size(12)
        .color(p.text_muted)
        .into()
    } else {
        row![
            pick_list(
                loader_ver_options,
                (!app.edit_loader_version.is_empty()).then(|| app.edit_loader_version.clone()),
                Message::EditLoaderVersionChanged,
            )
            .placeholder(if app.edit_loader_loading {
                app.tr("Loading versions...", "Đang tải phiên bản...")
            } else {
                app.tr("Select loader version", "Chọn phiên bản loader")
            })
            .text_size(12)
            .padding([7, 10])
            .width(260)
            .style(theme::pick_style(p)),
            text_input(
                app.tr("Or type loader version...", "Hoặc nhập phiên bản..."),
                &app.edit_loader_version,
            )
            .on_input(Message::EditLoaderVersionChanged)
            .size(12)
            .padding([7, 10])
            .width(200)
            .style(theme::input_style(p)),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    };

    column![
        text(app.tr("Version & Mod Loader", "Phiên bản & Mod Loader"))
            .size(16)
            .color(p.text),
        container(
            column![
                text(app.tr("Minecraft Version", "Phiên bản Minecraft"))
                    .size(12)
                    .color(p.text_muted),
                row![
                    pick_list(
                        mc_options,
                        (!app.edit_game_version.is_empty()).then(|| app.edit_game_version.clone()),
                        Message::EditGameVersionChanged,
                    )
                    .placeholder(app.tr("Select MC version", "Chọn phiên bản MC"))
                    .text_size(12)
                    .padding([7, 10])
                    .width(200)
                    .style(theme::pick_style(p)),
                    text_input("1.21.4", &app.edit_game_version)
                        .on_input(Message::EditGameVersionChanged)
                        .size(12)
                        .padding([7, 10])
                        .width(150)
                        .style(theme::input_style(p)),
                    button(text(app.tr("Refresh", "Làm mới")).size(12))
                        .on_press(Message::RefreshEditVersions)
                        .padding([7, 12])
                        .style(theme::dock_action_btn(p)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(app.tr("Mod Loader", "Bộ nạp Mod"))
                    .size(12)
                    .color(p.text_muted),
                loader_row,
                text(app.tr("Loader Version", "Phiên bản Loader"))
                    .size(12)
                    .color(p.text_muted),
                loader_ver_section,
                row![
                    button(
                        text(app.tr("Add Local Mod JAR...", "Thêm Mod JAR..."))
                            .size(12),
                    )
                    .on_press(Message::AddLocalModJar)
                    .padding([7, 14])
                    .style(theme::dock_action_btn(p)),
                    button(
                        text(app.tr("Save Version Changes", "Lưu thay đổi phiên bản"))
                            .size(12)
                            .color(Color::WHITE),
                    )
                    .on_press(Message::SaveEditInstance)
                    .padding([7, 14])
                    .style(theme::primary_btn(p)),
                ]
                .spacing(8),
            ]
            .spacing(10),
        )
        .padding(14)
        .width(Length::Fill)
        .style(theme::card_style(p, false)),
        text(format!("ID: {}", inst.id)).size(12).color(p.text_muted),
        text(format!(
            "Edition: {} · Directory: {}",
            inst.edition,
            inst.instance_dir.as_deref().unwrap_or("(none)")
        ))
        .size(12)
        .color(p.text_muted),
        button(text(app.tr("Change Icon...", "Đổi biểu tượng...")).size(13))
            .on_press(Message::OpenIconPicker {
                target_create: false,
            })
            .padding([8, 14])
            .style(theme::ghost_btn(p, false)),
    ]
    .spacing(10)
    .into()
}

fn view_settings_proxy(app: &App, p: Palette) -> Element<'_, Message> {
    let pw_badge = if app.proxy_password_configured {
        app.tr(
            "Proxy Password: Stored in OS keyring",
            "Mật khẩu Proxy: Đã lưu trong OS keyring",
        )
    } else {
        app.tr("Proxy Password: Not set", "Mật khẩu Proxy: Chưa đặt")
    };
    column![
        view_settings_kv(
            app,
            p,
            &[
                (
                    "proxy_type",
                    "Proxy Type (none / http / https; SOCKS5 unavailable)",
                    "none",
                ),
                ("proxy_host", "Proxy Host", ""),
                ("proxy_port", "Proxy Port", ""),
                ("proxy_user", "Proxy Username", ""),
            ],
        ),
        Space::with_height(4),
        container(text(pw_badge).size(12).color(if app.proxy_password_configured {
            p.accent_text
        } else {
            p.text_muted
        }))
        .padding([5, 10])
        .style(theme::badge_style(
            if app.proxy_password_configured {
                p.accent_soft
            } else {
                p.surface_hover
            },
            if app.proxy_password_configured {
                p.accent_border
            } else {
                p.rail_border
            },
            if app.proxy_password_configured {
                p.accent_text
            } else {
                p.text_muted
            },
        )),
        column![
            text(app.tr(
                "Proxy Password (OS keyring only, never stored in SQLite)",
                "Mật khẩu Proxy (chỉ lưu trong OS keyring, không lưu SQLite)",
            ))
            .size(13)
            .color(p.text_muted),
            row![
                text_input(
                    app.tr(
                        "Leave empty to keep saved password...",
                        "Để trống để giữ mật khẩu đã lưu...",
                    ),
                    &app.proxy_password_draft,
                )
                .on_input(Message::ProxyPasswordDraftChanged)
                .secure(true)
                .size(13)
                .padding([8, 12])
                .width(340)
                .style(theme::input_style(p)),
                button(text(app.tr("Clear Saved", "Xoá mật khẩu")).size(12))
                    .on_press_maybe(
                        app.proxy_password_configured
                            .then_some(Message::ClearProxyPassword),
                    )
                    .padding([8, 12])
                    .style(theme::danger_btn(p)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(4),
        text(app.tr(
            "Click Apply above to validate and apply proxy settings immediately.",
            "Nhấn Áp dụng ở trên để kiểm tra và áp dụng proxy ngay lập tức.",
        ))
        .size(12)
        .color(p.text_muted),
    ]
    .spacing(10)
    .into()
}

fn view_export_modal<'a>(app: &'a App, p: Palette, name: &str) -> Element<'a, Message> {
    let opts = &app.export_opts;
    container(
        column![
            row![
                text(format!("{} — {}", app.tr("Export ZIP", "Xuất ZIP"), truncate(name, 26)))
                    .size(17)
                    .color(p.text)
                    .width(Length::Fill),
                button(ui_icon(ui_icons::UI_CLOSE, 12.0, p.text_soft))
                    .on_press(Message::CloseModal)
                    .padding([4, 6])
                    .style(theme::ghost_btn(p, false)),
            ]
            .align_y(Alignment::Center),
            text(app.tr(
                "Choose which folders and files to include:",
                "Chọn thư mục và tệp muốn đưa vào tệp ZIP:",
            ))
            .size(13)
            .color(p.text_muted),
            checkbox("Mods", opts.include_mods)
                .on_toggle(Message::ExportOptModsToggled)
                .text_size(13),
            checkbox("Config", opts.include_config)
                .on_toggle(Message::ExportOptConfigToggled)
                .text_size(13),
            checkbox(
                app.tr("Resource / Shader / Data Packs", "Gói tài nguyên / Shader / Dữ liệu"),
                opts.include_packs,
            )
            .on_toggle(Message::ExportOptPacksToggled)
            .text_size(13),
            checkbox(
                app.tr("Saves (Worlds)", "Thế giới (Saves)"),
                opts.include_saves,
            )
            .on_toggle(Message::ExportOptSavesToggled)
            .text_size(13),
            checkbox(
                app.tr("Screenshots", "Ảnh chụp màn hình"),
                opts.include_screenshots,
            )
            .on_toggle(Message::ExportOptScreenshotsToggled)
            .text_size(13),
            checkbox("options.txt", opts.include_options_txt)
                .on_toggle(Message::ExportOptOptionsTxtToggled)
                .text_size(13),
            row![
                Space::with_width(Length::Fill),
                button(text(app.tr("Cancel", "Huỷ")).size(13))
                    .on_press(Message::CloseModal)
                    .padding([8, 16])
                    .style(theme::ghost_btn(p, false)),
                button(text(app.tr("Export ZIP", "Xuất ZIP")).size(13).color(Color::WHITE))
                    .on_press(Message::ConfirmExportInstance)
                    .padding([8, 16])
                    .style(theme::primary_btn(p)),
            ]
            .spacing(10),
        ]
        .spacing(10),
    )
    .padding(20)
    .width(420)
    .style(theme::panel_style(p))
    .into()
}

fn view_cf_blocked_modal<'a>(
    app: &'a App,
    p: Palette,
    pack_name: &str,
    downloaded: usize,
    blocked_files: &'a [String],
) -> Element<'a, Message> {
    let mut list = column![].spacing(6);
    for entry in blocked_files {
        list = list.push(
            container(text(entry.clone()).size(12).color(p.text_soft))
                .padding([6, 10])
                .width(Length::Fill)
                .style(theme::card_style(p, false)),
        );
    }

    container(
        column![
            row![
                text(app.tr(
                    "CurseForge Blocked Files",
                    "Tệp CurseForge bị chặn tải",
                ))
                .size(17)
                .color(p.warning)
                .width(Length::Fill),
                button(ui_icon(ui_icons::UI_CLOSE, 12.0, p.text_soft))
                    .on_press(Message::CloseModal)
                    .padding([4, 6])
                    .style(theme::ghost_btn(p, false)),
            ]
            .align_y(Alignment::Center),
            text(format!(
                "\"{}\" installed {downloaded} mod(s), but {} file(s) have third-party downloads disabled on CurseForge:",
                truncate(pack_name, 30),
                blocked_files.len()
            ))
            .size(13)
            .color(p.text_soft),
            scrollable(list).height(220),
            row![
                Space::with_width(Length::Fill),
                button(text(app.tr("Close", "Đóng")).size(13).color(Color::WHITE))
                    .on_press(Message::CloseModal)
                    .padding([8, 16])
                    .style(theme::primary_btn(p)),
            ],
        ]
        .spacing(12),
    )
    .padding(20)
    .width(540)
    .style(theme::panel_style(p))
    .into()
}
