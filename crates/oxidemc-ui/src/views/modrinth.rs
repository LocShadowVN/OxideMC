use crate::app::{Message, OxideApp};
use crate::theme::{
    Palette, card_style, input_style, nav_button, primary_button, secondary_button, subtle_box,
};
use crate::views::{format_downloads, pill};
use iced::widget::{
    button, column, container, image, pick_list, row, scrollable, text, text_input, toggler,
};
use iced::{Alignment, Color, Element, Length};
use oxidemc_core::modrinth::{ProjectType, SortOrder};

pub fn view<'a>(app: &'a OxideApp, p: Palette) -> Element<'a, Message> {
    let target_label = if app.modrinth_type == ProjectType::Modpack {
        "Modpack sẽ tự động tạo một Instance mới kèm toàn bộ mod & cấu hình (.mrpack)".to_string()
    } else if let Some(inst) = app.selected_instance() {
        format!(
            "Đang cài vào Instance: {} (MC {} • {})",
            inst.name,
            inst.mc_version,
            inst.loader.display_name()
        )
    } else {
        "Chưa chọn Instance đích — hãy tạo Instance ở tab Instances trước khi cài Mod.".to_string()
    };

    let header = row![
        column![
            text("Modrinth Store — Tải Mod 1-Click")
                .size(24)
                .color(p.text),
            text(target_label).size(13).color(p.info),
        ]
        .spacing(4)
        .width(Length::Fill),
        pill(
            format!("{} kết quả", app.modrinth_total),
            Color::from_rgba(p.accent.r, p.accent.g, p.accent.b, 0.18),
            p.accent
        ),
    ]
    .align_y(Alignment::Center);

    // Content Type Tabs
    let mut type_tabs = row![].spacing(8).align_y(Alignment::Center);
    for pt in ProjectType::ALL {
        let active = app.modrinth_type == *pt;
        type_tabs = type_tabs.push(
            button(text(pt.display_name()).size(13))
                .padding([8, 14])
                .style(nav_button(p, active))
                .on_press(Message::ModrinthTypeChanged(*pt)),
        );
    }

    // Search & filter bar
    let search_bar = container(
        column![
            row![
                text_input(
                    "Tìm kiếm mod, shader, resource pack, modpack (VD: sodium, iris, create, cobblemon)...",
                    &app.modrinth_query
                )
                .on_input(Message::ModrinthQueryChanged)
                .on_submit(Message::ModrinthSearchSubmit)
                .style(input_style(p))
                .padding(10)
                .width(Length::Fill),
                pick_list(
                    SortOrder::ALL,
                    Some(app.modrinth_sort),
                    Message::ModrinthSortChanged
                )
                .width(Length::Fixed(185.0)),
                button(text(if app.modrinth_loading {
                    "Đang tìm..."
                } else {
                    "Tìm kiếm"
                })
                .size(14))
                .padding([10, 18])
                .style(primary_button(p))
                .on_press(Message::ModrinthSearchSubmit),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            row![
                type_tabs,
                container("").width(Length::Fill),
                toggler(app.modrinth_filter_instance)
                    .label("Lọc theo MC Version & Loader của Instance đang chọn")
                    .on_toggle(Message::ModrinthFilterByInstanceToggled),
            ]
            .align_y(Alignment::Center)
            .spacing(12),
        ]
        .spacing(10),
    )
    .padding(14)
    .width(Length::Fill)
    .style(card_style(p));

    // Results list
    let mut results_col = column![].spacing(10).width(Length::Fill);

    if app.modrinth_loading && app.modrinth_hits.is_empty() {
        results_col = results_col.push(
            container(
                text("Đang tải dữ liệu từ Modrinth API v2...")
                    .size(14)
                    .color(p.text_muted),
            )
            .padding(24)
            .width(Length::Fill)
            .style(subtle_box(p)),
        );
    } else if app.modrinth_hits.is_empty() {
        results_col = results_col.push(
            container(
                text("Không tìm thấy kết quả nào. Hãy thử tắt bộ lọc phiên bản hoặc đổi từ khóa.")
                    .size(14)
                    .color(p.text_muted),
            )
            .padding(24)
            .width(Length::Fill)
            .style(subtle_box(p)),
        );
    } else {
        let already_installed_ids: std::collections::HashSet<&str> = app
            .selected_instance()
            .map(|inst| {
                inst.tracked_files
                    .values()
                    .map(|t| t.project_id.as_str())
                    .collect()
            })
            .unwrap_or_default();

        for hit in &app.modrinth_hits {
            let is_installing = app.installing_projects.contains(&hit.project_id);
            let is_installed = app.modrinth_type != ProjectType::Modpack
                && already_installed_ids.contains(hit.project_id.as_str());

            let mut cats_row = row![].spacing(6);
            for cat in hit.categories.iter().take(4) {
                cats_row = cats_row.push(pill(
                    cat.as_str(),
                    Color::from_rgba(p.border.r, p.border.g, p.border.b, 0.5),
                    p.text_muted,
                ));
            }

            let install_label = if is_installing {
                "Đang cài..."
            } else if is_installed {
                "✓ Đã cài"
            } else if app.modrinth_type == ProjectType::Modpack {
                "+ Cài Modpack"
            } else {
                "+ Cài ngay"
            };

            let action_btn = if is_installing {
                button(text(install_label).size(13))
                    .padding([9, 16])
                    .style(secondary_button(p))
            } else if is_installed {
                button(text(install_label).size(13))
                    .padding([9, 16])
                    .style(secondary_button(p))
                    .on_press(Message::ModrinthInstallHit(hit.clone()))
            } else {
                button(text(install_label).size(13))
                    .padding([9, 16])
                    .style(primary_button(p))
                    .on_press(Message::ModrinthInstallHit(hit.clone()))
            };

            let icon_key = format!("mod_{}", hit.project_id);
            let thumb: Element<'a, Message> = if let Some(handle) = app.image_cache.get(&icon_key) {
                image(handle.clone())
                    .width(Length::Fixed(48.0))
                    .height(Length::Fixed(48.0))
                    .into()
            } else {
                let initial = hit
                    .title
                    .chars()
                    .next()
                    .unwrap_or('M')
                    .to_ascii_uppercase()
                    .to_string();
                container(text(initial).size(20).color(p.accent))
                    .width(Length::Fixed(48.0))
                    .height(Length::Fixed(48.0))
                    .center_x(Length::Fixed(48.0))
                    .center_y(Length::Fixed(48.0))
                    .style(subtle_box(p))
                    .into()
            };

            let card = container(
                row![
                    thumb,
                    column![
                        row![
                            text(&hit.title).size(16).color(p.text),
                            text(format!("bởi {}", hit.author))
                                .size(12)
                                .color(p.text_muted),
                            pill(
                                format!("⬇ {}", format_downloads(hit.downloads)),
                                Color::from_rgba(p.info.r, p.info.g, p.info.b, 0.16),
                                p.info
                            ),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        text(&hit.description).size(13).color(p.text_muted),
                        cats_row,
                    ]
                    .spacing(6)
                    .width(Length::Fill),
                    action_btn,
                ]
                .spacing(14)
                .align_y(Alignment::Center),
            )
            .padding(14)
            .width(Length::Fill)
            .style(card_style(p));

            results_col = results_col.push(card);
        }
    }

    let current_page = (app.modrinth_offset / 24) + 1;
    let total_pages = app.modrinth_total.div_ceil(24).max(1);
    let prev_btn = {
        let b = button(text("← Trang trước").size(12))
            .padding([7, 14])
            .style(secondary_button(p));
        if app.modrinth_offset >= 24 && !app.modrinth_loading {
            b.on_press(Message::ModrinthPrevPage)
        } else {
            b
        }
    };
    let next_btn = {
        let b = button(text("Trang sau →").size(12))
            .padding([7, 14])
            .style(secondary_button(p));
        if app.modrinth_offset + 24 < app.modrinth_total && !app.modrinth_loading {
            b.on_press(Message::ModrinthNextPage)
        } else {
            b
        }
    };
    let pager = row![
        prev_btn,
        container("").width(Length::Fill),
        text(format!("Trang {current_page} / {total_pages}"))
            .size(12)
            .color(p.text_muted),
        container("").width(Length::Fill),
        next_btn,
    ]
    .align_y(Alignment::Center)
    .spacing(12);

    column![
        header,
        search_bar,
        scrollable(results_col).height(Length::Fill),
        pager,
    ]
    .spacing(12)
    .height(Length::Fill)
    .into()
}
