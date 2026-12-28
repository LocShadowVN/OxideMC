use crate::app::{LogFilter, Message, OxideApp};
use crate::theme::{
    Palette, banner_style, card_style, console_well, ghost_button, ghost_danger_button,
    input_style, primary_button, secondary_button, segmented_bar, segmented_tab_button,
};
use iced::widget::{button, column, container, row, scrollable, text, text_input};
use iced::{Alignment, Color, Element, Font, Length};
use oxidemc_core::minecraft::LogLevel;

const MAX_RENDERED_LOG_LINES: usize = 400;

pub fn view<'a>(app: &'a OxideApp, p: Palette) -> Element<'a, Message> {
    let i18n = app.i18n();
    let header = column![
        row![
            column![
                text(i18n.t("Console", "Console Log"))
                    .size(22)
                    .color(p.text),
                text(i18n.t(
                    "Live Minecraft stdout/stderr stream, Rust telemetry, and Rhai script output.",
                    "Theo dõi trực tiếp stdout/stderr của Minecraft, thông số Rust và đầu ra Rhai script."
                ))
                .size(12)
                .color(p.text_muted)
                .wrapping(text::Wrapping::WordOrGlyph),
            ]
            .spacing(3)
            .width(Length::Fill),
        ],
        row![
            button(text(i18n.t("Analyze Crash", "Phân tích Crash")).size(12))
                .padding([7, 12])
                .style(secondary_button(p))
                .on_press(Message::AnalyzeCrashNow),
            button(text(i18n.t("Crash Report", "Mở Crash Report")).size(12))
                .padding([7, 12])
                .style(ghost_button(p))
                .on_press(Message::OpenLatestCrashReport),
            button(text(i18n.t("Copy Logs", "Sao chép")).size(12))
                .padding([7, 12])
                .style(ghost_button(p))
                .on_press(Message::CopyConsoleLogs),
            button(text(i18n.t("Clear", "Xóa")).size(12))
                .padding([7, 12])
                .style(ghost_danger_button(p))
                .on_press(Message::ClearConsole),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .wrap()
        .vertical_spacing(6),
    ]
    .spacing(8);

    let filters: &[(LogFilter, &str)] = &[
        (LogFilter::All, i18n.t("All", "Tất cả")),
        (LogFilter::System, "OxideMC"),
        (LogFilter::Info, "INFO"),
        (LogFilter::Warn, "WARN"),
        (LogFilter::Error, "ERROR"),
    ];

    let mut filter_row = row![].spacing(4).align_y(Alignment::Center);
    for (f, label) in filters {
        let active = app.console_filter == *f;
        filter_row = filter_row.push(
            button(text(*label).size(12))
                .padding([5, 11])
                .style(segmented_tab_button(p, active))
                .on_press(Message::ConsoleFilterChanged(*f)),
        );
    }
    let filter_strip = container(filter_row).padding(3).style(segmented_bar(p));

    let needle = app.console_search.to_ascii_lowercase();
    let matched: Vec<_> = app
        .logs
        .iter()
        .filter(|entry| {
            let level_ok = match app.console_filter {
                LogFilter::All => true,
                LogFilter::System => entry.level == LogLevel::System,
                LogFilter::Info => entry.level == LogLevel::Info,
                LogFilter::Warn => entry.level == LogLevel::Warn,
                LogFilter::Error => entry.level == LogLevel::Error,
            };
            level_ok
                && (needle.is_empty()
                    || entry.message.to_ascii_lowercase().contains(&needle)
                    || entry.source.to_ascii_lowercase().contains(&needle))
        })
        .collect();

    let total_matched = matched.len();
    let skip_count = total_matched.saturating_sub(MAX_RENDERED_LOG_LINES);

    let toolbar = container(
        row![
            filter_strip,
            text_input(
                i18n.t("Filter logs by keyword...", "Lọc theo từ khóa trong log..."),
                &app.console_search
            )
            .on_input(Message::ConsoleSearchChanged)
            .style(input_style(p))
            .padding([7, 10])
            .width(Length::Fill),
            text(format!("{total_matched} {}", i18n.t("lines", "dòng")))
                .size(12)
                .color(p.text_muted),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding(10)
    .width(Length::Fill)
    .style(card_style(p));

    let mut lines_col = column![].spacing(3).width(Length::Fill);
    if skip_count > 0 {
        lines_col = lines_col.push(
            text(if i18n.is_vi() {
                format!(
                    "... đang ẩn {skip_count} dòng cũ hơn để giữ mượt UI (bấm Sao chép để lấy toàn bộ log)"
                )
            } else {
                format!(
                    "... hiding {skip_count} older lines for smooth UI (click Copy Logs for full transcript)"
                )
            })
            .font(Font::MONOSPACE)
            .size(11)
            .color(p.text_muted),
        );
    }

    for entry in matched.into_iter().skip(skip_count) {
        let (lvl_tag, color) = match entry.level {
            LogLevel::System => ("SYS ", p.accent),
            LogLevel::Info => ("INFO", p.text_secondary),
            LogLevel::Warn => ("WARN", p.warn),
            LogLevel::Error => ("ERR ", p.danger),
        };
        let ts = entry.timestamp.format("%H:%M:%S");
        lines_col = lines_col.push(
            text(format!(
                "[{ts}] [{lvl_tag}] [{}] {}",
                entry.source, entry.message
            ))
            .font(Font::MONOSPACE)
            .size(12)
            .color(color)
            .wrapping(text::Wrapping::WordOrGlyph),
        );
    }

    let log_box = container(scrollable(lines_col).height(Length::Fill))
        .padding(14)
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .style(console_well(p));

    let mut page = column![header, toolbar].spacing(12).height(Length::Fill);
    if let Some(diag) = &app.crash_diagnosis {
        let mut actions = row![].spacing(6).align_y(Alignment::Center);
        if let Some(inst) = app.selected_instance() {
            actions = actions.push(
                button(text(i18n.t("Safe Mode Launch", "Chạy An Toàn")).size(12))
                    .padding([6, 11])
                    .style(primary_button(p))
                    .on_press(Message::LaunchInstanceSafeMode(inst.id.clone())),
            );
        }
        actions = actions.push(
            button(text(i18n.t("Dismiss", "Ẩn")).size(12))
                .padding([6, 10])
                .style(ghost_button(p))
                .on_press(Message::DismissCrashDiagnosis),
        );
        let actions = actions.wrap().vertical_spacing(6);
        let diag_card = container(
            column![
                text(format!(
                    "{}: {}",
                    i18n.t("Automatic Crash Diagnosis", "Chẩn đoán Crash tự động"),
                    diag.title
                ))
                .size(14)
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
                text(format!(
                    "{}: {}",
                    i18n.t("Matched Log", "Log gốc"),
                    diag.matched_line
                ))
                .font(Font::MONOSPACE)
                .size(11)
                .color(p.text_muted)
                .wrapping(text::Wrapping::WordOrGlyph),
                actions,
            ]
            .spacing(5),
        )
        .padding(14)
        .width(Length::Fill)
        .clip(true)
        .style(banner_style(
            p,
            p.danger,
            Color::from_rgba(p.danger.r, p.danger.g, p.danger.b, 0.12),
        ));
        page = page.push(diag_card);
    }

    page.push(log_box).into()
}
