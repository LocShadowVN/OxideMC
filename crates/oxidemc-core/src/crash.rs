use crate::config::Language;
use crate::minecraft::GameLogEntry;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct CrashDiagnosis {
    pub title: String,
    pub cause: String,
    pub suggestion: String,
    pub matched_line: String,
}

/// Inspect recent Minecraft stdout/stderr logs in English (default).
pub fn analyze_logs(logs: &[GameLogEntry]) -> Option<CrashDiagnosis> {
    analyze_logs_localized(logs, Language::En)
}

/// Inspect recent Minecraft stdout/stderr logs and diagnose common fatal crash signatures in the chosen language.
pub fn analyze_logs_localized(logs: &[GameLogEntry], lang: Language) -> Option<CrashDiagnosis> {
    let lines: Vec<&str> = logs
        .iter()
        .rev()
        .take(500)
        .map(|e| e.message.as_str())
        .collect();
    analyze_line_slice(&lines, lang)
}

/// Read a Minecraft `crash-reports/crash-*.txt` file and run crash diagnosis on its contents.
pub fn analyze_crash_report_file(path: &Path, lang: Language) -> Option<CrashDiagnosis> {
    let raw = std::fs::read_to_string(path).ok()?;
    let lines: Vec<&str> = raw.lines().collect();
    analyze_line_slice(&lines, lang)
}

fn is_benign_non_crash_line(msg: &str) -> bool {
    let trimmed = msg.trim_start();
    // Fabric/Quilt dependency tree listing lines (e.g. `|-- fabric-crash-report-info-v1`)
    if trimmed.starts_with("|-- ") || trimmed.starts_with("\\-- ") {
        return true;
    }
    let lower = msg.to_ascii_lowercase();
    // Benign Minecraft startup JVM Flags summary & OxideMC diagnostic notes
    if lower.starts_with("jvm flags:")
        || lower.contains("] jvm flags:")
        || lower.starts_with("[oxideboost]")
        || lower.starts_with("[oxidecompanion]")
    {
        return true;
    }
    // Java 25 AOT / CDS informational & warning unified logs (e.g. Skipping ...: Signed JAR)
    if lower.contains("[warning][aot]")
        || lower.contains("[info][aot]")
        || lower.contains("[warning][cds]")
        || lower.contains("[info][cds]")
        || (lower.contains("skipping ") && lower.contains("signed jar"))
    {
        return true;
    }
    // Harmless Offline-mode Mojang profile/attributes & Realms 401 probes
    if lower.contains("failed to fetch user properties")
        || (lower.contains("invalidcredentialsexception") && lower.contains("401"))
        || lower.contains("path=/player/attributes")
        || lower.contains("failed to fetch realms")
        || lower.contains("couldn't connect to realms")
        || lower.contains("realmsserviceexception")
        || lower.contains("failed to parse into signedjwt")
    {
        return true;
    }
    // Harmless Linux X11 legacy Compose encoding warning (e.g. vi_VN.tcvn/Compose)
    if lower.contains("xkbcommon: error:") && lower.contains("/compose:") {
        return true;
    }
    false
}

fn analyze_line_slice(lines: &[&str], lang: Language) -> Option<CrashDiagnosis> {
    let vi = lang == Language::Vi;

    for &msg in lines {
        if is_benign_non_crash_line(msg) {
            continue;
        }
        if msg.contains("UnsupportedClassVersionError") {
            let (java_en, java_vi) = if msg.contains("version 69.0") {
                (
                    "Java 25 (required for Minecraft 26.x+)",
                    "Java 25 (bắt buộc cho Minecraft 26.x+)",
                )
            } else if msg.contains("version 65.0") {
                (
                    "Java 21 (required for Minecraft 1.20.5–1.21.x)",
                    "Java 21 (bắt buộc cho Minecraft 1.20.5–1.21.x)",
                )
            } else if msg.contains("version 61.0") {
                (
                    "Java 17 (required for Minecraft 1.17–1.20.4)",
                    "Java 17 (bắt buộc cho Minecraft 1.17–1.20.4)",
                )
            } else {
                ("a newer Java runtime", "phiên bản Java mới hơn")
            };
            return Some(CrashDiagnosis {
                title: if vi {
                    "Sai phiên bản Java Runtime"
                } else {
                    "Wrong Java Runtime Version"
                }
                .to_string(),
                cause: if vi {
                    format!("Minecraft hoặc mod yêu cầu {java_vi}.")
                } else {
                    format!("Minecraft or a mod requires {java_en}.")
                },
                suggestion: if vi {
                    format!("Vào tab 'Cài đặt' bấm tải {java_vi} (hoặc bật 'Tự động tải Java').")
                } else {
                    format!("Open Settings and install {java_en} (or enable 'Auto-download Java').")
                },
                matched_line: msg.to_string(),
            });
        }

        if msg.contains("Could not initialize class org.lwjgl.system.Library")
            || msg.contains("UnsatisfiedLinkError")
            || (msg.contains("NoClassDefFoundError")
                && (msg.contains("lwjgl") || msg.contains("glfw") || msg.contains("sdl")))
            || (msg.contains("SDL Platform:") && msg.contains("ERROR"))
        {
            return Some(CrashDiagnosis {
                title: if vi {
                    "Lỗi thư viện Native LWJGL / SDL"
                } else {
                    "LWJGL / SDL Native Library Error"
                }
                .to_string(),
                cause: if vi {
                    "Không thể nạp thư viện đồ họa gốc (liblwjgl / libSDL3 / libglfw) hoặc tệp natives bị thiếu/hỏng."
                } else {
                    "Failed to initialize native graphics libraries (liblwjgl / libSDL3 / libglfw), or natives are missing/corrupted."
                }
                .to_string(),
                suggestion: if vi {
                    "Bấm 'Kiểm tra / Sửa tệp' trong chi tiết Instance để tải & giải nén lại natives, và đảm bảo hệ thống có thư viện đồ họa (libgl1 / libx11 / libwayland)."
                } else {
                    "Click 'Verify / Repair' in Instance Details to re-verify and extract natives, and ensure OS graphics libraries (libgl1 / libx11 / libwayland) are installed."
                }
                .to_string(),
                matched_line: msg.to_string(),
            });
        }

        let lower = msg.to_ascii_lowercase();
        let lower_no_xlog = lower.replace("-xlog:aot=error", "");
        let is_aot_error = lower_no_xlog.contains("[error][aot]")
            || lower_no_xlog.contains("unable to use aot")
            || lower_no_xlog.contains("an error has occurred while processing")
            || lower_no_xlog.contains("shared archive file")
            || ((lower_no_xlog.contains("aotcache") || lower_no_xlog.contains("aot cache"))
                && (lower_no_xlog.contains("error")
                    || lower_no_xlog.contains("fail")
                    || lower_no_xlog.contains("cannot")
                    || lower_no_xlog.contains("unable")
                    || lower_no_xlog.contains("mismatch")
                    || lower_no_xlog.contains("incompatible")
                    || lower_no_xlog.contains("invalid")));
        if is_aot_error
            || msg.contains("Unrecognized VM option")
            || msg.contains("Improperly specified VM option")
            || msg.contains("is experimental and must be enabled")
            || msg.contains("Unrecognized option:")
            || msg.contains("Could not create the Java Virtual Machine")
        {
            return Some(CrashDiagnosis {
                title: if vi {
                    "Lỗi cờ JVM hoặc Java 25 AOT Cache"
                } else {
                    "Invalid JVM Option or Java 25 AOT Cache Mismatch"
                }
                .to_string(),
                cause: if vi {
                    "Cờ JVM không được phiên bản Java này hỗ trợ hoặc file AOT Cache đã cũ sau khi đổi mod/RAM."
                } else {
                    "A JVM flag is unsupported by this Java build, or the AOT cache became stale after changing mods or RAM."
                }
                .to_string(),
                suggestion: if vi {
                    "Thử chạy lại (OxideMC tự xóa AOT cache hỏng), tắt 'Java 25 AOT Cache' trong Cài đặt, hoặc kiểm tra JVM Arguments tùy chỉnh."
                } else {
                    "Try launching again (OxideMC auto-clears stale AOT caches), disable 'Java 25 AOT Cache' in Settings, or check custom JVM arguments."
                }
                .to_string(),
                matched_line: msg.to_string(),
            });
        }

        if msg.contains("java.lang.OutOfMemoryError") {
            return Some(CrashDiagnosis {
                title: if vi {
                    "Tràn bộ nhớ RAM (OutOfMemoryError)"
                } else {
                    "Out of Memory (OutOfMemoryError)"
                }
                .to_string(),
                cause: if vi {
                    "Minecraft/Modpack sử dụng vượt quá giới hạn RAM tối đa (-Xmx) của Instance."
                } else {
                    "Minecraft or mods exceeded the instance maximum RAM limit (-Xmx)."
                }
                .to_string(),
                suggestion: if vi {
                    "Tăng 'RAM tối đa' lên 4096–6144 MB, hoặc bấm 'Tối ưu FPS' để cài FerriteCore (giảm ~45% RAM) và bật Compact Object Headers."
                } else {
                    "Increase Max RAM to 4096–6144 MB, or click 'Optimize FPS' to install FerriteCore (~45% less RAM) and enable Compact Object Headers."
                }
                .to_string(),
                matched_line: msg.to_string(),
            });
        }

        if msg.contains("ModResolutionException")
            || msg.contains("Incompatible mods found")
            || msg.contains("Could not find required mod")
        {
            return Some(CrashDiagnosis {
                title: if vi {
                    "Thiếu thư viện phụ thuộc hoặc xung đột Mod"
                } else {
                    "Missing Dependency or Mod Conflict"
                }
                .to_string(),
                cause: if vi {
                    "Một mod yêu cầu thư viện (như Fabric API) chưa được cài hoặc không khớp phiên bản Minecraft."
                } else {
                    "A mod requires a missing library (such as Fabric API) or is incompatible with this Minecraft version."
                }
                .to_string(),
                suggestion: if vi {
                    "Kiểm tra dòng log bên dưới, cài thêm mod phụ thuộc trên Modrinth Store hoặc tạm 'Tắt' mod gây xung đột."
                } else {
                    "Check the matched log line below, install the missing dependency from Modrinth, or temporarily disable the conflicting mod."
                }
                .to_string(),
                matched_line: msg.to_string(),
            });
        }

        if msg.contains("GLFW error")
            || msg.contains("The driver does not appear to support OpenGL")
            || msg.contains("GLXBadFBConfig")
            || msg.contains("No X11 DISPLAY")
            || msg.contains("Couldn't open display")
            || msg.contains("failed to initialize SDL")
        {
            return Some(CrashDiagnosis {
                title: if vi {
                    "Lỗi Driver GPU / OpenGL / Màn hình"
                } else {
                    "GPU Driver / OpenGL / Display Error"
                }
                .to_string(),
                cause: if vi {
                    "Hệ thống không khởi tạo được ngữ cảnh đồ họa (OpenGL/GLFW/SDL/X11/Wayland) cho Minecraft."
                } else {
                    "Failed to create a compatible OpenGL/GLFW/SDL display context for Minecraft."
                }
                .to_string(),
                suggestion: if vi {
                    "Cập nhật driver đồ họa (Mesa/NVIDIA), kiểm tra phiên X11/Wayland, hoặc chuyển chế độ OxideBoost sang 'Potato PC' trong Cài đặt."
                } else {
                    "Update GPU drivers (Mesa/NVIDIA), verify your X11/Wayland display session, or switch OxideBoost preset to 'Potato PC' in Settings."
                }
                .to_string(),
                matched_line: msg.to_string(),
            });
        }

        if msg.contains("MixinTransformerError")
            || msg.contains("InvalidInjectionException")
            || msg.contains("MixinApplyError")
        {
            return Some(CrashDiagnosis {
                title: if vi {
                    "Lỗi Mixin (Mod không tương thích bản Minecraft)"
                } else {
                    "Mixin Error (Incompatible Mod)"
                }
                .to_string(),
                cause: if vi {
                    "Có mod được build cho phiên bản Minecraft khác đang cố vá bytecode."
                } else {
                    "An installed mod targeting a different Minecraft version failed to apply bytecode mixins."
                }
                .to_string(),
                suggestion: if vi {
                    "Vào tab Instances → bấm 'Cập nhật Mod' hoặc tắt lần lượt các mod mới cài."
                } else {
                    "Open Instances → click 'Update Mods' or disable recently installed mods one by one."
                }
                .to_string(),
                matched_line: msg.to_string(),
            });
        }

        if msg.contains("ZipException")
            || msg.contains("Invalid CEN header")
            || msg.contains("ClassFormatError")
        {
            return Some(CrashDiagnosis {
                title: if vi {
                    "Tệp JAR / Mod bị hỏng"
                } else {
                    "Corrupted JAR or Mod Archive"
                }
                .to_string(),
                cause: if vi {
                    "Một tệp thư viện hoặc mod JAR bị tải dở hoặc hỏng cấu trúc ZIP."
                } else {
                    "A game library or mod JAR is incomplete or corrupted."
                }
                .to_string(),
                suggestion: if vi {
                    "Bấm 'Kiểm tra / Sửa tệp' trong Instance hoặc xóa và cài lại mod vừa thêm."
                } else {
                    "Click 'Verify / Repair' in Instance Details, or remove and reinstall the recently added mod."
                }
                .to_string(),
                matched_line: msg.to_string(),
            });
        }
    }

    for &msg in lines.iter().take(150) {
        if msg.contains("Minecraft has crashed!")
            || msg.contains("Exception in thread \"main\"")
            || msg.contains("A fatal error has been detected by the Java Runtime Environment")
        {
            return Some(CrashDiagnosis {
                title: if vi {
                    "Minecraft gặp lỗi dừng đột ngột"
                } else {
                    "Minecraft Crashed Unexpectedly"
                }
                .to_string(),
                cause: if vi {
                    "Tiến trình Java thoát với ngoại lệ nghiêm trọng."
                } else {
                    "The Java process terminated with a fatal exception."
                }
                .to_string(),
                suggestion: if vi {
                    "Lọc mức 'ERROR' trong Console Log hoặc bấm 'Mở Crash Report' để xem stack trace đầy đủ."
                } else {
                    "Filter by 'ERROR' in Console Logs or click 'Open Crash Report' to inspect the full stack trace."
                }
                .to_string(),
                matched_line: msg.to_string(),
            });
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnoses_java25_class_version_mismatch() {
        let logs = vec![GameLogEntry::classify(
            "MC",
            "java.lang.UnsupportedClassVersionError: net/minecraft/client/main/Main has been compiled by a more recent version of the Java Runtime (class file version 69.0)".into(),
            true,
        )];
        let diag = analyze_logs(&logs).unwrap();
        assert!(diag.cause.contains("Java 25"));

        let diag_vi = analyze_logs_localized(&logs, Language::Vi).unwrap();
        assert!(diag_vi.title.contains("Java"));
    }

    #[test]
    fn diagnoses_lwjgl_native_init_failure() {
        let logs = vec![GameLogEntry::classify(
            "Test",
            "SDL Platform: ~~ERROR~~ NoClassDefFoundError: Could not initialize class org.lwjgl.system.Library".into(),
            false,
        )];
        let diag = analyze_logs(&logs).unwrap();
        assert!(diag.title.contains("LWJGL"));
    }

    #[test]
    fn diagnoses_aot_cache_mismatch() {
        let logs = vec![GameLogEntry::classify(
            "MC",
            "An error has occurred while processing the shared archive file (AOTCache).".into(),
            true,
        )];
        let diag = analyze_logs(&logs).unwrap();
        assert!(diag.title.contains("AOT"));

        let vm_err = vec![GameLogEntry::classify(
            "Test",
            "Error: VM option 'G1NewSizePercent' is experimental and must be enabled via -XX:+UnlockExperimentalVMOptions.".into(),
            true,
        )];
        assert!(analyze_logs(&vm_err).unwrap().title.contains("JVM"));
    }

    #[test]
    fn diagnoses_oom_and_mod_resolution() {
        let oom = vec![GameLogEntry::classify(
            "MC",
            "java.lang.OutOfMemoryError: Java heap space".into(),
            true,
        )];
        assert!(analyze_logs(&oom).unwrap().title.contains("Memory"));

        let mod_err = vec![GameLogEntry::classify(
            "MC",
            "net.fabricmc.loader.impl.discovery.ModResolutionException: Could not find required mod: fabric-api".into(),
            true,
        )];
        assert!(analyze_logs(&mod_err).unwrap().title.contains("Mod"));
    }

    #[test]
    fn ignores_benign_aot_signed_jar_and_offline_noise() {
        let benign = vec![
            GameLogEntry::classify(
                "Test",
                "[165,421s][warning][aot] Skipping net/fabricmc/loader/impl/discovery/ModResolutionException: Signed JAR".into(),
                true,
            ),
            GameLogEntry::classify(
                "Test",
                "    |-- fabric-crash-report-info-v1 1.0.9+fcdff87f5d".into(),
                false,
            ),
            GameLogEntry::classify(
                "Test",
                "[21:06:33] [main/WARN]: Sodium has applied one or more workarounds [NO_ERROR_CONTEXT_UNSUPPORTED]".into(),
                true,
            ),
            GameLogEntry::classify(
                "Test",
                "[21:06:57] [Download-2/ERROR]: Failed to fetch user properties".into(),
                true,
            ),
            GameLogEntry::classify(
                "Test",
                "xkbcommon: ERROR: /usr/share/X11/locale/vi_VN.tcvn/Compose:13:30: string literal is not a valid UTF-8 string".into(),
                true,
            ),
            GameLogEntry::classify(
                "Test",
                "    JVM Flags: 19 total; -Xms1024M -Xmx4096M -XX:AOTCacheOutput=/home/user/mc-java25.aot -Xlog:aot=error -XX:+UseCompactObjectHeaders".into(),
                false,
            ),
        ];
        assert!(analyze_logs(&benign).is_none());
    }
}
