use crate::app::{LogFilter, Message, OxideApp};
use crate::theme::{
    Palette, card_style, danger_button, input_style, nav_button, secondary_button, subtle_box,
};
use iced::widget::{button, column, container, row, scrollable, text, text_input};
use iced::{Alignment, Color, Element, Font, Length};
use oxidemc_core::minecraft::LogLevel;

pub fn view<'a>(app: &'a OxideApp, p: Palette) -> Element<'a, Message> {
    let i18n = app.i18n();
    let header = row![
        column![
            text(i18n.t("Realtime Console", "Console Log Realtime"))
                .size(24)
                .color(p.text),
            text(i18n.t(
                "Live Minecraft stdout/stderr stream, download telemetry, and Rhai script output.",
                "Theo dõi trực tiếp stdout/stderr của Minecraft, tiến trình tải mod và đầu ra Rhai script."
            ))
            .size(13)
            .color(p.text_muted),
        ]
        .spacing(4)
        .width(Length::Fill),
        button(text(i18n.t("Analyze Crash", "Phân tích Crash")).size(12))
            .padding([7, 12])
            .style(secondary_button(p))
            .on_press(Message::AnalyzeCrashNow),
        button(text(i18n.t("Open Crash Report", "Mở Crash Report")).size(12))
            .padding([7, 12])
            .style(secondary_button(p))
            .on_press(Message::OpenLatestCrashReport),
        button(text(i18n.t("Copy Logs", "Sao chép Log")).size(12))
            .padding([7, 12])
            .style(secondary_button(p))
            .on_press(Message::CopyConsoleLogs),
        button(text(i18n.t("Clear", "Xóa Console")).size(12))
            .padding([7, 12])
            .style(danger_button(p))
            .on_press(Message::ClearConsole),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let filters: &[(LogFilter, &str)] = &[
        (LogFilter::All, i18n.t("All", "Tất cả")),
        (LogFilter::System, "OxideMC"),
        (LogFilter::Info, "INFO"),
        (LogFilter::Warn, "WARN"),
        (LogFilter::Error, "ERROR"),
    ];

    let mut filter_row = row![].spacing(6).align_y(Alignment::Center);
    for (f, label) in filters {
        let active = app.console_filter == *f;
        filter_row = filter_row.push(
            button(text(*label).size(12))
                .padding([6, 12])
                .style(nav_button(p, active))
                .on_press(Message::ConsoleFilterChanged(*f)),
        );
    }

    let toolbar = container(
        row![
            filter_row,
            text_input(
                i18n.t("Filter logs by keyword...", "Lọc theo từ khóa trong log..."),
                &app.console_search
            )
            .on_input(Message::ConsoleSearchChanged)
            .style(input_style(p))
            .padding(8)
            .width(Length::Fill),
            text(format!("{} {}", app.logs.len(), i18n.t("lines", "dòng")))
                .size(12)
                .color(p.text_muted),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding(12)
    .width(Length::Fill)
    .style(card_style(p));

    let needle = app.console_search.to_ascii_lowercase();
    let mut lines_col = column![].spacing(3).width(Length::Fill);

    for entry in &app.logs {
        let level_ok = match app.console_filter {
            LogFilter::All => true,
            LogFilter::System => entry.level == LogLevel::System,
            LogFilter::Info => entry.level == LogLevel::Info,
            LogFilter::Warn => entry.level == LogLevel::Warn,
            LogFilter::Error => entry.level == LogLevel::Error,
        };
        if !level_ok {
            continue;
        }
        if !needle.is_empty()
            && !entry.message.to_ascii_lowercase().contains(&needle)
            && !entry.source.to_ascii_lowercase().contains(&needle)
        {
            continue;
        }

        let (lvl_tag, color) = match entry.level {
            LogLevel::System => ("SYS ", p.accent),
            LogLevel::Info => ("INFO", p.text),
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
            .color(color),
        );
    }

    let log_box = container(scrollable(lines_col).height(Length::Fill))
        .padding(14)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(subtle_box(p));

    let mut page = column![header, toolbar].spacing(12).height(Length::Fill);
    if let Some(diag) = &app.crash_diagnosis {
        let diag_card = container(
            column![
                text(format!(
                    "{}: {}",
                    i18n.t("Automatic Crash Diagnosis", "Chẩn đoán Crash tự động"),
                    diag.title
                ))
                .size(14)
                .color(p.danger),
                text(format!(
                    "{}: {}",
                    i18n.t("Cause", "Nguyên nhân"),
                    diag.cause
                ))
                .size(12)
                .color(p.text),
                text(format!(
                    "{}: {}",
                    i18n.t("Suggested Fix", "Gợi ý khắc phục"),
                    diag.suggestion
                ))
                .size(12)
                .color(p.accent),
                text(format!(
                    "{}: {}",
                    i18n.t("Matched Log", "Log gốc"),
                    diag.matched_line
                ))
                .font(Font::MONOSPACE)
                .size(11)
                .color(p.text_muted),
            ]
            .spacing(4),
        )
        .padding(12)
        .width(Length::Fill)
        .style(crate::theme::badge_style(
            Color::from_rgba(p.danger.r, p.danger.g, p.danger.b, 0.14),
            p.text,
        ));
        page = page.push(diag_card);
    }

    page.push(log_box).into()
}
