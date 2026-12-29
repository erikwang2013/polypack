//! 发布凭据环境注入：系统钥匙串档案 → sidecar extra_env（绝不进入 argv/日志/回执展示）。

use std::collections::BTreeMap;

use crate::credentials::keyring::{
    KeyringAvailability, KeyringBackend, KeyringError, SystemKeyring,
};
use crate::credentials::payload::payload_kind;

use super::{ALIPAY_CRED, DOUYIN_CRED, E_PUB_0001, OEM_CRED, QUICKAPP_CRED, WECHAT_CRED};

/// 凭据加载失败（只含档案名 / 原因，绝不携带载荷值）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CredentialError {
    UnknownProfile { profile: String },
    NotFound { profile: String },
    Keyring { profile: String, reason: String },
    EmptyPayload { profile: String },
    InvalidPayload { profile: String, detail: String },
}

impl CredentialError {
    pub fn profile(&self) -> &str {
        match self {
            Self::UnknownProfile { profile }
            | Self::NotFound { profile }
            | Self::Keyring { profile, .. }
            | Self::EmptyPayload { profile }
            | Self::InvalidPayload { profile, .. } => profile,
        }
    }

    pub fn code(&self) -> &'static str {
        E_PUB_0001
    }

    /// 原始错误文本（不含任何载荷值）。
    pub fn raw(&self) -> String {
        match self {
            Self::UnknownProfile { profile } => format!("未知的发布凭据档案：{profile}"),
            Self::NotFound { profile } => format!("钥匙串中没有档案 {profile} 的条目"),
            Self::Keyring { profile, reason } => {
                format!("钥匙串读取档案 {profile} 失败：{reason}")
            }
            Self::EmptyPayload { profile } => format!("档案 {profile} 的载荷为空"),
            Self::InvalidPayload { profile, detail } => {
                format!("档案 {profile} 的载荷无法解码：{detail}")
            }
        }
    }

    /// 本地化指引：指向「签名与凭据」页补齐档案，且不运行 sidecar。
    pub fn guidance(&self, lang: &str) -> String {
        let profile = self.profile();
        let raw = self.raw();
        if lang == "zh" {
            format!(
                "{raw}。请到「签名与凭据」页新增或更新凭据档案 {profile}（载荷为 base64(JSON)），然后重试。"
            )
        } else {
            format!(
                "{raw}. Add or update credential profile {profile} (base64(JSON) payload) on the Signing & Credentials page, then retry."
            )
        }
    }
}

fn env_var_for_profile(profile: &str) -> Option<&'static str> {
    [
        WECHAT_CRED,
        ALIPAY_CRED,
        DOUYIN_CRED,
        QUICKAPP_CRED,
        OEM_CRED,
    ]
    .iter()
    .find(|spec| spec.profile == profile)
    .map(|spec| spec.env_var)
}

/// 纯函数：档案名 + 钥匙串载荷 → `(环境变量名, 注入值)`；载荷必须是 base64(JSON) 对象。
pub fn credential_env_for(
    profile: &str,
    payload: &str,
) -> Result<(String, String), CredentialError> {
    let profile = profile.trim();
    let Some(env_var) = env_var_for_profile(profile) else {
        return Err(CredentialError::UnknownProfile {
            profile: profile.to_string(),
        });
    };
    let trimmed = payload.trim();
    if trimmed.is_empty() {
        return Err(CredentialError::EmptyPayload {
            profile: profile.to_string(),
        });
    }
    payload_kind(profile, trimmed).map_err(|err| CredentialError::InvalidPayload {
        profile: profile.to_string(),
        detail: err.text("zh"),
    })?;
    Ok((env_var.to_string(), trimmed.to_string()))
}

/// 从钥匙串读取档案并生成注入环境变量；缺失 / 不可解码都给出签名页指引。
pub fn load_credential_env(
    backend: &dyn KeyringBackend,
    profile: &str,
) -> Result<(String, String), CredentialError> {
    let profile = profile.trim();
    if env_var_for_profile(profile).is_none() {
        return Err(CredentialError::UnknownProfile {
            profile: profile.to_string(),
        });
    }
    if let KeyringAvailability::Unavailable(reason) = backend.probe() {
        return Err(CredentialError::Keyring {
            profile: profile.to_string(),
            reason,
        });
    }
    let payload = match backend.get(profile) {
        Ok(payload) => payload,
        Err(KeyringError::NotFound) => {
            return Err(CredentialError::NotFound {
                profile: profile.to_string(),
            });
        }
        Err(KeyringError::Unavailable(reason)) | Err(KeyringError::Other(reason)) => {
            return Err(CredentialError::Keyring {
                profile: profile.to_string(),
                reason,
            });
        }
    };
    credential_env_for(profile, &payload)
}

/// 把凭据环境变量并入基础 env（只用于 sidecar `extra_env`，不入 argv）。
pub fn with_credential_env(
    mut base: BTreeMap<String, String>,
    credential: (String, String),
) -> BTreeMap<String, String> {
    base.insert(credential.0, credential.1);
    base
}

/// 系统钥匙串读取入口（UI 后台线程用）。
pub fn load_system_credential_env(profile: &str) -> Result<(String, String), CredentialError> {
    load_credential_env(&SystemKeyring, profile)
}
