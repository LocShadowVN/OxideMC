use crate::app::{Message, OxideApp};
use crate::theme::{
    Palette, card_style, input_style, primary_button, secondary_button, subtle_box,
};
use crate::views::{neutral_tag, pill};
use iced::widget::{
    button, column, container, pick_list, row, scrollable, slider, text, text_input, toggler,
};
use iced::{Alignment, Color, Element, Font, Length};
use oxidemc_boost::BoostPreset;
use oxidemc_core::config::ThemeMode;

pub fn view<'a>(app: &'a OxideApp, p: Palette) -> Element<'a, Message> {
    let header = row![
        column![
            text("Cài đặt & Java Runtime").size(24).color(p.text),
            text("Quản lý Java tự động (Adoptium Temurin), RAM mặc định, tốc độ tải song song và giao diện.")
                .size(13)
                .color(p.text_muted),
        ]
        .spacing(4)
        .width(Length::Fill),
        button(text("Lưu cài đặt").size(14))
            .padding([10, 18])
            .style(primary_button(p))
            .on_press(Message::SaveGlobalSettings),
    ]
    .align_y(Alignment::Center);

    // Java Runtime Manager card
    let mut java_list = column![].spacing(6);
    if app.java_runtimes.is_empty() {
        java_list = java_list.push(
            text("Chưa phát hiện Java trên máy. Bấm tải Java 25 (cho MC 26.x+) hoặc Java 21 bên dưới — dùng bản portable cô lập, KHÔNG đụng apt/dpkg nên tránh hoàn toàn dependency hell!")
                .size(13)
                .color(p.warn),
        );
    } else {
        for (idx, rt) in app.java_runtimes.iter().enumerate() {
            let tag = if rt.managed {
                neutral_tag("Portable", p)
            } else {
                neutral_tag("System", p)
            };
            let health_info = app.java_health.get(idx);
            let health_badge = match health_info {
                Some(h) if h.healthy => pill(
                    format!("Deps OK ({})", h.libc),
                    Color::from_rgba(p.accent.r, p.accent.g, p.accent.b, 0.16),
                    p.accent,
                ),
                Some(_) => pill(
                    "Thiếu .so",
                    Color::from_rgba(p.danger.r, p.danger.g, p.danger.b, 0.2),
                    p.danger,
                ),
                None => pill(
                    "OK",
                    Color::from_rgba(p.info.r, p.info.g, p.info.b, 0.16),
                    p.info,
                ),
            };
            let health_hint = health_info
                .map(|h| h.hint.as_str())
                .unwrap_or("Runtime sẵn sàng.");
            java_list = java_list.push(
                container(
                    row![
                        column![
                            row![
                                text(format!("Java {} ({})", rt.major_version, rt.full_version))
                                    .size(13)
                                    .color(p.text),
                                tag,
                                health_badge,
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                            text(rt.path.display().to_string())
                                .font(Font::MONOSPACE)
                                .size(11)
                                .color(p.text_muted),
                            text(health_hint).size(11).color(
                                if health_info.map(|h| h.healthy).unwrap_or(true) {
                                    p.text_muted
                                } else {
                                    p.warn
                                }
                            ),
                        ]
                        .spacing(3)
                        .width(Length::Fill),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding([8, 12])
                .width(Length::Fill)
                .style(subtle_box(p)),
            );
        }
    }

    let java_dl_btn = |major: u32, desc: &'static str| {
        let busy = app.downloading_java == Some(major);
        let label = if busy {
            format!("Đang tải Java {major}...")
        } else {
            format!("Tải Java {major} ({desc})")
        };
        let base = button(text(label).size(12)).padding([8, 12]);
        let btn = if busy {
            base.style(secondary_button(p))
        } else {
            base.style(primary_button(p))
        };
        if app.downloading_java.is_none() {
            btn.on_press(Message::DownloadJavaRuntime(major))
        } else {
            btn
        }
    };

    let java_card = container(
        column![
            row![
                text("Trình quản lý Java Runtime (Adoptium Temurin)")
                    .size(16)
                    .color(p.text)
                    .width(Length::Fill),
                button(text("Quét lại").size(12))
                    .padding([6, 12])
                    .style(secondary_button(p))
                    .on_press(Message::RefreshJavaRuntimes),
            ]
            .align_y(Alignment::Center),
            row![
                java_dl_btn(25, "MC 26.x+"),
                java_dl_btn(21, "MC 1.20.5–1.21.x"),
                java_dl_btn(17, "MC 1.17–1.20.4"),
                java_dl_btn(8, "MC <= 1.16.5"),
            ]
            .spacing(8),
            container(
                text(format!(
                    "Phần cứng phát hiện: {} luồng CPU • {} MB RAM • GPU: {} • GameMode: {} • libc: {}",
                    app.hardware.cpu_threads,
                    app.hardware.total_ram_mb,
                    app.hardware.gpu_vendor,
                    if app.hardware.has_gamemode { "Có" } else { "Không" },
                    oxidemc_core::java::detect_libc_flavor()
                ))
                .size(12)
                .color(p.info),
            )
            .padding([8, 12])
            .width(Length::Fill)
            .style(subtle_box(p)),
            toggler(app.config.auto_download_java)
                .label("Tự động tải đúng phiên bản Java khi bấm Chơi nếu máy chưa cài")
                .on_toggle(Message::AutoDownloadJavaToggled),
            java_list,
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(card_style(p));

    // Performance & JVM defaults
    let native_status = match &app.native_bridge_path {
        Some(p_lib) => format!("Sẵn sàng ({})", p_lib.display()),
        None => {
            "Chưa đặt liboxidemc_native cạnh binary (tự bật trong bản Release/.deb)".to_string()
        }
    };
    let perf_card = container(
        column![
            text("Hiệu năng, OxideBoost & Rust Native FFM")
                .size(16)
                .color(p.text),
            row![
                text("Chế độ tối ưu OxideBoost:")
                    .size(13)
                    .color(p.text)
                    .width(Length::Fixed(240.0)),
                pick_list(
                    BoostPreset::ALL,
                    Some(app.active_boost_preset()),
                    Message::BoostPresetSelected
                )
                .width(Length::Fill),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            container(
                column![
                    row![
                        text(format!(
                            "Rust-in-Minecraft FFM Engine (Greedy Meshing / Fog+Frustum / 3D DDA / Palette): {native_status}"
                        ))
                        .size(12)
                        .color(p.accent)
                        .width(Length::Fill),
                        button(
                            text(if app.benchmark_running {
                                "Đang đo..."
                            } else {
                                "Chạy Benchmark CPU"
                            })
                            .size(12)
                        )
                        .padding([6, 12])
                        .style(secondary_button(p))
                        .on_press(Message::RunNativeBenchmark),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                    text(
                        app.last_benchmark
                            .as_ref()
                            .map(|b| b.summary_line())
                            .unwrap_or_else(|| "Bấm 'Chạy Benchmark CPU' để đo trực tiếp thông lượng nhân Rust trên máy này.".to_string())
                    )
                    .font(Font::MONOSPACE)
                    .size(11)
                    .color(p.info),
                ]
                .spacing(6),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(subtle_box(p)),
            row![
                text(format!(
                    "RAM tối thiểu mặc định: {} MB",
                    app.config.default_min_ram_mb
                ))
                .size(13)
                .color(p.text)
                .width(Length::Fixed(240.0)),
                slider(
                    512..=8192,
                    app.config.default_min_ram_mb,
                    Message::DefaultMinRamChanged
                )
                .step(256u32)
                .width(Length::Fill),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            row![
                text(format!(
                    "RAM tối đa mặc định: {} MB",
                    app.config.default_max_ram_mb
                ))
                .size(13)
                .color(p.text)
                .width(Length::Fixed(240.0)),
                slider(
                    1024..=16384,
                    app.config.default_max_ram_mb,
                    Message::DefaultMaxRamChanged
                )
                .step(512u32)
                .width(Length::Fill),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            row![
                text(format!(
                    "Luồng tải song song: {}",
                    app.config.download_concurrency
                ))
                .size(13)
                .color(p.text)
                .width(Length::Fixed(240.0)),
                slider(2..=24, app.config.download_concurrency as u32, |v| {
                    Message::DownloadConcurrencyChanged(v as usize)
                })
                .width(Length::Fill),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            text("JVM Arguments mặc định:").size(13).color(p.text_muted),
            text_input("JVM flags...", &app.config.default_jvm_args)
                .on_input(Message::DefaultJvmArgsChanged)
                .style(input_style(p))
                .padding(9)
                .width(Length::Fill),
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(card_style(p));

    // Appearance, Automation & Storage
    let general_card = container(
        column![
            text("Giao diện, Automation & Dữ liệu")
                .size(16)
                .color(p.text),
            row![
                text(format!(
                    "Chủ đề hiện tại: {}",
                    match app.config.theme {
                        ThemeMode::Dark => "Tối (Dark Slate + Emerald)",
                        ThemeMode::Light => "Sáng (Light Clean)",
                    }
                ))
                .size(13)
                .color(p.text)
                .width(Length::Fill),
                button(text("Đổi Dark / Light").size(13))
                    .padding([8, 14])
                    .style(secondary_button(p))
                    .on_press(Message::ToggleThemeMode),
            ]
            .align_y(Alignment::Center),
            toggler(app.config.run_automation_hooks)
                .label("Tự động kích hoạt Rhai Hooks (Pre-Launch / Post-Exit / On-Mod-Install)")
                .on_toggle(Message::RunHooksToggled),
            text("Microsoft Azure Client ID (tùy chọn nâng cao cho OAuth):")
                .size(12)
                .color(p.text_muted),
            text_input("Client ID...", &app.config.microsoft_client_id)
                .on_input(Message::MsClientIdChanged)
                .style(input_style(p))
                .padding(9)
                .width(Length::Fill),
            row![
                text(format!("Thư mục dữ liệu: {}", app.ctx.paths.root.display()))
                    .font(Font::MONOSPACE)
                    .size(12)
                    .color(p.text_muted)
                    .width(Length::Fill),
                button(text("Mở thư mục").size(12))
                    .padding([7, 12])
                    .style(secondary_button(p))
                    .on_press(Message::OpenDataDir),
            ]
            .align_y(Alignment::Center)
            .spacing(10),
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(card_style(p));

    // Application Auto-Update card
    let update_status_text = match &app.available_update {
        Some(u) => format!(
            "Có bản mới v{} (hiện tại v{})",
            u.latest_version, u.current_version
        ),
        None => format!("Phiên bản hiện tại: v{}", oxidemc_core::APP_VERSION),
    };
    let mut update_actions = row![
        text(update_status_text)
            .size(13)
            .color(p.text)
            .width(Length::Fill),
        button(
            text(if app.checking_updates {
                "Đang kiểm tra..."
            } else {
                "Kiểm tra cập nhật"
            })
            .size(12)
        )
        .padding([7, 12])
        .style(secondary_button(p))
        .on_press(Message::CheckForUpdatesNow),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if app.available_update.is_some() {
        update_actions = update_actions.push(
            button(
                text(if app.updating_app {
                    "Đang tải..."
                } else {
                    "Tải & Cài đặt"
                })
                .size(12),
            )
            .padding([7, 14])
            .style(primary_button(p))
            .on_press(Message::DownloadAndInstallUpdate),
        );
    }

    let update_card = container(
        column![
            text("Cập nhật ứng dụng (Auto-Update)")
                .size(15)
                .color(p.text),
            update_actions,
            toggler(app.config.auto_check_updates)
                .label("Tự động kiểm tra bản phát hành mới từ GitHub khi mở OxideMC")
                .on_toggle(Message::AutoCheckUpdatesToggled),
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(card_style(p));

    column![
        header,
        scrollable(column![update_card, java_card, perf_card, general_card].spacing(14))
            .height(Length::Fill),
    ]
    .spacing(12)
    .height(Length::Fill)
    .into()
}
