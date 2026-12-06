use crate::app::{Message, OxideApp, VisualActionKind};
use crate::theme::{
    Palette, card_style, danger_button, input_style, nav_button, primary_button, secondary_button,
    subtle_box,
};
use crate::views::{divider, pill};
use iced::widget::{
    button, column, container, pick_list, row, scrollable, text, text_editor, text_input, toggler,
};
use iced::{Alignment, Color, Element, Font, Length};
use oxidemc_script::ScriptHook;

pub fn view<'a>(app: &'a OxideApp, p: Palette) -> Element<'a, Message> {
    let header = row![
        column![
            text("Automation Studio (Rhai 100% Pure Rust)").size(24).color(p.text),
            text("Tự động hóa backup world, cập nhật mod, chỉnh options.txt, sync server bằng Visual Builder hoặc viết trực tiếp mã Rhai.")
                .size(13)
                .color(p.text_muted),
        ]
        .spacing(4)
        .width(Length::Fill),
        button(text("+ Tạo Script mới").size(13))
            .padding([10, 16])
            .style(primary_button(p))
            .on_press(Message::NewScript),
    ]
    .align_y(Alignment::Center)
    .spacing(12);

    // Left sidebar inside Automation Studio: Saved scripts + Template library
    let mut left_col = column![text("Kịch bản của bạn").size(14).color(p.text),]
        .spacing(8)
        .width(Length::Fill);

    for s in &app.script_store.scripts {
        let selected = app.selected_script_id.as_deref() == Some(s.id.as_str());
        let id_clone = s.id.clone();
        let row_item = container(
            column![
                row![
                    button(text(&s.name).size(13))
                        .width(Length::Fill)
                        .padding([6, 8])
                        .style(nav_button(p, selected))
                        .on_press(Message::SelectScript(s.id.clone())),
                    toggler(s.enabled)
                        .on_toggle(move |val| Message::ToggleScriptEnabled(id_clone.clone(), val)),
                ]
                .align_y(Alignment::Center)
                .spacing(6),
                row![pill(
                    s.hook.code_name(),
                    Color::from_rgba(p.info.r, p.info.g, p.info.b, 0.16),
                    p.info
                )]
                .padding([0, 8]),
            ]
            .spacing(4),
        )
        .padding(6)
        .width(Length::Fill)
        .style(subtle_box(p));
        left_col = left_col.push(row_item);
    }

    left_col = left_col
        .push(divider(p))
        .push(text("Thư viện Mẫu (1-Click)").size(14).color(p.text));

    for (idx, tpl) in app.templates.iter().enumerate() {
        left_col = left_col.push(
            container(
                column![
                    text(&tpl.name).size(12).color(p.text),
                    text(&tpl.description).size(11).color(p.text_muted),
                    button(text("+ Dùng mẫu này").size(11))
                        .padding([4, 10])
                        .style(secondary_button(p))
                        .on_press(Message::ImportTemplate(idx)),
                ]
                .spacing(5),
            )
            .padding(10)
            .width(Length::Fill)
            .style(subtle_box(p)),
        );
    }

    let left_pane = container(scrollable(left_col).height(Length::Fill))
        .width(Length::Fixed(300.0))
        .height(Length::Fill)
        .padding(12)
        .style(card_style(p));

    // Right pane: Script Editor + Visual Builder + Execution Output
    let right_pane: Element<'a, Message> = if let Some(script) = app.selected_script() {
        let mut target_options = vec!["Tất cả Instance".to_string()];
        for inst in &app.instances {
            target_options.push(inst.name.clone());
        }
        let selected_target = script
            .target_instance_id
            .as_deref()
            .and_then(|tid| {
                app.instances
                    .iter()
                    .find(|i| i.id == tid)
                    .map(|i| i.name.clone())
            })
            .unwrap_or_else(|| "Tất cả Instance".to_string());

        let meta_bar = column![
            row![
                text_input("Tên kịch bản...", &script.name)
                    .on_input(Message::ScriptNameChanged)
                    .style(input_style(p))
                    .padding(8)
                    .width(Length::Fill),
                pick_list(
                    ScriptHook::ALL,
                    Some(script.hook),
                    Message::ScriptHookSelected
                )
                .width(Length::Fixed(240.0)),
                pick_list(
                    target_options,
                    Some(selected_target),
                    Message::ScriptTargetSelected
                )
                .width(Length::Fixed(180.0)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            row![
                text_input("Mô tả ngắn...", &script.description)
                    .on_input(Message::ScriptDescChanged)
                    .style(input_style(p))
                    .padding(8)
                    .width(Length::Fill),
                button(
                    text(if app.show_visual_builder {
                        "Ẩn Visual Builder"
                    } else {
                        "✦ Visual Rule Builder"
                    })
                    .size(12)
                )
                .padding([8, 12])
                .style(secondary_button(p))
                .on_press(Message::ToggleVisualBuilder),
                button(text("Lưu").size(12))
                    .padding([8, 14])
                    .style(secondary_button(p))
                    .on_press(Message::SaveCurrentScript),
                button(
                    text(if app.script_running {
                        "Đang chạy..."
                    } else {
                        "▶ Chạy ngay"
                    })
                    .size(12)
                )
                .padding([8, 16])
                .style(primary_button(p))
                .on_press(Message::RunCurrentScript),
                button(text("Xóa").size(12))
                    .padding([8, 12])
                    .style(danger_button(p))
                    .on_press(Message::DeleteCurrentScript),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(8);

        let mut editor_col = column![meta_bar].spacing(10).height(Length::Fill);

        if app.show_visual_builder {
            editor_col = editor_col.push(visual_builder_panel(app, script, p));
        }

        let api_hint = container(
            text("API Rhai có sẵn: mc.log(s) • mc.backup_worlds() • mc.install_mod(slug) • mc.update_mods() • mc.enable_mod(f) • mc.disable_mod(f) • mc.set_ram(min, max) • mc.set_jvm_args(s) • mc.write_option(file, k, v) • mc.sync_dir(src, dst) • mc.http_get_json(url)  |  Biến: INSTANCE_NAME, MC_VERSION, LOADER, HOOK")
                .size(11)
                .color(p.text_muted),
        )
        .padding([6, 10])
        .width(Length::Fill)
        .style(subtle_box(p));

        let code_editor = text_editor(&app.script_editor_content)
            .font(Font::MONOSPACE)
            .size(13)
            .height(Length::FillPortion(3))
            .on_action(Message::ScriptCodeAction);

        editor_col = editor_col.push(api_hint).push(code_editor);

        // Execution Output Panel
        if let Some(res) = &app.last_script_result {
            let status_pill = if res.success {
                pill(
                    format!("THÀNH CÔNG ({} ms)", res.duration_ms),
                    Color::from_rgba(p.accent.r, p.accent.g, p.accent.b, 0.2),
                    p.accent,
                )
            } else {
                pill(
                    format!("LỖI ({} ms)", res.duration_ms),
                    Color::from_rgba(p.danger.r, p.danger.g, p.danger.b, 0.2),
                    p.danger,
                )
            };

            let mut out_lines = column![].spacing(3);
            for line in &res.logs {
                out_lines = out_lines.push(text(line).font(Font::MONOSPACE).size(12).color(p.text));
            }
            if let Some(err) = &res.error {
                out_lines = out_lines.push(
                    text(format!("ERROR: {err}"))
                        .font(Font::MONOSPACE)
                        .size(12)
                        .color(p.danger),
                );
            }
            if res.logs.is_empty() && res.error.is_none() {
                out_lines = out_lines.push(
                    text("(Kịch bản chạy xong, không có output log)")
                        .size(12)
                        .color(p.text_muted),
                );
            }

            let out_panel = container(
                column![
                    row![
                        text(format!("Kết quả chạy: {}", res.script_name))
                            .size(13)
                            .color(p.text)
                            .width(Length::Fill),
                        status_pill,
                    ]
                    .align_y(Alignment::Center),
                    scrollable(out_lines).height(Length::Fixed(120.0)),
                ]
                .spacing(6),
            )
            .padding(10)
            .width(Length::Fill)
            .style(subtle_box(p));

            editor_col = editor_col.push(out_panel);
        }

        container(editor_col)
            .padding(16)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(card_style(p))
            .into()
    } else {
        container(
            text("Chọn một kịch bản ở cột trái hoặc bấm '+ Tạo Script mới'.")
                .size(15)
                .color(p.text_muted),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(card_style(p))
        .into()
    };

    column![
        header,
        row![left_pane, right_pane]
            .spacing(16)
            .height(Length::Fill)
            .width(Length::Fill),
    ]
    .spacing(12)
    .height(Length::Fill)
    .into()
}

fn visual_builder_panel<'a>(
    app: &'a OxideApp,
    script: &'a oxidemc_script::AutomationScript,
    p: Palette,
) -> Element<'a, Message> {
    let mut arg_inputs = row![
        pick_list(
            VisualActionKind::ALL,
            Some(app.visual_kind),
            Message::VisualActionKindSelected
        )
        .width(Length::Fixed(240.0)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    match app.visual_kind {
        VisualActionKind::BackupWorlds => {
            arg_inputs = arg_inputs.push(
                text_input("Tên world (để trống = backup tất cả)", &app.visual_arg1)
                    .on_input(Message::VisualArg1Changed)
                    .style(input_style(p))
                    .padding(7)
                    .width(Length::Fill),
            );
        }
        VisualActionKind::UpdateAllMods => {
            arg_inputs = arg_inputs.push(
                text("Tự động cập nhật toàn bộ mod Modrinth tương thích.")
                    .size(12)
                    .color(p.text_muted)
                    .width(Length::Fill),
            );
        }
        VisualActionKind::InstallModrinthMod => {
            arg_inputs = arg_inputs.push(
                text_input(
                    "Modrinth slug (VD: sodium, lithium, iris)",
                    &app.visual_arg1,
                )
                .on_input(Message::VisualArg1Changed)
                .style(input_style(p))
                .padding(7)
                .width(Length::Fill),
            );
        }
        VisualActionKind::ToggleMod => {
            arg_inputs = arg_inputs
                .push(
                    text_input("Tên tệp mod (VD: sodium.jar)", &app.visual_arg1)
                        .on_input(Message::VisualArg1Changed)
                        .style(input_style(p))
                        .padding(7)
                        .width(Length::Fill),
                )
                .push(
                    text_input("true / false", &app.visual_arg2)
                        .on_input(Message::VisualArg2Changed)
                        .style(input_style(p))
                        .padding(7)
                        .width(Length::Fixed(100.0)),
                );
        }
        VisualActionKind::SetRam => {
            arg_inputs = arg_inputs
                .push(
                    text_input("Min MB (VD: 2048)", &app.visual_arg1)
                        .on_input(Message::VisualArg1Changed)
                        .style(input_style(p))
                        .padding(7)
                        .width(Length::Fixed(140.0)),
                )
                .push(
                    text_input("Max MB (VD: 4096)", &app.visual_arg2)
                        .on_input(Message::VisualArg2Changed)
                        .style(input_style(p))
                        .padding(7)
                        .width(Length::Fixed(140.0)),
                );
        }
        VisualActionKind::SetJvmArgs => {
            arg_inputs = arg_inputs.push(
                text_input("JVM Flags (VD: -XX:+UseG1GC)", &app.visual_arg1)
                    .on_input(Message::VisualArg1Changed)
                    .style(input_style(p))
                    .padding(7)
                    .width(Length::Fill),
            );
        }
        VisualActionKind::WriteOption => {
            arg_inputs = arg_inputs
                .push(
                    text_input("File (options.txt)", &app.visual_arg1)
                        .on_input(Message::VisualArg1Changed)
                        .style(input_style(p))
                        .padding(7)
                        .width(Length::Fixed(130.0)),
                )
                .push(
                    text_input("Key (maxFps)", &app.visual_arg2)
                        .on_input(Message::VisualArg2Changed)
                        .style(input_style(p))
                        .padding(7)
                        .width(Length::Fixed(130.0)),
                )
                .push(
                    text_input("Value (240)", &app.visual_arg3)
                        .on_input(Message::VisualArg3Changed)
                        .style(input_style(p))
                        .padding(7)
                        .width(Length::Fill),
                );
        }
        VisualActionKind::SyncDirectory => {
            arg_inputs = arg_inputs
                .push(
                    text_input("Thư mục nguồn", &app.visual_arg1)
                        .on_input(Message::VisualArg1Changed)
                        .style(input_style(p))
                        .padding(7)
                        .width(Length::Fill),
                )
                .push(
                    text_input("Thư mục đích (VD: config)", &app.visual_arg2)
                        .on_input(Message::VisualArg2Changed)
                        .style(input_style(p))
                        .padding(7)
                        .width(Length::Fixed(160.0)),
                );
        }
        VisualActionKind::LogMessage => {
            arg_inputs = arg_inputs.push(
                text_input("Nội dung thông báo log...", &app.visual_arg1)
                    .on_input(Message::VisualArg1Changed)
                    .style(input_style(p))
                    .padding(7)
                    .width(Length::Fill),
            );
        }
    }

    arg_inputs = arg_inputs.push(
        button(text("+ Thêm bước").size(12))
            .padding([7, 12])
            .style(primary_button(p))
            .on_press(Message::AddVisualAction),
    );

    let mut steps_col = column![].spacing(4);
    if script.visual_actions.is_empty() {
        steps_col = steps_col.push(
            text("Chưa có bước trực quan nào. Thêm hành động ở trên rồi bấm 'Sinh mã Rhai'!")
                .size(12)
                .color(p.text_muted),
        );
    } else {
        for (i, act) in script.visual_actions.iter().enumerate() {
            steps_col = steps_col.push(
                row![
                    text(format!("{}. {}", i + 1, act.summary()))
                        .size(12)
                        .color(p.text)
                        .width(Length::Fill),
                    button(text("✕").size(11))
                        .padding([2, 7])
                        .style(danger_button(p))
                        .on_press(Message::RemoveVisualAction(i)),
                ]
                .align_y(Alignment::Center)
                .spacing(6),
            );
        }
    }

    container(
        column![
            row![
                text("Visual Rule Builder (Không cần viết code)")
                    .size(13)
                    .color(p.accent)
                    .width(Length::Fill),
                button(text("⚡ Sinh mã Rhai từ các bước").size(12))
                    .padding([6, 12])
                    .style(primary_button(p))
                    .on_press(Message::CompileVisualToCode),
            ]
            .align_y(Alignment::Center),
            arg_inputs,
            steps_col,
        ]
        .spacing(8),
    )
    .padding(12)
    .width(Length::Fill)
    .style(subtle_box(p))
    .into()
}
