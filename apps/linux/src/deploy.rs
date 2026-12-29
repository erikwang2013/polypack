//! 部署（LINE LIFF）服务层：配置校验、保注释保存、参数构造与 `deploy_dry_run` 事件解析。
//!
//! 校验规则与 CLI `polypack deploy line-liff` 对齐（schema=1、必填、HTTPS 无 fragment、
//! channel_id 纯数字、scopes 非空、无空白/控制字符；CLI 拒绝未知字段）。
//! 部署本身是 dry-run：不联网、不上传，Console 步骤由人工执行。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

/// 默认配置文件名（相对工程根）。
pub const DEFAULT_CONFIG_NAME: &str = "line-liff.toml";
/// 默认静态目录（相对工程根，对应 `build --target web` 产物目录约定）。
pub const DEFAULT_STATIC_DIR: &str = "dist";
/// `docs/LINE-DEPLOY.md` 示例模板（新建配置时预填）。
pub const LIFF_EXAMPLE_TEMPLATE: &str = "schema = 1\nliff_id = \"1657038298-AbCdEfgh\"\nendpoint = \"https://example.com/liff/\"\nchannel_id = \"1657038298\"\nscopes = [\"profile\", \"openid\"]\n";
/// 配置允许的顶层字段（与 CLI `deny_unknown_fields` 对齐）。
pub const KNOWN_FIELDS: [&str; 5] = ["schema", "liff_id", "endpoint", "channel_id", "scopes"];

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// `line-liff.toml` schema（schema = 1）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LiffConfig {
    pub schema: u32,
    pub liff_id: String,
    pub endpoint: String,
    pub channel_id: String,
    pub scopes: Vec<String>,
}

/// 示例模板对应的结构化值（新建配置预填）。
pub fn example_config() -> LiffConfig {
    LiffConfig {
        schema: 1,
        liff_id: "1657038298-AbCdEfgh".to_string(),
        endpoint: "https://example.com/liff/".to_string(),
        channel_id: "1657038298".to_string(),
        scopes: vec!["profile".to_string(), "openid".to_string()],
    }
}

/// 本地校验问题（中英文 + 可选字段名）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeployIssue {
    pub field: Option<String>,
    zh: String,
    en: String,
}

impl DeployIssue {
    fn new(field: Option<&str>, zh: impl Into<String>, en: impl Into<String>) -> Self {
        Self {
            field: field.map(str::to_string),
            zh: zh.into(),
            en: en.into(),
        }
    }

    /// 当前语言文案。
    pub fn message(&self, lang: &str) -> String {
        if lang == "en" {
            self.en.clone()
        } else {
            self.zh.clone()
        }
    }

    /// 原始（中文/CLI 口径）文案。
    pub fn raw(&self) -> &str {
        &self.zh
    }
}

impl std::fmt::Display for DeployIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.zh)
    }
}

fn endpoint_issue(endpoint: &str) -> Option<DeployIssue> {
    let rest = endpoint
        .split_once("://")
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("https"))
        .map(|(_, rest)| rest);
    let Some(rest) = rest else {
        return Some(DeployIssue::new(
            Some("endpoint"),
            format!("endpoint 必须是 HTTPS URL：{endpoint}"),
            format!("endpoint must be an HTTPS URL: {endpoint}"),
        ));
    };
    if endpoint.contains('#') {
        return Some(DeployIssue::new(
            Some("endpoint"),
            format!("endpoint 不能包含 fragment（#…）：{endpoint}"),
            format!("endpoint must not contain a fragment (#…): {endpoint}"),
        ));
    }
    let authority = rest.split(['/', '?']).next().unwrap_or_default();
    if authority.is_empty() {
        return Some(DeployIssue::new(
            Some("endpoint"),
            format!("endpoint 缺少主机名：{endpoint}"),
            format!("endpoint is missing a host: {endpoint}"),
        ));
    }
    None
}

/// 收集全部字段违规（顺序与 CLI 校验一致：schema → 必填/空白 → channel_id 数字 → endpoint → scopes）。
pub fn config_issues(config: &LiffConfig) -> Vec<DeployIssue> {
    let mut issues = Vec::new();
    if config.schema != 1 {
        issues.push(DeployIssue::new(
            Some("schema"),
            format!(
                "不支持的 line-liff schema {}（当前只支持 1）",
                config.schema
            ),
            format!(
                "Unsupported line-liff schema {} (only 1 is supported)",
                config.schema
            ),
        ));
    }
    let mut clean = [true; 3];
    for (index, (name, value)) in [
        ("liff_id", &config.liff_id),
        ("endpoint", &config.endpoint),
        ("channel_id", &config.channel_id),
    ]
    .into_iter()
    .enumerate()
    {
        if value.trim().is_empty() {
            issues.push(DeployIssue::new(
                Some(name),
                format!("line-liff 缺少必填字段：{name}"),
                format!("line-liff missing required field: {name}"),
            ));
            clean[index] = false;
        } else if value.chars().any(|c| c.is_whitespace() || c.is_control()) {
            issues.push(DeployIssue::new(
                Some(name),
                format!("line-liff 字段 {name} 不能包含空白或控制字符"),
                format!("line-liff field {name} must not contain whitespace or control characters"),
            ));
            clean[index] = false;
        }
    }
    if clean[2] && !config.channel_id.chars().all(|c| c.is_ascii_digit()) {
        issues.push(DeployIssue::new(
            Some("channel_id"),
            format!("channel_id 必须是数字：{}", config.channel_id),
            format!("channel_id must be digits only: {}", config.channel_id),
        ));
    }
    if clean[1]
        && let Some(issue) = endpoint_issue(&config.endpoint)
    {
        issues.push(issue);
    }
    if config.scopes.is_empty() || config.scopes.iter().any(|scope| scope.trim().is_empty()) {
        issues.push(DeployIssue::new(
            Some("scopes"),
            "line-liff 的 scopes 不能为空，且每项必须非空",
            "line-liff scopes must not be empty, and each item must be non-empty",
        ));
    }
    issues
}

/// 校验结构化配置（返回首条违规，顺序与 CLI 一致）。
pub fn validate_config(config: &LiffConfig) -> Result<(), DeployIssue> {
    match config_issues(config).into_iter().next() {
        Some(issue) => Err(issue),
        None => Ok(()),
    }
}

/// 严格解析并校验文本：TOML 语法、未知字段、必填、类型与字段规则（对齐 CLI）。
pub fn parse_config(text: &str) -> Result<LiffConfig, DeployIssue> {
    let table: toml::Table = text.parse::<toml::Table>().map_err(|err| {
        DeployIssue::new(
            Some("toml"),
            format!("解析 LIFF 配置失败：{err}"),
            format!("Failed to parse LIFF config: {err}"),
        )
    })?;
    for key in table.keys() {
        if !KNOWN_FIELDS.contains(&key.as_str()) {
            return Err(DeployIssue::new(
                Some(key),
                format!("line-liff 不支持未知字段：{key}（CLI 会拒绝）"),
                format!("line-liff has an unknown field: {key} (rejected by the CLI)"),
            ));
        }
    }
    for name in KNOWN_FIELDS {
        if !table.contains_key(name) {
            return Err(DeployIssue::new(
                Some(name),
                format!("line-liff 缺少必填字段：{name}"),
                format!("line-liff missing required field: {name}"),
            ));
        }
    }
    let config: LiffConfig = toml::from_str(text).map_err(|err| {
        DeployIssue::new(
            Some("toml"),
            format!("解析 LIFF 配置失败：{err}"),
            format!("Failed to parse LIFF config: {err}"),
        )
    })?;
    validate_config(&config)?;
    Ok(config)
}

/// 宽松提取表单字段（加载已有/未保存文本到结构化表单；不校验、未知字段忽略）。
pub fn extract_fields(text: &str) -> LiffConfig {
    let mut config = LiffConfig {
        schema: 1,
        liff_id: String::new(),
        endpoint: String::new(),
        channel_id: String::new(),
        scopes: Vec::new(),
    };
    let Ok(table) = text.parse::<toml::Table>() else {
        return config;
    };
    if let Some(schema) = table
        .get("schema")
        .and_then(|value| value.as_integer())
        .and_then(|value| u32::try_from(value).ok())
    {
        config.schema = schema;
    }
    for (key, target) in [
        ("liff_id", &mut config.liff_id),
        ("endpoint", &mut config.endpoint),
        ("channel_id", &mut config.channel_id),
    ] {
        if let Some(value) = table.get(key).and_then(|value| value.as_str()) {
            *target = value.to_string();
        }
    }
    if let Some(items) = table.get("scopes").and_then(|value| value.as_array()) {
        config.scopes = items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_string))
            .collect();
    }
    config
}

/// 逗号分隔输入 → scopes（保留空项让校验如实报错；整体空白视为空）。
pub fn parse_scopes(text: &str) -> Vec<String> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    text.split(',')
        .map(|item| item.trim().to_string())
        .collect()
}

/// scopes → 逗号分隔输入。
pub fn format_scopes(scopes: &[String]) -> String {
    scopes.join(", ")
}

fn set_scalar(
    table: &mut toml_edit::Table,
    key: &str,
    mut value: toml_edit::Value,
) -> Result<(), DeployIssue> {
    if let Some(existing) = table.get_mut(key) {
        match existing {
            toml_edit::Item::Value(old) => {
                *value.decor_mut() = old.decor().clone();
                *old = value;
            }
            _ => {
                return Err(DeployIssue::new(
                    Some(key),
                    format!("line-liff 字段 {key} 不是标量值"),
                    format!("line-liff field {key} is not a scalar value"),
                ));
            }
        }
    } else {
        table.insert(key, toml_edit::Item::Value(value));
    }
    Ok(())
}

/// 结构化表单 → TOML 文本：在现有文档上只替换已知字段，保留注释与未知键。
pub fn apply_form(existing: &str, config: &LiffConfig) -> Result<String, DeployIssue> {
    let mut doc = if existing.trim().is_empty() {
        toml_edit::DocumentMut::new()
    } else {
        crate::project_edit::parse_toml(existing).map_err(|err| {
            DeployIssue::new(
                Some("toml"),
                format!("解析 LIFF 配置失败：{err}"),
                format!(
                    "Failed to parse LIFF config: line {}, column {}: {}",
                    err.line, err.column, err.message
                ),
            )
        })?
    };
    let table = doc.as_table_mut();
    set_scalar(
        table,
        "schema",
        toml_edit::Value::from(i64::from(config.schema)),
    )?;
    set_scalar(
        table,
        "liff_id",
        toml_edit::Value::from(config.liff_id.as_str()),
    )?;
    set_scalar(
        table,
        "endpoint",
        toml_edit::Value::from(config.endpoint.as_str()),
    )?;
    set_scalar(
        table,
        "channel_id",
        toml_edit::Value::from(config.channel_id.as_str()),
    )?;
    let mut array = toml_edit::Array::new();
    for scope in &config.scopes {
        array.push(scope.as_str());
    }
    set_scalar(table, "scopes", toml_edit::Value::Array(array))?;
    Ok(doc.to_string())
}

/// 保存失败原因。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeploySaveError {
    Validation(DeployIssue),
    Io(String),
}

impl DeploySaveError {
    pub fn message(&self, lang: &str) -> String {
        match self {
            Self::Validation(issue) => issue.message(lang),
            Self::Io(raw) => {
                if lang == "en" {
                    format!("Failed to write config: {raw}")
                } else {
                    format!("写入配置失败：{raw}")
                }
            }
        }
    }

    pub fn raw(&self) -> String {
        match self {
            Self::Validation(issue) => issue.raw().to_string(),
            Self::Io(raw) => raw.clone(),
        }
    }
}

struct TempGuard {
    path: PathBuf,
    armed: bool,
}

impl Drop for TempGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let dir = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(|err| format!("无法创建目录 {}：{err}", dir.display()))?;
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(DEFAULT_CONFIG_NAME);
    let temp = dir.join(format!(".{name}.tmp-{}-{seq}", std::process::id()));
    std::fs::write(&temp, text)
        .map_err(|err| format!("无法写入临时文件 {}：{err}", temp.display()))?;
    let mut guard = TempGuard {
        path: temp.clone(),
        armed: true,
    };
    if let Ok(metadata) = std::fs::metadata(path) {
        let _ = std::fs::set_permissions(&temp, metadata.permissions());
    }
    std::fs::rename(&temp, path)
        .map_err(|err| format!("无法替换配置文件 {}：{err}", path.display()))?;
    guard.armed = false;
    Ok(())
}

/// 结构化保存：先校验字段 → 保注释补丁 → 原子写入；未知键保留在文档中（CLI 运行时拒绝）。
pub fn save_form(
    path: &Path,
    existing: &str,
    config: &LiffConfig,
) -> Result<String, DeploySaveError> {
    validate_config(config).map_err(DeploySaveError::Validation)?;
    let candidate = apply_form(existing, config).map_err(DeploySaveError::Validation)?;
    write_atomic(path, &candidate).map_err(DeploySaveError::Io)?;
    Ok(candidate)
}

/// 原始 TOML 保存：严格解析校验（含未知字段拒绝）→ 原子写入。
pub fn save_raw(path: &Path, text: &str) -> Result<LiffConfig, DeploySaveError> {
    let config = parse_config(text).map_err(DeploySaveError::Validation)?;
    write_atomic(path, text).map_err(DeploySaveError::Io)?;
    Ok(config)
}

/// 默认配置文件路径 `<root>/line-liff.toml`。
pub fn default_config_path(root: &Path) -> PathBuf {
    root.join(DEFAULT_CONFIG_NAME)
}

/// 读取配置文本：不存在返回 `None`，其他 IO 错误返回可读原因。
pub fn load_text(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!("无法读取 {}：{err}", path.display())),
    }
}

/// 相对路径按工程根解析（绝对路径原样）。
pub fn resolve_project_path(root: &Path, value: &str) -> PathBuf {
    let path = PathBuf::from(value.trim());
    if path.is_absolute() {
        path
    } else {
        root.join(path)
    }
}

/// 构造 `deploy line-liff` 参数（不含 `--json`，由 sidecar 追加）。
pub fn build_deploy_args(dir: &Path, config: &Path) -> Vec<String> {
    vec![
        "deploy".to_string(),
        "line-liff".to_string(),
        "--dir".to_string(),
        dir.display().to_string(),
        "--config".to_string(),
        config.display().to_string(),
    ]
}

mod events;
pub use events::*;
