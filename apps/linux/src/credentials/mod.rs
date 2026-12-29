//! 签名 / 发布凭据服务层：档案目录、来源映射、状态判定与测试读取。
//!
//! 不依赖 GTK；机密值只经 [`keyring::KeyringBackend`] 读写，永不打印或回显。

pub mod fields;
pub mod keyring;
pub mod matrix;
pub mod payload;
mod profiles;
pub mod vault;

pub use profiles::*;

use std::collections::BTreeMap;

use crate::settings::is_allowed_env_key;

use keyring::{KeyringAvailability, KeyringBackend, KeyringError};
use payload::{CredentialKind, PayloadError, test_read_payload};
use vault::{ENV_VAULT_ADDR, ENV_VAULT_CACERT};

/// 内置签名档案（与 CLI 内置注册表一致；plugin-trust-root 与发布档案见下）。
pub const BUILTIN_SIGNING_PROFILES: [&str; 9] = [
    "android-keystore",
    "apple-codesign",
    "harmonyos-hap-sign",
    "windows-authenticode",
    "linux-repo-gpg",
    "tizen-author",
    "freebsd-repo-pkg",
    "openbsd-signify",
    "netbsd-repo-gpg",
];

/// 插件信任根档案名。
pub const PLUGIN_TRUST_PROFILE: &str = "plugin-trust-root";

/// 发布凭据档案与其侧车环境变量约定（App 从钥匙串读取后注入 env）。
pub const PUBLISH_PROFILES: [(&str, &str); 3] = [
    ("publish-wechat", "POLYPACK_WECHAT_CRED"),
    ("publish-alipay", "POLYPACK_ALIPAY_CRED"),
    ("publish-douyin", "POLYPACK_DOUYIN_CRED"),
];

/// 目标 → 签名档案（`None` 表示无须签名）。与 CLI builtin 映射一致。
pub const TARGET_SIGNING: [(&str, Option<&str>); 43] = [
    ("android", Some("android-keystore")),
    ("android-tv", Some("android-keystore")),
    ("fire-tv", Some("android-keystore")),
    ("grapheneos", Some("android-keystore")),
    ("android-automotive", Some("android-keystore")),
    ("wearos", Some("android-keystore")),
    ("ios", Some("apple-codesign")),
    ("tvos", Some("apple-codesign")),
    ("watchos", Some("apple-codesign")),
    ("harmonyos", Some("harmonyos-hap-sign")),
    ("harmonyos-tv", Some("harmonyos-hap-sign")),
    ("windows", Some("windows-authenticode")),
    ("macos", Some("apple-codesign")),
    ("linux", Some("linux-repo-gpg")),
    ("ubuntu", Some("linux-repo-gpg")),
    ("fedora", Some("linux-repo-gpg")),
    ("mint", Some("linux-repo-gpg")),
    ("chromeos", None),
    ("chromeos-pwa", None),
    ("web", None),
    ("wechat", None),
    ("alipay", None),
    ("douyin", None),
    ("quickapp", None),
    ("tiktok-minis", None),
    ("facebook-instant-games", None),
    ("webos-tv", None),
    ("vidaa-tv", None),
    ("smartcast-tv", None),
    ("roku", None),
    ("kaios", None),
    ("vxworks", None),
    ("zephyr", None),
    ("freertos", None),
    ("qnx", None),
    ("fitbit", None),
    ("zepp", None),
    ("autosar", None),
    ("garmin", None),
    ("tizen-tv", Some("tizen-author")),
    ("freebsd", Some("freebsd-repo-pkg")),
    ("openbsd", Some("openbsd-signify")),
    ("netbsd", Some("netbsd-repo-gpg")),
];

/// Apple 公证指引命令（仅展示，不自动执行）。
pub const NOTARY_COMMAND: &str = "xcrun notarytool store-credentials \"apple-codesign\" --apple-id \"<APPLE_ID>\" --team-id \"<TEAM_ID>\" --password \"<APP_SPECIFIC_PASSWORD>\"";

/// 配置中凭据引用的来源。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefSource {
    Keyring,
    Vault,
    Env(String),
}

impl RefSource {
    pub fn label(&self, lang: &str) -> String {
        let zh = lang == "zh";
        match self {
            Self::Keyring => {
                if zh {
                    "系统钥匙串".to_string()
                } else {
                    "System keychain".to_string()
                }
            }
            Self::Vault => "Vault".to_string(),
            Self::Env(var) => {
                if zh {
                    format!("环境变量 {var}")
                } else {
                    format!("Environment variable {var}")
                }
            }
        }
    }
}

/// 配置里的单条 `trust_root` 引用。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigRef {
    pub source: RefSource,
}

/// 档案行（由内置表 + 配置引用 + 设置里保存的档案名合并而成）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileRow {
    pub name: String,
    pub builtin: bool,
    pub saved: bool,
    pub build_targets: Vec<String>,
    pub config_refs: Vec<ConfigRef>,
    pub publish_env: Option<String>,
    pub default_kind: Option<CredentialKind>,
}

impl ProfileRow {
    /// Apple 公证走 macOS notarytool 钥匙串档案，不是 base64(JSON) 载荷。
    pub fn guidance_only(&self) -> bool {
        self.name == "apple-codesign"
    }

    pub fn is_publish(&self) -> bool {
        self.publish_env.is_some()
    }

    /// 该行是否管理与系统钥匙串（service=polypack, account=档案名）对应的载荷。
    pub fn keyring_actions(&self) -> bool {
        !self.guidance_only()
            && (self.builtin
                || self.saved
                || self.default_kind.is_some()
                || !self.build_targets.is_empty()
                || self.publish_env.is_some())
    }

    pub fn affected_targets(&self) -> &[String] {
        &self.build_targets
    }

    /// 构建签名只读钥匙串；钥匙串中没有可用条目时提示导入。
    pub fn build_requires_keychain(&self, keyring: &ProfileStatus) -> bool {
        !self.build_targets.is_empty() && !matches!(keyring, ProfileStatus::Available)
    }

    /// 更新/删除确认里说明受影响的引用。
    pub fn reference_labels(&self, lang: &str) -> Vec<String> {
        self.config_refs
            .iter()
            .map(|item| item.source.label(lang))
            .collect()
    }
}

/// 单个凭据档案的状态（available / unconfigured / unreadable）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileStatus {
    Available,
    Unconfigured,
    Unreadable(String),
}

impl ProfileStatus {
    pub fn key(&self) -> &'static str {
        match self {
            Self::Available => "signing.status_available",
            Self::Unconfigured => "signing.status_unconfigured",
            Self::Unreadable(_) => "signing.status_unreadable",
        }
    }

    pub fn label(&self, lang: &str) -> String {
        let zh = lang == "zh";
        match self {
            Self::Available => {
                if zh {
                    "可用".to_string()
                } else {
                    "Available".to_string()
                }
            }
            Self::Unconfigured => {
                if zh {
                    "未配置".to_string()
                } else {
                    "Not configured".to_string()
                }
            }
            Self::Unreadable(_) => {
                if zh {
                    "无法读取".to_string()
                } else {
                    "Unreadable".to_string()
                }
            }
        }
    }

    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::Unreadable(reason) => Some(reason),
            _ => None,
        }
    }
}

/// 环境侧可用性快照（来自设置 env_overrides 与钥匙串里的 Vault token 存在性）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EnvState {
    pub env_overrides: BTreeMap<String, String>,
    pub vault_token: bool,
}

impl EnvState {
    pub fn new(env_overrides: BTreeMap<String, String>, vault_token: bool) -> Self {
        let filtered: BTreeMap<String, String> = env_overrides
            .into_iter()
            .filter(|(key, _)| is_allowed_env_key(key))
            .collect();
        Self {
            env_overrides: filtered,
            vault_token,
        }
    }

    pub fn env_value(&self, variable: &str) -> Option<&str> {
        self.env_overrides
            .get(variable)
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
    }

    pub fn vault_addr(&self) -> Option<&str> {
        self.env_value(ENV_VAULT_ADDR)
    }

    pub fn vault_cacert(&self) -> Option<&str> {
        self.env_value(ENV_VAULT_CACERT)
    }

    pub fn vault_configured(&self) -> bool {
        self.vault_addr().is_some() && self.vault_token
    }
}

/// 钥匙串错误 → 本地化文本（不带任何机密值）。
pub fn keyring_error_text(err: &KeyringError, lang: &str) -> String {
    let zh = lang == "zh";
    match err {
        KeyringError::Unavailable(reason) => {
            if zh {
                format!("系统钥匙串不可用：{reason}")
            } else {
                format!("System keychain unavailable: {reason}")
            }
        }
        KeyringError::NotFound => {
            if zh {
                "钥匙串中没有该档案的条目".to_string()
            } else {
                "No keychain entry for this profile".to_string()
            }
        }
        KeyringError::Other(reason) => {
            if zh {
                format!("钥匙串操作失败：{reason}")
            } else {
                format!("Keychain operation failed: {reason}")
            }
        }
    }
}

/// 测试读取失败原因（只含字段名/原因，不回显值）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestReadError {
    NotFound,
    Keyring(String),
    Payload(PayloadError),
}

impl TestReadError {
    pub fn text(&self, lang: &str) -> String {
        let zh = lang == "zh";
        match self {
            Self::NotFound => {
                if zh {
                    "钥匙串中没有该档案的条目".to_string()
                } else {
                    "No keychain entry for this profile".to_string()
                }
            }
            Self::Keyring(reason) => {
                if zh {
                    format!("钥匙串读取失败：{reason}")
                } else {
                    format!("Keychain read failed: {reason}")
                }
            }
            Self::Payload(err) => err.text(lang),
        }
    }
}

/// 测试读取：从钥匙串取出载荷，解码 + 校验必填字段。
pub fn test_read(
    backend: &dyn KeyringBackend,
    profile: &str,
) -> Result<CredentialKind, TestReadError> {
    match backend.get(profile) {
        Err(KeyringError::NotFound) => Err(TestReadError::NotFound),
        Err(KeyringError::Unavailable(reason)) | Err(KeyringError::Other(reason)) => {
            Err(TestReadError::Keyring(reason))
        }
        Ok(payload) => test_read_payload(profile, &payload).map_err(TestReadError::Payload),
    }
}

/// 测试读取成功文案。
pub fn test_read_ok_text(lang: &str) -> &'static str {
    if lang == "zh" {
        "可用于签名"
    } else {
        "Usable for signing"
    }
}

/// 检查一个档案在钥匙串中的状态。
pub fn inspect_keyring_with(
    availability: &KeyringAvailability,
    backend: &dyn KeyringBackend,
    profile: &str,
    lang: &str,
) -> ProfileStatus {
    if let KeyringAvailability::Unavailable(reason) = availability {
        return ProfileStatus::Unreadable(reason.clone());
    }
    match backend.get(profile) {
        Err(KeyringError::NotFound) => ProfileStatus::Unconfigured,
        Err(KeyringError::Unavailable(reason)) | Err(KeyringError::Other(reason)) => {
            ProfileStatus::Unreadable(reason)
        }
        Ok(payload) => match test_read_payload(profile, &payload) {
            Ok(_) => ProfileStatus::Available,
            Err(err) => ProfileStatus::Unreadable(err.text(lang)),
        },
    }
}

pub fn inspect_keyring(backend: &dyn KeyringBackend, profile: &str, lang: &str) -> ProfileStatus {
    let availability = backend.probe();
    inspect_keyring_with(&availability, backend, profile, lang)
}
