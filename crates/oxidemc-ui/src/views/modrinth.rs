use crate::app::{ContentSource, Message, OxideApp};
use crate::i18n::Labeled;
use crate::theme::{
    Palette, card_style, ghost_button, input_style, nav_button, primary_button, secondary_button,
    segmented_bar, segmented_tab_button, subtle_box,
};
use crate::views::{format_downloads, neutral_tag};
use iced::widget::{
    button, column, container, image, pick_list, row, scrollable, text, text_input, toggler,
};
use iced::{Alignment, Element, Length};
use oxidemc_core::modrinth::{ProjectType, SortOrder};

pub fn view<'a>(app: &'a OxideApp, p: Palette) -> Element<'a, Message> {
    let i18n = app.i18n();
    let lang = app.lang();

    let is_cf = app.content_source == ContentSource::CurseForge;
    let cf_has_key =
        oxidemc_core::curseforge::resolve_api_key(Some(&app.config.curseforge_api_key)).is_some();

    let target_label = if app.modrinth_type == ProjectType::Modpack {
        if is_cf {
            i18n.t(
                "CurseForge Modpacks create a new Instance with overrides & Forge/NeoForge/Fabric loader.",
                "CurseForge Modpack tự tạo Instance mới kèm overrides & loader Forge/NeoForge/Fabric.",
            )
            .to_string()
        } else {
            i18n.t(
                "Modpacks automatically create a new Instance with all mods & overrides (.mrpack).",
                "Modpack sẽ tự động tạo một Instance mới kèm toàn bộ mod & cấu hình (.mrpack).",
            )
            .to_string()
        }
    } else if let Some(inst) = app.selected_instance() {
        format!(
            "{}: {} (MC {} • {})",
            i18n.t("Installing into Instance", "Đang cài vào Instance"),
            inst.name,
            inst.mc_version,
            inst.loader.display_name()
        )
    } else {
        i18n.t(
            "No target Instance selected — create or select an Instance first.",
            "Chưa chọn Instance đích — hãy tạo Instance ở tab Instances trước khi cài Mod.",
        )
        .to_string()
    };

    let mut source_tabs_row = row![].spacing(4).align_y(Alignment::Center);
    for src in ContentSource::ALL {
        let active = app.content_source == *src;
        source_tabs_row = source_tabs_row.push(
            button(text(src.display_name()).size(12))
                .padding([6, 14])
                .style(segmented_tab_button(p, active))
                .on_press(Message::ContentSourceChanged(*src)),
        );
    }
    let source_tabs = container(source_tabs_row)
        .padding(3)
        .style(segmented_bar(p));

    let header = row![
        column![
            text(if is_cf { "CurseForge" } else { "Modrinth" })
                .size(22)
                .color(p.text),
            text(target_label).size(12).color(p.text_muted),
        ]
        .spacing(2)
        .width(Length::Fill),
        source_tabs,
        neutral_tag(
            format!("{} {}", app.modrinth_total, i18n.t("results", "kết quả")),
            p
        ),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    // Segmented Content Type Tabs
    let mut type_tabs_row = row![].spacing(4).align_y(Alignment::Center);
    for pt in ProjectType::ALL {
        let active = app.modrinth_type == *pt;
        type_tabs_row = type_tabs_row.push(
            button(text(pt.display_name()).size(12))
                .padding([6, 12])
                .style(segmented_tab_button(p, active))
                .on_press(Message::ModrinthTypeChanged(*pt)),
        );
    }
    let type_tabs = container(type_tabs_row).padding(3).style(segmented_bar(p));

    // Localized SortOrder picker
    let sort_options: Vec<Labeled<SortOrder>> = SortOrder::ALL
        .iter()
        .map(|&s| Labeled::new(s, s.label(lang)))
        .collect();
    let selected_sort = Some(Labeled::new(
        app.modrinth_sort,
        app.modrinth_sort.label(lang),
    ));

    // Quick category filter pills (for Mods & Modpacks)
    let categories: &[(Option<&'static str>, &'static str)] = &[
        (None, i18n.t("All Categories", "Tất cả")),
        (Some("optimization"), i18n.t("Optimization", "Tối ưu FPS")),
        (Some("technology"), i18n.t("Technology", "Công nghệ")),
        (Some("adventure"), i18n.t("Adventure", "Phiêu lưu")),
        (Some("magic"), i18n.t("Magic", "Phép thuật")),
        (Some("utility"), i18n.t("Utility", "Tiện ích")),
        (Some("library"), i18n.t("Library", "Thư viện")),
    ];
    let mut cat_row = row![].spacing(6).align_y(Alignment::Center);
    for (slug, label) in categories {
        let active = app.modrinth_category.as_deref() == *slug;
        cat_row = cat_row.push(
            button(text(*label).size(11))
                .padding([4, 10])
                .style(nav_button(p, active))
                .on_press(Message::ModrinthCategoryChanged(
                    slug.map(|s| s.to_string()),
                )),
        );
    }

    // Search & filter bar
    let mut search_col = column![
        row![
            text_input(
                i18n.t(
                    "Search mods, shaders, resource packs, modpacks (e.g. sodium, iris, lithium, fabric-api)...",
                    "Tìm kiếm mod, shader, resource pack, modpack (VD: sodium, iris, create, cobblemon)..."
                ),
                &app.modrinth_query
            )
            .on_input(Message::ModrinthQueryChanged)
            .on_submit(Message::ModrinthSearchSubmit)
            .style(input_style(p))
            .padding(10)
            .width(Length::Fill),
            pick_list(sort_options, selected_sort, |item| {
                Message::ModrinthSortChanged(item.value)
            })
            .width(Length::Fixed(165.0)),
            button(
                text(if app.modrinth_loading {
                    i18n.t("Searching...", "Đang tìm...")
                } else {
                    i18n.t("Search", "Tìm kiếm")
                })
                .size(14)
            )
            .padding([10, 16])
            .style(primary_button(p))
            .on_press(Message::ModrinthSearchSubmit),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        row![
            type_tabs,
            toggler(app.modrinth_filter_instance)
                .label(i18n.t(
                    "Match selected Instance MC Version & Loader",
                    "Lọc theo MC Version & Loader của Instance đang chọn"
                ))
                .on_toggle(Message::ModrinthFilterByInstanceToggled),
        ]
        .align_y(Alignment::Center)
        .spacing(12)
        .wrap()
        .vertical_spacing(8),
    ]
    .spacing(10);

    if !is_cf && matches!(app.modrinth_type, ProjectType::Mod | ProjectType::Modpack) {
        search_col = search_col.push(cat_row.wrap().vertical_spacing(6));
    }

    let search_bar = container(search_col)
        .padding(14)
        .width(Length::Fill)
        .style(card_style(p));

    // Optional Version Inspector Drawer
    let version_drawer: Option<Element<'a, Message>> = app.inspecting_project.as_ref().map(|hit| {
        let mut ver_list = column![].spacing(6).width(Length::Fill);
        if app.loading_versions {
            ver_list = ver_list.push(
                text(i18n.t("Loading compatible versions...", "Đang tải danh sách phiên bản..."))
                    .size(12)
                    .color(p.text_muted),
            );
        } else if app.inspecting_versions.is_empty() {
            ver_list = ver_list.push(
                text(i18n.t(
                    "No compatible versions found for the selected Instance MC version/loader.",
                    "Không tìm thấy phiên bản tương thích với MC version/loader của Instance đang chọn."
                ))
                .size(12)
                .color(p.warn),
            );
        } else {
            for v in app.inspecting_versions.iter().take(20) {
                let gv_summary = v
                    .game_versions
                    .iter()
                    .take(4)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ");
                let loaders_summary = v.loaders.join(", ");
                let installing = app.installing_projects.contains(&hit.project_id);
                let btn = if installing {
                    button(text(i18n.t("Installing...", "Đang cài...")).size(11))
                        .padding([5, 10])
                        .style(secondary_button(p))
                } else {
                    button(text(i18n.t("Install", "Cài bản này")).size(11))
                        .padding([5, 10])
                        .style(primary_button(p))
                        .on_press(Message::InstallSpecificModrinthVersion {
                            project_id: hit.project_id.clone(),
                            title: hit.title.clone(),
                            version_id: v.id.clone(),
                        })
                };
                ver_list = ver_list.push(
                    container(
                        row![
                            column![
                                text(format!("{} ({})", v.name, v.version_number))
                                    .size(12)
                                    .color(p.text),
                                text(format!("MC: {gv_summary}  •  {loaders_summary}"))
                                    .size(11)
                                    .color(p.text_muted),
                            ]
                            .spacing(2)
                            .width(Length::Fill),
                            btn,
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding([6, 10])
                    .width(Length::Fill)
                    .style(subtle_box(p)),
                );
            }
        }

        container(
            column![
                row![
                    text(format!(
                        "{}: {}",
                        i18n.t("Versions for", "Các phiên bản của"),
                        hit.title
                    ))
                    .size(14)
                    .color(p.text)
                    .width(Length::Fill),
                    button(text(i18n.t("Close", "Đóng")).size(11))
                        .padding([4, 10])
                        .style(secondary_button(p))
                        .on_press(Message::CloseVersionInspector),
                ]
                .align_y(Alignment::Center),
                scrollable(ver_list).height(Length::Fixed(190.0)),
            ]
            .spacing(8),
        )
        .padding(12)
        .width(Length::Fill)
        .style(card_style(p))
        .into()
    });

    // Results list
    let mut results_col = column![].spacing(10).width(Length::Fill);

    if is_cf && !cf_has_key {
        results_col = results_col.push(
            container(
                column![
                    text(i18n.t(
                        "CurseForge API Key Required",
                        "Cần nhập CurseForge API Key"
                    ))
                    .size(15)
                    .color(p.text),
                    text(i18n.t(
                        "CurseForge Core API requires a free developer API key from console.curseforge.com. Local CurseForge .zip modpack import works in Instances even without a key.",
                        "CurseForge Core API yêu cầu một API key miễn phí từ console.curseforge.com. Nhập modpack .zip CurseForge cục bộ ở tab Instances vẫn hoạt động (trích overrides) kể cả khi chưa có key."
                    ))
                    .size(12)
                    .color(p.text_muted)
                    .wrapping(text::Wrapping::WordOrGlyph),
                    row![
                        text_input(
                            i18n.t("Paste CurseForge API Key ($2a$10$...)", "Dán CurseForge API Key ($2a$10$...)"),
                            &app.config.curseforge_api_key
                        )
                        .on_input(Message::CurseForgeApiKeyChanged)
                        .on_submit(Message::SaveGlobalSettings)
                        .secure(true)
                        .style(input_style(p))
                        .padding([9, 11])
                        .width(Length::Fill),
                        button(text(i18n.t("Save & Search", "Lưu & Tìm")).size(12))
                            .padding([9, 14])
                            .style(primary_button(p))
                            .on_press(Message::ModrinthSearchSubmit),
                        button(text(i18n.t("Get Free Key", "Lấy Key miễn phí")).size(12))
                            .padding([9, 14])
                            .style(secondary_button(p))
                            .on_press(Message::OpenUrl("https://console.curseforge.com/".to_string())),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                ]
                .spacing(10),
            )
            .padding(18)
            .width(Length::Fill)
            .style(card_style(p)),
        );
    } else if app.modrinth_loading && app.modrinth_hits.is_empty() {
        results_col = results_col.push(
            container(
                text(if is_cf {
                    i18n.t(
                        "Loading results from CurseForge API v1...",
                        "Đang tải dữ liệu từ CurseForge API v1...",
                    )
                } else {
                    i18n.t(
                        "Loading results from Modrinth API v2...",
                        "Đang tải dữ liệu từ Modrinth API v2...",
                    )
                })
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
                text(i18n.t(
                    "No results found. Try disabling the version filter or changing your keywords.",
                    "Không tìm thấy kết quả nào. Hãy thử tắt bộ lọc phiên bản hoặc đổi từ khóa.",
                ))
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
            let cf_tracked_key = format!("cf:{}", hit.project_id);
            let is_installed = app.modrinth_type != ProjectType::Modpack
                && (already_installed_ids.contains(hit.project_id.as_str())
                    || already_installed_ids.contains(cf_tracked_key.as_str()));

            let mut cats_row = row![].spacing(6);
            for cat in hit.categories.iter().take(4) {
                cats_row = cats_row.push(neutral_tag(cat.as_str(), p));
            }

            let install_label = if is_installing {
                i18n.t("Installing...", "Đang cài...")
            } else if is_installed {
                i18n.t("Installed", "Đã cài")
            } else if app.modrinth_type == ProjectType::Modpack {
                i18n.t("Install Modpack", "Cài Modpack")
            } else {
                i18n.t("Install", "Cài đặt")
            };

            let action_btn = if is_installing {
                button(text(install_label).size(13))
                    .padding([8, 14])
                    .style(secondary_button(p))
            } else if is_installed {
                button(text(install_label).size(13))
                    .padding([8, 14])
                    .style(secondary_button(p))
                    .on_press(Message::ModrinthInstallHit(hit.clone()))
            } else {
                button(text(install_label).size(13))
                    .padding([8, 14])
                    .style(primary_button(p))
                    .on_press(Message::ModrinthInstallHit(hit.clone()))
            };

            let web_url = if is_cf {
                let section = match app.modrinth_type {
                    ProjectType::Mod => "mc-mods",
                    ProjectType::Modpack => "modpacks",
                    ProjectType::ResourcePack => "texture-packs",
                    ProjectType::Shader => "shaders",
                };
                format!(
                    "https://www.curseforge.com/minecraft/{section}/{}",
                    hit.slug
                )
            } else {
                format!("https://modrinth.com/{}/{}", hit.project_type, hit.slug)
            };
            let mut right_actions = row![].spacing(6).align_y(Alignment::Center);
            if !is_cf && app.modrinth_type != ProjectType::Modpack {
                right_actions = right_actions.push(
                    button(text(i18n.t("Versions", "Phiên bản")).size(12))
                        .padding([7, 10])
                        .style(ghost_button(p))
                        .on_press(Message::InspectModrinthVersions(hit.clone())),
                );
            }
            right_actions = right_actions
                .push(
                    button(text(i18n.t("Web", "Web")).size(12))
                        .padding([7, 10])
                        .style(ghost_button(p))
                        .on_press(Message::OpenUrl(web_url)),
                )
                .push(action_btn);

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
                            text(&hit.title)
                                .size(15)
                                .color(p.text)
                                .wrapping(text::Wrapping::WordOrGlyph),
                            text(format!("{} {}", i18n.t("by", "bởi"), hit.author))
                                .size(12)
                                .color(p.text_muted),
                            neutral_tag(
                                format!(
                                    "{} {}",
                                    format_downloads(hit.downloads),
                                    i18n.t("downloads", "tải")
                                ),
                                p
                            ),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .wrap()
                        .vertical_spacing(4),
                        text(&hit.description)
                            .size(12)
                            .color(p.text_secondary)
                            .wrapping(text::Wrapping::WordOrGlyph),
                        cats_row.wrap().vertical_spacing(4),
                    ]
                    .spacing(6)
                    .width(Length::Fill),
                    right_actions,
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            )
            .padding([14, 16])
            .width(Length::Fill)
            .clip(true)
            .style(card_style(p));

            results_col = results_col.push(card);
        }
    }

    let current_page = (app.modrinth_offset / 24) + 1;
    let total_pages = app.modrinth_total.div_ceil(24).max(1);
    let prev_btn = {
        let b = button(text(i18n.t("Previous", "Trang trước")).size(12))
            .padding([7, 14])
            .style(secondary_button(p));
        if app.modrinth_offset >= 24 && !app.modrinth_loading {
            b.on_press(Message::ModrinthPrevPage)
        } else {
            b
        }
    };
    let next_btn = {
        let b = button(text(i18n.t("Next", "Trang sau")).size(12))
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
        text(format!(
            "{} {current_page} / {total_pages}",
            i18n.t("Page", "Trang")
        ))
        .size(12)
        .color(p.text_muted),
        container("").width(Length::Fill),
        next_btn,
    ]
    .align_y(Alignment::Center)
    .spacing(12);

    let mut page = column![header, search_bar].spacing(12).height(Length::Fill);
    if let Some(drawer) = version_drawer {
        page = page.push(drawer);
    }
    page.push(scrollable(results_col).height(Length::Fill))
        .push(pager)
        .into()
}
