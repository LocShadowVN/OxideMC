use crate::app::{InstanceSubTab, Message, OxideApp};
use crate::theme::{
    Palette, card_style, danger_button, input_style, primary_button, secondary_button, subtle_box,
};
use crate::views::{divider, format_bytes, pill};
use iced::widget::{
    button, column, container, pick_list, row, scrollable, slider, text, text_input, toggler,
};
use iced::{Alignment, Color, Element, Length};
use oxidemc_core::instance::ModLoader;

pub fn view<'a>(app: &'a OxideApp, p: Palette) -> Element<'a, Message> {
    let header = row![
        column![
            text("Quản lý Instances").size(24).color(p.text),
            text("Tạo nhiều phiên bản Minecraft độc lập (Vanilla, Fabric, Quilt, Modpack) và quản lý mod siêu nhanh.")
                .size(13)
                .color(p.text_muted),
        ]
        .spacing(2)
        .width(Length::Fill),
        button(text(if app.show_create_form {
            "Đóng form"
        } else {
            "+ Tạo Instance mới"
        })
        .size(14))
        .padding([10, 16])
        .style(primary_button(p))
        .on_press(Message::ToggleCreateForm),
    ]
    .align_y(Alignment::Center)
    .spacing(12);

    let mut page = column![header].spacing(14).height(Length::Fill);

    if app.show_create_form {
        page = page.push(create_instance_card(app, p));
    }

    // Left: Instances List | Right: Selected Instance Details
    let mut left_list = column![].spacing(8).width(Length::Fill);
    if app.instances.is_empty() {
        left_list = left_list.push(
            container(
                column![
                    text("Chưa có Instance nào").size(15).color(p.text),
                    text("Bấm '+ Tạo Instance mới' hoặc tải Modpack từ Modrinth Store.")
                        .size(12)
                        .color(p.text_muted),
                ]
                .spacing(6),
            )
            .padding(16)
            .width(Length::Fill)
            .style(subtle_box(p)),
        );
    } else {
        for inst in &app.instances {
            let selected = app.selected_instance_id.as_deref() == Some(inst.id.as_str());
            let is_running = app
                .running_game
                .as_ref()
                .map(|r| r.instance_id == inst.id)
                .unwrap_or(false);

            let card_row = column![
                row![
                    text(&inst.name).size(15).color(p.text).width(Length::Fill),
                    if is_running {
                        pill("RUNNING", p.accent, p.on_accent)
                    } else {
                        pill(
                            inst.loader.display_name(),
                            Color::from_rgba(p.info.r, p.info.g, p.info.b, 0.2),
                            p.info,
                        )
                    }
                ]
                .align_y(Alignment::Center)
                .spacing(6),
                row![
                    text(format!("MC {}", inst.mc_version))
                        .size(12)
                        .color(p.text_muted),
                    text("•").size(12).color(p.text_muted),
                    text(format!("{} tracked", inst.tracked_files.len()))
                        .size(12)
                        .color(p.text_muted),
                    text("•").size(12).color(p.text_muted),
                    text(format!("{} phút", inst.total_playtime_secs / 60))
                        .size(12)
                        .color(p.text_muted),
                ]
                .spacing(6),
            ]
            .spacing(6);

            let base_btn = button(card_row)
                .width(Length::Fill)
                .padding(12)
                .on_press(Message::SelectInstance(inst.id.clone()));
            let btn = if selected {
                base_btn.style(crate::theme::nav_button(p, true))
            } else {
                base_btn.style(secondary_button(p))
            };

            left_list = left_list.push(btn);
        }
    }

    let left_panel = container(scrollable(left_list).height(Length::Fill))
        .width(Length::Fixed(300.0))
        .height(Length::Fill)
        .padding(12)
        .style(card_style(p));

    let right_panel: Element<'a, Message> = if let Some(inst) = app.selected_instance() {
        instance_detail_panel(app, inst, p)
    } else {
        container(
            column![
                text("Chọn một Instance để quản lý & khởi chạy").size(16).color(p.text_muted),
                text("Mẹo: Hãy chọn Fabric + 1.21.4 để tải Sodium & hàng nghìn mod cực dễ từ Modrinth.")
                    .size(13)
                    .color(p.text_muted),
            ]
            .spacing(8),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(card_style(p))
        .into()
    };

    page = page.push(
        row![left_panel, right_panel]
            .spacing(16)
            .height(Length::Fill)
            .width(Length::Fill),
    );

    page.into()
}

fn create_instance_card<'a>(app: &'a OxideApp, p: Palette) -> Element<'a, Message> {
    let mc_versions: Vec<String> = if let Some(manifest) = &app.manifest {
        manifest
            .versions
            .iter()
            .filter(|v| app.show_snapshots || v.version_type == "release")
            .take(60)
            .map(|v| v.id.clone())
            .collect()
    } else {
        vec![
            "26.3".into(),
            "26.2".into(),
            "26.1".into(),
            "1.21.4".into(),
            "1.21.1".into(),
            "1.20.4".into(),
            "1.20.1".into(),
            "1.19.4".into(),
            "1.18.2".into(),
            "1.16.5".into(),
            "1.12.2".into(),
        ]
    };

    let loader_picker = pick_list(
        ModLoader::ALL,
        Some(app.new_inst_loader),
        Message::NewInstLoaderSelected,
    )
    .width(Length::Fixed(140.0));

    let version_picker = pick_list(
        mc_versions,
        Some(app.new_inst_mc_version.clone()),
        Message::NewInstVersionSelected,
    )
    .width(Length::Fixed(140.0));

    let loader_ver_widget: Element<'a, Message> = if app.new_inst_loader == ModLoader::Vanilla {
        text("Không cần Loader").size(12).color(p.text_muted).into()
    } else if app.available_loader_versions.is_empty() {
        text("Đang tải bản loader...")
            .size(12)
            .color(p.text_muted)
            .into()
    } else {
        pick_list(
            app.available_loader_versions.clone(),
            app.new_inst_loader_version.clone(),
            Message::NewInstLoaderVerSelected,
        )
        .width(Length::Fixed(150.0))
        .into()
    };

    container(
        column![
            text("Tạo Instance Minecraft mới").size(16).color(p.text),
            row![
                text_input(
                    "Tên Instance (VD: Survival Fabric 1.21)",
                    &app.new_inst_name
                )
                .on_input(Message::NewInstNameChanged)
                .on_submit(Message::CreateInstanceSubmit)
                .style(input_style(p))
                .padding(10)
                .width(Length::Fill),
                version_picker,
                loader_picker,
                loader_ver_widget,
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            row![
                toggler(app.show_snapshots)
                    .label("Hiện phiên bản Snapshot")
                    .on_toggle(Message::ToggleShowSnapshots),
                container("").width(Length::Fill),
                button(text("Tạo Instance").size(14))
                    .padding([8, 20])
                    .style(primary_button(p))
                    .on_press(Message::CreateInstanceSubmit),
            ]
            .align_y(Alignment::Center)
            .spacing(12),
            divider(p),
            row![
                text_input(
                    "Hoặc nhập tệp .mrpack cục bộ (hoặc kéo-thả file .mrpack vào cửa sổ)...",
                    &app.mrpack_import_path
                )
                .on_input(Message::ImportMrpackPathChanged)
                .on_submit(Message::ImportLocalMrpackSubmit)
                .style(input_style(p))
                .padding(8)
                .width(Length::Fill),
                button(text("Nhập .mrpack").size(13))
                    .padding([8, 14])
                    .style(secondary_button(p))
                    .on_press(Message::ImportLocalMrpackSubmit),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(12),
    )
    .padding(16)
    .width(Length::Fill)
    .style(card_style(p))
    .into()
}

fn instance_detail_panel<'a>(
    app: &'a OxideApp,
    inst: &'a oxidemc_core::instance::Instance,
    p: Palette,
) -> Element<'a, Message> {
    let is_this_running = app
        .running_game
        .as_ref()
        .map(|r| r.instance_id == inst.id)
        .unwrap_or(false);

    let play_btn = if is_this_running {
        button(text("■  DỪNG GAME").size(15))
            .padding([12, 24])
            .style(danger_button(p))
            .on_press(Message::StopRunningGame)
    } else if app.busy_launch {
        button(text("Đang chuẩn bị...").size(15))
            .padding([12, 24])
            .style(secondary_button(p))
    } else {
        button(text("▶  CHƠI NGAY").size(15))
            .padding([12, 26])
            .style(primary_button(p))
            .on_press(Message::LaunchInstance(inst.id.clone()))
    };

    let hero = row![
        column![
            row![
                text(&inst.name).size(22).color(p.text),
                pill(
                    format!("MC {}", inst.mc_version),
                    Color::from_rgba(p.accent.r, p.accent.g, p.accent.b, 0.2),
                    p.accent
                ),
                pill(
                    format!(
                        "{}{}",
                        inst.loader.display_name(),
                        inst.loader_version
                            .as_deref()
                            .map(|v| format!(" {v}"))
                            .unwrap_or_default()
                    ),
                    Color::from_rgba(p.info.r, p.info.g, p.info.b, 0.2),
                    p.info
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            text(format!(
                "ID: {} • Đã chơi: {} phút",
                inst.id,
                inst.total_playtime_secs / 60
            ))
            .size(12)
            .color(p.text_muted),
        ]
        .spacing(4)
        .width(Length::Fill),
        play_btn,
    ]
    .align_y(Alignment::Center)
    .spacing(12);

    let quick_actions = row![
        button(text("+ Tải Mod").size(13))
            .padding([8, 12])
            .style(primary_button(p))
            .on_press(Message::JumpToModrinthForInstance),
        button(
            text(if app.boosting_fps {
                "Đang tối ưu..."
            } else {
                "⚡ OxideBoost FPS"
            })
            .size(13)
        )
        .padding([8, 12])
        .style(primary_button(p))
        .on_press(Message::ApplyOxideBoostStack(inst.id.clone())),
        button(text("↻ Cập nhật Mod").size(13))
            .padding([8, 12])
            .style(secondary_button(p))
            .on_press(Message::UpdateInstanceMods(inst.id.clone())),
        button(text("⛁ Backup").size(13))
            .padding([8, 12])
            .style(secondary_button(p))
            .on_press(Message::BackupInstanceWorlds(inst.id.clone())),
        button(text("⬆ Xuất .mrpack").size(13))
            .padding([8, 12])
            .style(secondary_button(p))
            .on_press(Message::ExportInstanceMrpack(inst.id.clone())),
        button(text("⎘ Nhân bản").size(13))
            .padding([8, 12])
            .style(secondary_button(p))
            .on_press(Message::DuplicateInstance(inst.id.clone())),
        button(text("Thư mục").size(13))
            .padding([8, 12])
            .style(secondary_button(p))
            .on_press(Message::OpenInstanceFolder(inst.id.clone())),
        container("").width(Length::Fill),
        button(text("Xóa").size(13))
            .padding([8, 12])
            .style(danger_button(p))
            .on_press(Message::DeleteInstance(inst.id.clone())),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    // RAM, JVM & OxideBoost Runtime quick config
    let jvm_box = container(
        column![
            toggler(inst.oxide_boost)
                .label("Bật OxideBoost Runtime (Java 25 Compact Headers + AOT Cache + ZGC + GPU Threading — không ảnh hưởng gameplay)")
                .on_toggle(Message::ToggleInstanceOxideBoost),
            row![
                text(format!("RAM tối thiểu: {} MB", app.edit_inst_min_ram))
                    .size(12)
                    .color(p.text),
                slider(512..=8192, app.edit_inst_min_ram, Message::InstanceRamMinChanged)
                    .step(256u32)
                    .width(Length::Fill),
                text(format!("RAM tối đa: {} MB", app.edit_inst_max_ram))
                    .size(12)
                    .color(p.text),
                slider(1024..=16384, app.edit_inst_max_ram, Message::InstanceRamMaxChanged)
                    .step(512u32)
                    .width(Length::Fill),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            row![
                text_input("JVM Arguments...", &app.edit_inst_jvm_args)
                    .on_input(Message::InstanceJvmArgsChanged)
                    .style(input_style(p))
                    .padding(8)
                    .width(Length::Fill),
                button(text("Lưu RAM/JVM").size(12))
                    .padding([8, 14])
                    .style(secondary_button(p))
                    .on_press(Message::SaveInstanceSettings),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(8),
    )
    .padding(12)
    .width(Length::Fill)
    .style(subtle_box(p));

    // Installed Content & Worlds Tabs
    let content_tabs = row![
        sub_tab_btn(app, InstanceSubTab::Mods, "Mods", p),
        sub_tab_btn(app, InstanceSubTab::Shaders, "Shaders", p),
        sub_tab_btn(app, InstanceSubTab::ResourcePacks, "Resource Packs", p),
        sub_tab_btn(app, InstanceSubTab::Worlds, "Thế giới (Worlds)", p),
        container("").width(Length::Fill),
        if app.instance_sub_tab == InstanceSubTab::Worlds {
            Element::from(
                text(format!(
                    "{} thế giới • {} backup",
                    app.instance_worlds.len(),
                    app.instance_backups.len()
                ))
                .size(12)
                .color(p.text_muted),
            )
        } else {
            Element::from(
                text_input("Lọc nhanh tệp đã cài...", &app.mod_filter_query)
                    .on_input(Message::ModFilterChanged)
                    .style(input_style(p))
                    .padding([5, 10])
                    .width(Length::Fixed(220.0)),
            )
        },
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut files_col = column![].spacing(6).width(Length::Fill);
    if app.instance_sub_tab == InstanceSubTab::Worlds {
        if app.instance_worlds.is_empty() {
            files_col = files_col.push(
                container(
                    text("Chưa có thế giới nào trong saves/. Khi bạn tạo map trong Minecraft, thế giới sẽ hiển thị ở đây.")
                        .size(13)
                        .color(p.text_muted),
                )
                .padding(14)
                .width(Length::Fill)
                .style(subtle_box(p)),
            );
        } else {
            for w in &app.instance_worlds {
                files_col = files_col.push(
                    container(
                        row![
                            column![
                                text(&w.name).size(14).color(p.text),
                                text(format!("Dung lượng: {}", format_bytes(w.size_bytes)))
                                    .size(11)
                                    .color(p.text_muted),
                            ]
                            .spacing(2)
                            .width(Length::Fill),
                            button(text("⛁ Backup").size(12))
                                .padding([5, 10])
                                .style(secondary_button(p))
                                .on_press(Message::BackupSingleWorld(w.name.clone())),
                            button(text("Xóa").size(12))
                                .padding([5, 10])
                                .style(danger_button(p))
                                .on_press(Message::DeleteWorld(w.name.clone())),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding([8, 12])
                    .width(Length::Fill)
                    .style(subtle_box(p)),
                );
            }
        }

        if !app.instance_backups.is_empty() {
            files_col = files_col.push(divider(p)).push(
                text("Bản sao lưu (.zip) có thể khôi phục:")
                    .size(13)
                    .color(p.info),
            );
            for b in &app.instance_backups {
                files_col = files_col.push(
                    container(
                        row![
                            column![
                                text(&b.filename).size(13).color(p.text),
                                text(format_bytes(b.size_bytes))
                                    .size(11)
                                    .color(p.text_muted),
                            ]
                            .spacing(2)
                            .width(Length::Fill),
                            button(text("↺ Khôi phục").size(12))
                                .padding([5, 12])
                                .style(primary_button(p))
                                .on_press(Message::RestoreWorldBackup(b.path.clone())),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding([8, 12])
                    .width(Length::Fill)
                    .style(subtle_box(p)),
                );
            }
        }
    } else if app.installed_files.is_empty() {
        let tab_label = app
            .instance_sub_tab
            .content_kind()
            .map(|k| k.display_name())
            .unwrap_or("tệp");
        files_col = files_col.push(
            container(
                text(format!(
                    "Chưa có {tab_label} nào trong instance này. Bấm '+ Tải Mod' hoặc '⚡ OxideBoost FPS' để thêm cực nhanh!"
                ))
                .size(13)
                .color(p.text_muted),
            )
            .padding(16)
            .width(Length::Fill)
            .style(subtle_box(p)),
        );
    } else {
        let needle = app.mod_filter_query.to_ascii_lowercase();
        for f in &app.installed_files {
            let title_text = f
                .tracked
                .as_ref()
                .map(|t| format!("{}  [{}]", t.title, t.version_number))
                .unwrap_or_else(|| f.filename.clone());
            if !needle.is_empty()
                && !title_text.to_ascii_lowercase().contains(&needle)
                && !f.filename.to_ascii_lowercase().contains(&needle)
            {
                continue;
            }

            let status_pill = if f.enabled {
                pill(
                    "BẬT",
                    Color::from_rgba(p.accent.r, p.accent.g, p.accent.b, 0.2),
                    p.accent,
                )
            } else {
                pill(
                    "TẮT",
                    Color::from_rgba(p.warn.r, p.warn.g, p.warn.b, 0.2),
                    p.warn,
                )
            };

            let item_row = container(
                row![
                    column![
                        text(title_text).size(13).color(p.text),
                        text(format!("{} • {}", f.filename, format_bytes(f.size_bytes)))
                            .size(11)
                            .color(p.text_muted),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    status_pill,
                    button(text(if f.enabled { "Tắt" } else { "Bật" }).size(12))
                        .padding([5, 10])
                        .style(secondary_button(p))
                        .on_press(Message::ToggleContentFile(f.filename.clone())),
                    button(text("Xóa").size(12))
                        .padding([5, 10])
                        .style(danger_button(p))
                        .on_press(Message::RemoveContentFile(f.filename.clone())),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([8, 12])
            .width(Length::Fill)
            .style(subtle_box(p));

            files_col = files_col.push(item_row);
        }
    }

    container(
        column![
            hero,
            quick_actions,
            jvm_box,
            divider(p),
            content_tabs,
            scrollable(files_col).height(Length::Fill),
        ]
        .spacing(12)
        .height(Length::Fill),
    )
    .padding(18)
    .width(Length::Fill)
    .height(Length::Fill)
    .style(card_style(p))
    .into()
}

fn sub_tab_btn<'a>(
    app: &'a OxideApp,
    tab: InstanceSubTab,
    label: &'static str,
    p: Palette,
) -> Element<'a, Message> {
    let active = app.instance_sub_tab == tab;
    button(text(label).size(13))
        .padding([6, 12])
        .style(crate::theme::nav_button(p, active))
        .on_press(Message::SelectInstanceSubTab(tab))
        .into()
}
