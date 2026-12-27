// SPDX-License-Identifier: GPL-3.0-only
//! Slice N2/N3/N4 views: PrismFork 1.0.2 Servers Hub split layout + New Server modal,
//! Mod Bisect modal, extra Edit Instance tabs, Skins & Capes, and About/News.

use crate::app_state::{fmt_bytes, truncate, App, Message};
use crate::theme::{self, Palette};
use iced::widget::{
    button, checkbox, column, container, mouse_area, pick_list, row, scrollable, text,
    text_editor, text_input, Space,
};
use iced::{Alignment, Background, Border, Color, Element, Length};
use prismfork_core::mod_bisect::BisectOutcome;
use prismfork_core::servers;

pub fn view_edit_extra_tabs<'a>(app: &'a App, p: Palette, tab: crate::app_state::EditTab) -> Element<'a, Message> {
    use crate::app_state::EditTab;
    match tab {
        EditTab::Worlds => {
            let Some(inst) = app.editing_instance() else {
                return Space::new(0, 0).into();
            };
            let mut list = column![].spacing(6);
            if app.edit_worlds.is_empty() {
                list = list.push(
                    text(app.tr("No singleplayer worlds found.", "Chưa có thế giới đơn nào."))
                        .size(14)
                        .color(p.text_muted),
                );
            } else {
                for w in &app.edit_worlds {
                    list = list.push(
                        container(
                            row![
                                column![
                                    text(w.display_name.clone()).size(14).color(p.text),
                                    text(w.file_name.clone()).size(12).color(p.text_muted),
                                ]
                                .spacing(2)
                                .width(Length::Fill),
                                button(text(app.tr("Quick Play", "Chơi ngay")).size(12).color(Color::WHITE))
                                    .on_press(Message::LaunchInstance {
                                        id: inst.id.clone(),
                                        quick_play_world: Some(w.file_name.clone()),
                                        quick_play_server: None,
                                    })
                                    .padding([6, 12])
                                    .style(theme::primary_btn(p)),
                            ]
                            .align_y(Alignment::Center),
                        )
                        .padding(10)
                        .width(Length::Fill)
                        .style(theme::card_style(p, false)),
                    );
                }
            }
            scrollable(list).height(Length::Fill).into()
        }
        EditTab::Servers => {
            let Some(inst) = app.editing_instance() else {
                return Space::new(0, 0).into();
            };
            let mut list = column![].spacing(6);
            if app.edit_servers.is_empty() {
                list = list.push(
                    text(app.tr("No saved multiplayer servers in servers.dat.", "Chưa có máy chủ trong servers.dat."))
                        .size(14)
                        .color(p.text_muted),
                );
            } else {
                for (name, ip) in &app.edit_servers {
                    list = list.push(
                        container(
                            row![
                                column![
                                    text(name.clone()).size(14).color(p.text),
                                    text(ip.clone()).size(12).color(p.text_muted),
                                ]
                                .spacing(2)
                                .width(Length::Fill),
                                button(text(app.tr("Join", "Vào ngay")).size(12).color(Color::WHITE))
                                    .on_press(Message::LaunchInstance {
                                        id: inst.id.clone(),
                                        quick_play_world: None,
                                        quick_play_server: Some(ip.clone()),
                                    })
                                    .padding([6, 12])
                                    .style(theme::primary_btn(p)),
                            ]
                            .align_y(Alignment::Center),
                        )
                        .padding(10)
                        .width(Length::Fill)
                        .style(theme::card_style(p, false)),
                    );
                }
            }
            scrollable(list).height(Length::Fill).into()
        }
        EditTab::Screenshots => {
            let mut list = column![].spacing(6);
            if app.edit_screenshots.is_empty() {
                list = list.push(
                    text(app.tr("No screenshots yet.", "Chưa có ảnh chụp màn hình nào."))
                        .size(14)
                        .color(p.text_muted),
                );
            } else {
                for s in &app.edit_screenshots {
                    list = list.push(
                        container(
                            row![
                                column![
                                    text(s.file_name.clone()).size(14).color(p.text),
                                    text(fmt_bytes(s.size_bytes)).size(12).color(p.text_muted),
                                ]
                                .spacing(2)
                                .width(Length::Fill),
                                button(text(app.tr("Open", "Mở")).size(12))
                                    .on_press(Message::OpenScreenshot(s.file_name.clone()))
                                    .padding([6, 12])
                                    .style(theme::ghost_btn(p, false)),
                            ]
                            .align_y(Alignment::Center),
                        )
                        .padding(10)
                        .width(Length::Fill)
                        .style(theme::card_style(p, false)),
                    );
                }
            }
            scrollable(list).height(Length::Fill).into()
        }
        EditTab::OtherLogs => {
            let mut files_col = column![].spacing(6).width(220);
            if app.other_logs.is_empty() {
                files_col = files_col.push(
                    text(app.tr("No logs found.", "Không có file log.")).size(13).color(p.text_muted),
                );
            } else {
                for f in &app.other_logs {
                    let active = app.selected_other_log.as_deref() == Some(f.as_str());
                    files_col = files_col.push(
                        button(text(truncate(f, 24)).size(12))
                            .on_press(Message::SelectOtherLog(f.clone()))
                            .width(Length::Fill)
                            .padding([7, 10])
                            .style(theme::nav_btn(p, active)),
                    );
                }
            }
            row![
                scrollable(files_col).height(Length::Fill),
                scrollable(
                    container(text(app.edit_log_text.clone()).size(12).color(p.text_soft))
                        .padding(12)
                        .width(Length::Fill)
                        .style(theme::card_style(p, false)),
                )
                .width(Length::Fill)
                .height(Length::Fill),
            ]
            .spacing(12)
            .height(Length::Fill)
            .into()
        }
        _ => Space::new(0, 0).into(),
    }
}

pub fn view_mod_bisect_modal(app: &App, p: Palette) -> Element<'_, Message> {
    let body: Element<'_, Message> = match &app.bisect_state {
        None => column![
            text(app.tr(
                "Binary-search through enabled mods to find which one causes crashes.",
                "Tìm nhanh mod gây crash bằng thuật toán chia đôi (binary search)."
            ))
            .size(14)
            .color(p.text_soft),
            button(text(app.tr("Start Bisect", "Bắt đầu Bisect")).size(14).color(Color::WHITE))
                .on_press(Message::BisectStart)
                .padding([9, 18])
                .style(theme::primary_btn(p)),
        ]
        .spacing(12)
        .into(),
        Some(st) => {
            let outcome_view: Element<'_, Message> = match &st.outcome {
                BisectOutcome::InProgress => column![
                    text(format!(
                        "{} {} · {} {}",
                        app.tr("Step", "Bước"),
                        st.step,
                        st.suspects.len(),
                        app.tr("suspect(s) remaining", "mod nghi ngờ còn lại")
                    ))
                    .size(14)
                    .color(p.accent_text),
                    text(format!(
                        "{}: {}",
                        app.tr("Active batch enabled", "Đang bật nhóm thử"),
                        st.active_batch.len()
                    ))
                    .size(13)
                    .color(p.text_muted),
                    text(app.tr(
                        "Launch the game now, then report whether it crashed or ran fine:",
                        "Chạy game thử rồi chọn kết quả bên dưới:"
                    ))
                    .size(13)
                    .color(p.text_soft),
                    row![
                        button(text(app.tr("It Crashed", "Bị Crash")).size(13))
                            .on_press(Message::BisectStep(true))
                            .padding([8, 16])
                            .style(theme::danger_btn(p)),
                        button(text(app.tr("It Worked", "Chạy ổn")).size(13).color(Color::WHITE))
                            .on_press(Message::BisectStep(false))
                            .padding([8, 16])
                            .style(theme::primary_btn(p)),
                    ]
                    .spacing(10),
                ]
                .spacing(10)
                .into(),
                BisectOutcome::FoundSuspect(name) => column![
                    text(app.tr("Likely Culprit Found!", "Đã tìm ra mod nghi phạm!"))
                        .size(16)
                        .color(p.warning),
                    text(name.clone()).size(15).color(p.text),
                ]
                .spacing(8)
                .into(),
                BisectOutcome::NoSuspectFound => text(app.tr(
                    "No single crashing mod could be isolated.",
                    "Không tách được 1 mod duy nhất gây lỗi."
                ))
                .size(14)
                .color(p.text_muted)
                .into(),
            };
            column![
                outcome_view,
                button(text(app.tr("Restore All Mods & Exit", "Khôi phục toàn bộ mod")).size(13))
                    .on_press(Message::BisectRestore)
                    .padding([8, 14])
                    .style(theme::ghost_btn(p, false)),
            ]
            .spacing(14)
            .into()
        }
    };

    container(
        column![
            row![
                text(app.tr("Find Crashing Mod (Bisect)", "Tìm mod gây crash (Bisect)"))
                    .size(18)
                    .color(p.text)
                    .width(Length::Fill),
                button(text(app.tr("Close", "Đóng")).size(13))
                    .on_press(Message::CloseModal)
                    .padding([6, 12])
                    .style(theme::ghost_btn(p, false)),
            ]
            .align_y(Alignment::Center),
            body,
        ]
        .spacing(14),
    )
    .padding(20)
    .width(520)
    .style(theme::panel_style(p))
    .into()
}

/// Exact PrismFork 1.0.2 2-column Servers Hub layout (matching user's last screenshot).
pub fn view_servers_hub(app: &App, p: Palette) -> Element<'_, Message> {
    let mut left_list = column![].spacing(6);
    if app.servers.is_empty() {
        left_list = left_list.push(
            container(
                text(app.tr("No servers yet.", "Chưa có server nào."))
                    .size(12)
                    .color(p.text_muted),
            )
            .padding(12),
        );
    } else {
        for s in &app.servers {
            let selected = app.selected_server_id.as_deref() == Some(s.id.as_str());
            let running = app.running_server_ids.contains(&s.id);
            let name_el: Element<'_, Message> = if running {
                let dot = container(Space::new(7, 7)).style(move |_| container::Style {
                    background: Some(Background::Color(p.accent_text)),
                    border: Border {
                        radius: 4.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                });
                row![
                    text(truncate(&s.name, 22)).size(13).color(p.accent_text),
                    dot,
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into()
            } else {
                text(truncate(&s.name, 22)).size(13).color(p.text).into()
            };
            let card = container(
                column![
                    name_el,
                    text(format!("{} · {} · :{}", s.server_type, s.mc_version, s.port))
                        .size(11)
                        .color(p.text_muted),
                ]
                .spacing(2),
            )
            .padding([8, 10])
            .width(Length::Fill)
            .style(theme::card_style(p, selected));
            left_list = left_list.push(mouse_area(card).on_press(Message::SelectServer(s.id.clone())));
        }
    }

    let left_sidebar = container(
        column![
            row![
                button(text(app.tr("+ New Server", "+ Tạo Server")).size(12))
                    .on_press(Message::OpenNewServerModal)
                    .width(Length::Fill)
                    .padding([7, 10])
                    .style(theme::dock_action_btn(p)),
                button(text(app.tr("Refresh", "Làm mới")).size(12))
                    .on_press(Message::RefreshServers)
                    .padding([7, 10])
                    .style(theme::dock_action_btn(p)),
            ]
            .spacing(6),
            scrollable(left_list).height(Length::Fill),
        ]
        .spacing(10)
        .height(Length::Fill),
    )
    .padding(10)
    .width(240)
    .height(Length::Fill)
    .style(theme::rail_style(p));

    let selected = app
        .selected_server_id
        .as_deref()
        .and_then(|id| app.servers.iter().find(|s| s.id == id));
    let running = selected.is_some_and(|s| app.running_server_ids.contains(&s.id));
    let lan_ip = servers::local_lan_ip();
    let title = selected
        .map(|s| s.name.clone())
        .unwrap_or_else(|| app.tr("Select or create a local server", "Chọn hoặc tạo máy chủ cục bộ").to_string());

    let status_pill = container(
        text(if running {
            app.tr("Running", "Đang chạy")
        } else {
            app.tr("Stopped", "Đã dừng")
        })
        .size(11)
        .color(if running { p.accent_text } else { p.text_muted }),
    )
    .padding([4, 10])
    .style(theme::badge_style(
        if running { p.accent_soft } else { p.surface_alt },
        if running { p.accent_border } else { p.border },
        if running { p.accent_text } else { p.text_muted },
    ));

    let start_id = selected.map(|s| s.id.clone());
    let join_options: Vec<String> = app
        .instances
        .iter()
        .filter(|i| i.edition == "java")
        .map(|i| i.name.clone())
        .collect();
    let selected_join_name = app
        .srv_join_instance_id
        .as_deref()
        .and_then(|id| app.instances.iter().find(|i| i.id == id))
        .map(|i| i.name.clone())
        .or_else(|| join_options.first().cloned());

    let mut ctrl_row = row![
        button(text(app.tr("Start", "Khởi động")).size(12))
            .on_press_maybe((!running).then_some(start_id.clone()).flatten().map(Message::StartServer))
            .padding([6, 12])
            .style(theme::dock_action_btn(p)),
        button(text(app.tr("Stop", "Dừng")).size(12))
            .on_press_maybe(running.then_some(start_id.clone()).flatten().map(Message::StopServer))
            .padding([6, 12])
            .style(theme::dock_action_btn(p)),
        button(text(app.tr("Force Kill", "Buộc dừng")).size(12))
            .on_press_maybe(running.then_some(start_id.clone()).flatten().map(Message::KillServer))
            .padding([6, 12])
            .style(theme::dock_action_btn(p)),
        button(text(app.tr("Backup World", "Sao lưu")).size(12))
            .on_press_maybe(start_id.clone().map(Message::BackupServer))
            .padding([6, 12])
            .style(theme::dock_action_btn(p)),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if let Some(s) = selected {
        ctrl_row = ctrl_row
            .push(
                button(text(app.tr("Folder", "Thư mục")).size(12))
                    .on_press(Message::OpenServerFolder(s.dir.clone()))
                    .padding([6, 12])
                    .style(theme::dock_action_btn(p)),
            )
            .push(
                button(text(app.tr("Delete", "Xoá")).size(12))
                    .on_press(Message::DeleteServer(s.id.clone()))
                    .padding([6, 12])
                    .style(theme::danger_btn(p)),
            );
    }

    let join_row = row![
        text(app.tr("Join with:", "Vào bằng:")).size(12).color(p.text_muted),
        pick_list(
            join_options,
            selected_join_name,
            Message::ServerJoinInstancePicked,
        )
        .placeholder(app.tr("No Java instance", "Chưa có bản Java"))
        .text_size(12)
        .padding([6, 10])
        .width(Length::Fill)
        .style(theme::pick_style(p)),
        button(text("Join 127.0.0.1").size(12))
            .on_press_maybe(selected.is_some().then_some(Message::JoinLocalServer))
            .padding([6, 12])
            .style(theme::dock_action_btn(p)),
        button(text(format!("Copy LAN ({lan_ip})")).size(12))
            .on_press(Message::CopyLanAddress)
            .padding([6, 12])
            .style(theme::dock_action_btn(p)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let sub_tabs = row![
        button(text("Console").size(12))
            .on_press(Message::ServerTabProps(false))
            .padding([6, 14])
            .style(theme::pill_tab_btn(p, !app.srv_tab_props)),
        button(text("server.properties").size(12))
            .on_press_maybe(selected.is_some().then_some(Message::ServerTabProps(true)))
            .padding([6, 14])
            .style(theme::pill_tab_btn(p, app.srv_tab_props)),
    ]
    .spacing(4);

    let pane_body: Element<'_, Message> = if app.srv_tab_props && selected.is_some() {
        column![
            text_editor(&app.server_props_content)
                .on_action(Message::ServerPropsDraftChanged)
                .size(12)
                .height(Length::Fill),
            row![
                Space::with_width(Length::Fill),
                button(text(app.tr("Save server.properties", "Lưu server.properties")).size(13).color(Color::WHITE))
                    .on_press(Message::SaveServerProps)
                    .padding([7, 16])
                    .style(theme::primary_btn(p)),
            ],
        ]
        .spacing(8)
        .height(Length::Fill)
        .into()
    } else {
        column![
            container(
                scrollable(
                    text(if app.server_log_text.is_empty() {
                        ""
                    } else {
                        &app.server_log_text
                    })
                    .size(12)
                    .color(p.text_soft),
                )
                .width(Length::Fill)
                .height(Length::Fill),
            )
            .padding(12)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::card_style(p, false)),
            row![
                text_input(
                    app.tr(
                        "Type server command and press Enter (e.g. whitelist add Steve)...",
                        "Nhập lệnh máy chủ rồi nhấn Enter (vd: whitelist add Steve)..."
                    ),
                    &app.server_cmd_draft,
                )
                .on_input(Message::ServerCmdDraftChanged)
                .on_submit(Message::SendServerCmd)
                .size(12)
                .padding([8, 12])
                .width(Length::Fill)
                .style(theme::input_style(p)),
                button(text(app.tr("Send", "Gửi")).size(12).color(Color::WHITE))
                    .on_press_maybe(running.then_some(Message::SendServerCmd))
                    .padding([8, 14])
                    .style(theme::primary_btn(p)),
            ]
            .spacing(8),
        ]
        .spacing(8)
        .height(Length::Fill)
        .into()
    };

    let right_pane = container(
        column![
            row![
                text(title).size(19).color(p.text).width(Length::Fill),
                status_pill,
            ]
            .align_y(Alignment::Center),
            ctrl_row,
            join_row,
            sub_tabs,
            pane_body,
        ]
        .spacing(10)
        .height(Length::Fill),
    )
    .padding(14)
    .width(Length::Fill)
    .height(Length::Fill);

    row![left_sidebar, right_pane]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

pub fn view_new_server_modal(app: &App, p: Palette) -> Element<'_, Message> {
    let types = vec![
        "vanilla".to_string(),
        "paper".to_string(),
        "fabric".to_string(),
    ];
    let mc_versions: Vec<String> = app
        .mojang_versions
        .iter()
        .filter(|v| v.version_type == "release")
        .map(|v| v.id.clone())
        .collect();
    let ram_presets = vec![
        "1024".to_string(),
        "2048".to_string(),
        "4096".to_string(),
        "6144".to_string(),
        "8192".to_string(),
    ];

    container(
        column![
            row![
                text(app.tr("Create Local Minecraft Server", "Tạo máy chủ Minecraft cục bộ"))
                    .size(18)
                    .color(p.text)
                    .width(Length::Fill),
                button(text(app.tr("Close", "Đóng")).size(12))
                    .on_press(Message::CloseModal)
                    .padding([6, 12])
                    .style(theme::ghost_btn(p, false)),
            ]
            .align_y(Alignment::Center),
            column![
                text(app.tr("Server Name", "Tên máy chủ")).size(12).color(p.text_muted),
                text_input("My Survival Server", &app.srv_name)
                    .on_input(Message::ServerNameChanged)
                    .size(13)
                    .padding([8, 12])
                    .width(Length::Fill)
                    .style(theme::input_style(p)),
            ]
            .spacing(4),
            row![
                column![
                    text(app.tr("Server Type", "Loại máy chủ")).size(12).color(p.text_muted),
                    pick_list(types, Some(app.srv_type.clone()), Message::ServerTypeChanged)
                        .text_size(13)
                        .padding([8, 12])
                        .width(Length::Fill)
                        .style(theme::pick_style(p)),
                ]
                .spacing(4)
                .width(Length::Fill),
                column![
                    text(app.tr("Minecraft Version", "Phiên bản Minecraft")).size(12).color(p.text_muted),
                    pick_list(
                        mc_versions,
                        if app.srv_version.is_empty() {
                            None
                        } else {
                            Some(app.srv_version.clone())
                        },
                        Message::ServerVersionChanged,
                    )
                    .placeholder(app.tr("Loading versions...", "Đang tải phiên bản..."))
                    .text_size(13)
                    .padding([8, 12])
                    .width(Length::Fill)
                    .style(theme::pick_style(p)),
                ]
                .spacing(4)
                .width(Length::Fill),
            ]
            .spacing(12),
            row![
                column![
                    text(app.tr("Memory / RAM (MB) — 2048 MB = 2 GB", "Bộ nhớ RAM (MB) — 2048 MB = 2 GB"))
                        .size(12)
                        .color(p.text_muted),
                    pick_list(ram_presets, Some(app.srv_memory.clone()), Message::ServerMemoryChanged)
                        .text_size(13)
                        .padding([8, 12])
                        .width(Length::Fill)
                        .style(theme::pick_style(p)),
                ]
                .spacing(4)
                .width(Length::Fill),
                column![
                    text(app.tr("Network Port (default 25565)", "Cổng mạng / Port (mặc định 25565)"))
                        .size(12)
                        .color(p.text_muted),
                    text_input("25565", &app.srv_port)
                        .on_input(Message::ServerPortChanged)
                        .size(13)
                        .padding([8, 12])
                        .width(Length::Fill)
                        .style(theme::input_style(p)),
                ]
                .spacing(4)
                .width(Length::Fill),
            ]
            .spacing(12),
            checkbox(
                app.tr(
                    "I accept the Mojang Minecraft Server EULA",
                    "Tôi đồng ý với Mojang Minecraft Server EULA"
                ),
                app.srv_eula,
            )
            .on_toggle(Message::ServerEulaToggled)
            .text_size(13),
            row![
                Space::with_width(Length::Fill),
                button(text(app.tr("Cancel", "Huỷ")).size(13))
                    .on_press(Message::CloseModal)
                    .padding([8, 16])
                    .style(theme::ghost_btn(p, false)),
                button(
                    text(if app.srv_creating {
                        app.tr("Creating...", "Đang tạo...")
                    } else {
                        app.tr("Create Server", "Tạo máy chủ")
                    })
                    .size(13)
                    .color(Color::WHITE),
                )
                .on_press_maybe((!app.srv_creating).then_some(Message::CreateServer))
                .padding([8, 18])
                .style(theme::primary_btn(p)),
            ]
            .spacing(8),
        ]
        .spacing(14),
    )
    .padding(20)
    .width(560)
    .style(theme::panel_style(p))
    .into()
}

pub fn view_server_props_modal<'a>(
    app: &'a App,
    p: Palette,
    server_name: &str,
) -> Element<'a, Message> {
    container(
        column![
            row![
                text(format!("server.properties — {server_name}"))
                    .size(16)
                    .color(p.text)
                    .width(Length::Fill),
                button(text(app.tr("Close", "Đóng")).size(13))
                    .on_press(Message::CloseModal)
                    .padding([6, 12])
                    .style(theme::ghost_btn(p, false)),
            ]
            .align_y(Alignment::Center),
            text_editor(&app.server_props_content)
                .on_action(Message::ServerPropsDraftChanged)
                .size(12)
                .height(340),
            row![
                Space::with_width(Length::Fill),
                button(text(app.tr("Save", "Lưu")).size(13).color(Color::WHITE))
                    .on_press(Message::SaveServerProps)
                    .padding([8, 18])
                    .style(theme::primary_btn(p)),
            ],
        ]
        .spacing(12),
    )
    .padding(20)
    .width(660)
    .style(theme::panel_style(p))
    .into()
}

pub fn view_skins_capes_modal<'a>(
    app: &'a App,
    p: Palette,
    username: &str,
) -> Element<'a, Message> {
    let mut capes_col = column![].spacing(8);
    if app.skin_loading {
        capes_col = capes_col.push(
            text(app.tr("Loading capes...", "Đang tải áo choàng...")).size(13).color(p.accent_text),
        );
    } else if app.skin_capes.is_empty() {
        capes_col = capes_col.push(
            text(app.tr("No capes found for this account.", "Không có áo choàng nào cho tài khoản này."))
                .size(13)
                .color(p.text_muted),
        );
    } else {
        for c in &app.skin_capes {
            let active = c.state.eq_ignore_ascii_case("ACTIVE");
            capes_col = capes_col.push(
                container(
                    row![
                        column![
                            text(c.alias.clone()).size(14).color(p.text),
                            text(c.state.clone())
                                .size(11)
                                .color(if active { p.accent_text } else { p.text_muted }),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        button(
                            text(if active {
                                app.tr("Active", "Đang dùng")
                            } else {
                                app.tr("Equip", "Trang bị")
                            })
                            .size(12)
                            .color(Color::WHITE),
                        )
                        .on_press_maybe((!active).then_some(Message::ApplyCape(c.id.clone())))
                        .padding([6, 12])
                        .style(theme::primary_btn(p)),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding(10)
                .width(Length::Fill)
                .style(theme::card_style(p, active)),
            );
        }
    }

    container(
        column![
            row![
                text(format!("{} — {username}", app.tr("Skins & Capes", "Skin & Áo choàng")))
                    .size(17)
                    .color(p.text)
                    .width(Length::Fill),
                button(text(app.tr("Close", "Đóng")).size(13))
                    .on_press(Message::CloseModal)
                    .padding([6, 12])
                    .style(theme::ghost_btn(p, false)),
            ]
            .align_y(Alignment::Center),
            row![
                checkbox(app.tr("Slim arms (Alex)", "Tay thon (Alex)"), app.skin_slim)
                    .on_toggle(Message::SkinVariantChanged)
                    .text_size(13),
                Space::with_width(Length::Fill),
                button(text(app.tr("Upload Skin (.png)...", "Tải Skin (.png)...")).size(13).color(Color::WHITE))
                    .on_press(Message::UploadSkin)
                    .padding([8, 16])
                    .style(theme::primary_btn(p)),
            ]
            .align_y(Alignment::Center),
            text(app.tr("Owned Capes", "Áo choàng sở hữu")).size(14).color(p.text_muted),
            scrollable(capes_col).height(240),
        ]
        .spacing(12),
    )
    .padding(20)
    .width(560)
    .style(theme::panel_style(p))
    .into()
}

pub fn view_settings_about(app: &App, p: Palette) -> Element<'_, Message> {
    let mut col = column![
        text(format!(
            "PrismFork Native — Unified Edition v{}",
            env!("CARGO_PKG_VERSION")
        ))
        .size(18)
        .color(p.text),
        text(app.tr(
            "Pure Rust GUI powered by iced 0.13 + prismfork-core. Single process, zero WebView2.",
            "Giao diện thuần Rust dùng iced 0.13 + prismfork-core. 1 tiến trình duy nhất, không WebView2."
        ))
        .size(13)
        .color(p.text_muted),
        row![
            button(text(app.tr("Check for Updates", "Kiểm tra cập nhật")).size(13).color(Color::WHITE))
                .on_press(Message::CheckUpdates)
                .padding([8, 16])
                .style(theme::primary_btn(p)),
            button(
                text(if app.news_loading {
                    app.tr("Loading news...", "Đang tải tin...")
                } else {
                    app.tr("Load Releases News", "Tải tin phát hành")
                })
                .size(13),
            )
            .on_press(Message::LoadNews)
            .padding([8, 14])
            .style(theme::ghost_btn(p, false)),
            button(text("GitHub").size(13))
                .on_press(Message::OpenExternalUrl("https://github.com/oipnioi/prismfork".to_string()))
                .padding([8, 14])
                .style(theme::ghost_btn(p, false)),
        ]
        .spacing(10),
    ]
    .spacing(12);

    if !app.update_status.is_empty() {
        col = col.push(
            text(app.update_status.clone()).size(13).color(p.accent_text),
        );
    }

    for entry in &app.news_entries {
        col = col.push(
            container(
                column![
                    row![
                        text(format!("{} · {}", entry.tag, entry.title))
                            .size(14)
                            .color(p.text)
                            .width(Length::Fill),
                        button(text(app.tr("Open", "Mở")).size(12))
                            .on_press(Message::OpenExternalUrl(entry.url.clone()))
                            .padding([4, 10])
                            .style(theme::ghost_btn(p, false)),
                    ]
                    .align_y(Alignment::Center),
                    text(truncate(&entry.summary, 180)).size(12).color(p.text_muted),
                ]
                .spacing(4),
            )
            .padding(12)
            .width(Length::Fill)
            .style(theme::card_style(p, false)),
        );
    }

    col.into()
}

/// Dedicated 5-tab Edit Window for Bedrock Edition instances (matching PrismFork 1.0.2).
pub fn view_bedrock_edit_instance<'a>(
    app: &'a App,
    p: Palette,
    inst: &'a prismfork_core::db::InstanceRecord,
) -> Element<'a, Message> {
    use crate::app_state::{BedrockEditTab, BedrockPackTab};
    use crate::ui_icons::{self, ui_icon};

    let tabs = [
        (BedrockEditTab::MinecraftLog, ui_icons::UI_LOG, app.tr("Minecraft Log", "Nhật ký game")),
        (BedrockEditTab::BedrockSettings, ui_icons::UI_EDIT, app.tr("Bedrock Settings", "Cài đặt Bedrock")),
        (BedrockEditTab::WorldsAndPacks, ui_icons::UI_FOLDER, app.tr("Worlds & Packs", "Thế giới & Pack")),
        (BedrockEditTab::Notes, ui_icons::UI_NOTES, app.tr("Notes", "Ghi chú")),
        (BedrockEditTab::OtherLogs, ui_icons::UI_LOG, app.tr("Other Logs", "Log khác")),
    ];

    let mut side = column![].spacing(4).width(190);
    for (t, icon_bytes, label) in tabs {
        let active = app.bedrock_edit_tab == t;
        let col = if active { p.accent_text } else { p.text_muted };
        side = side.push(
            button(
                row![ui_icon(icon_bytes, 14.0, col), text(label).size(13)]
                    .spacing(9)
                    .align_y(Alignment::Center),
            )
            .on_press(Message::BedrockEditTabChanged(t))
            .width(Length::Fill)
            .padding([9, 12])
            .style(theme::nav_btn(p, active)),
        );
    }

    let center: Element<'_, Message> = match app.bedrock_edit_tab {
        BedrockEditTab::MinecraftLog => {
            let lq = app.bedrock_log_search.trim().to_ascii_lowercase();
            let filtered = if lq.is_empty() {
                app.edit_log_text.clone()
            } else {
                app.edit_log_text
                    .lines()
                    .filter(|l| l.to_ascii_lowercase().contains(&lq))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            column![
                row![
                    text(app.tr("Minecraft Log", "Nhật ký Minecraft"))
                        .size(16)
                        .color(p.text)
                        .width(Length::Fill),
                    button(text(app.tr("Copy", "Sao chép")).size(12))
                        .on_press(Message::CopyEditLog)
                        .padding([6, 12])
                        .style(theme::dock_action_btn(p)),
                    button(text(app.tr("Clear", "Xoá")).size(12))
                        .on_press(Message::ClearEditLog)
                        .padding([6, 12])
                        .style(theme::dock_action_btn(p)),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                container(
                    scrollable(text(filtered).size(12).color(p.text_soft))
                        .width(Length::Fill)
                        .height(Length::Fill),
                )
                .padding(12)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(theme::card_style(p, false)),
                text_input(app.tr("Search...", "Tìm trong log..."), &app.bedrock_log_search)
                    .on_input(Message::EditLogSearchChanged)
                    .size(12)
                    .padding([7, 12])
                    .width(Length::Fill)
                    .style(theme::input_style(p)),
            ]
            .spacing(10)
            .height(Length::Fill)
            .into()
        }
        BedrockEditTab::BedrockSettings => column![
            text(app.tr("Bedrock Settings", "Cài đặt Bedrock"))
                .size(16)
                .color(p.text),
            row![
                text(app.tr("Package Family:", "Package Family:"))
                    .size(12)
                    .color(p.text_muted)
                    .width(120),
                text_input("Microsoft.MinecraftUWP_8wekyb3d8bbwe", &app.bedrock_family)
                    .on_input(Message::BedrockFamilyChanged)
                    .size(12)
                    .padding([7, 10])
                    .width(Length::Fill)
                    .style(theme::input_style(p)),
                button(text(app.tr("Scan Installed", "Quét đã cài")).size(12))
                    .on_press(Message::ScanInstalledBedrock)
                    .padding([7, 12])
                    .style(theme::dock_action_btn(p)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            row![
                text(app.tr("Launch Mode:", "Chế độ chạy:"))
                    .size(12)
                    .color(p.text_muted)
                    .width(120),
                column![
                    checkbox(
                        "UWP package (AppsFolder)",
                        app.bedrock_is_uwp,
                    )
                    .on_toggle(Message::BedrockUwpToggled)
                    .text_size(12),
                    checkbox("GDK package", app.bedrock_is_gdk)
                        .on_toggle(Message::BedrockGdkToggled)
                        .text_size(12),
                ]
                .spacing(6),
            ]
            .spacing(8),
            row![
                text(app.tr("Install Path:", "Đường dẫn cài:"))
                    .size(12)
                    .color(p.text_muted)
                    .width(120),
                text(if app.bedrock_install_path.is_empty() {
                    "(auto)"
                } else {
                    &app.bedrock_install_path
                })
                .size(12)
                .color(p.text_soft),
            ]
            .spacing(8),
            row![
                text(app.tr("Options:", "Tuỳ chọn:"))
                    .size(12)
                    .color(p.text_muted)
                    .width(120),
                checkbox("Enable Editor Mode", app.bedrock_editor_mode)
                    .on_toggle(Message::BedrockEditorToggled)
                    .text_size(12),
                checkbox("Enable Console", app.bedrock_enable_console)
                    .on_toggle(Message::BedrockConsoleToggled)
                    .text_size(12),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            row![
                text(app.tr("Content & Tools:", "Nội dung & Công cụ:"))
                    .size(12)
                    .color(p.text_muted)
                    .width(120),
                button(text("Import .mcpack/.mcworld...").size(12))
                    .on_press(Message::ImportBedrockContent)
                    .padding([7, 12])
                    .style(theme::dock_action_btn(p)),
                button(text("Open com.mojang").size(12))
                    .on_press(Message::OpenComMojang)
                    .padding([7, 12])
                    .style(theme::dock_action_btn(p)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            container(
                text(app.tr(
                    "Note: raw DLL process injection is not bundled in PrismFork Native for safety. Use Save Changes above to persist Bedrock settings.",
                    "Lưu ý: tính năng tiêm DLL trực tiếp được bỏ qua trong bản thuần Rust để đảm bảo an toàn. Nhấn Save Changes ở trên để lưu cấu hình Bedrock."
                ))
                .size(12)
                .color(p.text_muted),
            )
            .padding(12)
            .width(Length::Fill)
            .style(theme::card_style(p, false)),
            row![
                Space::with_width(Length::Fill),
                button(text(app.tr("Save Changes", "Lưu thay đổi")).size(13).color(Color::WHITE))
                    .on_press(Message::SaveEditInstance)
                    .padding([8, 16])
                    .style(theme::primary_btn(p)),
            ],
        ]
        .spacing(14)
        .into(),
        BedrockEditTab::WorldsAndPacks => {
            let mut items_col = column![].spacing(6);
            if app.bedrock_pack_items.is_empty() {
                items_col = items_col.push(
                    text(app.tr("No items found in this folder.", "Không có mục nào trong thư mục này."))
                        .size(13)
                        .color(p.text_muted),
                );
            } else {
                for name in &app.bedrock_pack_items {
                    items_col = items_col.push(
                        container(text(name.clone()).size(13).color(p.text))
                            .padding(10)
                            .width(Length::Fill)
                            .style(theme::card_style(p, false)),
                    );
                }
            }
            column![
                text(app.tr("Worlds & Packs", "Thế giới & Pack")).size(16).color(p.text),
                row![
                    button(text(app.tr("Worlds", "Thế giới")).size(12))
                        .on_press(Message::BedrockPackTabChanged(BedrockPackTab::Worlds))
                        .padding([6, 12])
                        .style(theme::pill_tab_btn(p, app.bedrock_pack_tab == BedrockPackTab::Worlds)),
                    button(text("Resource Packs").size(12))
                        .on_press(Message::BedrockPackTabChanged(BedrockPackTab::ResourcePacks))
                        .padding([6, 12])
                        .style(theme::pill_tab_btn(p, app.bedrock_pack_tab == BedrockPackTab::ResourcePacks)),
                    button(text("Behavior Packs").size(12))
                        .on_press(Message::BedrockPackTabChanged(BedrockPackTab::BehaviorPacks))
                        .padding([6, 12])
                        .style(theme::pill_tab_btn(p, app.bedrock_pack_tab == BedrockPackTab::BehaviorPacks)),
                ]
                .spacing(6),
                container(scrollable(items_col).height(Length::Fill))
                    .padding(12)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(theme::card_style(p, false)),
                row![
                    button(text("Import .mcworld/.mcpack/.mcaddon...").size(12))
                        .on_press(Message::ImportBedrockContent)
                        .padding([7, 12])
                        .style(theme::dock_action_btn(p)),
                    Space::with_width(Length::Fill),
                    button(text(app.tr("Refresh", "Làm mới")).size(12))
                        .on_press(Message::RefreshBedrockPacks)
                        .padding([7, 12])
                        .style(theme::dock_action_btn(p)),
                    button(text(app.tr("Open Folder", "Mở thư mục")).size(12))
                        .on_press(Message::OpenBedrockPackFolder)
                        .padding([7, 12])
                        .style(theme::dock_action_btn(p)),
                ]
                .spacing(8),
            ]
            .spacing(10)
            .height(Length::Fill)
            .into()
        }
        BedrockEditTab::Notes => column![
            row![
                text(app.tr("Notes", "Ghi chú")).size(16).color(p.text).width(Length::Fill),
                button(text(app.tr("Save", "Lưu")).size(12).color(Color::WHITE))
                    .on_press(Message::SaveEditInstance)
                    .padding([6, 14])
                    .style(theme::primary_btn(p)),
            ]
            .align_y(Alignment::Center),
            text_editor(&app.edit_notes_content)
                .on_action(Message::EditNotesAction)
                .size(13)
                .height(Length::Fill),
        ]
        .spacing(10)
        .height(Length::Fill)
        .into(),
        BedrockEditTab::OtherLogs => {
            let mut files_col = column![].spacing(6).width(200);
            for f in &app.other_logs {
                let active = app.selected_other_log.as_deref() == Some(f.as_str());
                files_col = files_col.push(
                    button(text(truncate(f, 22)).size(12))
                        .on_press(Message::SelectOtherLog(f.clone()))
                        .width(Length::Fill)
                        .padding([7, 10])
                        .style(theme::nav_btn(p, active)),
                );
            }
            column![
                row![
                    text(app.tr("Other Logs", "Log khác")).size(16).color(p.text).width(Length::Fill),
                    button(text(app.tr("Copy", "Sao chép")).size(12))
                        .on_press(Message::CopyEditLog)
                        .padding([6, 12])
                        .style(theme::dock_action_btn(p)),
                    button(text(app.tr("Reload", "Tải lại")).size(12))
                        .on_press(Message::LoadEditLog)
                        .padding([6, 12])
                        .style(theme::dock_action_btn(p)),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                row![
                    container(scrollable(files_col).height(Length::Fill))
                        .padding(6)
                        .height(Length::Fill)
                        .style(theme::card_style(p, false)),
                    container(
                        scrollable(text(app.edit_log_text.clone()).size(12).color(p.text_soft))
                            .width(Length::Fill)
                            .height(Length::Fill),
                    )
                    .padding(12)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(theme::card_style(p, false)),
                ]
                .spacing(10)
                .height(Length::Fill),
            ]
            .spacing(10)
            .height(Length::Fill)
            .into()
        }
    };

    let footer = container(
        row![
            button(text(app.tr("Help", "Trợ giúp")).size(12))
                .on_press(Message::SettingsTabChanged(crate::app_state::SettingsTab::About))
                .padding([7, 14])
                .style(theme::dock_action_btn(p)),
            Space::with_width(Length::Fill),
            button(text(app.tr("Launch", "Chơi ngay")).size(12).color(Color::WHITE))
                .on_press(Message::LaunchInstance {
                    id: inst.id.clone(),
                    quick_play_world: None,
                    quick_play_server: None,
                })
                .padding([7, 16])
                .style(theme::primary_btn(p)),
            button(text(app.tr("Kill", "Dừng")).size(12))
                .on_press(Message::KillInstance(inst.id.clone()))
                .padding([7, 14])
                .style(theme::dock_action_btn(p)),
            button(text(app.tr("Close", "Đóng")).size(12))
                .on_press(Message::CloseEditInstance)
                .padding([7, 14])
                .style(theme::dock_action_btn(p)),
        ]
        .spacing(8),
    )
    .padding([10, 16])
    .width(Length::Fill)
    .style(theme::header_style(p));

    column![
        row![
            container(side)
                .padding(10)
                .height(Length::Fill)
                .style(theme::panel_style(p)),
            container(center)
                .padding(16)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(theme::panel_style(p)),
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

pub fn view_rename_modal<'a>(app: &'a App, p: Palette, draft: &str) -> Element<'a, Message> {
    container(
        column![
            text(app.tr("Rename Instance", "Đổi tên bản chơi"))
                .size(17)
                .color(p.text),
            text_input(app.tr("New instance name...", "Tên bản chơi mới..."), draft)
                .on_input(Message::RenameDraftChanged)
                .on_submit(Message::ConfirmRenameInstance)
                .size(13)
                .padding([8, 12])
                .style(theme::input_style(p)),
            row![
                Space::with_width(Length::Fill),
                button(text(app.tr("Cancel", "Huỷ")).size(13))
                    .on_press(Message::CloseModal)
                    .padding([8, 16])
                    .style(theme::ghost_btn(p, false)),
                button(text("OK").size(13).color(Color::WHITE))
                    .on_press(Message::ConfirmRenameInstance)
                    .padding([8, 20])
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
