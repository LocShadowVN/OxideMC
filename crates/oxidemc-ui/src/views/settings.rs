use crate::app::{Message, OxideApp};
use crate::i18n::Labeled;
use crate::icons::{self, MonoIcon};
use crate::theme::{
    Palette, card_style, console_well, ghost_button, input_style, primary_button, secondary_button,
    subtle_box,
};
use crate::views::{divider, neutral_tag, pill};
use iced::widget::{
    button, column, container, pick_list, row, scrollable, slider, text, text_input, toggler,
};
use iced::{Alignment, Color, Element, Font, Length};
use oxidemc_boost::BoostPreset;
use oxidemc_core::config::{Language, ThemeMode, UpdateChannel};

pub fn view<'a>(app: &'a OxideApp, p: Palette) -> Element<'a, Message> {
    let i18n = app.i18n();
    let lang = app.lang();

    let header = row![
        column![
            text(i18n.t("Settings", "Cài đặt")).size(22).color(p.text),
            text(i18n.t(
                "Appearance, automatic updates, portable Adoptium Java runtimes, OxideBoost, and Rust Native FFM.",
                "Giao diện, tự động cập nhật, trình quản lý Java portable, OxideBoost và nhân Rust Native FFM."
            ))
            .size(12)
            .color(p.text_muted),
        ]
        .spacing(3)
        .width(Length::Fill),
        button(text(i18n.t("Save Settings", "Lưu cài đặt")).size(13))
            .padding([9, 18])
            .style(primary_button(p))
            .on_press(Message::SaveGlobalSettings),
    ]
    .align_y(Alignment::Center);

    // 1. Language & Appearance Card
    let appearance_card = container(
        column![
            text(i18n.t("Language & Appearance", "Ngôn ngữ & Giao diện"))
                .size(15)
                .color(p.text),
            divider(p),
            row![
                text(i18n.t("Interface Language", "Ngôn ngữ giao diện"))
                    .size(13)
                    .color(p.text_secondary)
                    .width(Length::Fixed(190.0)),
                pick_list(
                    Language::ALL,
                    Some(app.config.language),
                    Message::LanguageSelected
                )
                .width(Length::Fixed(200.0)),
                container("").width(Length::Fill),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            row![
                column![
                    text(i18n.t("Color Theme", "Chủ đề màu sắc"))
                        .size(13)
                        .color(p.text_secondary),
                    text(match app.config.theme {
                        ThemeMode::Dark => i18n.t(
                            "Obsidian Graphite (Dark)",
                            "Obsidian Graphite (Tối tối giản)"
                        ),
                        ThemeMode::Light => i18n.t(
                            "Porcelain Neutral (Light)",
                            "Porcelain Neutral (Sáng tối giản)"
                        ),
                    })
                    .size(12)
                    .color(p.text_muted),
                ]
                .spacing(2)
                .width(Length::Fill),
                button(text(i18n.t("Switch Theme", "Đổi Sáng / Tối")).size(12))
                    .padding([8, 14])
                    .style(secondary_button(p))
                    .on_press(Message::ToggleThemeMode),
            ]
            .align_y(Alignment::Center),
            toggler(app.config.auto_open_console_on_launch)
                .label(i18n.t(
                    "Switch to Console tab automatically when launching Minecraft",
                    "Tự động chuyển sang tab Console khi bấm Khởi chạy Minecraft"
                ))
                .on_toggle(Message::AutoOpenConsoleToggled),
            toggler(app.config.run_automation_hooks)
                .label(i18n.t(
                    "Run Rhai Automation Hooks automatically (Pre-Launch / Post-Exit / On-Mod-Install)",
                    "Tự động kích hoạt Rhai Hooks (Pre-Launch / Post-Exit / On-Mod-Install)"
                ))
                .on_toggle(Message::RunHooksToggled),
            container(
                row![
                    column![
                        text(i18n.t("Data Directory", "Thư mục dữ liệu"))
                            .size(11)
                            .color(p.text_muted),
                        text(app.ctx.paths.root.display().to_string())
                            .font(Font::MONOSPACE)
                            .size(12)
                            .color(p.text_secondary)
                            .wrapping(text::Wrapping::WordOrGlyph),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    button(text(i18n.t("Open Folder", "Mở thư mục")).size(12))
                        .padding([7, 12])
                        .style(secondary_button(p))
                        .on_press(Message::OpenDataDir),
                ]
                .align_y(Alignment::Center)
                .spacing(10),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(subtle_box(p)),
        ]
        .spacing(12),
    )
    .padding(18)
    .width(Length::Fill)
    .style(card_style(p));

    // 2. Application Auto-Update & Auto-Restart Card
    let update_status_text = match &app.available_update {
        Some(u) => {
            let kind = if u.prerelease {
                "Pre-release"
            } else {
                "Stable"
            };
            if i18n.is_vi() {
                format!(
                    "Đã có phiên bản mới v{} ({kind}, hiện tại v{}) — cài xong sẽ tự khởi động lại.",
                    u.latest_version, u.current_version
                )
            } else {
                format!(
                    "Update v{} available ({kind}, current v{}) — auto-restarts once installation finishes.",
                    u.latest_version, u.current_version
                )
            }
        }
        None => format!(
            "{}: v{} ({}) — {}",
            i18n.t("Current version", "Phiên bản hiện tại"),
            oxidemc_core::APP_VERSION,
            app.config.update_channel.label(lang),
            i18n.t(
                "SHA-256 verified updates auto-restart when done.",
                "Cập nhật xác thực SHA-256 và tự khởi động lại khi xong."
            )
        ),
    };

    let mut update_btns = row![
        button(
            text(if app.checking_updates {
                i18n.t("Checking...", "Đang kiểm tra...")
            } else {
                i18n.t("Check for Updates", "Kiểm tra cập nhật")
            })
            .size(12)
        )
        .padding([7, 13])
        .style(secondary_button(p))
        .on_press(Message::CheckForUpdatesNow),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if app.available_update.is_some() {
        let base_install = button(
            text(if app.updating_app {
                i18n.t("Updating & Restarting...", "Đang cài & Tự khởi động lại...")
            } else {
                i18n.t("Update & Auto-Restart", "Cập nhật & Tự khởi động lại")
            })
            .size(12),
        )
        .padding([7, 14]);
        let install_btn = if app.updating_app {
            base_install.style(secondary_button(p))
        } else {
            base_install
                .style(primary_button(p))
                .on_press(Message::DownloadAndInstallUpdate)
        };
        update_btns = update_btns.push(install_btn);
    }

    let update_actions = column![
        text(update_status_text)
            .size(13)
            .color(p.text_secondary)
            .wrapping(text::Wrapping::WordOrGlyph),
        update_btns.wrap().vertical_spacing(6),
    ]
    .spacing(8);

    let channel_options: Vec<Labeled<UpdateChannel>> = UpdateChannel::ALL
        .iter()
        .map(|&ch| Labeled::new(ch, ch.label(lang)))
        .collect();
    let selected_channel = Some(Labeled::new(
        app.config.update_channel,
        app.config.update_channel.label(lang),
    ));
    let channel_badge = match app.config.update_channel {
        UpdateChannel::PreRelease => pill(
            "PRE-RELEASE",
            Color::from_rgba(p.warn.r, p.warn.g, p.warn.b, 0.18),
            p.warn,
        ),
        UpdateChannel::Stable => pill("STABLE", p.accent_soft, p.accent),
    };

    let update_card = container(
        column![
            row![
                text(i18n.t(
                    "Application Updates (Auto-Restart)",
                    "Cập nhật ứng dụng (Tự động khởi động lại)"
                ))
                .size(15)
                .color(p.text)
                .width(Length::Fill),
                channel_badge,
                neutral_tag("SHA-256 Verified", p),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            divider(p),
            row![
                text(i18n.t("Update Channel", "Kênh cập nhật"))
                    .size(13)
                    .color(p.text_secondary)
                    .width(Length::Fixed(190.0)),
                pick_list(channel_options, selected_channel, |item| {
                    Message::UpdateChannelSelected(item.value)
                })
                .width(Length::Fixed(240.0)),
                container("").width(Length::Fill),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            update_actions,
            toggler(app.config.auto_check_updates)
                .label(i18n.t(
                    "Automatically check GitHub Releases for updates on startup",
                    "Tự động kiểm tra bản phát hành mới từ GitHub khi mở OxideMC"
                ))
                .on_toggle(Message::AutoCheckUpdatesToggled),
        ]
        .spacing(11),
    )
    .padding(18)
    .width(Length::Fill)
    .style(card_style(p));

    // 3. Java Runtime Manager Card
    let mut java_list = column![].spacing(6);
    if app.java_runtimes.is_empty() {
        java_list = java_list.push(
            container(
                text(i18n.t(
                    "No Java runtime detected yet. Install portable Java 25 (MC 26.x+ / Rust FFM) or Java 21 below — isolated with zero system package conflicts.",
                    "Chưa phát hiện Java trên máy. Bấm tải Java 25 (cho MC 26.x+ / Mod Rust) hoặc Java 21 bên dưới — bản portable cô lập, không đụng apt/dpkg."
                ))
                .size(12)
                .color(p.warn),
            )
            .padding(12)
            .width(Length::Fill)
            .style(subtle_box(p)),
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
                Some(h) if h.healthy => {
                    pill(format!("Deps OK ({})", h.libc), p.accent_soft, p.accent)
                }
                Some(_) => pill(
                    i18n.t("Missing .so", "Thiếu .so"),
                    Color::from_rgba(p.danger.r, p.danger.g, p.danger.b, 0.18),
                    p.danger,
                ),
                None => neutral_tag("OK", p),
            };
            let health_hint = health_info
                .map(|h| h.hint.as_str())
                .unwrap_or(i18n.t("Runtime ready.", "Runtime sẵn sàng."));

            let mut title_row = row![
                text(format!("Java {} ({})", rt.major_version, rt.full_version))
                    .size(13)
                    .color(p.text),
                tag,
                health_badge,
            ]
            .spacing(7)
            .align_y(Alignment::Center);

            if rt.major_version >= 22 {
                title_row = title_row.push(pill(
                    i18n.t("Rust FFM Ready", "Hỗ trợ Mod Rust"),
                    p.accent_soft,
                    p.accent,
                ));
            }

            java_list = java_list.push(
                container(
                    column![
                        title_row.wrap().vertical_spacing(6),
                        text(rt.path.display().to_string())
                            .font(Font::MONOSPACE)
                            .size(11)
                            .color(p.text_muted)
                            .wrapping(text::Wrapping::WordOrGlyph),
                        text(health_hint)
                            .size(11)
                            .color(if health_info.map(|h| h.healthy).unwrap_or(true) {
                                p.text_muted
                            } else {
                                p.warn
                            })
                            .wrapping(text::Wrapping::WordOrGlyph),
                    ]
                    .spacing(3),
                )
                .padding([10, 12])
                .width(Length::Fill)
                .clip(true)
                .style(subtle_box(p)),
            );
        }
    }

    let java_dl_btn = |major: u32, desc: &'static str| {
        let busy = app.downloading_java == Some(major);
        let label = if busy {
            format!("{} {major}...", i18n.t("Downloading Java", "Đang tải Java"))
        } else {
            format!("Java {major} ({desc})")
        };
        let base = button(text(label).size(12)).padding([8, 12]);
        let btn = if busy {
            base.style(secondary_button(p))
        } else if major >= 22 {
            base.style(primary_button(p))
        } else {
            base.style(secondary_button(p))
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
                .size(15)
                .color(p.text)
                .width(Length::Fill),
                button(text(i18n.t("Rescan", "Quét lại")).size(12))
                    .padding([6, 12])
                    .style(secondary_button(p))
                    .on_press(Message::RefreshJavaRuntimes),
            ]
            .align_y(Alignment::Center),
            divider(p),
            row![
                java_dl_btn(25, "MC 26.x+ · Rust FFM"),
                java_dl_btn(21, "MC 1.20.5–1.21.x"),
                java_dl_btn(17, "MC 1.17–1.20.4"),
                java_dl_btn(8, "MC <= 1.16.5"),
            ]
            .spacing(8)
            .wrap()
            .vertical_spacing(8),
            container(
                text(format!(
                    "{}: {} {} · {} MB RAM · GPU: {} · GameMode: {} · libc: {}",
                    i18n.t("Hardware", "Phần cứng"),
                    app.hardware.cpu_threads,
                    i18n.t("threads", "luồng CPU"),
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
                .color(p.text_secondary)
                .wrapping(text::Wrapping::WordOrGlyph),
            )
            .padding([9, 12])
            .width(Length::Fill)
            .style(subtle_box(p)),
            toggler(app.config.auto_download_java)
                .label(i18n.t(
                    "Auto-download required portable Java runtime when launching if missing",
                    "Tự động tải đúng phiên bản Java portable khi bấm Chơi nếu máy chưa cài"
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
            .padding([8, 10])
            .width(Length::Fill),
            java_list,
        ]
        .spacing(11),
    )
    .padding(18)
    .width(Length::Fill)
    .style(card_style(p));

    // 4. Performance, OxideBoost & Rust Native FFM (Java 22+ Requirement)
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
            row![
                text(i18n.t(
                    "Performance, OxideBoost & Rust Native Engine",
                    "Hiệu năng, OxideBoost & Nhân Rust Native"
                ))
                .size(15)
                .color(p.text)
                .width(Length::Fill),
                pill(
                    format!(
                        "ABI v{} · Java 22+",
                        oxidemc_native::ABI_VERSION
                    ),
                    p.accent_soft,
                    p.accent
                ),
            ]
            .align_y(Alignment::Center),
            divider(p),
            row![
                text(i18n.t("OxideBoost Preset", "Chế độ tối ưu OxideBoost"))
                    .size(13)
                    .color(p.text_secondary)
                    .width(Length::Fixed(190.0)),
                pick_list(preset_options, selected_preset, |item| {
                    Message::BoostPresetSelected(item.value)
                })
                .width(Length::Fill),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            text(match app.active_boost_preset() {
                BoostPreset::UltraFps => i18n.t(
                    "Best for mid/high-end PCs: high-throughput G1GC + Rust ABI v8 kernels for maximum peak FPS.",
                    "Phù hợp máy tầm trung/mạnh: G1GC thông lượng cao + nhân Rust ABI v8 cho FPS đỉnh cao nhất."
                ),
                BoostPreset::PotatoPc => i18n.t(
                    "Best for dual-core CPUs, Intel HD iGPUs, or <=8 GB RAM: minimizes GPU fillrate & thread contention.",
                    "Phù hợp CPU 2 nhân, card tích hợp Intel HD hoặc RAM <=8 GB: giảm mạnh tải GPU và nghẽn luồng."
                ),
                BoostPreset::Balanced => i18n.t(
                    "Balanced stability, RAM deduplication, and smooth frame pacing for general play.",
                    "Cân bằng ổn định, tiết kiệm RAM và mượt khung hình cho chơi thông thường."
                ),
                BoostPreset::LowLatency => i18n.t(
                    "Uses Generational ZGC on >=8-thread / >=6 GB heap systems for sub-millisecond GC pauses.",
                    "Bật Generational ZGC trên máy >=8 luồng / >=6 GB heap để gần như không khựng GC."
                ),
            })
            .size(11)
            .color(p.text_muted)
            .wrapping(text::Wrapping::WordOrGlyph),
            toggler(app.config.auto_sync_companion_mod)
                .label(i18n.t(
                    "Auto-sync OxideEngine Rust Mod (MC 26.x+ / Java 22+ FFM + 24 Adaptive Mixins + F3 HUD)",
                    "Tự đồng bộ Mod Rust OxideEngine (MC 26.x+ / Java 22+ FFM + 24 Mixin Rust tự thích ứng + HUD F3)"
                ))
                .on_toggle(Message::AutoSyncCompanionToggled),
            container(
                row![
                    icons::render(MonoIcon::Info, 15.0, p.text_secondary),
                    column![
                        text(i18n.t(
                            "Faster Windows Launch Tip",
                            "Mẹo vào game nhanh hơn trên Windows"
                        ))
                        .size(12)
                        .color(p.text),
                        text(i18n.t(
                            "Windows Defender scans Minecraft .jar & asset files on launch. Adding the OxideMC data folder to Windows Security Exclusions can cut boot time from 3–5 min down to ~20s.",
                            "Windows Defender thường quét hàng nghìn tệp .jar/assets khi mở game. Thêm thư mục dữ liệu OxideMC vào mục loại trừ (Exclusions) của Windows Security giúp rút thời gian vào game từ 3–5 phút xuống ~20 giây."
                        ))
                        .size(11)
                        .color(p.text_muted)
                        .wrapping(text::Wrapping::WordOrGlyph),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    button(text(i18n.t("Open Folder", "Mở thư mục")).size(12))
                        .padding([6, 11])
                        .style(ghost_button(p))
                        .on_press(Message::OpenDataDir),
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .wrap()
                .vertical_spacing(6),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .clip(true)
            .style(subtle_box(p)),
            container(
                column![
                    row![
                        column![
                            text(format!(
                                "Rust Native FFM Engine (ABI v{}): {native_status}",
                                oxidemc_native::ABI_VERSION
                            ))
                            .size(12)
                            .color(p.text)
                            .wrapping(text::Wrapping::WordOrGlyph),
                            text(format!(
                                "Oxide Companion Mod (.jar): {companion_status}"
                            ))
                            .size(11)
                            .color(p.text_muted)
                            .wrapping(text::Wrapping::WordOrGlyph),
                            text(i18n.t(
                                "Note: OxideEngine Rust Mixins target modern unobfuscated Minecraft (26.x+ on Java 22+) where all Rust hooks run natively without yielding to redundant Java mods. Legacy MC versions cleanly use JVM-only OxideBoost.",
                                "Lưu ý: Mod Rust OxideEngine tập trung cho Minecraft mới không mã hóa (26.x+ chạy Java 22+), tự động chạy trực tiếp các nhân Rust không nhường mod Java trùng. Các bản MC cũ tự động dùng tối ưu JVM."
                            ))
                            .size(11)
                            .color(p.text_muted)
                            .wrapping(text::Wrapping::WordOrGlyph),
                        ]
                        .spacing(3)
                        .width(Length::Fill),
                        button(
                            text(if app.benchmark_running {
                                i18n.t("Benchmarking...", "Đang đo...")
                            } else {
                                i18n.t("Run CPU Benchmark", "Chạy Benchmark CPU")
                            })
                            .size(12)
                        )
                        .padding([7, 13])
                        .style(secondary_button(p))
                        .on_press(Message::RunNativeBenchmark),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                    container(
                        text(
                            app.last_benchmark
                                .as_ref()
                                .map(|b| b.summary_line())
                                .unwrap_or_else(|| {
                                    if i18n.is_vi() {
                                        format!(
                                            "Bấm 'Chạy Benchmark CPU' để đo trực tiếp hiệu năng các nhân Rust ABI v{} trên máy này.",
                                            oxidemc_native::ABI_VERSION
                                        )
                                    } else {
                                        format!(
                                            "Click 'Run CPU Benchmark' to measure Rust ABI v{} Greedy Mesh, Fog+Frustum, Lock-Free DDA, BitStorage, SectionScan, Perlin, Blended40 & Voronoi throughput.",
                                            oxidemc_native::ABI_VERSION
                                        )
                                    }
                                })
                        )
                        .font(Font::MONOSPACE)
                        .size(11)
                        .color(p.text_secondary)
                        .wrapping(text::Wrapping::WordOrGlyph),
                    )
                    .padding([8, 10])
                    .width(Length::Fill)
                    .clip(true)
                    .style(console_well(p)),
                ]
                .spacing(8),
            )
            .padding(12)
            .width(Length::Fill)
            .clip(true)
            .style(subtle_box(p)),
            row![
                text(format!(
                    "{}: {} MB",
                    i18n.t("Default Min RAM", "RAM tối thiểu mặc định"),
                    app.config.default_min_ram_mb
                ))
                .size(13)
                .color(p.text_secondary)
                .width(Length::Fixed(190.0)),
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
                .color(p.text_secondary)
                .width(Length::Fixed(190.0)),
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
                text(i18n.t("Advanced JVM & Network Settings", "Cài đặt nâng cao (JVM & Mạng)"))
                    .size(13)
                    .color(p.text_secondary)
                    .width(Length::Fill),
                button(
                    text(if app.show_advanced_settings {
                        i18n.t("Hide Advanced", "Ẩn nâng cao")
                    } else {
                        i18n.t("Show Advanced", "Hiện nâng cao")
                    })
                    .size(12)
                )
                .padding([6, 12])
                .style(secondary_button(p))
                .on_press(Message::ToggleAdvancedSettings),
            ]
            .align_y(Alignment::Center),
            if app.show_advanced_settings {
                Element::from(
                    container(
                        column![
                            toggler(app.config.enable_aot_cache)
                                .label(i18n.t(
                                    "Enable Java 25 AOT Cache (Vanilla only; auto-skipped on Fabric/Quilt to prevent boot stalls)",
                                    "Bật Java 25 AOT Cache (chỉ cho Vanilla; tự bỏ qua trên Fabric/Quilt để tránh treo khởi động)"
                                ))
                                .on_toggle(Message::EnableAotCacheToggled),
                            row![
                                text(format!(
                                    "{}: {}",
                                    i18n.t("Parallel Downloads", "Luồng tải song song"),
                                    app.config.download_concurrency
                                ))
                                .size(13)
                                .color(p.text_secondary)
                                .width(Length::Fixed(190.0)),
                                slider(2..=48, app.config.download_concurrency as u32, |v| {
                                    Message::DownloadConcurrencyChanged(v as usize)
                                })
                                .width(Length::Fill),
                            ]
                            .spacing(12)
                            .align_y(Alignment::Center),
                            text(i18n.t("Default JVM Arguments", "JVM Arguments mặc định"))
                                .size(12)
                                .color(p.text_muted),
                            text_input("JVM flags...", &app.config.default_jvm_args)
                                .on_input(Message::DefaultJvmArgsChanged)
                                .style(input_style(p))
                                .padding([9, 11])
                                .width(Length::Fill),
                            text(i18n.t(
                                "CurseForge API Key (optional — console.curseforge.com)",
                                "CurseForge API Key (tùy chọn — console.curseforge.com)"
                            ))
                            .size(12)
                            .color(p.text_muted),
                            row![
                                text_input(
                                    "$2a$10$...",
                                    &app.config.curseforge_api_key
                                )
                                .on_input(Message::CurseForgeApiKeyChanged)
                                .secure(true)
                                .style(input_style(p))
                                .padding([9, 11])
                                .width(Length::Fill),
                                button(text(i18n.t("Get Key", "Lấy Key")).size(12))
                                    .padding([8, 12])
                                    .style(secondary_button(p))
                                    .on_press(Message::OpenUrl(
                                        "https://console.curseforge.com/".to_string()
                                    )),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        ]
                        .spacing(10),
                    )
                    .padding(12)
                    .width(Length::Fill)
                    .style(subtle_box(p)),
                )
            } else {
                Element::from(container("").height(0))
            },
        ]
        .spacing(11),
    )
    .padding(18)
    .width(Length::Fill)
    .style(card_style(p));

    column![
        header,
        scrollable(column![appearance_card, update_card, perf_card, java_card].spacing(16))
            .height(Length::Fill),
    ]
    .spacing(14)
    .height(Length::Fill)
    .into()
}
