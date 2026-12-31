use crate::config::Language;
use crate::instance::ModLoader;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::path::Path;

const MAX_MOD_JSON_BYTES: u64 = 512 * 1024;
const MAX_NESTED_JAR_BYTES: u64 = 16 * 1024 * 1024;
const MAX_NESTED_JARS_PER_MOD: usize = 128;

#[derive(Debug, Clone, Default)]
pub struct PreflightReport {
    pub cleaned_stale_files: Vec<String>,
    pub repaired_configs: Vec<String>,
    pub warnings: Vec<String>,
    pub duplicate_mod_ids: Vec<String>,
    pub missing_dependencies: Vec<String>,
}

impl PreflightReport {
    pub fn is_clean(&self) -> bool {
        self.warnings.is_empty()
            && self.duplicate_mod_ids.is_empty()
            && self.missing_dependencies.is_empty()
    }
}

#[derive(Debug, Deserialize)]
struct FabricModJson {
    id: String,
    #[serde(default)]
    provides: Vec<String>,
    #[serde(default)]
    depends: HashMap<String, serde_json::Value>,
    #[serde(default)]
    jars: Vec<FabricNestedJar>,
}

#[derive(Debug, Deserialize)]
struct FabricNestedJar {
    file: String,
}

#[derive(Debug)]
struct ScannedMod {
    id: String,
    filename: String,
    depends: Vec<String>,
}

fn read_fabric_mod_json<R: Read + std::io::Seek>(
    zip: &mut zip::ZipArchive<R>,
) -> Option<FabricModJson> {
    let entry = zip.by_name("fabric.mod.json").ok()?;
    let mut raw = String::new();
    entry
        .take(MAX_MOD_JSON_BYTES)
        .read_to_string(&mut raw)
        .ok()?;
    serde_json::from_str::<FabricModJson>(&raw).ok()
}

fn is_ignored_builtin_dep(dep_id: &str, has_fabric_api: bool) -> bool {
    matches!(
        dep_id,
        "minecraft"
            | "java"
            | "fabricloader"
            | "fabric-loader"
            | "quilt_loader"
            | "quilted_fabric_loader"
            | "mixinextras"
    ) || (has_fabric_api && dep_id.starts_with("fabric-"))
}

fn collect_nested_mod_ids<R: Read + std::io::Seek>(
    outer: &mut zip::ZipArchive<R>,
    declared_jars: &[FabricNestedJar],
    provided_ids: &mut HashSet<String>,
) {
    let mut nested_paths: Vec<String> = declared_jars.iter().map(|j| j.file.clone()).collect();
    if nested_paths.is_empty() {
        for i in 0..outer.len() {
            if let Ok(entry) = outer.by_index(i) {
                let name = entry.name();
                if name.starts_with("META-INF/jars/") && name.ends_with(".jar") {
                    nested_paths.push(name.to_string());
                }
            }
        }
    }

    for nested_path in nested_paths.into_iter().take(MAX_NESTED_JARS_PER_MOD) {
        let Ok(entry) = outer.by_name(&nested_path) else {
            continue;
        };
        if entry.is_dir() || crate::security::is_zip_symlink(entry.unix_mode()) {
            continue;
        }
        let mut buf = Vec::new();
        if entry
            .take(MAX_NESTED_JAR_BYTES)
            .read_to_end(&mut buf)
            .is_err()
        {
            continue;
        }
        let Ok(mut inner) = zip::ZipArchive::new(std::io::Cursor::new(buf)) else {
            continue;
        };
        if let Some(meta) = read_fabric_mod_json(&mut inner) {
            let id = meta.id.trim().to_ascii_lowercase();
            if !id.is_empty() {
                provided_ids.insert(id);
            }
            for alias in meta.provides {
                let a = alias.trim().to_ascii_lowercase();
                if !a.is_empty() {
                    provided_ids.insert(a);
                }
            }
        }
    }
}

/// Automatically remove malformed mod configuration files that crash MC startup
/// (such as legacy `=`-delimited `config/badoptimizations.txt` or truncated JSON configs)
/// so the mod regenerates clean, version-matched defaults on launch.
/// Never follows symlinks.
pub fn repair_malformed_mod_configs(instance_dir: &Path) -> Vec<String> {
    let config_dir = instance_dir.join("config");
    let mut repaired = Vec::new();

    // 1. BadOptimizations requires `key: value` + `config_version: N`.
    // Legacy OxideBoost wrote `key=value` without `config_version:`, causing startup crashes
    // (ArrayIndexOutOfBoundsException / NumberFormatException) on MC 26.4 / Windows.
    let badopt_path = config_dir.join("badoptimizations.txt");
    if let Ok(meta) = std::fs::symlink_metadata(&badopt_path)
        && !meta.file_type().is_symlink()
        && meta.is_file()
        && let Ok(raw) = std::fs::read_to_string(&badopt_path)
    {
        let text = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
        let mut has_config_version = false;
        let mut has_eq_syntax = false;
        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with("config_version:") {
                has_config_version = true;
            }
            if let Some((lhs, _)) = line.split_once('=') {
                let key = lhs.trim();
                let colon_before_eq = key.contains(':');
                if !colon_before_eq
                    && !key.is_empty()
                    && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                {
                    has_eq_syntax = true;
                }
            }
        }
        if has_eq_syntax
            && (!has_config_version || text.contains('='))
            && std::fs::remove_file(&badopt_path).is_ok()
        {
            repaired.push("config/badoptimizations.txt (removed malformed '=' syntax)".to_string());
        }
    }

    // 2. Remove truncated/corrupted JSON performance configs so mods regenerate valid defaults.
    for name in ["sodium-options.json", "immediatelyfast.json"] {
        let cfg_path = config_dir.join(name);
        if let Ok(meta) = std::fs::symlink_metadata(&cfg_path)
            && !meta.file_type().is_symlink()
            && meta.is_file()
        {
            let invalid = match std::fs::read_to_string(&cfg_path) {
                Ok(raw) => {
                    let body = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
                    serde_json::from_str::<serde_json::Value>(body).is_err()
                }
                Err(_) => false,
            };
            if invalid && std::fs::remove_file(&cfg_path).is_ok() {
                repaired.push(format!("config/{name} (removed corrupted JSON)"));
            }
        }
    }

    repaired
}

/// Run fast, non-destructive pre-launch checks for an instance before starting Java:
/// 1. Cleans stale `mods/*.part` and `mods/*.tmp` files and repairs malformed mod configs (never follows symlinks).
/// 2. Checks RAM allocation sanity against system memory.
/// 3. On Fabric/Oxide/Quilt, scans enabled `mods/*.jar` (including nested Jar-in-Jar) to detect
///    duplicate mod IDs and missing required dependencies.
pub fn run_launch_preflight(
    instance_dir: &Path,
    loader: ModLoader,
    min_ram_mb: u32,
    max_ram_mb: u32,
    total_system_ram_mb: u64,
    lang: Language,
) -> PreflightReport {
    let vi = lang == Language::Vi;
    // 0. Repair malformed mod config files before checking mods/ (config/ may exist independently)
    let mut report = PreflightReport {
        repaired_configs: repair_malformed_mod_configs(instance_dir),
        ..Default::default()
    };

    // 1. RAM sanity checks
    if max_ram_mb < 512 {
        report.warnings.push(if vi {
            format!(
                "RAM tối đa ({max_ram_mb} MB) quá thấp — Minecraft hiện đại cần tối thiểu 512 MB (khuyến nghị 2048–4096 MB)."
            )
        } else {
            format!(
                "Max RAM ({max_ram_mb} MB) is very low — modern Minecraft needs at least 512 MB (2048–4096 MB recommended)."
            )
        });
    }
    if min_ram_mb > max_ram_mb {
        report.warnings.push(if vi {
            format!("RAM tối thiểu ({min_ram_mb} MB) lớn hơn RAM tối đa ({max_ram_mb} MB).")
        } else {
            format!("Min RAM ({min_ram_mb} MB) exceeds Max RAM ({max_ram_mb} MB).")
        });
    }
    if total_system_ram_mb > 0 {
        let safe_ceiling = total_system_ram_mb.saturating_mul(85) / 100;
        if (max_ram_mb as u64) > safe_ceiling {
            report.warnings.push(if vi {
                format!(
                    "RAM tối đa ({max_ram_mb} MB) vượt 85% tổng RAM máy ({total_system_ram_mb} MB) — có thể gây giật hoặc OS tự tắt game."
                )
            } else {
                format!(
                    "Max RAM ({max_ram_mb} MB) exceeds 85% of system memory ({total_system_ram_mb} MB) — may cause stuttering or OOM kills."
                )
            });
        }
    }

    let mods_dir = instance_dir.join("mods");
    let Ok(entries) = std::fs::read_dir(&mods_dir) else {
        return report;
    };

    let check_fabric_mods = matches!(
        loader,
        ModLoader::Oxide | ModLoader::Fabric | ModLoader::Quilt
    );
    let mut provided_ids: HashSet<String> = HashSet::new();
    let mut top_level_sources: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut scanned_mods: Vec<ScannedMod> = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower = fname.to_ascii_lowercase();

        // 2. Clean stale partial/temp download files left behind by interrupted writes
        if lower.ends_with(".part") || lower.ends_with(".tmp") {
            if std::fs::remove_file(&path).is_ok() {
                report.cleaned_stale_files.push(fname.to_string());
            }
            continue;
        }

        if !check_fabric_mods || !lower.ends_with(".jar") {
            continue;
        }

        let Ok(file) = std::fs::File::open(&path) else {
            report.warnings.push(if vi {
                format!("Không thể đọc tệp mod '{fname}'.")
            } else {
                format!("Unable to read mod archive '{fname}'.")
            });
            continue;
        };
        let Ok(mut zip) = zip::ZipArchive::new(file) else {
            report.warnings.push(if vi {
                format!("Tệp mod '{fname}' bị hỏng hoặc không phải JAR/ZIP hợp lệ.")
            } else {
                format!("Mod archive '{fname}' appears corrupted or is not a valid JAR/ZIP.")
            });
            continue;
        };

        let Some(mod_json) = read_fabric_mod_json(&mut zip) else {
            continue;
        };
        let id = mod_json.id.trim().to_ascii_lowercase();
        if id.is_empty() {
            continue;
        }
        provided_ids.insert(id.clone());
        for alias in &mod_json.provides {
            let a = alias.trim().to_ascii_lowercase();
            if !a.is_empty() {
                provided_ids.insert(a);
            }
        }
        top_level_sources
            .entry(id.clone())
            .or_default()
            .push(fname.to_string());

        collect_nested_mod_ids(&mut zip, &mod_json.jars, &mut provided_ids);

        let depends: Vec<String> = mod_json
            .depends
            .keys()
            .map(|k| k.trim().to_ascii_lowercase())
            .filter(|k| !k.is_empty())
            .collect();
        scanned_mods.push(ScannedMod {
            id,
            filename: fname.to_string(),
            depends,
        });
    }

    if !check_fabric_mods {
        report.cleaned_stale_files.sort();
        return report;
    }

    // 3. Report duplicate top-level mod IDs across different JAR files
    for (mod_id, mut files) in top_level_sources {
        if files.len() > 1 {
            files.sort();
            report
                .duplicate_mod_ids
                .push(format!("{mod_id} ({})", files.join(", ")));
        }
    }

    // 4. Report missing required dependencies
    let has_fabric_api = provided_ids.contains("fabric-api") || provided_ids.contains("fabric");
    let mut missing_set: HashSet<String> = HashSet::new();
    for m in scanned_mods {
        for dep in m.depends {
            if is_ignored_builtin_dep(&dep, has_fabric_api) || provided_ids.contains(&dep) {
                continue;
            }
            let key = format!("{} requires {dep} (in {})", m.id, m.filename);
            if missing_set.insert(key.clone()) {
                report.missing_dependencies.push(key);
            }
        }
    }

    report.cleaned_stale_files.sort();
    report.missing_dependencies.sort();
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn write_test_jar(path: &Path, fabric_mod_json: &str, nested_jars: &[(&str, &str)]) {
        let file = std::fs::File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        zip.start_file("fabric.mod.json", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(fabric_mod_json.as_bytes()).unwrap();
        for (entry_name, inner_json) in nested_jars {
            let mut inner_buf = Vec::new();
            {
                let mut inner_zip = zip::ZipWriter::new(std::io::Cursor::new(&mut inner_buf));
                inner_zip
                    .start_file("fabric.mod.json", SimpleFileOptions::default())
                    .unwrap();
                inner_zip.write_all(inner_json.as_bytes()).unwrap();
                inner_zip.finish().unwrap();
            }
            zip.start_file(*entry_name, SimpleFileOptions::default())
                .unwrap();
            zip.write_all(&inner_buf).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn cleans_stale_files_and_warns_on_ram() {
        let dir = tempfile::tempdir().unwrap();
        let mods = dir.path().join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(mods.join("sodium.jar.part"), b"partial").unwrap();
        std::fs::write(mods.join(".oxide-companion.jar.tmp"), b"temp").unwrap();

        let rep =
            run_launch_preflight(dir.path(), ModLoader::Oxide, 1024, 7000, 8192, Language::En);
        assert_eq!(
            rep.cleaned_stale_files,
            vec![".oxide-companion.jar.tmp", "sodium.jar.part"]
        );
        assert!(!mods.join("sodium.jar.part").exists());
        assert!(!mods.join(".oxide-companion.jar.tmp").exists());
        assert!(rep.warnings.iter().any(|w| w.contains("85%")));
    }

    #[test]
    fn detects_duplicates_and_missing_deps_and_respects_jij() {
        let dir = tempfile::tempdir().unwrap();
        let mods = dir.path().join("mods");
        std::fs::create_dir_all(&mods).unwrap();

        // Duplicate `sodium`
        write_test_jar(
            &mods.join("sodium-1.jar"),
            r#"{"id":"sodium","depends":{"fabricloader":">=0.16.0","minecraft":"26.3.x"}}"#,
            &[],
        );
        write_test_jar(
            &mods.join("sodium-2.jar"),
            r#"{"id":"sodium","depends":{"fabricloader":">=0.16.0"}}"#,
            &[],
        );
        // Mod with JiJ dependency satisfied (should NOT warn) + missing external dep (SHOULD warn)
        write_test_jar(
            &mods.join("moreculling.jar"),
            r#"{
                "id":"moreculling",
                "depends":{"conditional-mixin":">=0.6.0","cloth-config":">=16.0.0","fabricloader":">=0.15.0","java":">=25"},
                "jars":[{"file":"META-INF/jars/conditional-mixin.jar"}]
            }"#,
            &[(
                "META-INF/jars/conditional-mixin.jar",
                r#"{"id":"conditional-mixin"}"#,
            )],
        );

        let rep = run_launch_preflight(
            dir.path(),
            ModLoader::Oxide,
            1024,
            4096,
            16384,
            Language::En,
        );
        assert_eq!(rep.duplicate_mod_ids.len(), 1);
        assert!(rep.duplicate_mod_ids[0].contains("sodium"));
        assert_eq!(rep.missing_dependencies.len(), 1);
        assert!(rep.missing_dependencies[0].contains("cloth-config"));
        assert!(!rep.missing_dependencies[0].contains("conditional-mixin"));
    }

    #[test]
    fn fabric_api_satisfies_fabric_submodules_and_disabled_jars_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let mods = dir.path().join("mods");
        std::fs::create_dir_all(&mods).unwrap();

        write_test_jar(&mods.join("fabric-api.jar"), r#"{"id":"fabric-api"}"#, &[]);
        write_test_jar(
            &mods.join("needs-fapi.jar"),
            r#"{"id":"mymod","depends":{"fabric-lifecycle-events-v1":"*"}}"#,
            &[],
        );
        write_test_jar(
            &mods.join("broken.jar.disabled"),
            r#"{"id":"disabledmod","depends":{"nonexistent":"*"}}"#,
            &[],
        );

        let rep = run_launch_preflight(
            dir.path(),
            ModLoader::Fabric,
            1024,
            4096,
            16384,
            Language::En,
        );
        assert!(rep.is_clean(), "expected clean report, got: {rep:?}");
    }

    #[test]
    fn repairs_malformed_badoptimizations_and_corrupt_json_while_preserving_valid_configs() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("config");
        std::fs::create_dir_all(&cfg).unwrap();

        // Broken Windows CRLF + UTF-8 BOM + '=' syntax -> must be removed
        let badopt = cfg.join("badoptimizations.txt");
        std::fs::write(
            &badopt,
            "\u{feff}enable_lightmap_caching=true\r\nenable_sky_color_caching=true\r\n",
        )
        .unwrap();
        let sodium = cfg.join("sodium-options.json");
        std::fs::write(&sodium, "{broken json").unwrap();
        let imm = cfg.join("immediatelyfast.json");
        std::fs::write(&imm, r#"{"hud_batching":true}"#).unwrap();

        let rep = run_launch_preflight(
            dir.path(),
            ModLoader::Oxide,
            1024,
            4096,
            16384,
            Language::En,
        );
        assert_eq!(rep.repaired_configs.len(), 2);
        assert!(!badopt.exists());
        assert!(!sodium.exists());
        assert!(imm.exists());

        // Valid ': ' syntax with config_version must be preserved untouched
        let valid_body = "# BadOptimizations\nconfig_version: 6\nenable_lightmap_caching: true\n";
        std::fs::write(&badopt, valid_body).unwrap();
        let rep2 = repair_malformed_mod_configs(dir.path());
        assert!(rep2.is_empty());
        assert_eq!(std::fs::read_to_string(&badopt).unwrap(), valid_body);

        // Symlink must never be followed or deleted
        #[cfg(unix)]
        {
            let target = dir.path().join("outside.txt");
            std::fs::write(&target, "enable_lightmap_caching=true\n").unwrap();
            let _ = std::fs::remove_file(&badopt);
            std::os::unix::fs::symlink(&target, &badopt).unwrap();
            assert!(repair_malformed_mod_configs(dir.path()).is_empty());
            assert!(target.exists());
        }
    }
}
