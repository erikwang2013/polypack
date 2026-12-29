//! 农场页服务层：`farm worker / submit` 参数构造、事件解析与 S3 / 凭据环境变量转发辅助。
//!
//! GUI 侧车默认只继承基线环境；S3 与凭据相关的环境变量按「变量名」从本进程环境读出并
//! 临时并入 sidecar `extra_env`，界面与日志只出现变量名，绝不显示、保存或记录值。

pub mod args;
pub mod events;

pub use args::*;
pub use events::*;

use std::collections::BTreeMap;

/// S3 缓存后端识别的环境变量名（只展示名字；值从进程环境注入子进程）。
pub const S3_ENV_NAMES: [&str; 12] = [
    "POLYPACK_S3_ENDPOINT",
    "POLYPACK_S3_REGION",
    "POLYPACK_S3_ACCESS_KEY_ID",
    "POLYPACK_S3_SECRET_ACCESS_KEY",
    "POLYPACK_S3_SESSION_TOKEN",
    "POLYPACK_S3_PATH_STYLE",
    "POLYPACK_S3_OSS_COMPAT",
    "AWS_ACCESS_KEY_ID",
    "AWS_SECRET_ACCESS_KEY",
    "AWS_SESSION_TOKEN",
    "AWS_REGION",
    "AWS_DEFAULT_REGION",
];

/// 按变量名查表收集非空值（纯函数，便于测试；不记录值）。
pub fn env_values_from(
    names: &[String],
    mut lookup: impl FnMut(&str) -> Option<String>,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for name in names {
        if let Some(value) = lookup(name)
            && !value.is_empty()
        {
            out.insert(name.clone(), value);
        }
    }
    out
}

/// 从当前进程环境读取指定变量名对应的值（仅用于 sidecar `extra_env`）。
pub fn env_values_from_process(names: &[String]) -> BTreeMap<String, String> {
    env_values_from(names, |name| std::env::var(name).ok())
}

/// 读取当前进程环境中的 S3 相关变量（固定名单；不含值展示）。
pub fn s3_process_env() -> BTreeMap<String, String> {
    let names: Vec<String> = S3_ENV_NAMES
        .iter()
        .map(|name| (*name).to_string())
        .collect();
    env_values_from_process(&names)
}

/// 从已校验的凭据映射收集环境变量名（去重；只返回名字）。
pub fn credential_env_names(mappings: &[CredentialMapping]) -> Vec<String> {
    let mut names = Vec::new();
    for mapping in mappings {
        if !names.contains(&mapping.env_var) {
            names.push(mapping.env_var.clone());
        }
    }
    names
}

/// 从当前进程环境读取凭据映射指向的变量值（仅用于 sidecar `extra_env`）。
pub fn credential_process_env(mappings: &[CredentialMapping]) -> BTreeMap<String, String> {
    env_values_from_process(&credential_env_names(mappings))
}
