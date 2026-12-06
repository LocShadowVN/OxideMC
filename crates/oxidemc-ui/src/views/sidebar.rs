use crate::app::{Message, NavTab, OxideApp};
use crate::theme::{Palette, nav_button, sidebar_style, subtle_box};
use crate::views::{divider, pill};
use iced::widget::{button, column, container, image, progress_bar, row, text};
use iced::{Alignment, Color, Element, Length};

pub fn view<'a>(app: &'a OxideApp, p: Palette) -> Element<'a, Message> {
    let brand = column![
        row![
            pill("RUST", p.accent, p.on_accent),
            text("OxideMC").size(22).color(p.text),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        text(format!("v{} • 100% Pure Rust", oxidemc_core::APP_VERSION))
            .size(11)
            .color(p.text_muted),
    ]
    .spacing(4);

    let nav_items: &[(NavTab, &str)] = &[
        (NavTab::Instances, "▶  Instances"),
        (NavTab::Modrinth, "✦  Modrinth Store"),
        (NavTab::Automation, "⚙  Automation (Rhai)"),
        (NavTab::Accounts, "●  Tài khoản"),
        (NavTab::Console, ">_ Console Log"),
        (NavTab::Settings, "☰  Cài đặt & Java"),
    ];

    let mut nav_col = column![].spacing(6);
    for (tab, label) in nav_items {
        let active = app.active_tab == *tab;
        let btn = button(text(*label).size(14))
            .width(Length::Fill)
            .padding([10, 14])
            .style(nav_button(p, active))
            .on_press(Message::SelectTab(*tab));
        nav_col = nav_col.push(btn);
    }

    // Running game indicator
    let running_box: Element<'a, Message> = if let Some(run) = &app.running_game {
        let secs = run.started_at.elapsed().as_secs();
        let elapsed_str = format!("{:02}:{:02}", secs / 60, secs % 60);
        container(
            column![
                row![
                    pill(
                        "ĐANG CHẠY",
                        Color::from_rgba(p.accent.r, p.accent.g, p.accent.b, 0.2),
                        p.accent
                    ),
                    text(&run.instance_name)
                        .size(12)
                        .color(p.text)
                        .width(Length::Fill),
                    text(elapsed_str).size(11).color(p.text_muted),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                button(text("■ Dừng game").size(12))
                    .width(Length::Fill)
                    .padding([6, 10])
                    .style(crate::theme::danger_button(p))
                    .on_press(Message::StopRunningGame),
            ]
            .spacing(8),
        )
        .padding(10)
        .width(Length::Fill)
        .style(subtle_box(p))
        .into()
    } else {
        container("").height(0).into()
    };

    // Active download progress widget
    let progress_box: Element<'a, Message> = if let Some(prog) = &app.active_progress {
        let frac = prog.fraction().clamp(0.0, 1.0);
        container(
            column![
                text(&prog.current_label).size(11).color(p.info),
                progress_bar(0.0..=1.0, frac).girth(6.0),
                text(format!("{}/{} tệp", prog.completed_files, prog.total_files))
                    .size(11)
                    .color(p.text_muted),
            ]
            .spacing(5),
        )
        .padding(10)
        .width(Length::Fill)
        .style(subtle_box(p))
        .into()
    } else {
        container("").height(0).into()
    };

    // Active account card at bottom
    let account_box = if let Some(acc) = app.accounts.active_account() {
        let kind_pill = if acc.is_microsoft() {
            pill(
                "Microsoft",
                Color::from_rgba(p.info.r, p.info.g, p.info.b, 0.2),
                p.info,
            )
        } else {
            pill(
                "Offline",
                Color::from_rgba(p.warn.r, p.warn.g, p.warn.b, 0.2),
                p.warn,
            )
        };
        let avatar_key = format!("avatar_{}", acc.username);
        let avatar_widget: Element<'a, Message> =
            if let Some(handle) = app.image_cache.get(&avatar_key) {
                image(handle.clone())
                    .width(Length::Fixed(34.0))
                    .height(Length::Fixed(34.0))
                    .into()
            } else {
                let ch = acc
                    .username
                    .chars()
                    .next()
                    .unwrap_or('P')
                    .to_ascii_uppercase()
                    .to_string();
                container(text(ch).size(15).color(p.accent))
                    .width(Length::Fixed(34.0))
                    .height(Length::Fixed(34.0))
                    .center_x(Length::Fixed(34.0))
                    .center_y(Length::Fixed(34.0))
                    .style(crate::theme::badge_style(
                        Color::from_rgba(p.accent.r, p.accent.g, p.accent.b, 0.2),
                        p.accent,
                    ))
                    .into()
            };
        container(
            row![
                avatar_widget,
                column![
                    row![
                        text(&acc.username)
                            .size(13)
                            .color(p.text)
                            .width(Length::Fill),
                        kind_pill
                    ]
                    .align_y(Alignment::Center)
                    .spacing(6),
                    text(&acc.uuid[..13.min(acc.uuid.len())])
                        .size(11)
                        .color(p.text_muted),
                ]
                .spacing(3)
                .width(Length::Fill),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding(10)
        .width(Length::Fill)
        .style(subtle_box(p))
    } else {
        container(
            column![
                text("Chưa đăng nhập").size(13).color(p.warn),
                button(text("Thêm tài khoản").size(12))
                    .padding([5, 10])
                    .style(crate::theme::secondary_button(p))
                    .on_press(Message::SelectTab(NavTab::Accounts)),
            ]
            .spacing(6),
        )
        .padding(10)
        .width(Length::Fill)
        .style(subtle_box(p))
    };

    let content = column![
        brand,
        divider(p),
        nav_col,
        container("").height(Length::Fill),
        progress_box,
        running_box,
        account_box,
    ]
    .spacing(12)
    .height(Length::Fill);

    container(content)
        .width(Length::Fixed(232.0))
        .height(Length::Fill)
        .padding(16)
        .style(sidebar_style(p))
        .into()
}
