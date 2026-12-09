use crate::model::{AutomationScript, ScriptHook};
use oxidemc_core::instance::{ContentKind, Instance, InstanceManager};
use oxidemc_core::modrinth::{install_project_with_deps, safe_join, update_all_content};
use oxidemc_core::paths::LauncherPaths;
use reqwest::Client;
use rhai::{Array, Dynamic, Engine, EvalAltResult, Scope};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct ScriptExecutionResult {
    pub script_id: String,
    pub script_name: String,
    pub success: bool,
    pub logs: Vec<String>,
    pub duration_ms: u128,
    pub error: Option<String>,
    pub instance_modified: bool,
}

#[derive(Clone)]
struct McApi {
    paths: LauncherPaths,
    http: Client,
    rt: tokio::runtime::Handle,
    instance: Arc<Mutex<Option<Instance>>>,
    logs: Arc<Mutex<Vec<String>>>,
    modified: Arc<Mutex<bool>>,
}

impl McApi {
    fn push_log(&self, msg: impl Into<String>) {
        let s = msg.into();
        if let Ok(mut g) = self.logs.lock() {
            g.push(s);
        }
    }

    fn require_instance(&self) -> Result<Instance, Box<EvalAltResult>> {
        self.instance
            .lock()
            .map_err(|_| Box::<EvalAltResult>::from("Instance lock poisoned"))?
            .clone()
            .ok_or_else(|| {
                Box::<EvalAltResult>::from("No target Instance selected for this script action")
            })
    }

    fn save_instance(&self, inst: Instance) -> Result<(), Box<EvalAltResult>> {
        InstanceManager::new(&self.paths)
            .save(&inst)
            .map_err(|e| format!("Failed to save instance: {e}"))?;
        if let Ok(mut g) = self.instance.lock() {
            *g = Some(inst);
        }
        if let Ok(mut m) = self.modified.lock() {
            *m = true;
        }
        Ok(())
    }

    fn log(&mut self, msg: &str) {
        self.push_log(msg.to_string());
    }

    fn backup_worlds(&mut self) -> Result<String, Box<EvalAltResult>> {
        let inst = self.require_instance()?;
        let mgr = InstanceManager::new(&self.paths);
        let zip_path = mgr
            .backup_worlds(&inst, None)
            .map_err(|e| format!("Backup failed: {e}"))?;
        let display = zip_path.display().to_string();
        self.push_log(format!("[Backup] Created: {display}"));
        Ok(display)
    }

    fn backup_world(&mut self, world_name: &str) -> Result<String, Box<EvalAltResult>> {
        let inst = self.require_instance()?;
        let mgr = InstanceManager::new(&self.paths);
        let zip_path = mgr
            .backup_worlds(&inst, Some(world_name))
            .map_err(|e| format!("Backup '{world_name}' failed: {e}"))?;
        let display = zip_path.display().to_string();
        self.push_log(format!("[Backup] Created: {display}"));
        Ok(display)
    }

    fn list_mods(&mut self) -> Result<Array, Box<EvalAltResult>> {
        let inst = self.require_instance()?;
        let mgr = InstanceManager::new(&self.paths);
        let items = mgr
            .list_content(&inst, ContentKind::Mod)
            .map_err(|e| format!("Failed to list mods: {e}"))?;
        Ok(items
            .into_iter()
            .map(|f| Dynamic::from(f.filename))
            .collect())
    }

    fn has_mod(&mut self, needle: &str) -> Result<bool, Box<EvalAltResult>> {
        let inst = self.require_instance()?;
        let mgr = InstanceManager::new(&self.paths);
        let items = mgr
            .list_content(&inst, ContentKind::Mod)
            .map_err(|e| format!("Failed to list mods: {e}"))?;
        let lower = needle.to_ascii_lowercase();
        Ok(items.into_iter().any(|f| {
            f.filename.to_ascii_lowercase().contains(&lower)
                || f.tracked
                    .as_ref()
                    .map(|t| {
                        t.title.to_ascii_lowercase().contains(&lower)
                            || t.project_id.eq_ignore_ascii_case(needle)
                    })
                    .unwrap_or(false)
        }))
    }

    fn install_content(
        &mut self,
        slug: &str,
        kind: ContentKind,
    ) -> Result<Array, Box<EvalAltResult>> {
        let mut inst = self.require_instance()?;
        let http = self.http.clone();
        let paths = self.paths.clone();
        let slug_owned = slug.to_string();
        let report = self
            .rt
            .block_on(async move {
                install_project_with_deps(&http, &paths, &mut inst, &slug_owned, None, kind, None)
                    .await
                    .map(|rep| (inst, rep))
            })
            .map_err(|e| format!("Failed to install '{slug}': {e}"))?;

        let (updated_inst, rep) = report;
        self.save_instance(updated_inst)?;
        for item in &rep.installed {
            self.push_log(format!("[Modrinth] Installed: {item}"));
        }
        Ok(rep.installed.into_iter().map(Dynamic::from).collect())
    }

    fn install_mod(&mut self, slug: &str) -> Result<Array, Box<EvalAltResult>> {
        self.install_content(slug, ContentKind::Mod)
    }

    fn install_shader(&mut self, slug: &str) -> Result<Array, Box<EvalAltResult>> {
        self.install_content(slug, ContentKind::Shader)
    }

    fn install_resourcepack(&mut self, slug: &str) -> Result<Array, Box<EvalAltResult>> {
        self.install_content(slug, ContentKind::ResourcePack)
    }

    fn update_mods(&mut self) -> Result<i64, Box<EvalAltResult>> {
        let mut inst = self.require_instance()?;
        let http = self.http.clone();
        let paths = self.paths.clone();
        let (updated_inst, report) = self
            .rt
            .block_on(async move {
                update_all_content(&http, &paths, &mut inst, None)
                    .await
                    .map(|rep| (inst, rep))
            })
            .map_err(|e| format!("Mod update failed: {e}"))?;

        self.save_instance(updated_inst)?;
        for (title, old_v, new_v) in &report.updated {
            self.push_log(format!("[Update] {title}: {old_v} -> {new_v}"));
        }
        for fail in &report.failed {
            self.push_log(format!("[Update Warn] {fail}"));
        }
        Ok(report.updated.len() as i64)
    }

    fn toggle_mod_state(
        &mut self,
        filename: &str,
        want_enabled: bool,
    ) -> Result<bool, Box<EvalAltResult>> {
        let inst = self.require_instance()?;
        let mgr = InstanceManager::new(&self.paths);
        let dir = inst.content_dir(&self.paths, ContentKind::Mod);
        let base = filename.strip_suffix(".disabled").unwrap_or(filename);
        let enabled_path = dir.join(base);
        let disabled_path = dir.join(format!("{base}.disabled"));

        if want_enabled && disabled_path.exists() {
            mgr.toggle_content(&inst, ContentKind::Mod, &format!("{base}.disabled"))
                .map_err(|e| format!("Failed to enable mod: {e}"))?;
            self.push_log(format!("[Mod] Enabled: {base}"));
            return Ok(true);
        }
        if !want_enabled && enabled_path.exists() {
            mgr.toggle_content(&inst, ContentKind::Mod, base)
                .map_err(|e| format!("Failed to disable mod: {e}"))?;
            self.push_log(format!("[Mod] Disabled: {base}"));
            return Ok(true);
        }
        Ok(false)
    }

    fn enable_mod(&mut self, filename: &str) -> Result<bool, Box<EvalAltResult>> {
        self.toggle_mod_state(filename, true)
    }

    fn disable_mod(&mut self, filename: &str) -> Result<bool, Box<EvalAltResult>> {
        self.toggle_mod_state(filename, false)
    }

    fn set_ram(&mut self, min_mb: i64, max_mb: i64) -> Result<(), Box<EvalAltResult>> {
        let mut inst = self.require_instance()?;
        let min_v = min_mb.clamp(512, 65536) as u32;
        let max_v = max_mb.clamp(min_v as i64, 65536) as u32;
        inst.min_ram_mb = Some(min_v);
        inst.max_ram_mb = Some(max_v);
        self.save_instance(inst)?;
        self.push_log(format!("[JVM] Set RAM: {min_v}MB - {max_v}MB"));
        Ok(())
    }

    fn set_jvm_args(&mut self, args: &str) -> Result<(), Box<EvalAltResult>> {
        oxidemc_core::security::validate_safe_jvm_args(args)
            .map_err(|e| format!("JVM flag blocked for security: {e}"))?;
        let mut inst = self.require_instance()?;
        inst.jvm_args = Some(args.to_string());
        self.save_instance(inst)?;
        self.push_log(format!("[JVM] Updated JVM args: {args}"));
        Ok(())
    }

    fn write_option(
        &mut self,
        relative_path: &str,
        key: &str,
        value: &str,
    ) -> Result<(), Box<EvalAltResult>> {
        let inst = self.require_instance()?;
        let game_dir = inst.game_dir(&self.paths);
        let target =
            safe_join(&game_dir, relative_path).map_err(|e| format!("Invalid path: {e}"))?;

        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }

        let sep = if relative_path.ends_with(".properties") || relative_path.ends_with(".toml") {
            "="
        } else {
            ":"
        };

        let existing = if target.exists() {
            std::fs::read_to_string(&target).unwrap_or_default()
        } else {
            String::new()
        };

        let prefix = format!("{key}{sep}");
        let mut replaced = false;
        let mut lines: Vec<String> = existing
            .lines()
            .map(|line| {
                if line.starts_with(&prefix) {
                    replaced = true;
                    format!("{key}{sep}{value}")
                } else {
                    line.to_string()
                }
            })
            .collect();
        if !replaced {
            lines.push(format!("{key}{sep}{value}"));
        }
        let content = format!("{}\n", lines.join("\n"));
        std::fs::write(&target, content).map_err(|e| e.to_string())?;
        self.push_log(format!("[Config] {relative_path}: {key}{sep}{value}"));
        Ok(())
    }

    fn read_file(&mut self, relative_path: &str) -> Result<String, Box<EvalAltResult>> {
        let inst = self.require_instance()?;
        let target = safe_join(&inst.game_dir(&self.paths), relative_path)
            .map_err(|e| format!("Invalid path: {e}"))?;
        std::fs::read_to_string(target).map_err(|e| e.to_string().into())
    }

    fn write_file(&mut self, relative_path: &str, content: &str) -> Result<(), Box<EvalAltResult>> {
        let inst = self.require_instance()?;
        let target = safe_join(&inst.game_dir(&self.paths), relative_path)
            .map_err(|e| format!("Invalid path: {e}"))?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(target, content).map_err(|e| e.to_string())?;
        self.push_log(format!("[File] Wrote: {relative_path}"));
        Ok(())
    }

    fn sync_dir(
        &mut self,
        source_dir: &str,
        target_subpath: &str,
    ) -> Result<i64, Box<EvalAltResult>> {
        let inst = self.require_instance()?;
        let src = Path::new(source_dir);
        if !src.exists() || !src.is_dir() {
            return Err(format!("Source directory does not exist: {source_dir}").into());
        }
        // Sandbox guard: source directory must stay inside OxideMC data root (prevents reading ~/.ssh, /etc, etc.)
        let allowed_root = std::fs::canonicalize(&self.paths.root)
            .map_err(|e| format!("Failed to canonicalize data root: {e}"))?;
        let canonical_src = std::fs::canonicalize(src)
            .map_err(|e| format!("Failed to canonicalize source directory: {e}"))?;
        if !canonical_src.starts_with(&allowed_root) {
            return Err(format!(
                "Blocked sync_dir outside OxideMC data directory for security: {source_dir}"
            )
            .into());
        }
        let dst = safe_join(&inst.game_dir(&self.paths), target_subpath)
            .map_err(|e| format!("Invalid target path: {e}"))?;
        let copied = copy_dir_newer(&canonical_src, &dst).map_err(|e| e.to_string())?;
        self.push_log(format!(
            "[Sync] Synced {copied} files from '{source_dir}' -> '{target_subpath}'"
        ));
        Ok(copied as i64)
    }

    fn http_get_json(&mut self, url: &str) -> Result<Dynamic, Box<EvalAltResult>> {
        oxidemc_core::security::validate_https_url(url, None)
            .map_err(|e| format!("URL blocked for security: {e}"))?;
        let http = self.http.clone();
        let url_owned = url.to_string();
        let value: serde_json::Value =
            self.rt
                .block_on(async move {
                    const MAX_JSON_BYTES: usize = 2 * 1024 * 1024;
                    let mut resp = http
                        .get(&url_owned)
                        .send()
                        .await
                        .map_err(|e| e.to_string())?
                        .error_for_status()
                        .map_err(|e| e.to_string())?;
                    oxidemc_core::security::validate_https_url(resp.url().as_str(), None)
                        .map_err(|e| e.to_string())?;
                    if resp
                        .content_length()
                        .is_some_and(|n| n > MAX_JSON_BYTES as u64)
                    {
                        return Err("JSON response exceeds 2 MiB safety limit".to_string());
                    }
                    let mut bytes = Vec::with_capacity(8 * 1024);
                    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
                        if bytes.len().saturating_add(chunk.len()) > MAX_JSON_BYTES {
                            return Err("JSON response exceeded 2 MiB safety limit during stream"
                                .to_string());
                        }
                        bytes.extend_from_slice(&chunk);
                    }
                    serde_json::from_slice::<serde_json::Value>(&bytes).map_err(|e| e.to_string())
                })
                .map_err(|e| format!("HTTP GET failed: {e}"))?;
        rhai::serde::to_dynamic(&value).map_err(|e| format!("JSON conversion failed: {e}").into())
    }
}

fn copy_dir_newer(src: &Path, dst: &Path) -> std::io::Result<usize> {
    std::fs::create_dir_all(dst)?;
    let mut count = 0usize;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ft = entry.file_type()?;
        if ft.is_symlink() {
            continue;
        }
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if ft.is_dir() {
            count += copy_dir_newer(&src_path, &dst_path)?;
        } else if ft.is_file() {
            let should_copy = if !dst_path.exists() {
                true
            } else {
                let s_meta = src_path.metadata()?;
                let d_meta = dst_path.metadata()?;
                s_meta.len() != d_meta.len() || s_meta.modified().ok() > d_meta.modified().ok()
            };
            if should_copy {
                std::fs::copy(&src_path, &dst_path)?;
                count += 1;
            }
        }
    }
    Ok(count)
}

fn build_engine() -> Engine {
    let mut engine = Engine::new();
    // Sandbox safety limits: avoid accidental infinite loops or memory bombs
    engine.set_max_operations(500_000);
    engine.set_max_expr_depths(64, 64);
    engine.set_max_string_size(2 * 1024 * 1024);

    engine
        .register_type_with_name::<McApi>("McApi")
        .register_fn("log", McApi::log)
        .register_fn("backup_worlds", McApi::backup_worlds)
        .register_fn("backup_world", McApi::backup_world)
        .register_fn("list_mods", McApi::list_mods)
        .register_fn("has_mod", McApi::has_mod)
        .register_fn("install_mod", McApi::install_mod)
        .register_fn("install_shader", McApi::install_shader)
        .register_fn("install_resourcepack", McApi::install_resourcepack)
        .register_fn("update_mods", McApi::update_mods)
        .register_fn("enable_mod", McApi::enable_mod)
        .register_fn("disable_mod", McApi::disable_mod)
        .register_fn("set_ram", McApi::set_ram)
        .register_fn("set_jvm_args", McApi::set_jvm_args)
        .register_fn("write_option", McApi::write_option)
        .register_fn("read_file", McApi::read_file)
        .register_fn("write_file", McApi::write_file)
        .register_fn("sync_dir", McApi::sync_dir)
        .register_fn("http_get_json", McApi::http_get_json);

    engine
}

/// Execute a single Rhai automation script asynchronously without blocking the UI thread.
pub async fn run_script(
    paths: LauncherPaths,
    http: Client,
    script: AutomationScript,
    instance: Option<Instance>,
) -> ScriptExecutionResult {
    let rt = tokio::runtime::Handle::current();
    let started = Instant::now();
    let script_id = script.id.clone();
    let script_name = script.name.clone();

    let join = tokio::task::spawn_blocking(move || {
        let logs = Arc::new(Mutex::new(Vec::<String>::new()));
        let modified = Arc::new(Mutex::new(false));
        let inst_arc = Arc::new(Mutex::new(instance.clone()));

        let api = McApi {
            paths: paths.clone(),
            http,
            rt,
            instance: inst_arc,
            logs: logs.clone(),
            modified: modified.clone(),
        };

        let mut engine = build_engine();
        let print_logs = logs.clone();
        engine.on_print(move |text| {
            if let Ok(mut g) = print_logs.lock() {
                g.push(text.to_string());
            }
        });

        let mut scope = Scope::new();
        scope.push("mc", api);
        scope.push_constant("HOOK", script.hook.code_name().to_string());
        if let Some(inst) = &instance {
            scope.push_constant("INSTANCE_ID", inst.id.clone());
            scope.push_constant("INSTANCE_NAME", inst.name.clone());
            scope.push_constant("MC_VERSION", inst.mc_version.clone());
            scope.push_constant("LOADER", inst.loader.display_name().to_string());
            scope.push_constant("INSTANCE_DIR", inst.game_dir(&paths).display().to_string());
        } else {
            scope.push_constant("INSTANCE_ID", String::new());
            scope.push_constant("INSTANCE_NAME", String::new());
            scope.push_constant("MC_VERSION", String::new());
            scope.push_constant("LOADER", String::new());
            scope.push_constant("INSTANCE_DIR", String::new());
        }

        let eval_res = engine.eval_with_scope::<Dynamic>(&mut scope, &script.code);
        let collected_logs = logs.lock().map(|g| g.clone()).unwrap_or_default();
        let was_modified = modified.lock().map(|g| *g).unwrap_or(false);

        match eval_res {
            Ok(_) => ScriptExecutionResult {
                script_id: script.id,
                script_name: script.name,
                success: true,
                logs: collected_logs,
                duration_ms: started.elapsed().as_millis(),
                error: None,
                instance_modified: was_modified,
            },
            Err(err) => ScriptExecutionResult {
                script_id: script.id,
                script_name: script.name,
                success: false,
                logs: collected_logs,
                duration_ms: started.elapsed().as_millis(),
                error: Some(err.to_string()),
                instance_modified: was_modified,
            },
        }
    })
    .await;

    match join {
        Ok(res) => res,
        Err(e) => ScriptExecutionResult {
            script_id,
            script_name,
            success: false,
            logs: Vec::new(),
            duration_ms: started.elapsed().as_millis(),
            error: Some(format!("Script runner panic: {e}")),
            instance_modified: false,
        },
    }
}

/// Execute all enabled automation scripts matching a given lifecycle hook and instance.
pub async fn run_hook(
    paths: LauncherPaths,
    http: Client,
    scripts: &[AutomationScript],
    hook: ScriptHook,
    instance: &Instance,
) -> Vec<ScriptExecutionResult> {
    let mut results = Vec::new();
    let mgr = InstanceManager::new(&paths);

    for script in scripts {
        if !script.applies_to(hook, &instance.id) {
            continue;
        }
        // Reload fresh instance before each script in case a previous script modified RAM/mods
        let fresh = mgr.get(&instance.id).unwrap_or_else(|_| instance.clone());
        let res = run_script(paths.clone(), http.clone(), script.clone(), Some(fresh)).await;
        results.push(res);
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{VisualAction, compile_visual_actions_to_rhai};
    use oxidemc_core::build_http_client;
    use oxidemc_core::instance::ModLoader;
    use tempfile::tempdir;

    #[tokio::test]
    async fn executes_visual_compiled_rhai_script_end_to_end() {
        let tmp = tempdir().unwrap();
        let paths = LauncherPaths::new(tmp.path().to_path_buf());
        paths.ensure_all().unwrap();
        let mgr = InstanceManager::new(&paths);

        let inst = Instance::new(
            "TestPack",
            "1.21.4",
            ModLoader::Fabric,
            Some("0.16.10".into()),
        );
        mgr.create(&inst).unwrap();

        // Seed a fake world + mod
        let world_dir = inst.saves_dir(&paths).join("Hardcore");
        std::fs::create_dir_all(&world_dir).unwrap();
        std::fs::write(world_dir.join("level.dat"), b"test-world").unwrap();
        std::fs::write(
            inst.content_dir(&paths, ContentKind::Mod).join("iris.jar"),
            b"fake-mod",
        )
        .unwrap();

        let actions = vec![
            VisualAction::BackupWorlds {
                world_name: "Hardcore".to_string(),
            },
            VisualAction::SetRam {
                min_mb: 2048,
                max_mb: 6144,
            },
            VisualAction::WriteOption {
                relative_path: "options.txt".to_string(),
                key: "maxFps".to_string(),
                value: "240".to_string(),
            },
            VisualAction::ToggleMod {
                filename: "iris.jar".to_string(),
                enabled: false,
            },
        ];
        let code = compile_visual_actions_to_rhai(&actions);
        let script = AutomationScript::new("E2E Test", "desc", ScriptHook::PreLaunch, code);

        let http = build_http_client().unwrap();
        let res = run_script(paths.clone(), http, script, Some(inst.clone())).await;

        assert!(res.success, "Script failed: {:?}", res.error);
        assert!(res.instance_modified);

        // Verify persisted instance RAM updated
        let updated = mgr.get(&inst.id).unwrap();
        assert_eq!(updated.min_ram_mb, Some(2048));
        assert_eq!(updated.max_ram_mb, Some(6144));

        // Verify options.txt written
        let options = std::fs::read_to_string(inst.game_dir(&paths).join("options.txt")).unwrap();
        assert!(options.contains("maxFps:240"));

        // Verify mod disabled
        let mods = mgr.list_content(&updated, ContentKind::Mod).unwrap();
        assert_eq!(mods.len(), 1);
        assert!(!mods[0].enabled);
    }

    #[tokio::test]
    async fn blocks_infinite_loops_safely() {
        let tmp = tempdir().unwrap();
        let paths = LauncherPaths::new(tmp.path().to_path_buf());
        paths.ensure_all().unwrap();
        let script =
            AutomationScript::new("Infinite Loop", "safety", ScriptHook::Manual, "loop {}");
        let http = build_http_client().unwrap();
        let res = run_script(paths, http, script, None).await;
        assert!(!res.success);
        assert!(res.error.is_some());
    }

    #[tokio::test]
    async fn blocks_ssrf_host_read_and_unsafe_jvm_agent_in_rhai() {
        let tmp = tempdir().unwrap();
        let paths = LauncherPaths::new(tmp.path().to_path_buf());
        paths.ensure_all().unwrap();
        let mgr = InstanceManager::new(&paths);
        let inst = Instance::new("SecTest", "26.3", ModLoader::Fabric, None);
        mgr.create(&inst).unwrap();
        let http = build_http_client().unwrap();

        for bad_code in [
            r#"mc.http_get_json("http://127.0.0.1:8080/secret");"#,
            r#"mc.http_get_json("https://169.254.169.254/latest/meta-data");"#,
            r#"mc.set_jvm_args("-javaagent:/tmp/pwn.jar");"#,
            r#"mc.sync_dir("/etc", "config/stolen");"#,
            r#"mc.backup_world("../../etc");"#,
        ] {
            let s = AutomationScript::new("Bad", "sec", ScriptHook::Manual, bad_code);
            let res = run_script(paths.clone(), http.clone(), s, Some(inst.clone())).await;
            assert!(!res.success, "Expected security block for: {bad_code}");
        }
    }
}
