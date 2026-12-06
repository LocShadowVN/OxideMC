use crate::minecraft::GameLogEntry;

#[derive(Debug, Clone)]
pub struct CrashDiagnosis {
    pub title: String,
    pub cause: String,
    pub suggestion: String,
    pub matched_line: String,
}

/// Inspect recent Minecraft stdout/stderr logs and diagnose common fatal crash signatures.
pub fn analyze_logs(logs: &[GameLogEntry]) -> Option<CrashDiagnosis> {
    for entry in logs.iter().rev().take(400) {
        let msg = entry.message.as_str();

        if msg.contains("UnsupportedClassVersionError") {
            let java_hint = if msg.contains("version 69.0") {
                "Java 25 (bắt buộc cho Minecraft 26.x+)"
            } else if msg.contains("version 65.0") {
                "Java 21 (bắt buộc cho Minecraft 1.20.5–1.21.x)"
            } else if msg.contains("version 61.0") {
                "Java 17 (bắt buộc cho Minecraft 1.17–1.20.4)"
            } else {
                "phiên bản Java mới hơn"
            };
            return Some(CrashDiagnosis {
                title: "Sai phiên bản Java Runtime".to_string(),
                cause: format!("Minecraft hoặc mod yêu cầu {java_hint}."),
                suggestion: format!(
                    "Vào tab 'Cài đặt & Java' bấm tải {java_hint} (hoặc bật 'Tự động tải Java')."
                ),
                matched_line: msg.to_string(),
            });
        }

        if msg.contains("java.lang.OutOfMemoryError") {
            return Some(CrashDiagnosis {
                title: "Tràn bộ nhớ RAM (OutOfMemoryError)".to_string(),
                cause: "Minecraft/Modpack sử dụng vượt quá giới hạn RAM tối đa (-Xmx) của Instance."
                    .to_string(),
                suggestion: "Tăng thanh trượt 'RAM tối đa' lên 4096–6144 MB, hoặc bấm '⚡ OxideBoost FPS' để cài FerriteCore (giảm ~45% RAM) và bật Java 25 Compact Object Headers."
                    .to_string(),
                matched_line: msg.to_string(),
            });
        }

        if msg.contains("ModResolutionException")
            || msg.contains("Incompatible mods found")
            || msg.contains("Could not find required mod")
        {
            return Some(CrashDiagnosis {
                title: "Thiếu thư viện phụ thuộc hoặc xung đột Mod".to_string(),
                cause: "Một mod yêu cầu thư viện (như Fabric API) chưa được cài hoặc không khớp phiên bản Minecraft."
                    .to_string(),
                suggestion: "Kiểm tra dòng log bên dưới, cài thêm mod phụ thuộc trên Modrinth Store hoặc tạm 'Tắt' mod gây xung đột."
                    .to_string(),
                matched_line: msg.to_string(),
            });
        }

        if msg.contains("GLFW error 65542")
            || msg.contains("The driver does not appear to support OpenGL")
            || msg.contains("GLXBadFBConfig")
        {
            return Some(CrashDiagnosis {
                title: "Lỗi Driver GPU / OpenGL (GLFW)".to_string(),
                cause: "Hệ thống không khởi tạo được ngữ cảnh OpenGL tương thích cho Minecraft."
                    .to_string(),
                suggestion: "Cập nhật driver đồ họa (Mesa/NVIDIA), hoặc thử chuyển chế độ OxideBoost sang 'Potato PC' trong Cài đặt."
                    .to_string(),
                matched_line: msg.to_string(),
            });
        }

        if msg.contains("MixinTransformerError") || msg.contains("InvalidInjectionException") {
            return Some(CrashDiagnosis {
                title: "Lỗi Mixin (Mod không tương thích bản Minecraft)".to_string(),
                cause: "Có mod được build cho phiên bản Minecraft khác đang cố vá bytecode."
                    .to_string(),
                suggestion:
                    "Vào tab Instances → bấm '↻ Cập nhật Mod' hoặc tắt lần lượt các mod mới cài."
                        .to_string(),
                matched_line: msg.to_string(),
            });
        }
    }

    for entry in logs.iter().rev().take(120) {
        let msg = entry.message.as_str();
        if msg.contains("Minecraft has crashed!") || msg.contains("Exception in thread \"main\"") {
            return Some(CrashDiagnosis {
                title: "Minecraft gặp lỗi dừng đột ngột".to_string(),
                cause: "Tiến trình Java thoát với ngoại lệ nghiêm trọng.".to_string(),
                suggestion: "Mở tab 'Console Log' lọc mức 'ERROR' để xem stack trace chi tiết."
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
    }

    #[test]
    fn diagnoses_oom_and_mod_resolution() {
        let oom = vec![GameLogEntry::classify(
            "MC",
            "java.lang.OutOfMemoryError: Java heap space".into(),
            true,
        )];
        assert!(analyze_logs(&oom).unwrap().title.contains("RAM"));

        let mod_err = vec![GameLogEntry::classify(
            "MC",
            "net.fabricmc.loader.impl.discovery.ModResolutionException: Could not find required mod: fabric-api".into(),
            true,
        )];
        assert!(analyze_logs(&mod_err).unwrap().title.contains("Mod"));
    }
}
