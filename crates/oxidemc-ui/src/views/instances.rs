use crate::app::{InstanceSubTab, Message, OxideApp};
use crate::theme::{
    Palette, card_style, danger_button, input_style, primary_button, secondary_button, subtle_box,
};
use crate::views::{divider, format_bytes, neutral_tag, pill};
use iced::widget::{
    button, column, container, pick_list, row, scrollable, slider, text, text_input, toggler,
};
use iced::{Alignment, Color, Element, Length};
use oxidemc_core::instance::ModLoader;

pub fn view<'a>(app: &'a OxideApp, p: Palette) -> Element<'a, Message> {
    let i18n = app.i18n();
    let header = row![
        column![
            text("Instances").size(22).color(p.text),
            text(i18n.t(
                "Manage Minecraft instances, mods, worlds, backups, and JVM tuning. Drag & drop .mrpack, .jar, or .zip anytime.",
                "Quản lý phiên bản Minecraft, mod, thế giới, sao lưu và JVM. Kéo-thả tệp .mrpack, .jar hoặc .zip trực tiếp vào cửa sổ."
            ))
            .size(12)
            .color(p.text_muted),
        ]
        .spacing(2)
        .width(Length::Fill),
        button(
            text(if app.show_create_form {
                i18n.t("Close", "Đóng")
            } else {
                i18n.t("+ New Instance", "+ Tạo Instance")
            })
            .size(13)
        )
        .padding([8, 14])
        .style(primary_button(p))
        .on_press(Message::ToggleCreateForm),
    ]
    .align_y(Alignment::Center)
    .spacing(12);

    let mut page = column![header].spacing(14).height(Length::Fill);

    if app.show_create_form {
        page = page.push(create_instance_card(app, p));
    }

    // Left: Instances List with quick search
    let mut left_list = column![].spacing(8).width(Length::Fill);
    let inst_needle = app.instance_search.to_ascii_lowercase();
    let filtered_instances: Vec<_> = app
        .instances
        .iter()
        .filter(|inst| {
            inst_needle.is_empty()
                || inst.name.to_ascii_lowercase().contains(&inst_needle)
                || inst.mc_version.to_ascii_lowercase().contains(&inst_needle)
                || inst
                    .loader
                    .display_name()
                    .to_ascii_lowercase()
                    .contains(&inst_needle)
        })
        .collect();

    if app.instances.is_empty() {
        left_list = left_list.push(
            container(
                column![
                    text(i18n.t("No Instances yet", "Chưa có Instance nào"))
                        .size(15)
                        .color(p.text),
                    text(i18n.t(
                        "Click '+ New Instance' above or install a Modpack from Modrinth.",
                        "Bấm '+ Tạo Instance' hoặc tải Modpack từ Modrinth Store."
                    ))
                    .size(12)
                    .color(p.text_muted),
                ]
                .spacing(6),
            )
            .padding(16)
            .width(Length::Fill)
            .style(subtle_box(p)),
        );
    } else if filtered_instances.is_empty() {
        left_list = left_list.push(
            container(
                text(i18n.t("No matching instances.", "Không có Instance phù hợp."))
                    .size(12)
                    .color(p.text_muted),
            )
            .padding(12)
            .width(Length::Fill)
            .style(subtle_box(p)),
        );
    } else {
        for inst in filtered_instances {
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
                        pill(i18n.t("Running", "Đang chạy"), p.accent, p.on_accent)
                    } else {
                        neutral_tag(inst.loader.display_name(), p)
                    }
                ]
                .align_y(Alignment::Center)
                .spacing(6),
                row![
                    text(format!("MC {}", inst.mc_version))
                        .size(12)
                        .color(p.text_muted),
                    text("•").size(12).color(p.text_muted),
                    text(format!("{} mods", inst.tracked_files.len()))
                        .size(12)
                        .color(p.text_muted),
                    text("•").size(12).color(p.text_muted),
                    text(format!(
                        "{} {}",
                        inst.total_playtime_secs / 60,
                        i18n.t("min", "phút")
                    ))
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

    let left_panel = container(
        column![
            text_input(
                i18n.t("Filter instances...", "Lọc Instance..."),
                &app.instance_search
            )
            .on_input(Message::InstanceSearchChanged)
            .style(input_style(p))
            .padding(7)
            .width(Length::Fill),
            scrollable(left_list).height(Length::Fill),
        ]
        .spacing(10)
        .height(Length::Fill),
    )
    .width(Length::Fixed(300.0))
    .height(Length::Fill)
    .padding(12)
    .style(card_style(p));

    let right_panel: Element<'a, Message> = if let Some(inst) = app.selected_instance() {
        instance_detail_panel(app, inst, p)
    } else {
        container(
            column![
                text(i18n.t(
                    "Select an Instance to manage & launch",
                    "Chọn một Instance để quản lý & khởi chạy"
                ))
                .size(16)
                .color(p.text_muted),
                text(i18n.t(
                    "Tip: Choose Oxide (Ultra-FPS) or Fabric to install Sodium, Lithium, and thousands of mods from Modrinth.",
                    "Mẹo: Hãy chọn Oxide (Ultra-FPS) hoặc Fabric để tải Sodium & hàng nghìn mod cực dễ từ Modrinth."
                ))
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

fn available_mc_versions(app: &OxideApp) -> Vec<String> {
    if let Some(manifest) = &app.manifest {
        manifest
            .versions
            .iter()
            .filter(|v| app.show_snapshots || v.version_type == "release")
            .take(80)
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
    }
}

fn create_instance_card<'a>(app: &'a OxideApp, p: Palette) -> Element<'a, Message> {
    let i18n = app.i18n();
    let mc_versions = available_mc_versions(app);

    let loader_picker = pick_list(
        ModLoader::SUPPORTED,
        Some(app.new_inst_loader),
        Message::NewInstLoaderSelected,
    )
    .width(Length::Fixed(160.0));

    let version_picker = pick_list(
        mc_versions,
        Some(app.new_inst_mc_version.clone()),
        Message::NewInstVersionSelected,
    )
    .width(Length::Fixed(140.0));

    let loader_ver_widget: Element<'a, Message> = if app.new_inst_loader == ModLoader::Vanilla {
        text(i18n.t("No loader needed", "Không cần Loader"))
            .size(12)
            .color(p.text_muted)
            .into()
    } else if app.available_loader_versions.is_empty() {
        text(i18n.t("Loading loader versions...", "Đang tải bản loader..."))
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
            text(i18n.t("Create New Minecraft Instance", "Tạo Instance Minecraft mới"))
                .size(16)
                .color(p.text),
            row![
                text_input(
                    i18n.t(
                        "Instance Name (e.g. Survival Fabric 26.3)",
                        "Tên Instance (VD: Survival Fabric 26.3)"
                    ),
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
                    .label(i18n.t("Show Snapshot versions", "Hiện phiên bản Snapshot"))
                    .on_toggle(Message::ToggleShowSnapshots),
                container("").width(Length::Fill),
                button(text(i18n.t("Create Instance", "Tạo Instance")).size(14))
                    .padding([8, 20])
                    .style(primary_button(p))
                    .on_press(Message::CreateInstanceSubmit),
            ]
            .align_y(Alignment::Center)
            .spacing(12),
            divider(p),
            row![
                text_input(
                    i18n.t(
                        "Or import a local .mrpack path (or drag & drop .mrpack into this window)...",
                        "Hoặc nhập tệp .mrpack cục bộ (hoặc kéo-thả file .mrpack vào cửa sổ)..."
                    ),
                    &app.mrpack_import_path
                )
                .on_input(Message::ImportMrpackPathChanged)
                .on_submit(Message::ImportLocalMrpackSubmit)
                .style(input_style(p))
                .padding(8)
                .width(Length::Fill),
                button(text(i18n.t("Import .mrpack", "Nhập .mrpack")).size(13))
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
    let i18n = app.i18n();
    let is_this_running = app
        .running_game
        .as_ref()
        .map(|r| r.instance_id == inst.id)
        .unwrap_or(false);

    let play_btn = if is_this_running {
        button(text(i18n.t("Stop Game", "Dừng game")).size(14))
            .padding([10, 22])
            .style(danger_button(p))
            .on_press(Message::StopRunningGame)
    } else if app.busy_launch {
        button(text(i18n.t("Preparing...", "Đang chuẩn bị...")).size(14))
            .padding([10, 22])
            .style(secondary_button(p))
    } else {
        button(text(i18n.t("Launch", "Khởi chạy")).size(14))
            .padding([10, 24])
            .style(primary_button(p))
            .on_press(Message::LaunchInstance(inst.id.clone()))
    };

    let hero = row![
        column![
            row![
                text(&inst.name).size(20).color(p.text),
                neutral_tag(format!("MC {}", inst.mc_version), p),
                neutral_tag(
                    format!(
                        "{}{}",
                        inst.loader.display_name(),
                        inst.loader_version
                            .as_deref()
                            .map(|v| format!(" {v}"))
                            .unwrap_or_default()
                    ),
                    p
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            text(format!(
                "ID: {} • {}: {} {}",
                inst.id,
                i18n.t("Playtime", "Đã chơi"),
                inst.total_playtime_secs / 60,
                i18n.t("min", "phút")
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

    let confirm_del = app.confirm_delete_instance.as_deref() == Some(inst.id.as_str());
    let mut quick_actions = row![
        button(text(i18n.t("Add Mods", "Thêm Mod")).size(12))
            .padding([7, 11])
            .style(secondary_button(p))
            .on_press(Message::JumpToModrinthForInstance),
        button(
            text(if app.boosting_fps {
                i18n.t("Optimizing...", "Đang tối ưu...")
            } else {
                i18n.t("Optimize FPS", "Tối ưu FPS")
            })
            .size(12)
        )
        .padding([7, 11])
        .style(secondary_button(p))
        .on_press(Message::ApplyOxideBoostStack(inst.id.clone())),
        button(
            text(if app.updating_mods {
                i18n.t("Updating...", "Đang cập nhật...")
            } else {
                i18n.t("Update Mods", "Cập nhật Mod")
            })
            .size(12)
        )
        .padding([7, 11])
        .style(secondary_button(p))
        .on_press(Message::UpdateInstanceMods(inst.id.clone())),
        button(
            text(if app.busy_repair {
                i18n.t("Verifying...", "Đang kiểm tra...")
            } else {
                i18n.t("Verify / Repair", "Kiểm tra / Sửa tệp")
            })
            .size(12)
        )
        .padding([7, 11])
        .style(secondary_button(p))
        .on_press(Message::RepairInstance(inst.id.clone())),
        button(text(i18n.t("Backup", "Sao lưu")).size(12))
            .padding([7, 11])
            .style(secondary_button(p))
            .on_press(Message::BackupInstanceWorlds(inst.id.clone())),
        button(text(i18n.t("Export", "Xuất .mrpack")).size(12))
            .padding([7, 11])
            .style(secondary_button(p))
            .on_press(Message::ExportInstanceMrpack(inst.id.clone())),
        button(text(i18n.t("Duplicate", "Nhân bản")).size(12))
            .padding([7, 11])
            .style(secondary_button(p))
            .on_press(Message::DuplicateInstance(inst.id.clone())),
        button(
            text(if app.show_edit_instance {
                i18n.t("Hide Edit", "Ẩn sửa")
            } else {
                i18n.t("Edit", "Sửa")
            })
            .size(12)
        )
        .padding([7, 11])
        .style(secondary_button(p))
        .on_press(Message::ToggleEditInstance),
        button(text(i18n.t("Folder", "Thư mục")).size(12))
            .padding([7, 11])
            .style(secondary_button(p))
            .on_press(Message::OpenInstanceFolder(inst.id.clone())),
        container("").width(Length::Fill),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if confirm_del {
        quick_actions = quick_actions
            .push(
                button(text(i18n.t("Confirm Delete", "Xác nhận xóa")).size(12))
                    .padding([7, 11])
                    .style(danger_button(p))
                    .on_press(Message::DeleteInstance(inst.id.clone())),
            )
            .push(
                button(text(i18n.t("Cancel", "Hủy")).size(12))
                    .padding([7, 11])
                    .style(secondary_button(p))
                    .on_press(Message::CancelDeleteInstance),
            );
    } else {
        quick_actions = quick_actions.push(
            button(text(i18n.t("Delete", "Xóa")).size(12))
                .padding([7, 11])
                .style(danger_button(p))
                .on_press(Message::RequestDeleteInstance(inst.id.clone())),
        );
    }

    // Optional Edit Instance Profile panel
    let edit_panel: Option<Element<'a, Message>> = if app.show_edit_instance {
        let mc_versions = available_mc_versions(app);
        Some(
            container(
                column![
                    text(i18n.t("Edit Instance Profile", "Chỉnh sửa thông tin Instance"))
                        .size(14)
                        .color(p.accent),
                    row![
                        text_input(i18n.t("Instance name", "Tên Instance"), &app.edit_inst_name)
                            .on_input(Message::EditInstNameChanged)
                            .style(input_style(p))
                            .padding(7)
                            .width(Length::Fill),
                        pick_list(
                            mc_versions,
                            Some(app.edit_inst_mc_version.clone()),
                            Message::EditInstVersionSelected
                        )
                        .width(Length::Fixed(130.0)),
                        pick_list(
                            ModLoader::SUPPORTED,
                            Some(app.edit_inst_loader),
                            Message::EditInstLoaderSelected
                        )
                        .width(Length::Fixed(150.0)),
                        text_input(
                            i18n.t("Loader ver (auto)", "Bản loader (tự động)"),
                            &app.edit_inst_loader_version
                        )
                        .on_input(Message::EditInstLoaderVerChanged)
                        .style(input_style(p))
                        .padding(7)
                        .width(Length::Fixed(130.0)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    row![
                        text(i18n.t("Resolution:", "Độ phân giải:"))
                            .size(12)
                            .color(p.text_muted),
                        text_input("Width (e.g. 1280)", &app.edit_inst_width)
                            .on_input(Message::EditInstWidthChanged)
                            .style(input_style(p))
                            .padding(6)
                            .width(Length::Fixed(120.0)),
                        text("×").size(12).color(p.text_muted),
                        text_input("Height (e.g. 720)", &app.edit_inst_height)
                            .on_input(Message::EditInstHeightChanged)
                            .style(input_style(p))
                            .padding(6)
                            .width(Length::Fixed(120.0)),
                        toggler(app.edit_inst_fullscreen)
                            .label(i18n.t("Fullscreen", "Toàn màn hình"))
                            .on_toggle(Message::EditInstFullscreenToggled),
                        container("").width(Length::Fill),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    row![
                        text_input(
                            i18n.t(
                                "Per-instance Java path (optional, overrides global Java)...",
                                "Đường dẫn Java riêng cho Instance (tùy chọn)..."
                            ),
                            &app.edit_inst_java_path
                        )
                        .on_input(Message::EditInstJavaPathChanged)
                        .style(input_style(p))
                        .padding(7)
                        .width(Length::Fill),
                        button(text(i18n.t("Save Profile", "Lưu thông tin")).size(12))
                            .padding([7, 14])
                            .style(primary_button(p))
                            .on_press(Message::SaveInstanceProfile),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                ]
                .spacing(8),
            )
            .padding(12)
            .width(Length::Fill)
            .style(subtle_box(p))
            .into(),
        )
    } else {
        None
    };

    // RAM, JVM & OxideBoost Runtime quick config
    let jvm_box = container(
        column![
            toggler(inst.oxide_boost)
                .label(i18n.t(
                    "Enable OxideBoost Runtime (Java 25 Compact Headers + AOT Cache + ZGC + GPU Threading — zero gameplay changes)",
                    "Bật OxideBoost Runtime (Java 25 Compact Headers + AOT Cache + ZGC + GPU Threading — không ảnh hưởng gameplay)"
                ))
                .on_toggle(Message::ToggleInstanceOxideBoost),
            row![
                text(format!(
                    "{}: {} MB",
                    i18n.t("Min RAM", "RAM tối thiểu"),
                    app.edit_inst_min_ram
                ))
                .size(12)
                .color(p.text),
                slider(512..=8192, app.edit_inst_min_ram, Message::InstanceRamMinChanged)
                    .step(256u32)
                    .width(Length::Fill),
                text(format!(
                    "{}: {} MB",
                    i18n.t("Max RAM", "RAM tối đa"),
                    app.edit_inst_max_ram
                ))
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
                button(text(i18n.t("Save RAM / JVM", "Lưu RAM/JVM")).size(12))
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
        sub_tab_btn(
            app,
            InstanceSubTab::Worlds,
            i18n.t("Worlds", "Thế giới (Worlds)"),
            p
        ),
        container("").width(Length::Fill),
        if app.instance_sub_tab == InstanceSubTab::Worlds {
            Element::from(
                text(format!(
                    "{} {} • {} {}",
                    app.instance_worlds.len(),
                    i18n.t("worlds", "thế giới"),
                    app.instance_backups.len(),
                    i18n.t("backups", "backup")
                ))
                .size(12)
                .color(p.text_muted),
            )
        } else {
            Element::from(
                text_input(
                    i18n.t("Filter installed files...", "Lọc nhanh tệp đã cài..."),
                    &app.mod_filter_query,
                )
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
                    text(i18n.t(
                        "No worlds found in saves/. Once you create a world in Minecraft, it will appear here.",
                        "Chưa có thế giới nào trong saves/. Khi bạn tạo map trong Minecraft, thế giới sẽ hiển thị ở đây."
                    ))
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
                                text(format!(
                                    "{}: {}",
                                    i18n.t("Size", "Dung lượng"),
                                    format_bytes(w.size_bytes)
                                ))
                                .size(11)
                                .color(p.text_muted),
                            ]
                            .spacing(2)
                            .width(Length::Fill),
                            button(text(i18n.t("Backup", "Sao lưu")).size(12))
                                .padding([5, 10])
                                .style(secondary_button(p))
                                .on_press(Message::BackupSingleWorld(w.name.clone())),
                            button(text(i18n.t("Delete", "Xóa")).size(12))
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
                text(i18n.t(
                    "Restorable World Backups (.zip):",
                    "Bản sao lưu (.zip) có thể khôi phục:",
                ))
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
                            button(text(i18n.t("Restore", "Khôi phục")).size(12))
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
            .unwrap_or("files");
        files_col = files_col.push(
            container(
                text(if i18n.is_vi() {
                    format!(
                        "Chưa có {tab_label} nào. Chọn 'Thêm Mod', 'Tối ưu FPS', hoặc kéo-thả tệp .jar/.zip vào cửa sổ."
                    )
                } else {
                    format!(
                        "No {tab_label} installed yet. Click 'Add Mods', 'Optimize FPS', or drag & drop .jar/.zip files here."
                    )
                })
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
                    i18n.t("ON", "BẬT"),
                    Color::from_rgba(p.accent.r, p.accent.g, p.accent.b, 0.2),
                    p.accent,
                )
            } else {
                pill(
                    i18n.t("OFF", "TẮT"),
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
                    button(
                        text(if f.enabled {
                            i18n.t("Disable", "Tắt")
                        } else {
                            i18n.t("Enable", "Bật")
                        })
                        .size(12)
                    )
                    .padding([5, 10])
                    .style(secondary_button(p))
                    .on_press(Message::ToggleContentFile(f.filename.clone())),
                    button(text(i18n.t("Remove", "Xóa")).size(12))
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

    let mut detail_col = column![hero, quick_actions]
        .spacing(12)
        .height(Length::Fill);
    if let Some(ep) = edit_panel {
        detail_col = detail_col.push(ep);
    }
    detail_col = detail_col
        .push(jvm_box)
        .push(divider(p))
        .push(content_tabs)
        .push(scrollable(files_col).height(Length::Fill));

    container(detail_col)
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
