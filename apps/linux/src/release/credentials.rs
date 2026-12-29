//! Vault token 注入：凭据引用含 `vault` 时从系统钥匙串读取 `vault-token`，仅经 extra_env 传入。

use std::collections::BTreeMap;

use crate::credentials::keyring::{
    KeyringAvailability, KeyringBackend, KeyringError, SystemKeyring, VAULT_TOKEN_ACCOUNT,
};

/// 注入的进程环境变量名（与 `polypack-sign` Vault 后端一致）。
pub const VAULT_TOKEN_ENV: &str = "VAULT_TOKEN";

/// Vault 环境注入失败（不含任何 token 值）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VaultEnvError {
    Unavailable(String),
    Missing,
    Read(String),
}

impl VaultEnvError {
    pub fn raw(&self) -> String {
        match self {
            Self::Unavailable(reason) => format!("系统钥匙串不可用：{reason}"),
            Self::Missing => format!("钥匙串中没有 {VAULT_TOKEN_ACCOUNT} 条目"),
            Self::Read(reason) => format!("读取钥匙串 {VAULT_TOKEN_ACCOUNT} 失败：{reason}"),
        }
    }

    /// 本地化指引：指向「签名与凭据」页保存 Vault token，且不运行 sidecar。
    pub fn guidance(&self, lang: &str) -> String {
        let raw = self.raw();
        if lang == "zh" {
            format!(
                "{raw}。当前凭据引用使用 vault，请在「签名与凭据」页保存 VAULT_TOKEN（只存系统钥匙串），或在「设置」页确认 VAULT_ADDR，然后重试。"
            )
        } else {
            format!(
                "{raw}. A credential reference uses vault; save VAULT_TOKEN on the Signing & Credentials page (keychain only) or check VAULT_ADDR in Settings, then retry."
            )
        }
    }
}

/// 引用是否为 Vault 来源：`vault` / `vault:名`，或按目标覆盖右侧 `TARGET=vault...`。
pub fn is_vault_ref(reference: &str) -> bool {
    let looks_vault = |value: &str| {
        let value = value.trim();
        value == "vault" || value.starts_with("vault:")
    };
    let reference = reference.trim();
    if looks_vault(reference) {
        return true;
    }
    reference
        .split_once('=')
        .is_some_and(|(_, right)| looks_vault(right))
}

/// 任一引用需要 Vault。
pub fn refs_need_vault(refs: &[String]) -> bool {
    refs.iter().any(|reference| is_vault_ref(reference))
}

/// 纯函数：需要 Vault 时读取钥匙串 `vault-token` 并生成 `(VAULT_TOKEN, 值)`；无需时返回 `None`。
pub fn vault_env_for_refs(
    backend: &dyn KeyringBackend,
    refs: &[String],
) -> Result<Option<(String, String)>, VaultEnvError> {
    if !refs_need_vault(refs) {
        return Ok(None);
    }
    if let KeyringAvailability::Unavailable(reason) = backend.probe() {
        return Err(VaultEnvError::Unavailable(reason));
    }
    let token = match backend.get(VAULT_TOKEN_ACCOUNT) {
        Ok(token) => token.trim().to_string(),
        Err(KeyringError::NotFound) => return Err(VaultEnvError::Missing),
        Err(KeyringError::Unavailable(reason)) | Err(KeyringError::Other(reason)) => {
            return Err(VaultEnvError::Read(reason));
        }
    };
    if token.is_empty() {
        return Err(VaultEnvError::Missing);
    }
    Ok(Some((VAULT_TOKEN_ENV.to_string(), token)))
}

/// 把 Vault 环境变量并入基础 env（只用于 sidecar `extra_env`）。
pub fn with_vault_env(
    mut base: BTreeMap<String, String>,
    vault: Option<(String, String)>,
) -> BTreeMap<String, String> {
    if let Some((key, value)) = vault {
        base.insert(key, value);
    }
    base
}

/// 系统钥匙串读取入口（UI 后台线程用）。
pub fn load_system_vault_env(refs: &[String]) -> Result<Option<(String, String)>, VaultEnvError> {
    vault_env_for_refs(&SystemKeyring, refs)
}
