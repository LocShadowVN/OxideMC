use crate::model::{AutomationScript, ScriptHook, VisualAction, compile_visual_actions_to_rhai};

/// Built-in starter scripts added on first launch (disabled by default so user explicitly opts in).
pub fn default_initial_scripts() -> Vec<AutomationScript> {
    let mut templates = builtin_templates();
    for s in &mut templates {
        s.enabled = false;
    }
    templates.truncate(3);
    templates
}

/// Library of ready-to-use Rhai automation templates.
pub fn builtin_templates() -> Vec<AutomationScript> {
    let backup_actions = vec![VisualAction::BackupWorlds {
        world_name: String::new(),
    }];
    let mut auto_backup = AutomationScript::new(
        "Auto Backup World (Pre-Launch)",
        "Tự động nén thư mục saves/ thành file ZIP trước khi mở game để tránh mất map khi lỗi mod.",
        ScriptHook::PreLaunch,
        compile_visual_actions_to_rhai(&backup_actions),
    );
    auto_backup.visual_actions = backup_actions;

    let update_actions = vec![VisualAction::UpdateAllMods];
    let mut auto_update = AutomationScript::new(
        "Auto Update Modrinth Mods",
        "Tự động kiểm tra và tải phiên bản mới nhất của tất cả mod Modrinth tương thích.",
        ScriptHook::Manual,
        compile_visual_actions_to_rhai(&update_actions),
    );
    auto_update.visual_actions = update_actions;

    let fps_pack = AutomationScript::new(
        "Cài bộ tối ưu FPS (Oxide / Fabric)",
        "Cài đặt Sodium, Lithium, ImmediatelyFast, FerriteCore, EntityCulling và cấu hình JVM mượt mà không ảnh hưởng gameplay.",
        ScriptHook::Manual,
        r#"// Bộ tăng FPS siêu nhẹ cho Oxide / Fabric (không đổi gameplay gốc)
mc.log("Kiểm tra loader: " + LOADER + " | MC " + MC_VERSION);

if LOADER != "Fabric" && LOADER != "Oxide (Ultra-FPS)" {
    mc.log("Cảnh báo: Kịch bản này dành cho instance Oxide hoặc Fabric!");
} else {
    let mods = ["sodium", "lithium", "immediatelyfast", "ferrite-core", "entityculling"];
    for slug in mods {
        mc.log("Đang cài mod tối ưu: " + slug);
        mc.install_mod(slug);
    }
    mc.set_ram(2048, 4096);
    mc.log("Đã tối ưu hóa hoàn tất cho " + INSTANCE_NAME + "!");
}
"#,
    );

    let options_sync = AutomationScript::new(
        "Cấu hình options.txt tự động",
        "Đặt sẵn renderDistance, maxFps và fullbright/gamma mỗi khi khởi chạy game.",
        ScriptHook::PreLaunch,
        r#"// Chuẩn hóa options.txt trước khi mở Minecraft
mc.write_option("options.txt", "maxFps", "260");
mc.write_option("options.txt", "renderDistance", "12");
mc.write_option("options.txt", "enableVsync", "false");
mc.write_option("options.txt", "narrator", "0");
mc.log("Đã áp dụng cấu hình options.txt cho " + INSTANCE_NAME);
"#,
    );

    let server_sync = AutomationScript::new(
        "Đồng bộ Mod từ JSON Server Manifest",
        "Tải danh sách slug mod từ URL JSON (ví dụ server bạn bè) và tự cài các mod còn thiếu.",
        ScriptHook::Manual,
        r#"// Ví dụ JSON tại URL: { "mods": ["fabric-api", "sodium", "voicechat"] }
let manifest_url = "https://example.com/server-mods.json";
mc.log("Đang đọc manifest từ: " + manifest_url);

// Bỏ chú thích dòng dưới sau khi thay bằng URL server thật của bạn:
// let data = mc.http_get_json(manifest_url);
// for slug in data["mods"] {
//     if !mc.has_mod(slug) {
//         mc.log("Cài mod mới từ server: " + slug);
//         mc.install_mod(slug);
//     }
// }
mc.log("Hãy chỉnh manifest_url thành địa chỉ JSON của server bạn.");
"#,
    );

    vec![
        auto_backup,
        auto_update,
        fps_pack,
        options_sync,
        server_sync,
    ]
}
