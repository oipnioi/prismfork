// SPDX-License-Identifier: GPL-3.0-only
//! Slice N2 views: Mod Bisect modal, Server Console & properties modal,
//! extra Edit Instance tabs (Worlds/Servers/Screenshots/Other Logs), and About/News.

use crate::app_state::{fmt_bytes, truncate, App, Message};
use crate::theme::{self, Palette};
use iced::widget::{
    button, checkbox, column, container, row, scrollable, text, text_editor, text_input, Space,
};
use iced::{Alignment, Color, Element, Length};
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

pub fn view_server_console_panel(app: &App, p: Palette) -> Element<'_, Message> {
    let Some(srv) = app
        .selected_server_id
        .as_deref()
        .and_then(|id| app.servers.iter().find(|s| s.id == id))
    else {
        return container(
            text(app.tr(
                "Select a server above to start, send console commands, backup worlds, or edit server.properties.",
                "Chọn 1 máy chủ ở trên để khởi động, gửi lệnh console, sao lưu thế giới hoặc sửa server.properties."
            ))
            .size(13)
            .color(p.text_muted),
        )
        .padding(14)
        .width(Length::Fill)
        .style(theme::panel_style(p))
        .into();
    };

    let running = app.running_server_ids.contains(&srv.id);
    let lan_ip = servers::local_lan_ip();
    let ctrl_btn: Element<'_, Message> = if running {
        row![
            button(text(app.tr("Stop", "Dừng êm")).size(13))
                .on_press(Message::StopServer(srv.id.clone()))
                .padding([7, 14])
                .style(theme::ghost_btn(p, true)),
            button(text(app.tr("Kill", "Buộc dừng")).size(13))
                .on_press(Message::KillServer(srv.id.clone()))
                .padding([7, 14])
                .style(theme::danger_btn(p)),
        ]
        .spacing(8)
        .into()
    } else {
        button(text(app.tr("▶ Start Server", "▶ Khởi động")).size(13).color(Color::WHITE))
            .on_press(Message::StartServer(srv.id.clone()))
            .padding([7, 16])
            .style(theme::primary_btn(p))
            .into()
    };

    container(
        column![
            row![
                column![
                    text(srv.name.clone()).size(16).color(p.text),
                    text(format!("LAN: {lan_ip}:{}", srv.port)).size(12).color(p.accent_text),
                ]
                .spacing(2)
                .width(Length::Fill),
                ctrl_btn,
                button(text("server.properties").size(12))
                    .on_press(Message::OpenServerProps(srv.id.clone()))
                    .padding([7, 12])
                    .style(theme::ghost_btn(p, false)),
                button(text(app.tr("Backup", "Sao lưu")).size(12))
                    .on_press(Message::BackupServer(srv.id.clone()))
                    .padding([7, 12])
                    .style(theme::ghost_btn(p, false)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            scrollable(
                container(
                    text(if app.server_log_text.is_empty() {
                        app.tr("Server console output will appear here.", "Log máy chủ sẽ hiển thị tại đây.")
                            .to_string()
                    } else {
                        app.server_log_text.clone()
                    })
                    .size(12)
                    .color(p.text_soft),
                )
                .padding(10)
                .width(Length::Fill)
                .style(theme::card_style(p, false)),
            )
            .height(170),
            row![
                text_input(
                    app.tr("Type command (e.g. say hello, op name)...", "Nhập lệnh (vd: say hello)..."),
                    &app.server_cmd_draft,
                )
                .on_input(Message::ServerCmdDraftChanged)
                .on_submit(Message::SendServerCmd)
                .size(13)
                .padding([7, 12])
                .width(Length::Fill)
                .style(theme::input_style(p)),
                button(text(app.tr("Send", "Gửi")).size(13).color(Color::WHITE))
                    .on_press_maybe(running.then_some(Message::SendServerCmd))
                    .padding([7, 16])
                    .style(theme::primary_btn(p)),
            ]
            .spacing(8),
        ]
        .spacing(10),
    )
    .padding(14)
    .width(Length::Fill)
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
