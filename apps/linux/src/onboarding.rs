//! 首次引导服务层：宿主目标推荐、探测状态 / 描述 / 优先级与安装命令提取。

use std::path::{Path, PathBuf};

use crate::doctor::ProbeItem;
use crate::settings::Settings;
use crate::targets::TargetsCatalog;

/// 当前宿主操作系统（`linux` / `macos` / `windows` / 其它）。
pub fn host_os() -> &'static str {
    std::env::consts::OS
}

/// `polypack targets` 里 hosts 字段的宿主记法（windows → `win`）。
pub fn catalog_host_token(host_os: &str) -> &str {
    match host_os {
        "windows" => "win",
        other => other,
    }
}

/// 本机宿主可构建的目标集合（用于区分「缺失」与「可选」探测）。
pub fn host_capable_targets(host_os: &str) -> Vec<String> {
    let mut out = vec![
        host_os.to_string(),
        "web".to_string(),
        "android".to_string(),
    ];
    if host_os == "macos" {
        out.push("ios".to_string());
    }
    out
}

/// 按宿主与就绪目标推荐 2–3 个目标：宿主本身 + Web，Android 就绪时追加 Android。
pub fn recommended_targets(host_os: &str, ready_targets: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    if host_os != "web" {
        out.push(host_os.to_string());
    }
    out.push("web".to_string());
    if ready_targets.iter().any(|target| target == "android") && !out.iter().any(|t| t == "android")
    {
        out.push("android".to_string());
    }
    out
}

/// 可选目标：优先工程声明的目标，否则取 `targets` 目录里本机可构建的 tier 1 目标。
pub fn selectable_targets(
    declared: &[String],
    catalog: Option<&TargetsCatalog>,
    host_os: &str,
) -> Vec<String> {
    if !declared.is_empty() {
        return declared.to_vec();
    }
    let Some(catalog) = catalog else {
        return Vec::new();
    };
    let token = catalog_host_token(host_os);
    catalog
        .targets
        .iter()
        .filter(|target| target.tier <= 1 && target.hosts.iter().any(|host| host == token))
        .map(|target| target.id.clone())
        .collect()
}

/// 默认勾选：推荐项与可选目标的交集；交集为空时退回第一个可选目标。
pub fn default_checked(selectable: &[String], recommended: &[String]) -> Vec<String> {
    let picked: Vec<String> = recommended
        .iter()
        .filter(|id| selectable.contains(id))
        .cloned()
        .collect();
    if !picked.is_empty() {
        return picked;
    }
    selectable.first().cloned().into_iter().collect()
}

/// 探测行状态：已找到 / 缺失 / 可选（缺失且本机目标不需要）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeStatus {
    Found,
    Missing,
    Optional,
}

pub fn probe_status(probe: &ProbeItem, host_os: &str) -> ProbeStatus {
    if probe.found.is_some() {
        return ProbeStatus::Found;
    }
    if probe.required_for.is_empty() {
        return ProbeStatus::Missing;
    }
    let capable = host_capable_targets(host_os);
    if probe
        .required_for
        .iter()
        .any(|target| capable.iter().any(|item| item == target))
    {
        ProbeStatus::Missing
    } else {
        ProbeStatus::Optional
    }
}

/// 常见探测器的「这是什么？」说明（中文，英文）。
pub fn probe_description(id: &str) -> Option<(&'static str, &'static str)> {
    let pair = match id {
        "rust" => (
            "Rust 工具链（rustc / cargo），用于编译核心与命令行产物。",
            "Rust toolchain (rustc / cargo) that compiles the core and CLI outputs.",
        ),
        "android-sdk" => (
            "Android SDK，用于构建 Android 应用包。",
            "Android SDK used to build Android packages.",
        ),
        "android-ndk" => (
            "Android NDK，用于编译原生库。",
            "Android NDK used to compile native libraries.",
        ),
        "harmonyos-sdk" => (
            "HarmonyOS SDK，用于构建 HarmonyOS 应用。",
            "HarmonyOS SDK used to build HarmonyOS apps.",
        ),
        "xcode" => (
            "Xcode，macOS / iOS / watchOS 的编译工具链（仅 macOS 宿主）。",
            "Xcode toolchain for macOS / iOS / watchOS (macOS hosts only).",
        ),
        "msvc" => (
            "MSVC 生成工具，Windows 桌面包的编译工具链（仅 Windows 宿主）。",
            "MSVC build tools for Windows desktop packages (Windows hosts only).",
        ),
        "emsdk" => (
            "Emscripten SDK，Web 目标编译 WASM 所需。",
            "Emscripten SDK needed for Web (WASM) targets.",
        ),
        "qnx-sdp" => (
            "QNX SDP，构建 QNX 目标所需。",
            "QNX SDP needed for QNX targets.",
        ),
        "node" => (
            "Node.js，用于运行前端构建工具（Vite）。",
            "Node.js used to run frontend build tooling (Vite).",
        ),
        "vite" => ("Vite，前端 UI 打包工具。", "Vite frontend bundler."),
        "java" => (
            "Java 运行时，Android 打包工具链需要。",
            "Java runtime needed by Android packaging tools.",
        ),
        _ => return None,
    };
    Some(pair)
}

/// 探测项在「最高优先级缺失」排序中的位置（越小越优先）。
pub fn probe_priority(id: &str) -> usize {
    const ORDER: [&str; 11] = [
        "rust",
        "android-sdk",
        "android-ndk",
        "harmonyos-sdk",
        "xcode",
        "msvc",
        "emsdk",
        "qnx-sdp",
        "node",
        "vite",
        "java",
    ];
    ORDER
        .iter()
        .position(|item| *item == id)
        .unwrap_or(ORDER.len())
}

/// 缺失探测按「非可选优先 → 优先级表 → id」排序。
pub fn missing_priority(probes: &[ProbeItem], host_os: &str) -> Vec<String> {
    let mut missing: Vec<&ProbeItem> = probes
        .iter()
        .filter(|probe| probe.found.is_none())
        .collect();
    missing.sort_by(|a, b| {
        let a_optional = probe_status(a, host_os) == ProbeStatus::Optional;
        let b_optional = probe_status(b, host_os) == ProbeStatus::Optional;
        a_optional
            .cmp(&b_optional)
            .then_with(|| probe_priority(&a.id).cmp(&probe_priority(&b.id)))
            .then_with(|| a.id.cmp(&b.id))
    });
    missing.into_iter().map(|probe| probe.id.clone()).collect()
}

/// 从 probe note 提取可复制的安装命令：优先反引号内容，其次 `git clone <url>`。
pub fn extract_install_command(note: &str) -> Option<String> {
    let note = note.trim();
    if let Some(start) = note.find('`') {
        let rest = &note[start + 1..];
        if let Some(end) = rest.find('`') {
            let command = rest[..end].trim();
            if !command.is_empty() {
                return Some(command.to_string());
            }
        }
    }
    let start = note.find("git clone ")?;
    let rest = &note[start..];
    let prefix = "git clone ".len();
    let end = rest[prefix..]
        .char_indices()
        .find(|(_, ch)| {
            ch.is_whitespace() || matches!(ch, '）' | ')' | '，' | '。' | '；' | '、' | '】')
        })
        .map(|(index, _)| prefix + index)
        .unwrap_or(rest.len());
    let command = rest[..end].trim().trim_end_matches(['.', ',']);
    if command.len() > "git clone ".len() {
        Some(command.to_string())
    } else {
        None
    }
}

/// 目标的一句话人话说明（中文，英文）。
pub fn target_description(id: &str) -> Option<(&'static str, &'static str)> {
    let pair = match id {
        "web" => (
            "生成可直接托管的静态站点。",
            "Builds a static site you can host anywhere.",
        ),
        "linux" => (
            "生成 AppImage / deb 安装包。",
            "Builds an AppImage / deb installer.",
        ),
        "macos" => (
            "生成 macOS .app / dmg 安装包。",
            "Builds a macOS .app / dmg installer.",
        ),
        "windows" => (
            "生成 Windows msi 安装包。",
            "Builds a Windows msi installer.",
        ),
        "android" => (
            "生成 Android AAB / APK 安装包。",
            "Builds an Android AAB / APK package.",
        ),
        "ios" => ("生成 iOS .ipa 安装包。", "Builds an iOS .ipa package."),
        "harmonyos" => (
            "生成 HarmonyOS .hap 应用包。",
            "Builds a HarmonyOS .hap package.",
        ),
        "watchos" => (
            "生成 watchOS 伴生应用（实验，需要 Xcode）。",
            "Builds a watchOS companion app (experimental; requires Xcode).",
        ),
        "wearos" => ("生成 Wear OS 应用包。", "Builds a Wear OS package."),
        "tvos" => ("生成 tvOS 应用包。", "Builds a tvOS package."),
        "tizen-tv" => ("生成 Tizen TV 应用包。", "Builds a Tizen TV package."),
        _ => return None,
    };
    Some(pair)
}

/// 目标 id 的展示名（常见目标的规范大小写）。
pub fn target_label(id: &str) -> String {
    match id {
        "web" => "Web".to_string(),
        "linux" => "Linux".to_string(),
        "macos" => "macOS".to_string(),
        "windows" => "Windows".to_string(),
        "android" => "Android".to_string(),
        "ios" => "iOS".to_string(),
        "harmonyos" => "HarmonyOS".to_string(),
        "watchos" => "watchOS".to_string(),
        "wearos" => "Wear OS".to_string(),
        "tvos" => "tvOS".to_string(),
        other => other.to_string(),
    }
}

/// 产物输出目录：`<root>/.polypack/packages`。
pub fn artifacts_dir(root: &Path) -> PathBuf {
    root.join(".polypack").join("packages")
}

/// 标记引导完成并持久化设置。
pub fn finish_onboarding(settings_path: &Path, settings: &mut Settings) -> Result<(), String> {
    let previous = settings.clone();
    settings.onboarding_done = true;
    crate::settings::save(settings_path, settings).inspect_err(|_| *settings = previous)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doctor::ProbeFound;

    fn missing_probe(id: &str, required_for: &[&str]) -> ProbeItem {
        ProbeItem {
            id: id.to_string(),
            found: None,
            required_for: required_for
                .iter()
                .map(|item| (*item).to_string())
                .collect(),
            note: None,
        }
    }

    fn found_probe(id: &str) -> ProbeItem {
        ProbeItem {
            id: id.to_string(),
            found: Some(ProbeFound {
                id: id.to_string(),
                path: "/x".into(),
                version: "1.0".into(),
            }),
            required_for: vec!["linux".into()],
            note: None,
        }
    }

    #[test]
    fn recommended_targets_follow_host_and_android_readiness() {
        assert_eq!(
            recommended_targets("linux", &[]),
            vec!["linux".to_string(), "web".to_string()]
        );
        assert_eq!(
            recommended_targets("macos", &[]),
            vec!["macos".to_string(), "web".to_string()]
        );
        assert_eq!(
            recommended_targets("windows", &["android".to_string()]),
            vec![
                "windows".to_string(),
                "web".to_string(),
                "android".to_string()
            ]
        );
        assert_eq!(catalog_host_token("windows"), "win");
        assert_eq!(catalog_host_token("linux"), "linux");
    }

    #[test]
    fn selectable_and_default_checked_cover_declared_and_catalog() {
        let declared = vec!["linux".to_string(), "web".to_string()];
        assert_eq!(
            selectable_targets(&declared, None, "linux"),
            vec!["linux", "web"]
        );
        let recommended = recommended_targets("linux", &[]);
        assert_eq!(
            default_checked(&declared, &recommended),
            vec!["linux", "web"]
        );
        // watchos 工程只有 watchos 声明；推荐交集为空时退回第一个可选目标。
        let watch = vec!["watchos".to_string()];
        assert_eq!(default_checked(&watch, &recommended), vec!["watchos"]);
        assert!(default_checked(&[], &recommended).is_empty());

        let target = |id: &str, hosts: &[&str]| crate::targets::TargetInfo {
            id: id.into(),
            tier: 1,
            format: String::new(),
            runtime: String::new(),
            hosts: hosts.iter().map(|host| (*host).to_string()).collect(),
            verify: Vec::new(),
            publish: Vec::new(),
            required_probes: Vec::new(),
            bridge: None,
            builder: None,
            experimental: false,
            ui: Vec::new(),
        };
        let catalog = TargetsCatalog {
            count: 3,
            headless: false,
            tier: None,
            targets: vec![
                target("linux", &["linux"]),
                target("web", &["linux", "macos"]),
                target("ios", &["macos"]),
            ],
        };
        assert_eq!(
            selectable_targets(&[], Some(&catalog), "linux"),
            vec!["linux", "web"]
        );
        assert_eq!(
            selectable_targets(&[], Some(&catalog), "macos"),
            vec!["web", "ios"]
        );
    }

    #[test]
    fn probe_status_marks_foreign_toolchains_optional() {
        let missing = missing_probe("emsdk", &["web"]);
        let xcode = missing_probe("xcode", &["ios", "macos"]);
        let found = found_probe("rust");
        assert_eq!(probe_status(&found, "linux"), ProbeStatus::Found);
        assert_eq!(probe_status(&missing, "linux"), ProbeStatus::Missing);
        assert_eq!(probe_status(&xcode, "linux"), ProbeStatus::Optional);
        assert_eq!(probe_status(&xcode, "macos"), ProbeStatus::Missing);
        let no_requirements = missing_probe("custom", &[]);
        assert_eq!(
            probe_status(&no_requirements, "linux"),
            ProbeStatus::Missing
        );
    }

    #[test]
    fn missing_priority_prefers_required_then_priority_order() {
        let probes = vec![
            found_probe("rust"),
            missing_probe("qnx-sdp", &["qnx"]),
            missing_probe("emsdk", &["web"]),
            missing_probe("xcode", &["ios", "macos"]),
            missing_probe("android-sdk", &["android"]),
        ];
        assert_eq!(
            missing_priority(&probes, "linux"),
            vec!["android-sdk", "emsdk", "xcode", "qnx-sdp"]
        );
    }

    #[test]
    fn extracts_install_commands_from_notes() {
        let emsdk = "未找到 emsdk（git clone https://github.com/emscripten-core/emsdk 后 ./emsdk install latest）";
        assert_eq!(
            extract_install_command(emsdk).as_deref(),
            Some("git clone https://github.com/emscripten-core/emsdk")
        );
        assert_eq!(
            extract_install_command("未找到 QNX：`source qnxsdp-env.sh` 或设变量").as_deref(),
            Some("source qnxsdp-env.sh")
        );
        assert!(extract_install_command("仅 macOS 宿主（本机无 xcodebuild）").is_none());
    }

    #[test]
    fn probe_and_target_descriptions_exist() {
        for id in [
            "rust",
            "android-sdk",
            "android-ndk",
            "harmonyos-sdk",
            "xcode",
            "msvc",
            "emsdk",
            "qnx-sdp",
            "node",
            "vite",
            "java",
        ] {
            let (zh, en) = probe_description(id).expect("应有说明");
            assert!(!zh.trim().is_empty());
            assert!(!en.trim().is_empty());
        }
        assert!(probe_description("unknown").is_none());
        for id in ["web", "linux", "macos", "windows", "android", "watchos"] {
            let (zh, en) = target_description(id).expect("应有说明");
            assert!(!zh.trim().is_empty());
            assert!(!en.trim().is_empty());
        }
        assert_eq!(target_label("macos"), "macOS");
        assert_eq!(target_label("custom"), "custom");
    }

    #[test]
    fn finish_onboarding_persists_flag() {
        let dir =
            std::env::temp_dir().join(format!("polypack-gtk-onboarding-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let mut settings = Settings::default();
        assert!(!settings.onboarding_done);
        finish_onboarding(&path, &mut settings).expect("保存成功");
        assert!(settings.onboarding_done);
        let loaded = crate::settings::load(&path);
        assert!(loaded.onboarding_done);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn artifacts_dir_is_under_polypack_packages() {
        assert_eq!(
            artifacts_dir(Path::new("/work/demo")),
            PathBuf::from("/work/demo/.polypack/packages")
        );
    }
}
