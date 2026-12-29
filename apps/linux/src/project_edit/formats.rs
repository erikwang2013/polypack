//! 目标 → 可用格式映射（CLI 目标目录只给默认格式，这里对齐打包器实际支持的格式）。

use crate::targets::{TargetInfo, TargetsCatalog};

/// 单个目标支持的格式列表（首项为目录默认格式）。
pub fn supported_formats(target: &TargetInfo) -> Vec<String> {
    let mut formats: Vec<&str> = match target.id.as_str() {
        "windows" => vec!["msi", "nsis"],
        "linux" => vec!["appimage", "deb", "rpm", "flatpak", "snap"],
        "ubuntu" => vec!["deb", "flatpak", "snap"],
        "fedora" => vec!["rpm", "flatpak"],
        "mint" => vec!["deb", "flatpak"],
        "vxworks" => vec!["library", "image"],
        "qnx" => vec!["image", "library"],
        _ => Vec::new(),
    };
    if !target.format.is_empty() && !formats.contains(&target.format.as_str()) {
        formats.push(target.format.as_str());
    }
    if formats.is_empty() && !target.id.is_empty() {
        // 未知目标至少保留目录默认格式，避免出现空下拉。
        formats.push("");
    }
    formats
        .into_iter()
        .filter(|format| !format.is_empty())
        .map(str::to_string)
        .collect()
}

/// 目标格式下拉选项：支持格式 + 当前覆盖值（若不在支持表内也保留）。
pub fn format_choices(target: Option<&TargetInfo>, current: Option<&str>) -> Vec<String> {
    let mut choices = target.map(supported_formats).unwrap_or_default();
    if let Some(current) = current
        && !current.is_empty()
        && !choices.iter().any(|choice| choice == current)
    {
        choices.push(current.to_string());
    }
    choices
}

/// 「添加目标」可选项：(目标 id, 默认格式)，排除已声明目标。
pub fn add_target_options(catalog: &TargetsCatalog, declared: &[String]) -> Vec<(String, String)> {
    catalog
        .targets
        .iter()
        .filter(|target| !target.id.is_empty() && !declared.contains(&target.id))
        .map(|target| (target.id.clone(), target.format.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(id: &str, format: &str) -> TargetInfo {
        TargetInfo {
            id: id.to_string(),
            tier: 1,
            format: format.to_string(),
            runtime: String::new(),
            hosts: Vec::new(),
            verify: Vec::new(),
            publish: Vec::new(),
            required_probes: Vec::new(),
            bridge: None,
            builder: None,
            experimental: false,
            ui: Vec::new(),
        }
    }

    #[test]
    fn maps_known_targets_to_supported_formats() {
        assert_eq!(
            supported_formats(&target("linux", "appimage")),
            vec!["appimage", "deb", "rpm", "flatpak", "snap"]
        );
        assert_eq!(
            supported_formats(&target("windows", "msi")),
            vec!["msi", "nsis"]
        );
        assert_eq!(
            supported_formats(&target("ubuntu", "deb")),
            vec!["deb", "flatpak", "snap"]
        );
        assert_eq!(supported_formats(&target("android", "aab")), vec!["aab"]);
    }

    #[test]
    fn format_choices_keeps_current_override() {
        let linux = target("linux", "appimage");
        let choices = format_choices(Some(&linux), Some("weird"));
        assert!(choices.contains(&"weird".to_string()));
        assert!(choices.contains(&"deb".to_string()));
        let unknown = format_choices(None, Some("custom"));
        assert_eq!(unknown, vec!["custom"]);
    }

    #[test]
    fn add_target_options_excludes_declared() {
        let catalog = TargetsCatalog {
            targets: vec![target("linux", "appimage"), target("windows", "msi")],
            ..Default::default()
        };
        let options = add_target_options(&catalog, &["linux".to_string()]);
        assert_eq!(options, vec![("windows".to_string(), "msi".to_string())]);
    }
}
