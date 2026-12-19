use crate::app::{Message, NavTab, OxideApp};
use crate::icons::{self, MonoIcon};
use crate::theme::{Palette, ghost_button, nav_button, sidebar_style, subtle_box};
use crate::views::{divider, neutral_tag, pill};
use iced::widget::{button, column, container, image, progress_bar, row, text};
use iced::{Alignment, Background, Border, Color, Element, Length};
use oxidemc_core::minecraft::LogLevel;

pub fn view<'a>(app: &'a OxideApp, p: Palette) -> Element<'a, Message> {
    let i18n = app.i18n();

    // Clean monochrome brand header
    let brand = row![
        container(icons::render(MonoIcon::Brand, 20.0, p.text))
            .width(Length::Fixed(34.0))
            .height(Length::Fixed(34.0))
            .center_x(Length::Fixed(34.0))
            .center_y(Length::Fixed(34.0))
            .style(subtle_box(p)),
        column![
            row![
                text("OxideMC").size(17).color(p.text),
                neutral_tag(format!("v{}", oxidemc_core::APP_VERSION), p),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            text(format!("Rust ABI v{}", oxidemc_native::ABI_VERSION))
                .size(11)
                .color(p.text_muted),
        ]
        .spacing(2),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let err_count = app
        .logs
        .iter()
        .filter(|l| l.level == LogLevel::Error)
        .count();

    let nav_items: &[(NavTab, MonoIcon, &str)] = &[
        (
            NavTab::Instances,
            MonoIcon::Instances,
            i18n.t("Instances", "Instances"),
        ),
        (
            NavTab::Modrinth,
            MonoIcon::Modrinth,
            i18n.t("Discover", "Kho Mod"),
        ),
        (NavTab::Automation, MonoIcon::Automation, "Automation"),
        (
            NavTab::Accounts,
            MonoIcon::Accounts,
            i18n.t("Accounts", "Tài khoản"),
        ),
        (NavTab::Console, MonoIcon::Console, "Console"),
        (
            NavTab::Settings,
            MonoIcon::Settings,
            i18n.t("Settings", "Cài đặt"),
        ),
    ];

    let mut nav_col = column![].spacing(4);
    for &(tab, icon, label) in nav_items {
        let active = app.active_tab == tab;
        let fg = if active { p.text } else { p.text_muted };

        // Subtle left accent rail for active item
        let indicator = container("")
            .width(Length::Fixed(3.0))
            .height(Length::Fixed(16.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(if active {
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

        let mut item_row = row![
            indicator,
            icons::render(icon, 15.0, fg),
            text(label).size(13).color(fg).width(Length::Fill),
        ]
        .spacing(9)
        .align_y(Alignment::Center);

        match tab {
            NavTab::Instances if !app.instances.is_empty() => {
                item_row = item_row.push(
                    text(app.instances.len().to_string())
                        .size(11)
                        .color(p.text_muted),
                );
            }
            NavTab::Console if err_count > 0 => {
                item_row = item_row.push(pill(
                    err_count.to_string(),
                    Color::from_rgba(p.danger.r, p.danger.g, p.danger.b, 0.16),
                    p.danger,
                ));
            }
            NavTab::Settings if app.available_update.is_some() => {
                item_row = item_row.push(pill(i18n.t("Update", "Mới"), p.accent_soft, p.accent));
            }
            _ => {}
        }

        let btn = button(item_row)
            .width(Length::Fill)
            .padding([9, 10])
            .style(nav_button(p, active))
            .on_press(Message::SelectTab(tab));
        nav_col = nav_col.push(btn);
    }

    // Running game indicator
    let running_box: Element<'a, Message> = if let Some(run) = &app.running_game {
        let secs = run.started_at.elapsed().as_secs();
        let elapsed_str = format!("{:02}:{:02}", secs / 60, secs % 60);
        container(
            column![
                row![
                    pill(i18n.t("LIVE", "CHẠY"), p.accent_soft, p.accent),
                    text(&run.instance_name)
                        .size(12)
                        .color(p.text)
                        .wrapping(text::Wrapping::WordOrGlyph)
                        .width(Length::Fill),
                    text(elapsed_str).size(11).color(p.text_muted),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                button(text(i18n.t("Stop Game", "Dừng game")).size(12))
                    .width(Length::Fill)
                    .padding([6, 10])
                    .style(crate::theme::danger_button(p))
                    .on_press(Message::StopRunningGame),
            ]
            .spacing(8),
        )
        .padding(11)
        .width(Length::Fill)
        .clip(true)
        .style(subtle_box(p))
        .into()
    } else {
        container("").height(0).into()
    };

    // Active download / update progress widget
    let progress_box: Element<'a, Message> = if let Some(prog) = &app.active_progress {
        let frac = prog.fraction().clamp(0.0, 1.0);
        let pct = (frac * 100.0).round() as u32;
        container(
            column![
                row![
                    text(&prog.current_label)
                        .size(11)
                        .color(p.text_secondary)
                        .wrapping(text::Wrapping::WordOrGlyph)
                        .width(Length::Fill),
                    text(format!("{pct}%")).size(11).color(p.accent),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                progress_bar(0.0..=1.0, frac).girth(5.0),
                text(format!(
                    "{}/{} {}",
                    prog.completed_files,
                    prog.total_files,
                    i18n.t("steps", "bước")
                ))
                .size(11)
                .color(p.text_muted),
            ]
            .spacing(6),
        )
        .padding(11)
        .width(Length::Fill)
        .clip(true)
        .style(subtle_box(p))
        .into()
    } else {
        container("").height(0).into()
    };

    // Active account card at bottom (clickable to switch account quickly)
    let account_box: Element<'a, Message> = if let Some(acc) = app.accounts.active_account() {
        let kind_pill = if acc.is_microsoft() {
            neutral_tag("MSA", p)
        } else {
            neutral_tag("Local", p)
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
                container(text(ch).size(14).color(p.text))
                    .width(Length::Fixed(34.0))
                    .height(Length::Fixed(34.0))
                    .center_x(Length::Fixed(34.0))
                    .center_y(Length::Fixed(34.0))
                    .style(subtle_box(p))
                    .into()
            };
        button(
            row![
                avatar_widget,
                column![
                    row![
                        text(&acc.username)
                            .size(13)
                            .color(p.text)
                            .wrapping(text::Wrapping::WordOrGlyph)
                            .width(Length::Fill),
                        kind_pill
                    ]
                    .align_y(Alignment::Center)
                    .spacing(6),
                    text(&acc.uuid[..13.min(acc.uuid.len())])
                        .size(11)
                        .color(p.text_muted),
                ]
                .spacing(2)
                .width(Length::Fill),
            ]
            .spacing(9)
            .align_y(Alignment::Center),
        )
        .padding(10)
        .width(Length::Fill)
        .style(ghost_button(p))
        .on_press(Message::SelectTab(NavTab::Accounts))
        .into()
    } else {
        container(
            column![
                text(i18n.t("Not signed in", "Chưa đăng nhập"))
                    .size(12)
                    .color(p.warn),
                button(text(i18n.t("Add Account", "Thêm tài khoản")).size(12))
                    .width(Length::Fill)
                    .padding([6, 10])
                    .style(crate::theme::secondary_button(p))
                    .on_press(Message::SelectTab(NavTab::Accounts)),
            ]
            .spacing(8),
        )
        .padding(11)
        .width(Length::Fill)
        .style(subtle_box(p))
        .into()
    };

    let content = column![
        brand,
        divider(p),
        nav_col,
        container("").height(Length::Fill),
        progress_box,
        running_box,
        divider(p),
        account_box,
    ]
    .spacing(12)
    .height(Length::Fill);

    container(content)
        .width(Length::Fixed(218.0))
        .height(Length::Fill)
        .padding([16, 12])
        .clip(true)
        .style(sidebar_style(p))
        .into()
}
