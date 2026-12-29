//! 新建项目向导服务层：模板清单 / 摘要预览、名称与版本校验、冲突检测与 init 参数。
//!
//! 模板文件清单与缺省值与 `crates/polypack-cli/src/init.rs` 保持同步（仅用于预览与
//! 提交前冲突检测；真值仍由 CLI 生成）。

use std::path::Path;

use serde_json::Value;

use crate::sidecar::SidecarOutput;

/// 向导可选模板（`polypack init --target`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Template {
    App,
    Watchos,
}

pub const TEMPLATES: [Template; 2] = [Template::App, Template::Watchos];

/// 全栈示例模板文件清单（与 CLI `APP_FILES` 同步）。
const APP_FILES: &[&str] = &[
    ".gitignore",
    "README.md",
    "polypack.toml",
    "core/Cargo.toml",
    "core/src/main.rs",
    "ui/index.html",
    "ui/main.jsx",
    "ui/package.json",
    "ui/tokens.css",
    "ui/vite.config.js",
    "ui/public/icon.svg",
    "ui/public/sw.js",
];

/// watchOS 伴生模板文件清单（与 CLI `WATCHOS_FILES` 同步）。
const WATCHOS_FILES: &[&str] = &[
    ".gitignore",
    "README.md",
    "polypack.toml",
    "WatchApp/PolyPackWatch.swift",
    "WatchApp/ContentView.swift",
    "WatchApp/CoreBridge.swift",
    "WatchApp/WatchConnectivity.swift",
    "WatchApp/Info.plist",
    "PolyPackWatch.xcodeproj/project.pbxproj",
    "PolyPackWatch.xcodeproj/xcshareddata/xcschemes/PolyPackWatch.xcscheme",
];

impl Template {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Watchos => "watchos",
        }
    }

    pub fn default_name(self) -> &'static str {
        match self {
            Self::App => "polypack-app",
            Self::Watchos => "polypack-watch",
        }
    }

    pub fn default_version(self) -> &'static str {
        "0.1.0"
    }

    pub fn files(self) -> &'static [&'static str] {
        match self {
            Self::App => APP_FILES,
            Self::Watchos => WATCHOS_FILES,
        }
    }
}

/// `polypack.toml` 摘要预览（模板静态字段 + 用户输入的名称 / 版本）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplatePreview {
    pub package_name: String,
    pub package_version: String,
    pub ui_framework: String,
    pub ui_entry: String,
    pub core_crate: String,
    pub targets: Vec<(String, String)>,
    pub retention_cache_days: u32,
    pub retention_cache_gib: u32,
    pub retention_artifact_builds: u32,
}

/// 按模板生成 `polypack.toml` 摘要；名称 / 版本为空时回退模板缺省值。
pub fn preview(template: Template, name: &str, version: &str) -> TemplatePreview {
    let name = name.trim();
    let version = version.trim();
    let package_name = if name.is_empty() {
        template.default_name().to_string()
    } else {
        name.to_string()
    };
    let package_version = if version.is_empty() {
        template.default_version().to_string()
    } else {
        version.to_string()
    };
    let (ui_framework, ui_entry, targets) = match template {
        Template::App => (
            "react",
            "ui/index.html",
            vec![
                ("windows".to_string(), "msi".to_string()),
                ("macos".to_string(), "dmg".to_string()),
                ("linux".to_string(), "appimage".to_string()),
                ("web".to_string(), "static-site".to_string()),
            ],
        ),
        Template::Watchos => (
            "swiftui",
            "WatchApp/ContentView.swift",
            vec![("watchos".to_string(), "watch".to_string())],
        ),
    };
    TemplatePreview {
        package_name,
        package_version,
        ui_framework: ui_framework.to_string(),
        ui_entry: ui_entry.to_string(),
        core_crate: "core".to_string(),
        targets,
        retention_cache_days: 30,
        retention_cache_gib: 20,
        retention_artifact_builds: 10,
    }
}

/// 与 `ProductInfo::kebab_name` 同形的 kebab-case 派生。
pub fn kebab_case(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut prev_dash = false;
    for ch in name.chars() {
        if ch.is_alphanumeric() {
            out.extend(ch.to_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

/// 由应用名派生的展示标识符：`com.polypack.<kebab>`（仅展示；写入配置的字段由 CLI 模板决定）。
pub fn identifier_for(name: &str) -> String {
    let kebab = kebab_case(name);
    let slug: &str = if kebab.is_empty() {
        "app"
    } else {
        kebab.as_str()
    };
    format!("com.polypack.{slug}")
}

/// 应用名校验失败原因（对齐 `ProductInfo::validate` 的 name 规则）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameError {
    Empty,
    SurroundingWhitespace,
    EdgePunctuation,
    BadChar(char),
}

impl NameError {
    pub fn message(&self, lang: &str) -> String {
        if lang == "zh" {
            match self {
                Self::Empty => "请输入项目名称".to_string(),
                Self::SurroundingWhitespace => "名称不得含首尾空白".to_string(),
                Self::EdgePunctuation => "名称不得以 . 或 - 开头或结尾".to_string(),
                Self::BadChar(ch) => {
                    format!("名称含不允许的字符 {ch:?}（仅允许字母数字与空格 - _ . + ( )）")
                }
            }
        } else {
            match self {
                Self::Empty => "Project name is required".to_string(),
                Self::SurroundingWhitespace => {
                    "Name must not have leading or trailing whitespace".to_string()
                }
                Self::EdgePunctuation => "Name must not start or end with . or -".to_string(),
                Self::BadChar(ch) => format!(
                    "Name contains a disallowed character {ch:?} (letters, digits and space - _ . + ( ) only)"
                ),
            }
        }
    }
}

/// 应用名校验：非空、仅字母数字与 ` -_.+()`、无首尾空白、不以 `.` / `-` 开头结尾。
pub fn validate_name(name: &str) -> Result<(), NameError> {
    if name.trim().is_empty() {
        return Err(NameError::Empty);
    }
    const ALLOWED: &[char] = &[' ', '-', '_', '.', '+', '(', ')'];
    if let Some(bad) = name
        .chars()
        .find(|ch| ch.is_control() || !(ch.is_alphanumeric() || ALLOWED.contains(ch)))
    {
        return Err(NameError::BadChar(bad));
    }
    if name.trim() != name {
        return Err(NameError::SurroundingWhitespace);
    }
    if name.starts_with(['.', '-']) || name.ends_with(['.', '-']) {
        return Err(NameError::EdgePunctuation);
    }
    Ok(())
}

/// 版本校验失败原因。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionError {
    Empty,
    Invalid,
}

impl VersionError {
    pub fn message(&self, lang: &str) -> String {
        if lang == "zh" {
            match self {
                Self::Empty => "请输入版本号".to_string(),
                Self::Invalid => "版本号须为 主.次.补丁（可选 -预发布 / +构建）".to_string(),
            }
        } else {
            match self {
                Self::Empty => "Version is required".to_string(),
                Self::Invalid => {
                    "Version must be MAJOR.MINOR.PATCH (optional -prerelease / +build)".to_string()
                }
            }
        }
    }
}

/// 与 `polypack-bundle::inputs::version_is_valid` 同形的语义化版本检查。
pub fn version_is_valid(version: &str) -> bool {
    let core = version.split(['-', '+']).next().unwrap_or(version);
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3 {
        return false;
    }
    if !parts
        .iter()
        .all(|part| !part.is_empty() && part.chars().all(|ch| ch.is_ascii_digit()))
    {
        return false;
    }
    version
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '+'))
}

pub fn validate_version(version: &str) -> Result<(), VersionError> {
    if version.trim().is_empty() {
        return Err(VersionError::Empty);
    }
    if !version_is_valid(version) {
        return Err(VersionError::Invalid);
    }
    Ok(())
}

/// 目标目录本身的问题（与模板文件冲突分开处理）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetDirError {
    NotSet,
    NotDirectory,
}

impl TargetDirError {
    pub fn message(&self, lang: &str) -> String {
        if lang == "zh" {
            match self {
                Self::NotSet => "请选择保存位置".to_string(),
                Self::NotDirectory => "目标路径已存在但不是文件夹".to_string(),
            }
        } else {
            match self {
                Self::NotSet => "Choose a save location".to_string(),
                Self::NotDirectory => "Target path exists and is not a directory".to_string(),
            }
        }
    }
}

/// dir 为空返回 `NotSet`；已存在但不是目录返回 `NotDirectory`；不存在视为可创建。
pub fn check_target_dir(dir: &Path) -> Result<(), TargetDirError> {
    if dir.as_os_str().is_empty() {
        return Err(TargetDirError::NotSet);
    }
    if dir.exists() && !dir.is_dir() {
        return Err(TargetDirError::NotDirectory);
    }
    Ok(())
}

/// 目标目录下已存在的模板文件（与 CLI `init` 不带 `--force` 的冲突判定一致）。
pub fn conflicts(dir: &Path, template: Template) -> Vec<String> {
    template
        .files()
        .iter()
        .filter(|path| dir.join(path).exists())
        .map(|path| (*path).to_string())
        .collect()
}

/// 传给 `Sidecar::run_json` 的 `init` 参数；`--json` 由 `run_json` 自动追加（重复会报错）。
pub fn init_args(
    template: Template,
    name: &str,
    version: &str,
    dir: &Path,
    force: bool,
) -> Vec<String> {
    let mut args = vec![
        "init".to_string(),
        "--target".to_string(),
        template.as_str().to_string(),
        "--name".to_string(),
        name.to_string(),
        "--version".to_string(),
        version.to_string(),
    ];
    if force {
        args.push("--force".to_string());
    }
    args.push(dir.display().to_string());
    args
}

/// `polypack init --json` 的 `init` 事件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitReport {
    pub target: String,
    pub root: String,
    pub package_name: String,
    pub package_version: String,
    pub files: Vec<String>,
}

impl InitReport {
    pub fn from_events(events: &[Value]) -> Option<Self> {
        let event = events
            .iter()
            .rev()
            .find(|event| event.get("event").and_then(Value::as_str) == Some("init"))?;
        let files = event
            .get("files")?
            .as_array()?
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect();
        Some(Self {
            target: event
                .get("target")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            root: event
                .get("root")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            package_name: event
                .pointer("/package/name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            package_version: event
                .pointer("/package/version")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            files,
        })
    }

    pub fn from_output(output: &SidecarOutput) -> Option<Self> {
        Self::from_events(&output.events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kebab_and_identifier_follow_product_rules() {
        assert_eq!(kebab_case("Pax Notes"), "pax-notes");
        assert_eq!(kebab_case("  My__App!! "), "my-app");
        assert_eq!(kebab_case("---"), "");
        assert_eq!(identifier_for("Pax Notes"), "com.polypack.pax-notes");
        assert_eq!(identifier_for("!!!"), "com.polypack.app");
    }

    #[test]
    fn name_and_version_validation_reject_invalid_input() {
        assert!(validate_name("Pax Notes").is_ok());
        assert!(validate_name("应用 2.0").is_ok());
        assert_eq!(validate_name("  "), Err(NameError::Empty));
        assert_eq!(validate_name(" pax"), Err(NameError::SurroundingWhitespace));
        assert_eq!(validate_name("-pax"), Err(NameError::EdgePunctuation));
        assert_eq!(validate_name("pax."), Err(NameError::EdgePunctuation));
        assert_eq!(validate_name("a/b"), Err(NameError::BadChar('/')));
        assert!(validate_version("0.1.0").is_ok());
        assert!(validate_version("1.2.3-beta.1+build5").is_ok());
        assert_eq!(validate_version(""), Err(VersionError::Empty));
        assert_eq!(validate_version("1.2"), Err(VersionError::Invalid));
        assert_eq!(validate_version("1.x.0"), Err(VersionError::Invalid));
    }

    #[test]
    fn init_args_builder_orders_flags_and_force() {
        let dir = Path::new("/tmp/demo");
        let args = init_args(Template::App, "Pax Notes", "0.2.0", dir, false);
        assert_eq!(
            args,
            vec![
                "init",
                "--target",
                "app",
                "--name",
                "Pax Notes",
                "--version",
                "0.2.0",
                "/tmp/demo"
            ]
        );
        let force = init_args(Template::Watchos, "Watch", "0.1.0", dir, true);
        assert!(force.contains(&"--force".to_string()));
        assert_eq!(force[2], "watchos");
        assert!(!force.iter().any(|arg| arg == "--json"));
    }

    #[test]
    fn init_report_parses_event_stream() {
        let events = vec![
            serde_json::json!({"event":"probe","id":"rust"}),
            serde_json::json!({
                "event":"init",
                "target":"watchos",
                "root":"/tmp/w",
                "package":{"name":"Watch","version":"0.1.0"},
                "files":["README.md","polypack.toml"]
            }),
        ];
        let report = InitReport::from_events(&events).expect("可解析");
        assert_eq!(report.target, "watchos");
        assert_eq!(report.root, "/tmp/w");
        assert_eq!(report.package_name, "Watch");
        assert_eq!(report.package_version, "0.1.0");
        assert_eq!(report.files, vec!["README.md", "polypack.toml"]);
        assert!(InitReport::from_events(&[]).is_none());
    }
}
