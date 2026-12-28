use crate::app::{InstanceSubTab, Message, OxideApp};
use crate::icons::{self, MonoIcon};
use crate::theme::{
    Palette, banner_style, card_style, danger_button, ghost_button, ghost_danger_button,
    input_style, instance_item_button, primary_button, secondary_button, segmented_bar,
    segmented_tab_button, subtle_box,
};
use crate::views::{divider, format_bytes, neutral_tag, pill};
use iced::widget::{
    button, column, container, pick_list, progress_bar, row, scrollable, slider, text, text_input,
    toggler,
};
use iced::{Alignment, Background, Border, Color, Element, Length};
use oxidemc_boost::BoostPreset;
use oxidemc_core::instance::ModLoader;
use oxidemc_core::java::required_java_major;

pub fn view<'a>(app: &'a OxideApp, p: Palette) -> Element<'a, Message> {
    let i18n = app.i18n();
    let create_toggle_btn = if app.show_create_form {
        button(text(i18n.t("Close", "Đóng")).size(13))
            .padding([9, 16])
            .style(secondary_button(p))
            .on_press(Message::ToggleCreateForm)
    } else {
        button(
            row![
                icons::render(MonoIcon::Plus, 14.0, p.on_accent),
                text(i18n.t("New Instance", "Tạo Instance")).size(13),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([9, 16])
        .style(primary_button(p))
        .on_press(Message::ToggleCreateForm)
    };

    let header = row![
        column![
            text("Instances").size(22).color(p.text),
            text(i18n.t(
                "Manage Minecraft profiles, mods, worlds, and JVM tuning. Drag & drop .mrpack, .jar, or .zip anytime.",
                "Quản lý phiên bản Minecraft, mod, thế giới và JVM. Kéo-thả .mrpack, .jar hoặc .zip trực tiếp vào cửa sổ."
            ))
            .size(12)
            .color(p.text_muted)
            .wrapping(text::Wrapping::WordOrGlyph),
        ]
        .spacing(3)
        .width(Length::Fill),
        create_toggle_btn,
    ]
    .align_y(Alignment::Center)
    .spacing(12);

    let mut page = column![header].spacing(16).height(Length::Fill);

    if app.show_create_form {
        page = page.push(create_instance_card(app, p));
    }

    // Left: Instances List with quick filter
    let mut left_list = column![].spacing(6).width(Length::Fill);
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
                        .size(14)
                        .color(p.text),
                    text(i18n.t(
                        "Create your first profile or install a Modpack from Modrinth.",
                        "Tạo profile đầu tiên hoặc tải nhanh một Modpack từ Modrinth."
                    ))
                    .size(12)
                    .color(p.text_muted),
                    button(text(i18n.t("+ New Instance", "+ Tạo Instance")).size(12))
                        .padding([7, 12])
                        .style(primary_button(p))
                        .on_press(Message::ToggleCreateForm),
                ]
                .spacing(8),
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
            .padding(14)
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

            let active_rail = container("")
                .width(Length::Fixed(3.0))
                .height(Length::Fixed(34.0))
                .style(move |_| container::Style {
                    background: Some(Background::Color(if is_running || selected {
                        p.accent
                    } else {
                        Color::TRANSPARENT
                    })),
                    border: Border {
                        radius: 2.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                });

            let card_row = row![
                active_rail,
                column![
                    row![
                        text(&inst.name)
                            .size(13)
                            .color(p.text)
                            .wrapping(text::Wrapping::WordOrGlyph)
                            .width(Length::Fill),
                        if is_running {
                            pill(i18n.t("LIVE", "CHẠY"), p.accent_soft, p.accent)
                        } else {
                            neutral_tag(inst.loader.display_name(), p)
                        }
                    ]
                    .align_y(Alignment::Center)
                    .spacing(6),
                    row![
                        text(format!("MC {}", inst.mc_version))
                            .size(11)
                            .color(p.text_muted),
                        text("·").size(11).color(p.text_muted),
                        text(format!("{} mods", inst.tracked_files.len()))
                            .size(11)
                            .color(p.text_muted),
                        text("·").size(11).color(p.text_muted),
                        text(format!(
                            "{} {}",
                            inst.total_playtime_secs / 60,
                            i18n.t("min", "phút")
                        ))
                        .size(11)
                        .color(p.text_muted),
                    ]
                    .spacing(5),
                ]
                .spacing(5)
                .width(Length::Fill),
            ]
            .spacing(10)
            .align_y(Alignment::Center);

            let btn = button(card_row)
                .width(Length::Fill)
                .padding([10, 11])
                .style(instance_item_button(p, selected))
                .on_press(Message::SelectInstance(inst.id.clone()));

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
            .padding([8, 10])
            .width(Length::Fill),
            scrollable(left_list).height(Length::Fill),
        ]
        .spacing(10)
        .height(Length::Fill),
    )
    .width(Length::Fixed(246.0))
    .height(Length::Fill)
    .padding(12)
    .clip(true)
    .style(card_style(p));

    let right_panel: Element<'a, Message> = if let Some(inst) = app.selected_instance() {
        instance_detail_panel(app, inst, p)
    } else {
        container(
            column![
                text(i18n.t(
                    "Select an Instance to get started",
                    "Chọn một Instance để quản lý & khởi chạy"
                ))
                .size(16)
                .color(p.text),
                text(i18n.t(
                    "Tip: Use Oxide (Ultra-FPS) or Fabric on Minecraft with Java 22+ to unlock the Rust Native FFM Engine.",
                    "Mẹo: Dùng Oxide (Ultra-FPS) hoặc Fabric với Minecraft chạy Java 22+ để kích hoạt Rust Native FFM Engine."
                ))
                .size(12)
                .color(p.text_muted),
            ]
            .spacing(8)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .padding(24)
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
    .width(Length::Fixed(158.0));

    let version_picker = pick_list(
        mc_versions,
        Some(app.new_inst_mc_version.clone()),
        Message::NewInstVersionSelected,
    )
    .width(Length::Fixed(122.0));

    let loader_ver_widget: Element<'a, Message> = if app.new_inst_loader == ModLoader::Vanilla {
        text(i18n.t("No loader needed", "Không cần Loader"))
            .size(12)
            .color(p.text_muted)
            .into()
    } else if app.available_loader_versions.is_empty() {
        text(i18n.t("Loading versions...", "Đang tải loader..."))
            .size(12)
            .color(p.text_muted)
            .into()
    } else {
        pick_list(
            app.available_loader_versions.clone(),
            app.new_inst_loader_version.clone(),
            Message::NewInstLoaderVerSelected,
        )
        .width(Length::Fixed(140.0))
        .into()
    };

    container(
        column![
            text(i18n.t("Create New Instance", "Tạo Instance mới"))
                .size(15)
                .color(p.text),
            row![
                text_input(
                    i18n.t(
                        "Instance name (e.g. Survival 26.3)",
                        "Tên Instance (VD: Survival 26.3)"
                    ),
                    &app.new_inst_name
                )
                .on_input(Message::NewInstNameChanged)
                .on_submit(Message::CreateInstanceSubmit)
                .style(input_style(p))
                .padding([9, 11])
                .width(Length::Fill),
                version_picker,
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            row![
                loader_picker,
                loader_ver_widget,
                toggler(app.show_snapshots)
                    .label(i18n.t("Show Snapshots", "Hiện bản Snapshot"))
                    .on_toggle(Message::ToggleShowSnapshots),
                button(text(i18n.t("Create Instance", "Tạo Instance")).size(13))
                    .padding([8, 18])
                    .style(primary_button(p))
                    .on_press(Message::CreateInstanceSubmit),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .wrap()
            .vertical_spacing(8),
            divider(p),
            row![
                text_input(
                    i18n.t(
                        "Or import a local .mrpack / CurseForge .zip path (or drag & drop anywhere)...",
                        "Hoặc nhập đường dẫn .mrpack / CurseForge .zip (hoặc kéo-thả vào cửa sổ)..."
                    ),
                    &app.mrpack_import_path
                )
                .on_input(Message::ImportMrpackPathChanged)
                .on_submit(Message::ImportLocalMrpackSubmit)
                .style(input_style(p))
                .padding([8, 10])
                .width(Length::Fill),
                button(text(i18n.t("Import Pack", "Nhập Modpack")).size(12))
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

    let req_java = required_java_major(&inst.mc_version, None);
    let supports_rust_loader = matches!(
        inst.loader,
        ModLoader::Oxide | ModLoader::Fabric | ModLoader::Quilt
    );
    let supports_rust_mc = oxidemc_boost::is_companion_supported_mc_version(&inst.mc_version);
    let rust_tag: Element<'a, Message> =
        if supports_rust_loader && supports_rust_mc && req_java >= 22 {
            pill(
                i18n.t("Rust FFM Ready (ABI v8)", "Mod Rust FFM sẵn sàng (ABI v8)"),
                p.accent_soft,
                p.accent,
            )
        } else if supports_rust_loader {
            neutral_tag(
                format!(
                    "{} (Java {req_java})",
                    i18n.t("JVM Boost Only", "Chỉ tối ưu JVM")
                ),
                p,
            )
        } else {
            neutral_tag(format!("Java {req_java}"), p)
        };

    let play_btn = if is_this_running {
        button(
            row![
                icons::render(MonoIcon::Stop, 14.0, p.on_accent),
                text(i18n.t("Stop Game", "Dừng game")).size(14),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .padding([10, 20])
        .style(danger_button(p))
        .on_press(Message::StopRunningGame)
    } else if app.busy_launch {
        button(text(i18n.t("Preparing...", "Đang chuẩn bị...")).size(14))
            .padding([10, 22])
            .style(secondary_button(p))
    } else {
        button(
            row![
                icons::render(MonoIcon::Play, 14.0, p.on_accent),
                text(i18n.t("Play", "Chơi ngay")).size(14),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .padding([10, 24])
        .style(primary_button(p))
        .on_press(Message::LaunchInstance(inst.id.clone()))
    };

    let hero = column![
        row![
            text(&inst.name)
                .size(20)
                .color(p.text)
                .wrapping(text::Wrapping::WordOrGlyph)
                .width(Length::Fill),
            button(
                row![
                    icons::render(MonoIcon::Edit, 13.0, p.text_secondary),
                    text(if app.show_edit_instance {
                        i18n.t("Hide Edit", "Ẩn sửa")
                    } else {
                        i18n.t("Edit", "Sửa")
                    })
                    .size(12),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([7, 11])
            .style(ghost_button(p))
            .on_press(Message::ToggleEditInstance),
            button(
                row![
                    icons::render(MonoIcon::Folder, 13.0, p.text_secondary),
                    text(i18n.t("Folder", "Thư mục")).size(12),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([7, 11])
            .style(ghost_button(p))
            .on_press(Message::OpenInstanceFolder(inst.id.clone())),
            play_btn,
        ]
        .align_y(Alignment::Center)
        .spacing(6),
        row![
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
            rust_tag,
            text(format!(
                "{}: {} {}  ·  RAM: {}–{} MB",
                i18n.t("Playtime", "Đã chơi"),
                inst.total_playtime_secs / 60,
                i18n.t("min", "phút"),
                app.edit_inst_min_ram,
                app.edit_inst_max_ram,
            ))
            .size(12)
            .color(p.text_muted),
        ]
        .spacing(7)
        .align_y(Alignment::Center)
        .wrap()
        .vertical_spacing(6),
    ]
    .spacing(8);

    // Responsive wrapping action toolbar grouped clearly with monochrome hairline icons
    let primary_actions = row![
        button(
            row![
                icons::render(MonoIcon::Plus, 13.0, p.text_secondary),
                text(i18n.t("Add Mods", "Thêm Mod")).size(12),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([7, 11])
        .style(secondary_button(p))
        .on_press(Message::JumpToModrinthForInstance),
        button(
            row![
                icons::render(MonoIcon::Boost, 13.0, p.accent),
                text(if app.boosting_fps {
                    i18n.t("Optimizing...", "Đang tối ưu...")
                } else {
                    i18n.t("Optimize FPS", "Tối ưu FPS")
                })
                .size(12),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([7, 11])
        .style(secondary_button(p))
        .on_press(Message::ApplyOxideBoostStack(inst.id.clone())),
        button(
            row![
                icons::render(MonoIcon::Refresh, 13.0, p.text_secondary),
                text(if app.updating_mods {
                    i18n.t("Updating...", "Đang cập nhật...")
                } else {
                    i18n.t("Update Mods", "Cập nhật Mod")
                })
                .size(12),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([7, 11])
        .style(secondary_button(p))
        .on_press(Message::UpdateInstanceMods(inst.id.clone())),
        button(
            row![
                icons::render(MonoIcon::Shield, 13.0, p.text_secondary),
                text(if app.busy_repair {
                    i18n.t("Verifying...", "Đang kiểm tra...")
                } else {
                    i18n.t("Verify / Repair", "Kiểm tra / Sửa")
                })
                .size(12),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([7, 11])
        .style(secondary_button(p))
        .on_press(Message::RepairInstance(inst.id.clone())),
        button(text(i18n.t("Safe Mode", "Chế độ An toàn")).size(12))
            .padding([7, 10])
            .style(ghost_button(p))
            .on_press(Message::LaunchInstanceSafeMode(inst.id.clone())),
        button(text(i18n.t("Backup", "Sao lưu")).size(12))
            .padding([7, 10])
            .style(ghost_button(p))
            .on_press(Message::BackupInstanceWorlds(inst.id.clone())),
        button(text(i18n.t("Export", "Xuất .mrpack")).size(12))
            .padding([7, 10])
            .style(ghost_button(p))
            .on_press(Message::ExportInstanceMrpack(inst.id.clone())),
        button(text(i18n.t("Duplicate", "Nhân bản")).size(12))
            .padding([7, 10])
            .style(ghost_button(p))
            .on_press(Message::DuplicateInstance(inst.id.clone())),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .wrap()
    .vertical_spacing(6);

    // Inline live launch progress bar front-and-center when preparing game launch
    let launch_progress_card: Option<Element<'a, Message>> = if app.busy_launch {
        app.active_progress.as_ref().map(|prog| {
            let frac = prog.fraction().clamp(0.0, 1.0);
            let pct = (frac * 100.0).round() as u32;
            let bytes_info = if prog.downloaded_bytes > 0 {
                format!(" · {}", format_bytes(prog.downloaded_bytes))
            } else {
                String::new()
            };
            container(
                column![
                    row![
                        text(&prog.current_label)
                            .size(12)
                            .color(p.text)
                            .wrapping(text::Wrapping::WordOrGlyph)
                            .width(Length::Fill),
                        text(format!("{pct}%{bytes_info}")).size(12).color(p.accent),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    progress_bar(0.0..=1.0, frac).girth(6.0),
                ]
                .spacing(6),
            )
            .padding([10, 14])
            .width(Length::Fill)
            .clip(true)
            .style(subtle_box(p))
            .into()
        })
    } else {
        None
    };

    // Smart low-end hardware advisor (auto-detects iGPU / <=4 threads / <8 GB RAM and offers 1-click 720p + Potato Boost)
    let needs_low_end_tip = app.hardware.is_low_end_hardware()
        && !app.dismissed_hardware_tip
        && (app.active_boost_preset() != BoostPreset::PotatoPc
            || inst.window_width != Some(1280)
            || inst.window_height != Some(720));
    let hardware_advisor: Option<Element<'a, Message>> = if needs_low_end_tip {
        let hw_summary = format!(
            "{} {} · {} · {:.1} GB RAM",
            app.hardware.cpu_threads,
            i18n.t("threads", "luồng CPU"),
            app.hardware.gpu_vendor,
            app.hardware.total_ram_mb as f64 / 1024.0
        );
        Some(
            container(
                row![
                    icons::render(MonoIcon::Info, 16.0, p.text_secondary),
                    column![
                        text(format!(
                            "{} ({hw_summary})",
                            i18n.t("Low-End Hardware Detected", "Phát hiện cấu hình máy yếu / iGPU")
                        ))
                        .size(12)
                        .color(p.text)
                        .wrapping(text::Wrapping::WordOrGlyph),
                        text(i18n.t(
                            "Switching to 1280×720 + Potato PC (Fast Leaves, No Smooth Lighting, Sim Distance 5) cuts GPU pixel load by 2.25× for much smoother FPS.",
                            "Chuyển sang cửa sổ 1280×720 + chế độ Potato PC (tắt Smooth Lighting, lá Fast, Sim Distance 5) giảm 2.25× tải GPU để tăng FPS rõ rệt."
                        ))
                        .size(11)
                        .color(p.text_muted)
                        .wrapping(text::Wrapping::WordOrGlyph),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    button(
                        text(if app.boosting_fps {
                            i18n.t("Applying...", "Đang áp dụng...")
                        } else {
                            i18n.t("Apply 720p Boost", "Bật tối ưu 720p")
                        })
                        .size(12)
                    )
                    .padding([7, 12])
                    .style(primary_button(p))
                    .on_press(Message::ApplyLowEndPreset(inst.id.clone())),
                    button(text(i18n.t("Dismiss", "Ẩn")).size(12))
                        .padding([7, 10])
                        .style(ghost_button(p))
                        .on_press(Message::DismissHardwareTip),
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .wrap()
                .vertical_spacing(6),
            )
            .padding([10, 14])
            .width(Length::Fill)
            .clip(true)
            .style(subtle_box(p))
            .into(),
        )
    } else {
        None
    };

    let confirm_del = app.confirm_delete_instance.as_deref() == Some(inst.id.as_str());
    let delete_strip: Element<'a, Message> = if confirm_del {
        row![
            button(text(i18n.t("Confirm Delete", "Xác nhận xóa")).size(12))
                .padding([6, 12])
                .style(danger_button(p))
                .on_press(Message::DeleteInstance(inst.id.clone())),
            button(text(i18n.t("Cancel", "Hủy")).size(12))
                .padding([6, 11])
                .style(secondary_button(p))
                .on_press(Message::CancelDeleteInstance),
        ]
        .spacing(6)
        .into()
    } else {
        button(text(i18n.t("Delete", "Xóa")).size(12))
            .padding([6, 11])
            .style(ghost_danger_button(p))
            .on_press(Message::RequestDeleteInstance(inst.id.clone()))
            .into()
    };

    // Optional Edit Instance Profile panel
    let edit_panel: Option<Element<'a, Message>> = if app.show_edit_instance {
        let mc_versions = available_mc_versions(app);
        Some(
            container(
                column![
                    row![
                        text(i18n.t("Edit Instance Profile", "Chỉnh sửa thông tin Instance"))
                            .size(13)
                            .color(p.text)
                            .width(Length::Fill),
                        delete_strip,
                    ]
                    .align_y(Alignment::Center),
                    row![
                        text_input(i18n.t("Instance name", "Tên Instance"), &app.edit_inst_name)
                            .on_input(Message::EditInstNameChanged)
                            .style(input_style(p))
                            .padding([7, 10])
                            .width(Length::Fill),
                        pick_list(
                            mc_versions,
                            Some(app.edit_inst_mc_version.clone()),
                            Message::EditInstVersionSelected
                        )
                        .width(Length::Fixed(118.0)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    row![
                        pick_list(
                            ModLoader::SUPPORTED,
                            Some(app.edit_inst_loader),
                            Message::EditInstLoaderSelected
                        )
                        .width(Length::Fixed(148.0)),
                        text_input(
                            i18n.t("Loader ver (auto)", "Loader (tự động)"),
                            &app.edit_inst_loader_version
                        )
                        .on_input(Message::EditInstLoaderVerChanged)
                        .style(input_style(p))
                        .padding([7, 10])
                        .width(Length::Fill),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    row![
                        text(i18n.t("Resolution:", "Độ phân giải:"))
                            .size(12)
                            .color(p.text_muted),
                        text_input("1280", &app.edit_inst_width)
                            .on_input(Message::EditInstWidthChanged)
                            .style(input_style(p))
                            .padding([6, 8])
                            .width(Length::Fixed(80.0)),
                        text("×").size(12).color(p.text_muted),
                        text_input("720", &app.edit_inst_height)
                            .on_input(Message::EditInstHeightChanged)
                            .style(input_style(p))
                            .padding([6, 8])
                            .width(Length::Fixed(80.0)),
                        button(text("720p").size(11))
                            .padding([5, 9])
                            .style(secondary_button(p))
                            .on_press(Message::ApplyResolutionPreset(Some(1280), Some(720))),
                        button(text("900p").size(11))
                            .padding([5, 9])
                            .style(secondary_button(p))
                            .on_press(Message::ApplyResolutionPreset(Some(1600), Some(900))),
                        button(text("1080p").size(11))
                            .padding([5, 9])
                            .style(secondary_button(p))
                            .on_press(Message::ApplyResolutionPreset(Some(1920), Some(1080))),
                        button(text(i18n.t("Auto", "Mặc định")).size(11))
                            .padding([5, 9])
                            .style(ghost_button(p))
                            .on_press(Message::ApplyResolutionPreset(None, None)),
                        toggler(app.edit_inst_fullscreen)
                            .label(i18n.t("Fullscreen", "Toàn màn hình"))
                            .on_toggle(Message::EditInstFullscreenToggled),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center)
                    .wrap()
                    .vertical_spacing(6),
                    row![
                        text_input(
                            i18n.t(
                                "Per-instance Java path (optional; Java 22+ enables Rust FFM mod)...",
                                "Đường dẫn Java riêng (tùy chọn; Java 22+ sẽ bật Mod Rust FFM)..."
                            ),
                            &app.edit_inst_java_path
                        )
                        .on_input(Message::EditInstJavaPathChanged)
                        .style(input_style(p))
                        .padding([7, 10])
                        .width(Length::Fill),
                        button(text(i18n.t("Save Profile", "Lưu thông tin")).size(12))
                            .padding([7, 14])
                            .style(primary_button(p))
                            .on_press(Message::SaveInstanceProfile),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                ]
                .spacing(9),
            )
            .padding(14)
            .width(Length::Fill)
            .style(subtle_box(p))
            .into(),
        )
    } else {
        None
    };

    // Compact collapsible OxideBoost + RAM/JVM card
    let mut jvm_col = column![
        row![
            column![
                toggler(inst.oxide_boost)
                    .label("OxideBoost Runtime")
                    .on_toggle(Message::ToggleInstanceOxideBoost),
                text(i18n.t(
                    "Java 22+ Rust FFM Engine · Tuned G1GC · Compact Headers · GPU Threading",
                    "Mod Rust FFM cho Java 22+ · G1GC tối ưu · Compact Headers · GPU Threading"
                ))
                .size(11)
                .color(p.text_muted)
                .wrapping(text::Wrapping::WordOrGlyph),
            ]
            .spacing(3)
            .width(Length::Fill),
            button(
                text(if app.show_jvm_config {
                    i18n.t("Hide RAM / JVM", "Ẩn RAM / JVM")
                } else {
                    i18n.t("RAM / JVM", "RAM / JVM")
                })
                .size(12)
            )
            .padding([5, 11])
            .style(secondary_button(p))
            .on_press(Message::ToggleJvmConfig),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    ]
    .spacing(10);

    if app.show_jvm_config {
        jvm_col = jvm_col
            .push(divider(p))
            .push(
                row![
                    text(i18n.t("Quick RAM:", "Chọn nhanh RAM:"))
                        .size(12)
                        .color(p.text_muted),
                    button(text("2 GB").size(11))
                        .padding([4, 9])
                        .style(secondary_button(p))
                        .on_press(Message::ApplyRamPreset(1024, 2048)),
                    button(text("3 GB").size(11))
                        .padding([4, 9])
                        .style(secondary_button(p))
                        .on_press(Message::ApplyRamPreset(1024, 3072)),
                    button(text("4 GB").size(11))
                        .padding([4, 9])
                        .style(secondary_button(p))
                        .on_press(Message::ApplyRamPreset(1024, 4096)),
                    button(text("6 GB").size(11))
                        .padding([4, 9])
                        .style(secondary_button(p))
                        .on_press(Message::ApplyRamPreset(2048, 6144)),
                    button(text("8 GB").size(11))
                        .padding([4, 9])
                        .style(secondary_button(p))
                        .on_press(Message::ApplyRamPreset(2048, 8192)),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .wrap()
                .vertical_spacing(6),
            )
            .push(
                row![
                    text(format!(
                        "{}: {} MB",
                        i18n.t("Min RAM", "RAM tối thiểu"),
                        app.edit_inst_min_ram
                    ))
                    .size(12)
                    .color(p.text_secondary)
                    .width(Length::Fixed(145.0)),
                    slider(
                        512..=8192,
                        app.edit_inst_min_ram,
                        Message::InstanceRamMinChanged
                    )
                    .step(256u32)
                    .width(Length::Fill),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .push(
                row![
                    text(format!(
                        "{}: {} MB",
                        i18n.t("Max RAM", "RAM tối đa"),
                        app.edit_inst_max_ram
                    ))
                    .size(12)
                    .color(p.text_secondary)
                    .width(Length::Fixed(145.0)),
                    slider(
                        1024..=16384,
                        app.edit_inst_max_ram,
                        Message::InstanceRamMaxChanged
                    )
                    .step(512u32)
                    .width(Length::Fill),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .push(
                row![
                    text_input("JVM Arguments...", &app.edit_inst_jvm_args)
                        .on_input(Message::InstanceJvmArgsChanged)
                        .style(input_style(p))
                        .padding([8, 10])
                        .width(Length::Fill),
                    button(text(i18n.t("Save RAM / JVM", "Lưu RAM / JVM")).size(12))
                        .padding([8, 14])
                        .style(primary_button(p))
                        .on_press(Message::SaveInstanceSettings),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
    }

    let jvm_box = container(jvm_col)
        .padding([10, 14])
        .width(Length::Fill)
        .style(subtle_box(p));

    // Segmented Installed Content & Worlds Tabs
    let segmented_tabs = container(
        row![
            sub_tab_btn(app, InstanceSubTab::Mods, "Mods", p),
            sub_tab_btn(app, InstanceSubTab::Shaders, "Shaders", p),
            sub_tab_btn(app, InstanceSubTab::ResourcePacks, "Resource Packs", p),
            sub_tab_btn(app, InstanceSubTab::Worlds, i18n.t("Worlds", "Thế giới"), p),
        ]
        .spacing(4),
    )
    .padding(3)
    .style(segmented_bar(p));

    let content_tabs = row![
        segmented_tabs,
        if app.instance_sub_tab == InstanceSubTab::Worlds {
            Element::from(
                text(format!(
                    "{} {} · {} {}",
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
                .padding([6, 10])
                .width(Length::Fixed(190.0)),
            )
        },
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .wrap()
    .vertical_spacing(8);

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
                .padding(16)
                .width(Length::Fill)
                .style(subtle_box(p)),
            );
        } else {
            for w in &app.instance_worlds {
                files_col = files_col.push(
                    container(
                        row![
                            column![
                                text(&w.name).size(13).color(p.text),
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
                                .padding([5, 11])
                                .style(secondary_button(p))
                                .on_press(Message::BackupSingleWorld(w.name.clone())),
                            button(text(i18n.t("Delete", "Xóa")).size(12))
                                .padding([5, 11])
                                .style(ghost_danger_button(p))
                                .on_press(Message::DeleteWorld(w.name.clone())),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding([9, 13])
                    .width(Length::Fill)
                    .style(subtle_box(p)),
                );
            }
        }

        if !app.instance_backups.is_empty() {
            files_col = files_col.push(divider(p)).push(
                text(i18n.t(
                    "Restorable World Backups (.zip)",
                    "Bản sao lưu (.zip) có thể khôi phục",
                ))
                .size(12)
                .color(p.text_secondary),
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
                    .padding([9, 13])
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
            .padding(18)
            .width(Length::Fill)
            .style(subtle_box(p)),
        );
    } else {
        let needle = app.mod_filter_query.to_ascii_lowercase();
        for f in &app.installed_files {
            let title_text = f
                .tracked
                .as_ref()
                .map(|t| format!("{}  ({})", t.title, t.version_number))
                .unwrap_or_else(|| f.filename.clone());
            if !needle.is_empty()
                && !title_text.to_ascii_lowercase().contains(&needle)
                && !f.filename.to_ascii_lowercase().contains(&needle)
            {
                continue;
            }

            let status_pill = if f.enabled {
                pill(i18n.t("ON", "BẬT"), p.accent_soft, p.accent)
            } else {
                pill(
                    i18n.t("OFF", "TẮT"),
                    Color::from_rgba(p.warn.r, p.warn.g, p.warn.b, 0.14),
                    p.warn,
                )
            };

            let item_row = container(
                row![
                    column![
                        text(title_text)
                            .size(13)
                            .color(p.text)
                            .wrapping(text::Wrapping::WordOrGlyph),
                        text(format!("{} · {}", f.filename, format_bytes(f.size_bytes)))
                            .size(11)
                            .color(p.text_muted)
                            .wrapping(text::Wrapping::WordOrGlyph),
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
                        .style(ghost_danger_button(p))
                        .on_press(Message::RemoveContentFile(f.filename.clone())),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([9, 13])
            .width(Length::Fill)
            .style(subtle_box(p));

            files_col = files_col.push(item_row);
        }
    }

    let mut detail_col = column![hero, primary_actions]
        .spacing(12)
        .height(Length::Fill);
    if let Some(lp) = launch_progress_card {
        detail_col = detail_col.push(lp);
    }
    if let Some(diag) = &app.crash_diagnosis {
        detail_col = detail_col.push(
            container(
                column![
                    text(format!(
                        "{}: {}",
                        i18n.t("Crash Diagnosis", "Chẩn đoán lỗi"),
                        diag.title
                    ))
                    .size(13)
                    .color(p.danger)
                    .wrapping(text::Wrapping::WordOrGlyph),
                    text(format!(
                        "{}: {}",
                        i18n.t("Cause", "Nguyên nhân"),
                        diag.cause
                    ))
                    .size(12)
                    .color(p.text)
                    .wrapping(text::Wrapping::WordOrGlyph),
                    text(format!(
                        "{}: {}",
                        i18n.t("Suggested Fix", "Gợi ý khắc phục"),
                        diag.suggestion
                    ))
                    .size(12)
                    .color(p.accent)
                    .wrapping(text::Wrapping::WordOrGlyph),
                    row![
                        button(text(i18n.t("View Errors", "Xem lỗi (Console)")).size(12))
                            .padding([6, 11])
                            .style(secondary_button(p))
                            .on_press(Message::OpenConsoleErrors),
                        button(text(i18n.t("Safe Mode Launch", "Chạy An Toàn")).size(12))
                            .padding([6, 11])
                            .style(primary_button(p))
                            .on_press(Message::LaunchInstanceSafeMode(inst.id.clone())),
                        button(text(i18n.t("Verify / Repair", "Kiểm tra / Sửa")).size(12))
                            .padding([6, 11])
                            .style(secondary_button(p))
                            .on_press(Message::RepairInstance(inst.id.clone())),
                        button(text(i18n.t("Dismiss", "Ẩn")).size(12))
                            .padding([6, 10])
                            .style(ghost_button(p))
                            .on_press(Message::DismissCrashDiagnosis),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .wrap()
                    .vertical_spacing(6),
                ]
                .spacing(6),
            )
            .padding(12)
            .width(Length::Fill)
            .clip(true)
            .style(banner_style(
                p,
                p.danger,
                Color::from_rgba(p.danger.r, p.danger.g, p.danger.b, 0.12),
            )),
        );
    }
    if let Some(adv) = hardware_advisor {
        detail_col = detail_col.push(adv);
    }
    if let Some(ep) = edit_panel {
        detail_col = detail_col.push(ep);
    } else if confirm_del {
        detail_col = detail_col.push(
            container(
                row![
                    text(i18n.t(
                        "Permanently delete this instance and all saves/mods?",
                        "Xóa vĩnh viễn Instance này cùng toàn bộ map và mod?"
                    ))
                    .size(12)
                    .color(p.danger)
                    .width(Length::Fill),
                    button(text(i18n.t("Confirm Delete", "Xác nhận xóa")).size(12))
                        .padding([6, 12])
                        .style(danger_button(p))
                        .on_press(Message::DeleteInstance(inst.id.clone())),
                    button(text(i18n.t("Cancel", "Hủy")).size(12))
                        .padding([6, 11])
                        .style(secondary_button(p))
                        .on_press(Message::CancelDeleteInstance),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([9, 13])
            .width(Length::Fill)
            .style(subtle_box(p)),
        );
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
        .clip(true)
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
    button(text(label).size(12))
        .padding([6, 12])
        .style(segmented_tab_button(p, active))
        .on_press(Message::SelectInstanceSubTab(tab))
        .into()
}
