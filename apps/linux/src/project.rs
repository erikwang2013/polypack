//! 工程配置摘要与校验（只读薄封装，业务真值仍在 CLI / crates）。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::sidecar::Sidecar;

/// 默认配置文件名。
pub const CONFIG_FILE: &str = "polypack.toml";

/// 配置文件摘要。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConfigSummary {
    pub config_path: PathBuf,
    pub root: PathBuf,
    pub is_workspace: bool,
    pub package_name: String,
    pub package_version: String,
    pub ui_framework: String,
    pub ui_entry: String,
    pub core_crate: String,
    pub declared_targets: Vec<String>,
    pub workspace_members: Vec<String>,
}

/// 打开后的工程上下文。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenedProject {
    pub config_path: PathBuf,
    pub root: PathBuf,
    pub summary: ConfigSummary,
}

/// 从文件夹打开工程：读取 `<dir>/polypack.toml`。
pub fn open_folder(dir: &Path) -> Result<OpenedProject, String> {
    if dir.is_file() {
        return open_config(dir);
    }
    let config = dir.join(CONFIG_FILE);
    if !config.is_file() {
        return Err(format!(
            "文件夹 {} 中没有 {CONFIG_FILE}。请选择包含配置文件的工程目录，或使用「打开配置文件…」。",
            dir.display()
        ));
    }
    open_config(&config)
}

/// 从显式配置文件路径（任意文件名）打开工程。
pub fn open_config(path: &Path) -> Result<OpenedProject, String> {
    if path.is_dir() {
        return open_folder(path);
    }
    let config_path = absolute_path(path);
    let text = std::fs::read_to_string(&config_path)
        .map_err(|err| format!("无法读取配置 {}：{err}", config_path.display()))?;
    let value: toml::Value = toml::from_str(&text)
        .map_err(|err| format!("配置文件 {} 解析失败：{err}", config_path.display()))?;
    let table = value
        .as_table()
        .ok_or_else(|| format!("配置文件 {} 顶层必须是 TOML 表", config_path.display()))?;
    let root = config_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("/"))
        .to_path_buf();
    let summary = summarize(&config_path, &root, table);
    Ok(OpenedProject {
        config_path,
        root,
        summary,
    })
}

fn summarize(config_path: &Path, root: &Path, table: &toml::Table) -> ConfigSummary {
    // 与 CLI `is_workspace_root` 同口径：顶层 `[workspace]` 表且没有 `[package]`。
    let workspace_table = table.get("workspace").and_then(|ws| ws.as_table());
    let workspace_members: Vec<String> = workspace_table
        .and_then(|ws| ws.get("members"))
        .and_then(|members| members.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let is_workspace = workspace_table.is_some() && !table.contains_key("package");
    if is_workspace {
        return ConfigSummary {
            config_path: config_path.to_path_buf(),
            root: root.to_path_buf(),
            is_workspace: true,
            package_name: String::new(),
            package_version: String::new(),
            ui_framework: String::new(),
            ui_entry: String::new(),
            core_crate: String::new(),
            declared_targets: Vec::new(),
            workspace_members,
        };
    }
    let declared_targets = table
        .get("targets")
        .and_then(|targets| targets.as_table())
        .map(|targets| targets.keys().cloned().collect())
        .unwrap_or_default();
    ConfigSummary {
        config_path: config_path.to_path_buf(),
        root: root.to_path_buf(),
        is_workspace: false,
        package_name: section_str(table, "package", "name"),
        package_version: section_str(table, "package", "version"),
        ui_framework: section_str(table, "ui", "framework"),
        ui_entry: section_str(table, "ui", "entry"),
        core_crate: section_str(table, "core", "crate"),
        declared_targets,
        workspace_members: Vec::new(),
    }
}

fn section_str(table: &toml::Table, section: &str, key: &str) -> String {
    table
        .get(section)
        .and_then(|value| value.as_table())
        .and_then(|section| section.get(key))
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string()
}

fn absolute_path(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(path)
        }
    })
}

// ------------------------------------------------------------------ 配置校验

/// `polypack config validate --json` 的目标可达性行。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetReachability {
    pub id: String,
    pub reachable: bool,
    #[serde(default)]
    pub reason: Option<String>,
}

/// 配置诊断（与 CLI `Diagnostic` 同形）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigError {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub hint: Option<String>,
}

/// `config_validate` 事件解析结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigValidation {
    pub valid: bool,
    pub config: String,
    pub package_name: String,
    pub package_version: String,
    pub workspace_members: Vec<String>,
    pub targets: Vec<TargetReachability>,
    pub errors: Vec<ConfigError>,
}

#[derive(Deserialize)]
struct RawValidation {
    valid: bool,
    #[serde(default)]
    config: String,
    #[serde(default)]
    package: RawPackage,
    #[serde(default)]
    workspace: Option<RawWorkspace>,
    #[serde(default)]
    targets: Vec<TargetReachability>,
    #[serde(default)]
    errors: Vec<ConfigError>,
}

#[derive(Deserialize, Default)]
struct RawPackage {
    #[serde(default)]
    name: String,
    #[serde(default)]
    version: String,
}

#[derive(Deserialize, Default)]
struct RawWorkspace {
    #[serde(default)]
    members: Vec<RawWorkspaceMember>,
}

/// CLI 的 `workspace.members` 现为 `{id, path}` 对象；兼容旧测试 / 旧版本的裸路径字符串。
#[derive(Deserialize)]
#[serde(untagged)]
enum RawWorkspaceMember {
    Path(String),
    Object {
        #[serde(default)]
        id: String,
        #[serde(default)]
        path: String,
    },
}

impl RawWorkspaceMember {
    fn into_path(self) -> String {
        match self {
            Self::Path(path) => path,
            Self::Object { id, path } => {
                if path.is_empty() {
                    id
                } else {
                    path
                }
            }
        }
    }
}

impl ConfigValidation {
    /// 从 `--json` 事件流中提取 `config_validate` 事件。
    pub fn from_events(events: &[Value]) -> Option<Self> {
        events
            .iter()
            .rev()
            .find(|event| event.get("event").and_then(Value::as_str) == Some("config_validate"))
            .and_then(Self::from_event)
    }

    /// 解析单条 `config_validate` 事件。
    pub fn from_event(event: &Value) -> Option<Self> {
        let raw: RawValidation = serde_json::from_value(event.clone()).ok()?;
        Some(Self {
            valid: raw.valid,
            config: raw.config,
            package_name: raw.package.name,
            package_version: raw.package.version,
            workspace_members: raw
                .workspace
                .map(|workspace| {
                    workspace
                        .members
                        .into_iter()
                        .map(RawWorkspaceMember::into_path)
                        .collect()
                })
                .unwrap_or_default(),
            targets: raw.targets,
            errors: raw.errors,
        })
    }
}

/// 通过 sidecar 运行 `config validate --json` 并解析结果。
pub fn validate_config(
    sidecar: &Sidecar,
    config_path: &Path,
    extra_env: &BTreeMap<String, String>,
    extra_path: &[String],
) -> Result<ConfigValidation, String> {
    let abs = absolute_path(config_path);
    let args = vec![
        "config".to_string(),
        "validate".to_string(),
        "--config".to_string(),
        abs.display().to_string(),
    ];
    let output = sidecar.run_json(&args, abs.parent(), extra_env, extra_path)?;
    if let Some(validation) = ConfigValidation::from_events(&output.events) {
        return Ok(validation);
    }
    let stderr = output.stderr.trim();
    Err(if stderr.is_empty() {
        format!(
            "config validate 未返回 config_validate 事件（退出码 {:?}）",
            output.code
        )
    } else {
        format!("config validate 失败：{stderr}")
    })
}

#[cfg(test)]
mod tests;
