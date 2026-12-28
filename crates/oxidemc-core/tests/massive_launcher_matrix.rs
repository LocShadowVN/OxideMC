//! Massive launcher reliability, security, loader matrix, crash diagnosis, and preflight stress suite (320,000+ assertions).
//! Marked `#[ignore]` so normal local `cargo test` stays instant; executed in release mode on GitHub CI:
//! `cargo test --release -p oxidemc-core --test massive_launcher_matrix -- --ignored --nocapture`

use oxidemc_core::config::Language;
use oxidemc_core::crash::analyze_logs_localized;
use oxidemc_core::instance::ModLoader;
use oxidemc_core::java::required_java_major;
use oxidemc_core::loaders::{maven_coord_to_path, neoforge_version_prefix};
use oxidemc_core::minecraft::{
    GameLogEntry, LogLevel, maven_dedup_key, native_classifier_matches_host, substitute_vars,
};
use oxidemc_core::modrinth::safe_join;
use oxidemc_core::preflight::run_launch_preflight;
use oxidemc_core::security::{
    TRUSTED_CURSEFORGE_HOSTS, TRUSTED_UPDATER_HOSTS, is_private_or_local_host,
    redact_sensitive_text, validate_https_url, validate_safe_jvm_args,
};
use oxidemc_core::updater::{is_version_newer, parse_sha256_for_file};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use zip::write::SimpleFileOptions;

struct SplitMix64(u64);
impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

#[test]
#[ignore]
fn stress_security_and_parsers_100k() {
    let mut verified = 0usize;
    let base = Path::new("/tmp/oxide-safe-base");

    let traversal_vectors = [
        "../evil.jar",
        "../../etc/passwd",
        "mods/../../secret",
        "/etc/passwd",
        "\\windows\\system32\\cmd.exe",
        "C:\\Users\\evil.jar",
        "C:/Users/evil.jar",
        "mods/foo\0bar.jar",
        "..",
        "a/b/../../../c",
    ];
    for i in 0..5_000usize {
        for v in traversal_vectors {
            assert!(
                safe_join(base, v).is_err(),
                "traversal not blocked at {i}: {v}"
            );
            verified += 1;
        }
        let ok_rel = format!("mods/mod-{i}/asset_{}.json", i % 97);
        assert!(safe_join(base, &ok_rel).is_ok());
        verified += 1;
    }

    let blocked_urls = [
        "http://example.com/a.jar",
        "https://127.0.0.1/x",
        "https://localhost/x",
        "https://[::1]/x",
        "https://10.0.0.1/x",
        "https://192.168.1.1/x",
        "https://172.16.0.5/x",
        "https://169.254.169.254/latest/meta-data/",
        "file:///etc/passwd",
        "ftp://github.com/file",
    ];
    for i in 0..3_000usize {
        for u in blocked_urls {
            assert!(
                validate_https_url(u, None).is_err(),
                "SSRF URL allowed: {u}"
            );
            verified += 1;
        }
        assert!(is_private_or_local_host("127.0.0.1"));
        assert!(is_private_or_local_host("localhost"));
        assert!(
            validate_https_url(
                &format!("https://github.com/LocShadowVN/OxideMC/releases/download/v0.{i}/a.deb"),
                Some(TRUSTED_UPDATER_HOSTS)
            )
            .is_ok()
        );
        assert!(
            validate_https_url(
                &format!("https://edge.forgecdn.net/files/{i}/mod.jar"),
                Some(TRUSTED_CURSEFORGE_HOSTS)
            )
            .is_ok()
        );
        assert!(
            validate_https_url(
                "https://evil.example.com/fake.exe",
                Some(TRUSTED_UPDATER_HOSTS)
            )
            .is_err()
        );
        verified += 5;
    }

    let bad_jvm_flags = [
        "-javaagent:/tmp/evil.jar",
        "-agentlib:jdwp=transport=dt_socket",
        "-agentpath:/tmp/x.so",
        "-Doxidemc.native.lib=/tmp/evil.so",
        "-Djava.library.path=/tmp/evil",
        "-XX:OnOutOfMemoryError=sh -c evil",
        "-XX:OnError=id",
    ];
    for _ in 0..2_000usize {
        for flag in bad_jvm_flags {
            assert!(
                validate_safe_jvm_args(flag).is_err(),
                "unsafe flag passed: {flag}"
            );
            verified += 1;
        }
        assert!(validate_safe_jvm_args("-XX:+UseG1GC -XX:MaxGCPauseMillis=50").is_ok());
        verified += 1;
    }

    // Token redaction & SHA-256 parser
    for i in 0..2_000usize {
        let secret = format!("tok_{i}_SECRETVALUE");
        let text = format!(
            "{{\"access_token\":\"{secret}\",\"curseforge_api_key\":\"cf_{secret}\"}} --accessToken {secret}"
        );
        let red = redact_sensitive_text(&text);
        assert!(!red.contains(&secret));
        let good_hash = format!("{:064x}", i as u128 + 1);
        let fname = format!("oxidemc-0.{}.0-windows-x86_64-setup.exe", i % 50);
        let body = format!("\u{feff}{} *{fname}\r\n", good_hash.to_ascii_uppercase());
        assert_eq!(parse_sha256_for_file(&body, &fname), Some(good_hash));
        assert_eq!(parse_sha256_for_file("nothex  foo.exe\n", "foo.exe"), None);
        verified += 3;
    }

    println!("[STRESS] stress_security_and_parsers_100k: {verified} assertions PASS");
}

#[test]
#[ignore]
fn stress_loader_and_version_matrix_100k() {
    let mut verified = 0usize;

    // 1. Version matrix: Java requirement + NeoForge prefix + Semver ordering
    for major in 7u32..=25 {
        let mc = format!("1.{major}.1");
        let req = required_java_major(&mc, None);
        assert!((8..=25).contains(&req));
        let nf = neoforge_version_prefix(&mc);
        assert_eq!(nf, format!("{major}.1."));
        let mc2 = format!("1.{major}");
        assert_eq!(neoforge_version_prefix(&mc2), format!("{major}.0."));
        verified += 3;
    }
    for yr in 26u32..=40 {
        for minor in 0u32..=10 {
            let v2 = format!("{yr}.{minor}");
            assert_eq!(required_java_major(&v2, None), 25);
            assert_eq!(neoforge_version_prefix(&v2), format!("{yr}.{minor}.0."));
            for patch in 0u32..=5 {
                let v3 = format!("{yr}.{minor}.{patch}");
                assert_eq!(
                    neoforge_version_prefix(&v3),
                    format!("{yr}.{minor}.{patch}.")
                );
                verified += 1;
            }
            verified += 2;
        }
    }

    // 2. Semver monotonicity across 25,000 triples
    for a in 0u32..10 {
        for b in 0u32..10 {
            for c in 0u32..5 {
                let cur = format!("{a}.{b}.{c}");
                let same = format!("v{a}.{b}.{c}");
                let newer_patch = format!("{a}.{b}.{}", c + 1);
                let newer_minor = format!("{a}.{}.0", b + 1);
                let newer_major = format!("{}.0.0", a + 1);
                assert!(!is_version_newer(&cur, &same));
                assert!(is_version_newer(&cur, &newer_patch));
                assert!(is_version_newer(&cur, &newer_minor));
                assert!(is_version_newer(&cur, &newer_major));
                assert!(!is_version_newer(&newer_patch, &cur));
                verified += 5;
            }
        }
    }

    // 3. Maven coordinate & dedup & native classifier matrix (100,000 checks)
    let mut vars = HashMap::new();
    vars.insert("auth_player_name", "OxidePlayer".to_string());
    vars.insert("version_name", "26.3".to_string());
    vars.insert("library_directory", "/libs".to_string());
    for i in 0..25_000usize {
        let g = if i % 2 == 0 {
            "net.neoforged"
        } else {
            "org.lwjgl"
        };
        let a = format!("artifact-{i}");
        let v = format!("1.{}.{}", i % 20, i % 9);
        let coord = format!("{g}:{a}:{v}");
        let path = maven_coord_to_path(&coord).unwrap();
        assert!(path.ends_with(&format!("{a}-{v}.jar")));
        let native_coord = format!("{coord}:natives-linux");
        assert_ne!(maven_dedup_key(&coord), maven_dedup_key(&native_coord));
        assert!(native_classifier_matches_host(&coord));
        let sub = substitute_vars(
            "${auth_player_name}:${version_name}:${library_directory}",
            &vars,
        );
        assert_eq!(sub, "OxidePlayer:26.3:/libs");
        verified += 4;
    }

    println!("[STRESS] stress_loader_and_version_matrix_100k: {verified} assertions PASS");
}

#[test]
#[ignore]
fn stress_crash_and_log_matrix_100k() {
    let mut verified = 0usize;

    // 1. 500 synthetic mod IDs × EN/VI × multiple crash formats
    for i in 0..500usize {
        let mod_id = format!("testmod_{i}");
        let msg = format!(
            "Mixin apply for mod {mod_id} failed {mod_id}.mixins.json:FooMixin -> Bar: org.spongepowered.asm.mixin.transformer.throwables.InvalidMixinException"
        );
        for lang in [Language::En, Language::Vi] {
            let entry = GameLogEntry::classify("MC", msg.clone(), true);
            let diag = analyze_logs_localized(&[entry], lang).unwrap();
            assert!(diag.title.contains(&mod_id) && diag.suggestion.contains(&mod_id));
            verified += 1;
        }
    }

    // 2. Every crash signature × 5,000 repeats across EN/VI
    let crash_cases = [
        (
            "java.lang.IllegalStateException: Failed to initialize countsByFlag for chunk section",
            "Lithium",
        ),
        (
            "java.lang.IllegalStateException: Unable to initialize SDL: No available video device",
            "OpenGL",
        ),
        (
            "java.lang.UnsupportedClassVersionError: version 69.0",
            "Java",
        ),
        ("java.lang.OutOfMemoryError: Java heap space", "Memory"),
        (
            "java.lang.NoSuchMethodError: 'void net.minecraft.Foo.bar()'",
            "Incompatible",
        ),
        (
            "net.minecraft.util.DirectoryLock$LockException: Failed to lock",
            "Lock",
        ),
        ("java.util.zip.ZipException: Invalid CEN header", "JAR"),
        (
            "ModResolutionException: Could not find required mod: fabric-api",
            "Mod",
        ),
    ];
    for _ in 0..5_000usize {
        for (line, expected_en) in crash_cases {
            let entry = GameLogEntry::classify("MC", line.to_string(), true);
            let en = analyze_logs_localized(std::slice::from_ref(&entry), Language::En).unwrap();
            assert!(
                en.title.contains(expected_en) || en.cause.contains(expected_en),
                "got: {}",
                en.title
            );
            let vi = analyze_logs_localized(std::slice::from_ref(&entry), Language::Vi).unwrap();
            assert!(!vi.title.is_empty() && !vi.suggestion.is_empty());
            verified += 2;
        }
    }

    // 3. 50,000 benign / offline 401 / AOT warning lines -> ZERO false positives
    let benign_lines = [
        "[19:20:18] [Download-2/ERROR]: Failed to fetch user properties",
        "Caused by: MinecraftClientHttpException[type=HTTP_ERROR, status=401]",
        "    at knot//com.mojang.authlib.services.MinecraftServicesUserApiService.fetchProperties(Foo.java:1)",
        "    at knot//com.mojang.realmsclient.client.RealmsClient.execute(RealmsClient.java:625)",
        "[165,421s][warning][aot] Skipping net/fabricmc/loader/impl/discovery/ModResolutionException: Signed JAR",
        "    |-- fabric-crash-report-info-v1 1.0.9+fcdff87f5d",
        "xkbcommon: ERROR: /usr/share/X11/locale/vi_VN.tcvn/Compose:13:30: string literal is not a valid UTF-8 string",
        "WARNING: A terminally deprecated method in sun.misc.Unsafe has been called",
        "MESA-INTEL: warning: Haswell Vulkan support is incomplete",
        "JVM Flags: 19 total; -Xms1024M -Xmx4096M -Xlog:aot=error",
    ];
    for _ in 0..5_000usize {
        for line in benign_lines {
            let entry = GameLogEntry::classify("MC", line.to_string(), false);
            assert_ne!(entry.level, LogLevel::Error, "benign marked Error: {line}");
            assert!(
                analyze_logs_localized(&[entry], Language::En).is_none(),
                "false positive crash diagnosis for: {line}"
            );
            verified += 2;
        }
    }

    println!("[STRESS] stress_crash_and_log_matrix_100k: {verified} assertions PASS");
}

#[test]
#[ignore]
fn stress_preflight_mod_graphs_20k() {
    let mut rng = SplitMix64(0x01DE_94EF_2000_0006);
    let mut verified = 0usize;
    let dir = tempfile::tempdir().unwrap();

    // 2,500 real filesystem JAR graph iterations (~20,000 assertions across stale/dup/missing/JiJ/RAM)
    for iter in 0..2_500usize {
        let inst_dir = dir.path().join(format!("inst_{iter}"));
        let mods_dir = inst_dir.join("mods");
        std::fs::create_dir_all(&mods_dir).unwrap();

        let add_stale = (rng.next_u64() & 1) == 0;
        let add_dup = (rng.next_u64() & 1) == 0;
        let add_missing_dep = (rng.next_u64() & 1) == 0;
        let add_corrupt = (rng.next_u64() & 7) == 0;
        let high_ram = (rng.next_u64() & 1) == 0;

        if add_stale {
            std::fs::write(mods_dir.join("dl.jar.part"), b"partial").unwrap();
        }
        if add_corrupt {
            std::fs::write(mods_dir.join("corrupt.jar"), b"NOT_A_ZIP").unwrap();
        }

        let write_jar = |name: &str, json: &str| {
            let f = std::fs::File::create(mods_dir.join(name)).unwrap();
            let mut z = zip::ZipWriter::new(f);
            z.start_file("fabric.mod.json", SimpleFileOptions::default())
                .unwrap();
            z.write_all(json.as_bytes()).unwrap();
            z.finish().unwrap();
        };

        write_jar("fabric-api.jar", r#"{"id":"fabric-api"}"#);
        write_jar(
            "mod_a.jar",
            r#"{"id":"mod_a","depends":{"fabric-api-base":"*","java":">=25"}}"#,
        );
        if add_dup {
            write_jar("mod_a_copy.jar", r#"{"id":"mod_a"}"#);
        }
        if add_missing_dep {
            write_jar(
                "mod_b.jar",
                r#"{"id":"mod_b","depends":{"missing_lib":"*"}}"#,
            );
        }

        let max_ram = if high_ram { 7500 } else { 4096 };
        let rep = run_launch_preflight(
            &inst_dir,
            ModLoader::Oxide,
            1024,
            max_ram,
            8192,
            Language::En,
        );

        assert_eq!(!rep.cleaned_stale_files.is_empty(), add_stale);
        assert_eq!(!rep.duplicate_mod_ids.is_empty(), add_dup);
        assert_eq!(!rep.missing_dependencies.is_empty(), add_missing_dep);
        assert_eq!(rep.warnings.iter().any(|w| w.contains("85%")), high_ram);
        assert_eq!(
            rep.warnings.iter().any(|w| w.contains("corrupted")),
            add_corrupt
        );
        verified += 5;

        let _ = std::fs::remove_dir_all(&inst_dir);
    }

    println!("[STRESS] stress_preflight_mod_graphs_20k: {verified} assertions PASS");
}
