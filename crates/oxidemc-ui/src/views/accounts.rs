use crate::app::{Message, OxideApp};
use crate::theme::{
    Palette, card_style, danger_button, ghost_danger_button, input_style, primary_button,
    secondary_button, subtle_box,
};
use crate::views::{neutral_tag, pill};
use iced::widget::{button, column, container, image, row, scrollable, text, text_input};
use iced::{Alignment, Element, Font, Length};

pub fn view<'a>(app: &'a OxideApp, p: Palette) -> Element<'a, Message> {
    let i18n = app.i18n();
    let header = column![
        text(i18n.t("Accounts", "Tài khoản Minecraft"))
            .size(22)
            .color(p.text),
        text(i18n.t(
            "Manage Offline/Local player profiles (standard Mojang UUIDv3) for instant play.",
            "Quản lý tài khoản Offline/Local (tự sinh UUIDv3 chuẩn Mojang) để chơi ngay."
        ))
        .size(12)
        .color(p.text_muted),
    ]
    .spacing(3);

    // Offline quick add card (Primary)
    let offline_card = container(
        column![
            text(i18n.t("Add Offline / Local Account", "Thêm tài khoản Offline / Local"))
                .size(16)
                .color(p.text),
            text(i18n.t(
                "Ideal for Singleplayer, LAN, and modpack testing (generates standard Mojang UUIDv3 automatically).",
                "Phù hợp chơi Singleplayer, LAN hoặc test modpack nhanh (tự sinh UUIDv3 chuẩn Mojang)."
            ))
            .size(12)
            .color(p.text_muted),
            row![
                text_input(
                    i18n.t("Enter player username (e.g. Steve)", "Nhập tên người chơi (VD: Steve_VN)"),
                    &app.offline_username_input
                )
                .on_input(Message::OfflineUsernameChanged)
                .on_submit(Message::AddOfflineAccount)
                .style(input_style(p))
                .padding(10)
                .width(Length::Fill),
                button(text(i18n.t("+ Add Offline Account", "+ Thêm tài khoản Offline")).size(14))
                    .padding([10, 18])
                    .style(primary_button(p))
                    .on_press(Message::AddOfflineAccount),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        ]
        .spacing(8),
    )
    .padding(16)
    .width(Length::Fill)
    .style(card_style(p));

    // Microsoft OAuth notice card (deferred per user preference, backend kept intact)
    let ms_card: Element<'a, Message> = if let Some(flow) = &app.ms_device_flow {
        container(
            column![
                text(i18n.t(
                    "Waiting for Microsoft sign-in verification...",
                    "Đang chờ xác nhận đăng nhập Microsoft..."
                ))
                .size(16)
                .color(p.info),
                text(i18n.t(
                    "Open the URL below in your browser and enter the verification code:",
                    "Truy cập địa chỉ bên dưới trên trình duyệt và nhập mã xác nhận:"
                ))
                .size(13)
                .color(p.text_muted),
                row![
                    container(
                        text(&flow.user_code)
                            .font(Font::MONOSPACE)
                            .size(26)
                            .color(p.accent)
                    )
                    .padding([10, 20])
                    .style(subtle_box(p)),
                    column![
                        text(&flow.verification_uri).size(14).color(p.info),
                        row![
                            button(text(i18n.t("Open Browser", "Mở trình duyệt")).size(13))
                                .padding([8, 14])
                                .style(primary_button(p))
                                .on_press(Message::OpenUrl(flow.verification_uri.clone())),
                            button(text(i18n.t("Cancel", "Hủy")).size(13))
                                .padding([8, 14])
                                .style(danger_button(p))
                                .on_press(Message::CancelMicrosoftAuth),
                        ]
                        .spacing(8),
                    ]
                    .spacing(6),
                ]
                .spacing(16)
                .align_y(Alignment::Center),
            ]
            .spacing(10),
        )
        .padding(16)
        .width(Length::Fill)
        .style(card_style(p))
        .into()
    } else {
        container(
            row![
                column![
                    text(i18n.t(
                        "Microsoft Account (Deferred for a future release)",
                        "Đăng nhập Microsoft (Tạm hoãn cho bản sau)"
                    ))
                    .size(14)
                    .color(p.text_muted),
                    text(i18n.t(
                        "Offline/Local accounts are recommended for now. Optional Device Code OAuth remains available if you configure a custom Azure Client ID in Settings.",
                        "Khuyên dùng tài khoản Offline/Local ở trên. OAuth Device Code vẫn giữ sẵn nếu bạn nhập Azure Client ID tùy chỉnh trong Cài đặt."
                    ))
                    .size(12)
                    .color(p.text_muted),
                ]
                .spacing(4)
                .width(Length::Fill),
                button(
                    text(if app.ms_auth_busy {
                        i18n.t("Starting...", "Đang khởi tạo...")
                    } else {
                        i18n.t("Sign in (Optional)", "Đăng nhập (Tùy chọn)")
                    })
                    .size(12)
                )
                .padding([8, 14])
                .style(secondary_button(p))
                .on_press(Message::StartMicrosoftAuth),
            ]
            .align_y(Alignment::Center)
            .spacing(12),
        )
        .padding(14)
        .width(Length::Fill)
        .style(subtle_box(p))
        .into()
    };

    // Saved Accounts list
    let mut acc_list = column![
        text(i18n.t("Saved Accounts", "Danh sách tài khoản đã lưu"))
            .size(16)
            .color(p.text)
    ]
    .spacing(8);

    if app.accounts.accounts.is_empty() {
        acc_list = acc_list.push(
            container(
                text(i18n.t(
                    "No accounts yet. Add an Offline/Local player profile above to start playing.",
                    "Chưa có tài khoản nào. Hãy thêm tài khoản Offline/Local ở trên để bắt đầu chơi."
                ))
                .size(13)
                .color(p.text_muted),
            )
            .padding(16)
            .width(Length::Fill)
            .style(subtle_box(p)),
        );
    } else {
        for acc in &app.accounts.accounts {
            let is_active =
                app.accounts.active_account().map(|a| a.id.as_str()) == Some(acc.id.as_str());

            let type_badge = if acc.is_microsoft() {
                neutral_tag("Microsoft", p)
            } else {
                neutral_tag("Local", p)
            };

            let mut actions = row![].spacing(8).align_y(Alignment::Center);
            if is_active {
                actions =
                    actions.push(pill(i18n.t("ACTIVE", "ĐANG DÙNG"), p.accent_soft, p.accent));
            } else {
                actions = actions.push(
                    button(text(i18n.t("Select", "Chọn")).size(12))
                        .padding([6, 12])
                        .style(primary_button(p))
                        .on_press(Message::SelectAccount(acc.id.clone())),
                );
            }
            if acc.is_microsoft() {
                actions = actions.push(
                    button(text(i18n.t("Refresh Token", "Làm mới token")).size(12))
                        .padding([6, 12])
                        .style(secondary_button(p))
                        .on_press(Message::RefreshMicrosoftAccount(acc.id.clone())),
                );
            }
            actions = actions.push(
                button(text(i18n.t("Remove", "Xóa")).size(12))
                    .padding([6, 12])
                    .style(ghost_danger_button(p))
                    .on_press(Message::RemoveAccount(acc.id.clone())),
            );

            let avatar_key = format!("avatar_{}", acc.username);
            let avatar_widget: Element<'a, Message> =
                if let Some(handle) = app.image_cache.get(&avatar_key) {
                    image(handle.clone())
                        .width(Length::Fixed(40.0))
                        .height(Length::Fixed(40.0))
                        .into()
                } else {
                    let ch = acc
                        .username
                        .chars()
                        .next()
                        .unwrap_or('P')
                        .to_ascii_uppercase()
                        .to_string();
                    container(text(ch).size(18).color(p.accent))
                        .width(Length::Fixed(40.0))
                        .height(Length::Fixed(40.0))
                        .center_x(Length::Fixed(40.0))
                        .center_y(Length::Fixed(40.0))
                        .style(subtle_box(p))
                        .into()
                };

            let card = container(
                row![
                    avatar_widget,
                    column![
                        row![
                            text(&acc.username)
                                .size(15)
                                .color(p.text)
                                .wrapping(text::Wrapping::WordOrGlyph),
                            type_badge
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .wrap()
                        .vertical_spacing(4),
                        text(format!("UUID: {}", acc.uuid))
                            .font(Font::MONOSPACE)
                            .size(11)
                            .color(p.text_muted)
                            .wrapping(text::Wrapping::WordOrGlyph),
                    ]
                    .spacing(4)
                    .width(Length::Fill),
                    actions,
                ]
                .align_y(Alignment::Center)
                .spacing(12),
            )
            .padding(14)
            .width(Length::Fill)
            .clip(true)
            .style(card_style(p));

            acc_list = acc_list.push(card);
        }
    }

    column![
        header,
        offline_card,
        scrollable(acc_list).height(Length::Fill),
        ms_card,
    ]
    .spacing(12)
    .height(Length::Fill)
    .into()
}
