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

fn extract_mixin_culprit(msg: &str) -> Option<&str> {
    let prefix = "Mixin apply for mod ";
    let start = msg.find(prefix)? + prefix.len();
    let rest = &msg[start..];
    let end = rest.find(" failed")?;
    let culprit = rest[..end].trim();
    if culprit.is_empty() {
        None
    } else {
        Some(culprit)
    }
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

        if msg.contains("Failed to initialize countsByFlag") || msg.contains("LithiumSectionData") {
            return Some(CrashDiagnosis {
                title: if vi {
                    "Xung đột đếm block chunk với Lithium"
                } else {
                    "Chunk-Section Counting Conflict with Lithium"
                }
                .to_string(),
                cause: if vi {
                    "Một mod khác đã bỏ qua hàm recalcBlockCounts() của LevelChunkSection khiến Lithium không khởi tạo được countsByFlag."
                } else {
                    "A mod bypassed LevelChunkSection.recalcBlockCounts(), preventing Lithium from initializing its countsByFlag cache."
                }
                .to_string(),
                suggestion: if vi {
                    "Cập nhật OxideMC lên bản mới nhất hoặc thử 'Chạy An Toàn (Safe Mode)' để xác định mod gây xung đột."
                } else {
                    "Update OxideMC to the latest release, or try 'Safe Mode Launch' to isolate the conflicting mod."
                }
                .to_string(),
                matched_line: msg.to_string(),
            });
        }

        let is_badopt_crash = lower.contains("badoptimizations.mixins.json")
            || (lower.contains("badoptimizations")
                && (lower.contains("numberformatexception")
                    || lower.contains("arrayindexoutofboundsexception")
                    || lower.contains("badoptimizations.txt")
                    || lower.contains("config")
                    || lower.contains("mixin")
                    || lower.contains("thosea")));
        if is_badopt_crash {
            return Some(CrashDiagnosis {
                title: if vi {
                    "Lỗi cấu hình hoặc tương thích BadOptimizations"
                } else {
                    "BadOptimizations Config or Version Crash"
                }
                .to_string(),
                cause: if vi {
                    "Tệp config/badoptimizations.txt bị sai định dạng ('=' thay vì ': ') hoặc bản BadOptimizations cũ không tương thích MC 26.4."
                } else {
                    "config/badoptimizations.txt is malformed (uses '=' instead of ': '), or an older BadOptimizations build is incompatible with MC 26.4."
                }
                .to_string(),
                suggestion: if vi {
                    "Khởi chạy lại để OxideMC tự xoá config hỏng, hoặc cập nhật BadOptimizations >= 3.0.3 (hay tạm tắt mod trong Instances)."
                } else {
                    "Relaunch so OxideMC auto-repairs the malformed config, or update BadOptimizations >= 3.0.3 (or disable it in Instances)."
                }
                .to_string(),
                matched_line: msg.to_string(),
            });
        }

        if lower.contains("exception_access_violation")
            || lower.contains("0xc0000005")
            || lower.contains("ig75icd")
            || lower.contains("nvoglv64")
            || lower.contains("atio6axx")
        {
            return Some(CrashDiagnosis {
                title: if vi {
                    "Lỗi truy cập bộ nhớ Native / Driver GPU Windows"
                } else {
                    "Windows Native / GPU Driver Access Violation (0xC0000005)"
                }
                .to_string(),
                cause: if vi {
                    "Driver đồ họa Intel/NVIDIA/AMD trên Windows hoặc thư viện native gặp lỗi bộ nhớ nghiêm trọng."
                } else {
                    "A Windows Intel/NVIDIA/AMD graphics driver or native library triggered a fatal access violation."
                }
                .to_string(),
                suggestion: if vi {
                    "Cập nhật driver GPU, giảm độ phân giải cửa sổ hoặc bật preset 'Potato PC' / 'Chạy An Toàn (Safe Mode)'."
                } else {
                    "Update GPU drivers, lower window resolution, or try the 'Potato PC' preset / 'Safe Mode Launch'."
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
            || lower.contains("failed to initialize sdl")
            || lower.contains("unable to initialize sdl")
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
            || msg.contains("InvalidMixinException")
            || msg.contains("MixinApplyError")
            || msg.contains("Mixin apply for mod ")
        {
            let culprit = extract_mixin_culprit(msg);
            return Some(CrashDiagnosis {
                title: if vi {
                    match culprit {
                        Some(m) => format!("Lỗi Mixin ở mod '{m}'"),
                        None => "Lỗi Mixin (Mod không tương thích bản Minecraft)".to_string(),
                    }
                } else {
                    match culprit {
                        Some(m) => format!("Mixin Error in mod '{m}'"),
                        None => "Mixin Error (Incompatible Mod)".to_string(),
                    }
                },
                cause: if vi {
                    match culprit {
                        Some(m) => format!(
                            "Mod '{m}' không khớp bytecode với phiên bản Minecraft hiện tại hoặc xung đột với mod khác."
                        ),
                        None => {
                            "Có mod được build cho phiên bản Minecraft khác đang cố vá bytecode."
                                .to_string()
                        }
                    }
                } else {
                    match culprit {
                        Some(m) => format!(
                            "Mod '{m}' does not match this Minecraft version's bytecode or conflicts with another mod."
                        ),
                        None => "An installed mod targeting a different Minecraft version failed to apply bytecode mixins."
                            .to_string(),
                    }
                },
                suggestion: if vi {
                    match culprit {
                        Some(m) => format!(
                            "Thử 'Chạy An Toàn (Safe Mode)', cập nhật hoặc tạm tắt mod '{m}'."
                        ),
                        None => "Vào tab Instances → bấm 'Cập nhật Mod' hoặc thử 'Chạy An Toàn (Safe Mode)'."
                            .to_string(),
                    }
                } else {
                    match culprit {
                        Some(m) => format!(
                            "Try 'Safe Mode Launch', update mod '{m}', or temporarily disable it."
                        ),
                        None => "Open Instances → click 'Update Mods' or try 'Safe Mode Launch'."
                            .to_string(),
                    }
                },
                matched_line: msg.to_string(),
            });
        }

        if msg.contains("NoSuchMethodError")
            || msg.contains("NoSuchFieldError")
            || msg.contains("ClassNotFoundException")
            || msg.contains("VerifyError")
        {
            return Some(CrashDiagnosis {
                title: if vi {
                    "Mod không tương thích phiên bản Minecraft / Loader"
                } else {
                    "Mod Incompatible with Minecraft / Loader Version"
                }
                .to_string(),
                cause: if vi {
                    "Một mod gọi method, field hoặc class không tồn tại trong bản Minecraft/loader hiện tại."
                } else {
                    "A mod referenced a method, field, or class missing in this Minecraft/loader version."
                }
                .to_string(),
                suggestion: if vi {
                    "Cập nhật các mod lên đúng phiên bản Minecraft, hoặc thử 'Chạy An Toàn (Safe Mode)'."
                } else {
                    "Update installed mods to match this Minecraft version, or try 'Safe Mode Launch'."
                }
                .to_string(),
                matched_line: msg.to_string(),
            });
        }

        if msg.contains("SessionLock")
            || msg.contains("Failed to lock")
            || msg.contains("AccessDeniedException")
        {
            return Some(CrashDiagnosis {
                title: if vi {
                    "Thế giới / tệp đang bị khóa bởi tiến trình khác"
                } else {
                    "World or File Locked by Another Process"
                }
                .to_string(),
                cause: if vi {
                    "Một phiên Minecraft khác đang mở cùng thế giới/thư mục instance, hoặc thiếu quyền ghi tệp."
                } else {
                    "Another Minecraft process is holding a lock on the world/instance directory, or write permission was denied."
                }
                .to_string(),
                suggestion: if vi {
                    "Đóng toàn bộ cửa sổ Minecraft đang chạy cùng instance này rồi thử mở lại."
                } else {
                    "Close any other running Minecraft window using this instance and try launching again."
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

    #[test]
    fn diagnoses_lithium_counts_by_flag_and_mixin_culprit() {
        let lithium = vec![GameLogEntry::classify(
            "MC",
            "Caused by: java.lang.IllegalStateException: Failed to initialize countsByFlag for chunk section".into(),
            false,
        )];
        let d_lit = analyze_logs(&lithium).unwrap();
        assert!(d_lit.title.contains("Lithium"));

        let mixin = vec![GameLogEntry::classify(
            "MC",
            "Mixin apply for mod oxide-companion failed oxide-companion.mixins.json:RustBiomeVoronoiMixin -> BiomeManager: InvalidMixinException".into(),
            true,
        )];
        let d_mix = analyze_logs(&mixin).unwrap();
        assert!(d_mix.title.contains("oxide-companion"));
        assert!(d_mix.suggestion.contains("oxide-companion"));
    }

    #[test]
    fn diagnoses_sdl_unable_linkage_and_session_lock() {
        let sdl = vec![GameLogEntry::classify(
            "MC",
            "java.lang.IllegalStateException: Unable to initialize SDL: No available video device"
                .into(),
            true,
        )];
        assert!(analyze_logs(&sdl).unwrap().title.contains("OpenGL"));

        let nsm = vec![GameLogEntry::classify(
            "MC",
            "java.lang.NoSuchMethodError: 'void net.minecraft.Foo.bar()'".into(),
            true,
        )];
        assert!(analyze_logs(&nsm).unwrap().title.contains("Incompatible"));

        let lock = vec![GameLogEntry::classify(
            "MC",
            "net.minecraft.util.DirectoryLock$LockException: /world/session.lock: Failed to lock"
                .into(),
            true,
        )];
        assert!(analyze_logs(&lock).unwrap().title.contains("Locked"));
    }

    #[test]
    fn diagnoses_badoptimizations_and_windows_access_violation() {
        let badopt_cfg = vec![GameLogEntry::classify(
            "MC",
            "java.lang.ArrayIndexOutOfBoundsException in BadOptimizations config parser (badoptimizations.txt)".into(),
            true,
        )];
        assert!(
            analyze_logs(&badopt_cfg)
                .unwrap()
                .title
                .contains("BadOptimizations")
        );
        assert!(
            analyze_logs_localized(&badopt_cfg, Language::Vi)
                .unwrap()
                .suggestion
                .contains("BadOptimizations")
        );

        let badopt_mixin = vec![GameLogEntry::classify(
            "MC",
            "Mixin apply failed badoptimizations.mixins.json:tick.MixinLightmapTextureManager"
                .into(),
            true,
        )];
        assert!(
            analyze_logs(&badopt_mixin)
                .unwrap()
                .title
                .contains("BadOptimizations")
        );

        let win_av = vec![GameLogEntry::classify(
            "MC",
            "#  EXCEPTION_ACCESS_VIOLATION (0xc0000005) at pc=0x00007ff, pid=1234, problem frame: C [ig75icd64.dll+0x123]".into(),
            false,
        )];
        assert!(analyze_logs(&win_av).unwrap().title.contains("0xC0000005"));
        assert!(
            analyze_logs_localized(&win_av, Language::Vi)
                .unwrap()
                .title
                .contains("Windows")
        );
    }
}
