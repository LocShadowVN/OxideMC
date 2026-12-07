use crate::app::{Message, OxideApp};
use crate::i18n::Labeled;
use crate::theme::{
    Palette, card_style, input_style, primary_button, secondary_button, subtle_box,
};
use crate::views::{neutral_tag, pill};
use iced::widget::{
    button, column, container, pick_list, row, scrollable, slider, text, text_input, toggler,
};
use iced::{Alignment, Color, Element, Font, Length};
use oxidemc_boost::BoostPreset;
use oxidemc_core::config::{Language, ThemeMode};

pub fn view<'a>(app: &'a OxideApp, p: Palette) -> Element<'a, Message> {
    let i18n = app.i18n();
    let lang = app.lang();

    let header = row![
        column![
            text(i18n.t("Settings & Java Runtime", "Cài đặt & Java Runtime"))
                .size(24)
                .color(p.text),
            text(i18n.t(
                "Language, appearance, portable Adoptium Java runtimes, OxideBoost engine, and storage.",
                "Ngôn ngữ, giao diện, quản lý Java tự động (Adoptium Temurin), OxideBoost và dữ liệu."
            ))
            .size(13)
            .color(p.text_muted),
        ]
        .spacing(4)
        .width(Length::Fill),
        button(text(i18n.t("Save Settings", "Lưu cài đặt")).size(14))
            .padding([10, 18])
            .style(primary_button(p))
            .on_press(Message::SaveGlobalSettings),
    ]
    .align_y(Alignment::Center);

    // Language & Appearance Card (placed prominently at top)
    let appearance_card = container(
        column![
            text(i18n.t("Language, Appearance & Behavior", "Ngôn ngữ, Giao diện & Hành vi"))
                .size(16)
                .color(p.text),
            row![
                text(i18n.t("Interface Language:", "Ngôn ngữ giao diện:"))
                    .size(13)
                    .color(p.text)
                    .width(Length::Fixed(240.0)),
                pick_list(
                    Language::ALL,
                    Some(app.config.language),
                    Message::LanguageSelected
                )
                .width(Length::Fixed(220.0)),
                container("").width(Length::Fill),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            row![
                text(format!(
                    "{} {}",
                    i18n.t("Theme:", "Chủ đề hiện tại:"),
                    match app.config.theme {
                        ThemeMode::Dark => i18n.t("Dark (Neutral Graphite)", "Tối (Neutral Graphite)"),
                        ThemeMode::Light => i18n.t("Light (Clean)", "Sáng (Light Clean)"),
                    }
                ))
                .size(13)
                .color(p.text)
                .width(Length::Fill),
                button(text(i18n.t("Toggle Dark / Light", "Đổi Dark / Light")).size(13))
                    .padding([8, 14])
                    .style(secondary_button(p))
                    .on_press(Message::ToggleThemeMode),
            ]
            .align_y(Alignment::Center),
            toggler(app.config.auto_open_console_on_launch)
                .label(i18n.t(
                    "Automatically switch to Console tab when launching Minecraft",
                    "Tự động chuyển sang tab Console khi bấm Khởi chạy Minecraft"
                ))
                .on_toggle(Message::AutoOpenConsoleToggled),
            toggler(app.config.run_automation_hooks)
                .label(i18n.t(
                    "Run Rhai Automation Hooks automatically (Pre-Launch / Post-Exit / On-Mod-Install)",
                    "Tự động kích hoạt Rhai Hooks (Pre-Launch / Post-Exit / On-Mod-Install)"
                ))
                .on_toggle(Message::RunHooksToggled),
            row![
                text(format!(
                    "{}: {}",
                    i18n.t("Data Directory", "Thư mục dữ liệu"),
                    app.ctx.paths.root.display()
                ))
                .font(Font::MONOSPACE)
                .size(12)
                .color(p.text_muted)
                .width(Length::Fill),
                button(text(i18n.t("Open Folder", "Mở thư mục")).size(12))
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

    // Java Runtime Manager card
    let mut java_list = column![].spacing(6);
    if app.java_runtimes.is_empty() {
        java_list = java_list.push(
            text(i18n.t(
                "No Java runtime detected yet. Click Download Java 25 (MC 26.x+) or Java 21 below — portable isolated builds with zero system package conflicts.",
                "Chưa phát hiện Java trên máy. Bấm tải Java 25 (cho MC 26.x+) hoặc Java 21 bên dưới — dùng bản portable cô lập, KHÔNG đụng apt/dpkg nên tránh hoàn toàn dependency hell!"
            ))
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
                    i18n.t("Missing .so", "Thiếu .so"),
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
                .unwrap_or(i18n.t("Runtime ready.", "Runtime sẵn sàng."));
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
            format!("{} {major}...", i18n.t("Downloading Java", "Đang tải Java"))
        } else {
            format!("{} {major} ({desc})", i18n.t("Install Java", "Tải Java"))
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
                text(i18n.t(
                    "Java Runtime Manager (Adoptium Temurin)",
                    "Trình quản lý Java Runtime (Adoptium Temurin)"
                ))
                .size(16)
                .color(p.text)
                .width(Length::Fill),
                button(text(i18n.t("Rescan", "Quét lại")).size(12))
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
                    "{}: {} {} • {} MB RAM • GPU: {} • GameMode: {} • libc: {}",
                    i18n.t("Detected Hardware", "Phần cứng phát hiện"),
                    app.hardware.cpu_threads,
                    i18n.t("CPU threads", "luồng CPU"),
                    app.hardware.total_ram_mb,
                    app.hardware.gpu_vendor,
                    if app.hardware.has_gamemode {
                        i18n.t("Available", "Có")
                    } else {
                        i18n.t("No", "Không")
                    },
                    oxidemc_core::java::detect_libc_flavor()
                ))
                .size(12)
                .color(p.info),
            )
            .padding([8, 12])
            .width(Length::Fill)
            .style(subtle_box(p)),
            toggler(app.config.auto_download_java)
                .label(i18n.t(
                    "Auto-download required Java runtime when launching if missing",
                    "Tự động tải đúng phiên bản Java khi bấm Chơi nếu máy chưa cài"
                ))
                .on_toggle(Message::AutoDownloadJavaToggled),
            text(i18n.t(
                "Custom global Java binary path (optional, leave empty for auto-detection):",
                "Đường dẫn binary Java tùy chỉnh (tùy chọn, để trống để tự chọn):"
            ))
            .size(12)
            .color(p.text_muted),
            text_input(
                i18n.t("/path/to/java (optional)", "/duong/dan/toi/java (tùy chọn)"),
                &app.custom_java_input
            )
            .on_input(Message::CustomJavaPathChanged)
            .style(input_style(p))
            .padding(8)
            .width(Length::Fill),
            java_list,
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(card_style(p));

    // Performance & JVM defaults
    let preset_options: Vec<Labeled<BoostPreset>> = BoostPreset::ALL
        .iter()
        .map(|&bp| Labeled::new(bp, bp.label(lang)))
        .collect();
    let active_preset = app.active_boost_preset();
    let selected_preset = Some(Labeled::new(active_preset, active_preset.label(lang)));

    let native_status = match &app.native_bridge_path {
        Some(p_lib) => format!("{} ({})", i18n.t("Ready", "Sẵn sàng"), p_lib.display()),
        None => i18n
            .t(
                "liboxidemc_native not found next to binary (bundled in Release installers)",
                "Chưa đặt liboxidemc_native cạnh binary (tự bật trong bản Release/.deb)",
            )
            .to_string(),
    };
    let companion_status = match &app.companion_mod_path {
        Some(p_jar) => format!("{} ({})", i18n.t("Ready", "Sẵn sàng"), p_jar.display()),
        None => i18n
            .t(
                "Not bundled in dev target (included in Release installers)",
                "Chưa có bản build cục bộ (đóng gói sẵn trong bản Release)",
            )
            .to_string(),
    };

    let perf_card = container(
        column![
            text(i18n.t(
                "Performance, OxideBoost & Rust Native FFM",
                "Hiệu năng, OxideBoost & Rust Native FFM"
            ))
            .size(16)
            .color(p.text),
            row![
                text(i18n.t("OxideBoost Preset:", "Chế độ tối ưu OxideBoost:"))
                    .size(13)
                    .color(p.text)
                    .width(Length::Fixed(240.0)),
                pick_list(preset_options, selected_preset, |item| {
                    Message::BoostPresetSelected(item.value)
                })
                .width(Length::Fill),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            toggler(app.config.enable_aot_cache)
                .label(i18n.t(
                    "Enable Java 25 AOT Cache (40–60% faster restarts, auto-retrains when mods/flags change)",
                    "Bật Java 25 AOT Cache (khởi động nhanh hơn 40–60%, tự làm mới khi đổi mod/JVM)"
                ))
                .on_toggle(Message::EnableAotCacheToggled),
            toggler(app.config.auto_sync_companion_mod)
                .label(i18n.t(
                    "Auto-sync Oxide Companion Mod (Java 25 FFM ABI v4 + Rust Mixins + F3 HUD) for Oxide/Fabric/Quilt instances",
                    "Tự đồng bộ Oxide Companion Mod (Java 25 FFM ABI v4 + Mixin Rust + HUD F3) cho instance Oxide/Fabric/Quilt"
                ))
                .on_toggle(Message::AutoSyncCompanionToggled),
            container(
                column![
                    row![
                        column![
                            text(format!(
                                "Rust Native FFM Engine (ABI v4): {native_status}"
                            ))
                            .size(12)
                            .color(p.accent),
                            text(format!(
                                "Oxide Companion Mod (.jar + Mixins): {companion_status}"
                            ))
                            .size(11)
                            .color(p.text_muted),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        button(
                            text(if app.benchmark_running {
                                i18n.t("Benchmarking...", "Đang đo...")
                            } else {
                                i18n.t("Run CPU Benchmark", "Chạy Benchmark CPU")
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
                            .unwrap_or_else(|| i18n
                                .t(
                                    "Click 'Run CPU Benchmark' to measure Rust Greedy Meshing, Fog+Frustum, 3D DDA, and Palette throughput on this CPU.",
                                    "Bấm 'Chạy Benchmark CPU' để đo trực tiếp thông lượng nhân Rust trên máy này."
                                )
                                .to_string())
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
                    "{}: {} MB",
                    i18n.t("Default Min RAM", "RAM tối thiểu mặc định"),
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
                    "{}: {} MB",
                    i18n.t("Default Max RAM", "RAM tối đa mặc định"),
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
                    "{}: {}",
                    i18n.t("Parallel Downloads", "Luồng tải song song"),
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
            text(i18n.t("Default JVM Arguments:", "JVM Arguments mặc định:"))
                .size(13)
                .color(p.text_muted),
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

    // Application Auto-Update card
    let update_status_text = match &app.available_update {
        Some(u) => {
            if i18n.is_vi() {
                format!(
                    "Có bản mới v{} (hiện tại v{})",
                    u.latest_version, u.current_version
                )
            } else {
                format!(
                    "Update v{} available (current v{})",
                    u.latest_version, u.current_version
                )
            }
        }
        None => format!(
            "{}: v{}",
            i18n.t("Current version", "Phiên bản hiện tại"),
            oxidemc_core::APP_VERSION
        ),
    };
    let mut update_actions = row![
        text(update_status_text)
            .size(13)
            .color(p.text)
            .width(Length::Fill),
        button(
            text(if app.checking_updates {
                i18n.t("Checking...", "Đang kiểm tra...")
            } else {
                i18n.t("Check for Updates", "Kiểm tra cập nhật")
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
                    i18n.t("Downloading...", "Đang tải...")
                } else {
                    i18n.t("Download & Install", "Tải & Cài đặt")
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
            text(i18n.t(
                "Application Updates (Auto-Update)",
                "Cập nhật ứng dụng (Auto-Update)"
            ))
            .size(15)
            .color(p.text),
            update_actions,
            toggler(app.config.auto_check_updates)
                .label(i18n.t(
                    "Automatically check GitHub Releases for updates on startup",
                    "Tự động kiểm tra bản phát hành mới từ GitHub khi mở OxideMC"
                ))
                .on_toggle(Message::AutoCheckUpdatesToggled),
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(card_style(p));

    column![
        header,
        scrollable(column![appearance_card, update_card, java_card, perf_card].spacing(14))
            .height(Length::Fill),
    ]
    .spacing(12)
    .height(Length::Fill)
    .into()
}
