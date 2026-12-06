use crate::app::{Message, OxideApp};
use crate::theme::{
    Palette, card_style, danger_button, input_style, primary_button, secondary_button, subtle_box,
};
use crate::views::pill;
use iced::widget::{button, column, container, image, row, scrollable, text, text_input};
use iced::{Alignment, Color, Element, Font, Length};

pub fn view<'a>(app: &'a OxideApp, p: Palette) -> Element<'a, Message> {
    let header = column![
        text("Quản lý Tài khoản Minecraft").size(24).color(p.text),
        text("Hỗ trợ song song tài khoản Microsoft chính hãng (OAuth Device Code) và tài khoản Offline/Local.")
            .size(13)
            .color(p.text_muted),
    ]
    .spacing(4);

    // Microsoft OAuth card
    let ms_card: Element<'a, Message> = if let Some(flow) = &app.ms_device_flow {
        container(
            column![
                text("Đang chờ xác nhận đăng nhập Microsoft...")
                    .size(16)
                    .color(p.info),
                text("1. Truy cập địa chỉ bên dưới trên trình duyệt và nhập mã xác nhận:")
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
                            button(text("Mở trình duyệt đăng nhập").size(13))
                                .padding([8, 14])
                                .style(primary_button(p))
                                .on_press(Message::OpenUrl(flow.verification_uri.clone())),
                            button(text("Hủy").size(13))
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
                text("Launcher sẽ tự động hoàn tất ngay sau khi bạn xác nhận trên Microsoft.")
                    .size(12)
                    .color(p.text_muted),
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
                    text("Đăng nhập Microsoft (Tạm hoãn — nâng cấp ở bản sau)")
                        .size(15)
                        .color(p.text_muted),
                    text("OAuth 2.0 Device Code đã có khung cơ bản nhưng tạm gác để ưu tiên hoàn thiện launcher & engine; khuyên dùng tài khoản Offline/Local ở trên để chơi ngay.")
                        .size(12)
                        .color(p.text_muted),
                ]
                .spacing(4)
                .width(Length::Fill),
                button(text(if app.ms_auth_busy {
                    "Đang khởi tạo..."
                } else {
                    "Đăng nhập Microsoft"
                })
                .size(14))
                .padding([10, 18])
                .style(primary_button(p))
                .on_press(Message::StartMicrosoftAuth),
            ]
            .align_y(Alignment::Center)
            .spacing(12),
        )
        .padding(16)
        .width(Length::Fill)
        .style(card_style(p))
        .into()
    };

    // Offline quick add card
    let offline_card = container(
        column![
            text("Thêm tài khoản Offline / Local").size(16).color(p.text),
            text("Phù hợp chơi Singleplayer, LAN hoặc test modpack nhanh (tự sinh UUIDv3 chuẩn Mojang).")
                .size(12)
                .color(p.text_muted),
            row![
                text_input("Nhập tên người chơi (VD: Steve_VN)", &app.offline_username_input)
                    .on_input(Message::OfflineUsernameChanged)
                    .on_submit(Message::AddOfflineAccount)
                    .style(input_style(p))
                    .padding(10)
                    .width(Length::Fill),
                button(text("+ Thêm tài khoản Offline").size(14))
                    .padding([10, 18])
                    .style(secondary_button(p))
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

    // Saved Accounts list
    let mut acc_list =
        column![text("Danh sách tài khoản đã lưu").size(16).color(p.text)].spacing(8);

    if app.accounts.accounts.is_empty() {
        acc_list = acc_list.push(
            container(
                text("Chưa có tài khoản nào. Hãy thêm tài khoản Offline hoặc đăng nhập Microsoft ở trên.")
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

            let mut actions = row![].spacing(8).align_y(Alignment::Center);
            if is_active {
                actions = actions.push(pill("ĐANG DÙNG", p.accent, p.on_accent));
            } else {
                actions = actions.push(
                    button(text("Chọn").size(12))
                        .padding([6, 12])
                        .style(primary_button(p))
                        .on_press(Message::SelectAccount(acc.id.clone())),
                );
            }
            if acc.is_microsoft() {
                actions = actions.push(
                    button(text("Làm mới token").size(12))
                        .padding([6, 12])
                        .style(secondary_button(p))
                        .on_press(Message::RefreshMicrosoftAccount(acc.id.clone())),
                );
            }
            actions = actions.push(
                button(text("Xóa").size(12))
                    .padding([6, 12])
                    .style(danger_button(p))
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
                        row![text(&acc.username).size(16).color(p.text), type_badge]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        text(format!("UUID: {}", acc.uuid))
                            .font(Font::MONOSPACE)
                            .size(11)
                            .color(p.text_muted),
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
            .style(card_style(p));

            acc_list = acc_list.push(card);
        }
    }

    column![
        header,
        offline_card,
        ms_card,
        scrollable(acc_list).height(Length::Fill),
    ]
    .spacing(12)
    .height(Length::Fill)
    .into()
}
