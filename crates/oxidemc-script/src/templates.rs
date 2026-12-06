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
        "Auto Backup Worlds (Pre-Launch)",
        "Automatically compress saves/ into a timestamped ZIP before launching to prevent world loss.",
        ScriptHook::PreLaunch,
        compile_visual_actions_to_rhai(&backup_actions),
    );
    auto_backup.visual_actions = backup_actions;

    let update_actions = vec![VisualAction::UpdateAllMods];
    let mut auto_update = AutomationScript::new(
        "Auto Update Modrinth Mods",
        "Check and download the latest compatible versions of all tracked Modrinth mods.",
        ScriptHook::Manual,
        compile_visual_actions_to_rhai(&update_actions),
    );
    auto_update.visual_actions = update_actions;

    let fps_pack = AutomationScript::new(
        "Install Ultra-FPS Stack (Oxide / Fabric)",
        "Install Sodium, Lithium, ImmediatelyFast, FerriteCore, EntityCulling and tune RAM with zero gameplay changes.",
        ScriptHook::Manual,
        r#"// Lightweight zero-gameplay-impact FPS pack for Oxide / Fabric
mc.log("Checking loader: " + LOADER + " | MC " + MC_VERSION);

if LOADER != "Fabric" && LOADER != "Oxide (Ultra-FPS)" {
    mc.log("Warning: This script targets Oxide or Fabric instances.");
} else {
    let mods = ["sodium", "lithium", "immediatelyfast", "ferrite-core", "entityculling"];
    for slug in mods {
        mc.log("Installing FPS mod: " + slug);
        mc.install_mod(slug);
    }
    mc.set_ram(2048, 4096);
    mc.log("FPS optimization finished for " + INSTANCE_NAME + "!");
}
"#,
    );

    let options_sync = AutomationScript::new(
        "Auto-Configure options.txt",
        "Enforce renderDistance, maxFps, vsync, and narrator settings before every launch.",
        ScriptHook::PreLaunch,
        r#"// Standardize options.txt before launching Minecraft
mc.write_option("options.txt", "maxFps", "260");
mc.write_option("options.txt", "renderDistance", "12");
mc.write_option("options.txt", "enableVsync", "false");
mc.write_option("options.txt", "narrator", "0");
mc.log("Applied options.txt defaults for " + INSTANCE_NAME);
"#,
    );

    let server_sync = AutomationScript::new(
        "Sync Mods from JSON Server Manifest",
        "Fetch a list of Modrinth mod slugs from a JSON URL (e.g. friends' server) and install missing mods.",
        ScriptHook::Manual,
        r#"// Example JSON at URL: { "mods": ["fabric-api", "sodium", "voicechat"] }
let manifest_url = "https://example.com/server-mods.json";
mc.log("Reading manifest from: " + manifest_url);

// Uncomment after replacing manifest_url with your server JSON endpoint:
// let data = mc.http_get_json(manifest_url);
// for slug in data["mods"] {
//     if !mc.has_mod(slug) {
//         mc.log("Installing server mod: " + slug);
//         mc.install_mod(slug);
//     }
// }
mc.log("Edit manifest_url to point to your server JSON manifest.");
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
