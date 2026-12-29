//! 插件配置模型：`[[plugins]]` 条目、信任根引用与授权清单（与 core `PluginSection` 同形）。

use std::path::Path;

use crate::credentials::PLUGIN_TRUST_PROFILE;

/// 默认本地索引状态目录（与 CLI `--state` 默认值一致）。
pub const DEFAULT_STATE_DIR: &str = ".polypack/plugin-index";

/// 配置中 `trust_root.source` 的三类来源（`keyring` / `vault` / `env.variable`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrustSource {
    Keyring,
    Vault,
    Env(String),
}

/// 配置中的 `trust_root` 值：公开档案名 + 凭据来源（不保存任何密钥明文）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustRootRef {
    pub name: String,
    pub source: TrustSource,
}

impl TrustRootRef {
    /// 环境变量来源的变量名（其他来源为 `None`）。
    pub fn env_var(&self) -> Option<&str> {
        match &self.source {
            TrustSource::Env(var) => Some(var),
            TrustSource::Keyring | TrustSource::Vault => None,
        }
    }
}

/// 单个插件的授权清单（默认全空 = 无文件、无网络）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Grants {
    pub fs_read: Vec<String>,
    pub fs_write: Vec<String>,
    pub net: Vec<String>,
}

impl Grants {
    pub fn is_empty(&self) -> bool {
        self.fs_read.is_empty() && self.fs_write.is_empty() && self.net.is_empty()
    }
}

/// 当前工程 `polypack.toml` 中声明的一条 `[[plugins]]`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginConfigEntry {
    pub id: String,
    pub path: String,
    pub sri: Option<String>,
    pub signature: Option<String>,
    pub trust_root: Option<TrustRootRef>,
    pub grants: Grants,
}

/// 新增 `[[plugins]]` 条目的输入（授权默认全空）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddPluginInput {
    pub id: String,
    pub path: String,
    pub sri: Option<String>,
    pub signature: Option<String>,
    pub trust_root: Option<TrustRootRef>,
}

/// 校验并规范化信任根档案名（复用凭据服务规则，拒绝保留名）。
pub fn validate_profile_name(raw: &str) -> Result<String, String> {
    crate::credentials::payload::normalize_profile_name(raw).map_err(|_| {
        "信任根档案名非法：需 1–64 位 ASCII 字母、数字、-、_、.，且不能使用保留名".to_string()
    })
}

/// 校验并规范化环境变量名（与凭据配置解析同口径）。
pub fn validate_env_var(raw: &str) -> Result<String, String> {
    let value = raw.trim();
    let valid = !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
    if valid {
        Ok(value.to_string())
    } else {
        Err("环境变量名非法：需 1–128 位 ASCII 字母、数字或下划线".to_string())
    }
}

/// 校验配置用信任根结构，返回规范化副本。
pub fn validate_trust_root(root: &TrustRootRef) -> Result<TrustRootRef, String> {
    let name = validate_profile_name(&root.name)?;
    let source = match &root.source {
        TrustSource::Keyring => TrustSource::Keyring,
        TrustSource::Vault => TrustSource::Vault,
        TrustSource::Env(var) => TrustSource::Env(validate_env_var(var)?),
    };
    Ok(TrustRootRef { name, source })
}

/// 解析 CLI 凭据引用 `env:VAR` / `keyring[:条目名]` / `vault[:条目名]`。
///
/// 档案名缺省用 `default_name`（env 引用与 CLI 一致不取名，用缺省档案名）。
pub fn parse_credential_ref(value: &str, default_name: &str) -> Result<TrustRootRef, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(
            "请输入信任根凭据引用：env:变量名 / keyring[:条目名] / vault[:条目名]".to_string(),
        );
    }
    let default_name = validate_profile_name(default_name)?;
    let (kind, arg) = match trimmed.split_once(':') {
        Some((kind, arg)) => (kind, Some(arg.trim()).filter(|arg| !arg.is_empty())),
        None => (trimmed, None),
    };
    match kind {
        "env" => {
            let Some(variable) = arg else {
                return Err("env: 引用需要变量名（例如 env:PLUGIN_TRUST_ROOT）".to_string());
            };
            Ok(TrustRootRef {
                name: default_name,
                source: TrustSource::Env(validate_env_var(variable)?),
            })
        }
        "keyring" => Ok(TrustRootRef {
            name: match arg {
                Some(alias) => validate_profile_name(alias)?,
                None => default_name,
            },
            source: TrustSource::Keyring,
        }),
        "vault" => Ok(TrustRootRef {
            name: match arg {
                Some(alias) => validate_profile_name(alias)?,
                None => default_name,
            },
            source: TrustSource::Vault,
        }),
        _ => Err(
            "无法解析信任根引用：可写 env:变量名 / keyring[:条目名] / vault[:条目名]".to_string(),
        ),
    }
}

/// 配置信任根 → CLI 引用字符串（env 来源只显示 `env:变量名`）。
pub fn format_credential_ref(root: &TrustRootRef) -> String {
    match &root.source {
        TrustSource::Keyring => format!("keyring:{}", root.name),
        TrustSource::Vault => format!("vault:{}", root.name),
        TrustSource::Env(var) => format!("env:{var}"),
    }
}

/// 新建插件时的缺省信任根档案名。
pub fn default_trust_profile() -> &'static str {
    PLUGIN_TRUST_PROFILE
}

/// 解析 `polypack.toml` 文本里的 `[[plugins]]` 列表（只读展示；宽松读取字段）。
pub fn parse_plugins_text(text: &str) -> Result<Vec<PluginConfigEntry>, String> {
    let value: toml::Value =
        toml::from_str(text).map_err(|err| format!("配置文件解析失败：{err}"))?;
    let Some(plugins) = value.get("plugins") else {
        return Ok(Vec::new());
    };
    let items = plugins
        .as_array()
        .ok_or_else(|| "plugins 必须是 [[plugins]] 表数组".to_string())?;
    let mut entries = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let table = item
            .as_table()
            .ok_or_else(|| format!("[[plugins]] 第 {} 项不是表", index + 1))?;
        let id = table
            .get("id")
            .and_then(toml::Value::as_str)
            .unwrap_or("")
            .to_string();
        let path = table
            .get("path")
            .and_then(toml::Value::as_str)
            .unwrap_or("")
            .to_string();
        let sri = optional_str(table, "sri", &id)?;
        let signature = optional_str(table, "signature", &id)?;
        let trust_root = match table.get("trust_root") {
            Some(value) => Some(parse_trust_root_value(value, &id)?),
            None => None,
        };
        let grants = Grants {
            fs_read: string_list(table, "fs_read", &id)?,
            fs_write: string_list(table, "fs_write", &id)?,
            net: string_list(table, "net", &id)?,
        };
        entries.push(PluginConfigEntry {
            id,
            path,
            sri,
            signature,
            trust_root,
            grants,
        });
    }
    Ok(entries)
}

/// 读取工程配置文件的 `[[plugins]]` 列表。
pub fn read_plugins(config_path: &Path) -> Result<Vec<PluginConfigEntry>, String> {
    let text = std::fs::read_to_string(config_path)
        .map_err(|err| format!("无法读取配置 {}：{err}", config_path.display()))?;
    parse_plugins_text(&text)
}

fn optional_str(table: &toml::Table, key: &str, id: &str) -> Result<Option<String>, String> {
    match table.get(key) {
        None => Ok(None),
        Some(toml::Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(format!("插件 {id} 的 {key} 必须是字符串")),
    }
}

fn string_list(table: &toml::Table, key: &str, id: &str) -> Result<Vec<String>, String> {
    let Some(value) = table.get(key) else {
        return Ok(Vec::new());
    };
    let items = value
        .as_array()
        .ok_or_else(|| format!("插件 {id} 的 {key} 必须是字符串数组"))?;
    items
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_string)
                .ok_or_else(|| format!("插件 {id} 的 {key} 只能包含字符串"))
        })
        .collect()
}

fn parse_trust_root_value(value: &toml::Value, id: &str) -> Result<TrustRootRef, String> {
    let table = value
        .as_table()
        .ok_or_else(|| format!("插件 {id} 的 trust_root 必须是表"))?;
    let name = table
        .get("name")
        .and_then(toml::Value::as_str)
        .ok_or_else(|| format!("插件 {id} 的 trust_root 缺少 name"))?;
    let name = validate_profile_name(name)?;
    let source = match table.get("source") {
        Some(toml::Value::String(kind)) if kind == "keyring" => TrustSource::Keyring,
        Some(toml::Value::String(kind)) if kind == "vault" => TrustSource::Vault,
        Some(toml::Value::Table(source)) => {
            let variable = source
                .get("env")
                .and_then(toml::Value::as_table)
                .and_then(|env| env.get("variable"))
                .and_then(toml::Value::as_str)
                .ok_or_else(|| format!("插件 {id} 的 trust_root.source 无法识别"))?;
            TrustSource::Env(validate_env_var(variable)?)
        }
        _ => {
            return Err(format!(
                "插件 {id} 的 trust_root.source 必须是 keyring / vault / env"
            ));
        }
    };
    Ok(TrustRootRef { name, source })
}
