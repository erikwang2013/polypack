//! 档案目录构造、配置引用解析与有效来源状态判定。

use std::collections::{BTreeMap, BTreeSet};

use crate::project::OpenedProject;

use super::keyring::{KeyringBackend, KeyringError, VAULT_TOKEN_ACCOUNT};
use super::payload::{kind_for_profile, normalize_profile_name};
use super::{
    BUILTIN_SIGNING_PROFILES, ConfigRef, EnvState, PLUGIN_TRUST_PROFILE, PUBLISH_PROFILES,
    ProfileRow, ProfileStatus, RefSource, TARGET_SIGNING,
};

fn merge_status(left: ProfileStatus, right: ProfileStatus) -> ProfileStatus {
    match (left, right) {
        (ProfileStatus::Unreadable(reason), _) | (_, ProfileStatus::Unreadable(reason)) => {
            ProfileStatus::Unreadable(reason)
        }
        (ProfileStatus::Unconfigured, _) | (_, ProfileStatus::Unconfigured) => {
            ProfileStatus::Unconfigured
        }
        _ => ProfileStatus::Available,
    }
}

/// 按有效来源合并状态：构建签名只看钥匙串；发布看钥匙串注入的 env；
/// 插件 trust_root 按配置引用逐条判定；release/update 可用 env/keyring/vault，缺省钥匙串。
pub fn row_status(row: &ProfileRow, keyring: &ProfileStatus, env: &EnvState) -> ProfileStatus {
    if row.guidance_only() {
        return ProfileStatus::Unconfigured;
    }
    let mut acc: Option<ProfileStatus> = None;
    let uses_keyring =
        row.config_refs.is_empty() || !row.build_targets.is_empty() || row.publish_env.is_some();
    if uses_keyring {
        acc = Some(keyring.clone());
    }
    for item in &row.config_refs {
        let status = match &item.source {
            RefSource::Keyring => keyring.clone(),
            RefSource::Vault => {
                if env.vault_configured() {
                    ProfileStatus::Available
                } else {
                    ProfileStatus::Unconfigured
                }
            }
            RefSource::Env(variable) => {
                if env.env_value(variable).is_some() {
                    ProfileStatus::Available
                } else {
                    ProfileStatus::Unconfigured
                }
            }
        };
        acc = Some(match acc {
            Some(current) => merge_status(current, status),
            None => status,
        });
    }
    acc.unwrap_or(ProfileStatus::Unconfigured)
}

/// 解析配置文本里的 `[[plugins]] trust_root` 凭据引用。
pub fn parse_trust_root_refs(text: &str) -> Vec<(String, RefSource)> {
    let Ok(toml::Value::Table(table)) = toml::from_str::<toml::Value>(text) else {
        return Vec::new();
    };
    let Some(plugins) = table.get("plugins").and_then(|value| value.as_array()) else {
        return Vec::new();
    };
    let mut refs = Vec::new();
    for plugin in plugins {
        let Some(trust) = plugin.get("trust_root").and_then(|value| value.as_table()) else {
            continue;
        };
        let Some(name) = trust
            .get("name")
            .and_then(|value| value.as_str())
            .and_then(|raw| normalize_profile_name(raw).ok())
        else {
            continue;
        };
        let Some(source) = trust.get("source").and_then(parse_ref_source) else {
            continue;
        };
        refs.push((name, source));
    }
    refs
}

fn parse_ref_source(value: &toml::Value) -> Option<RefSource> {
    match value {
        toml::Value::String(name) if name == "keyring" => Some(RefSource::Keyring),
        toml::Value::String(name) if name == "vault" => Some(RefSource::Vault),
        toml::Value::Table(table) => {
            let env = table.get("env")?.as_table()?;
            let variable = env.get("variable")?.as_str()?.trim();
            if variable.is_empty()
                || variable.len() > 128
                || !variable
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                return None;
            }
            Some(RefSource::Env(variable.to_string()))
        }
        _ => None,
    }
}

fn targets_for(profile: &str, declared: Option<&[String]>) -> Vec<String> {
    TARGET_SIGNING
        .iter()
        .filter(|(_, mapped)| *mapped == Some(profile))
        .filter(|(target, _)| declared.is_none_or(|list| list.iter().any(|item| item == target)))
        .map(|(target, _)| (*target).to_string())
        .collect()
}

fn push_row(
    rows: &mut Vec<ProfileRow>,
    seen: &mut BTreeSet<String>,
    name: &str,
    builtin: bool,
    saved: &[String],
    declared: Option<&[String]>,
    refs: &mut BTreeMap<String, Vec<ConfigRef>>,
) {
    if !seen.insert(name.to_string()) {
        return;
    }
    rows.push(ProfileRow {
        name: name.to_string(),
        builtin,
        saved: saved.iter().any(|item| item == name),
        build_targets: if builtin {
            targets_for(name, declared)
        } else {
            Vec::new()
        },
        config_refs: refs.remove(name).unwrap_or_default(),
        publish_env: PUBLISH_PROFILES
            .iter()
            .find(|(profile, _)| *profile == name)
            .map(|(_, env)| (*env).to_string()),
        default_kind: kind_for_profile(name),
    });
}

/// 合并内置档案、配置里的 trust_root 引用、设置里保存的档案名与发布档案。
pub fn collect_profiles(project: Option<&OpenedProject>, saved: &[String]) -> Vec<ProfileRow> {
    let declared: Option<Vec<String>> = match project {
        Some(opened)
            if !opened.summary.is_workspace && !opened.summary.declared_targets.is_empty() =>
        {
            Some(opened.summary.declared_targets.clone())
        }
        _ => None,
    };
    let declared_slice = declared.as_deref();
    let mut refs: BTreeMap<String, Vec<ConfigRef>> = BTreeMap::new();
    if let Some(opened) = project
        && let Ok(text) = std::fs::read_to_string(&opened.config_path)
    {
        for (name, source) in parse_trust_root_refs(&text) {
            refs.entry(name).or_default().push(ConfigRef { source });
        }
    }
    let saved: Vec<String> = saved
        .iter()
        .filter_map(|name| normalize_profile_name(name).ok())
        .collect();
    let mut rows = Vec::new();
    let mut seen = BTreeSet::new();
    for profile in BUILTIN_SIGNING_PROFILES {
        push_row(
            &mut rows,
            &mut seen,
            profile,
            true,
            &saved,
            declared_slice,
            &mut refs,
        );
    }
    push_row(
        &mut rows,
        &mut seen,
        PLUGIN_TRUST_PROFILE,
        true,
        &saved,
        declared_slice,
        &mut refs,
    );
    for (profile, _) in PUBLISH_PROFILES {
        push_row(
            &mut rows,
            &mut seen,
            profile,
            true,
            &saved,
            declared_slice,
            &mut refs,
        );
    }
    for name in &saved {
        push_row(
            &mut rows,
            &mut seen,
            name,
            false,
            &saved,
            declared_slice,
            &mut refs,
        );
    }
    for name in refs.keys().cloned().collect::<Vec<_>>() {
        push_row(
            &mut rows,
            &mut seen,
            &name,
            false,
            &saved,
            declared_slice,
            &mut refs,
        );
    }
    rows
}

/// 读取并保存 Vault token 到钥匙串（不写入设置、不打印）。
pub fn save_vault_token(backend: &dyn KeyringBackend, token: &str) -> Result<(), KeyringError> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Err(KeyringError::Other("token is empty".to_string()));
    }
    backend.set(VAULT_TOKEN_ACCOUNT, trimmed)
}

pub fn vault_token_present(backend: &dyn KeyringBackend) -> bool {
    matches!(backend.get(VAULT_TOKEN_ACCOUNT), Ok(value) if !value.trim().is_empty())
}
