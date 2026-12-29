//! 商店提审服务层：渠道可用性矩阵、声明渠道推导、代码包定位、凭据环境注入与回执读取。
//!
//! 只在 `apps/linux` 内做界面所需的薄封装；发布真值仍以 CLI `polypack publish --json` 为准。
//! 凭据值只经 sidecar `extra_env` 注入：不进 argv、不进日志、不进回执展示。

pub mod args;
pub mod credentials;
pub mod events;
pub mod metadata;
mod metadata_fs;
pub(crate) mod metadata_set;
pub mod metadata_validate;
pub mod receipts;

pub use args::{
    MaterialsMode, PublishArgsInput, build_check_metadata_args, build_publish_args, credential_ref,
};
pub use credentials::{
    CredentialError, credential_env_for, load_credential_env, load_system_credential_env,
    with_credential_env,
};
pub use events::{
    DryRunReport, MetadataCheckReport, PublishEvents, PublishFailure, PublishFinished,
    PublishSummary, PublishedEvent, collect_warnings, extract_stderr_warnings, finish_publish,
    parse_publish_events,
};
pub use metadata::{
    DEFAULT_LOCALE, MetadataDoc, MetadataSaveError, Platform, PlatformRules, Violation,
    fallback_warning, length_units, load_locale_doc, locale_choices, locale_files,
    normalize_locale, save_validated, valid_locale_input,
};
pub use metadata_set::validate_metadata_dir;
pub use metadata_validate::validate_doc;
pub use receipts::{
    PollEntry, PublishReceipt, ReceiptHistory, ReceiptRecord, find_existing_receipt, load_receipt,
    read_receipts, receipt_root, redact_value,
};

use std::path::{Path, PathBuf};

use crate::targets::TargetsCatalog;

pub const CHANNEL_WECHAT: &str = "wechat-open-platform";
pub const CHANNEL_ALIPAY: &str = "alipay-open-platform";
pub const CHANNEL_DOUYIN: &str = "douyin-open-platform";
pub const CHANNEL_QUICKAPP: &str = "quickapp-union-store";
pub const CHANNEL_OEM: &str = "oem-channel";
pub const TARGET_QUICKAPP: &str = "quickapp";

pub const E_PUBLISH_0001: &str = "polypack::E_PUBLISH_0001";
pub const E_PUBLISH_0002: &str = "polypack::E_PUBLISH_0002";
pub const E_PUB_0001: &str = "polypack::E_PUB_0001";
pub const E_PUB_0006: &str = "polypack::E_PUB_0006";

/// 发布凭据档案与注入子进程的环境变量（App 从钥匙串读取后经 extra_env 传入）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CredentialSpec {
    pub profile: &'static str,
    pub env_var: &'static str,
}

const WECHAT_CRED: CredentialSpec = CredentialSpec {
    profile: "publish-wechat",
    env_var: "POLYPACK_WECHAT_CRED",
};
const ALIPAY_CRED: CredentialSpec = CredentialSpec {
    profile: "publish-alipay",
    env_var: "POLYPACK_ALIPAY_CRED",
};
const DOUYIN_CRED: CredentialSpec = CredentialSpec {
    profile: "publish-douyin",
    env_var: "POLYPACK_DOUYIN_CRED",
};
const QUICKAPP_CRED: CredentialSpec = CredentialSpec {
    profile: "publish-quickapp",
    env_var: "POLYPACK_QUICKAPP_CRED",
};
const OEM_CRED: CredentialSpec = CredentialSpec {
    profile: "publish-oem",
    env_var: "POLYPACK_OEM_CRED",
};

/// 渠道可用性类别（决定是否可提交、预演与材料编辑）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelKind {
    /// 微信 / 支付宝 / 抖音：可 dry-run、可提交。
    Submittable,
    /// 快应用联盟商店：无 CLI 客户端（E_PUBLISH_0002），仅 web 控制台人工提交；可 dry-run。
    QuickAppConsole,
    /// 车厂 / OEM：占位 Publisher 需车厂凭据（E_PUB_0006）；可 dry-run。
    OemPlaceholder,
    /// 未接入渠道：无 CLI 客户端（E_PUBLISH_0002），console 指引。
    Unsupported,
}

/// 单个目标 + 渠道的诚实可用性矩阵（纯函数，可测）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelState {
    pub target: String,
    pub channel: String,
    pub kind: ChannelKind,
    pub submit_enabled: bool,
    pub dry_run_enabled: bool,
    pub reason_code: Option<&'static str>,
    pub credential: Option<CredentialSpec>,
    pub requires_api_base: bool,
    pub metadata_platform: Option<Platform>,
    pub console_guidance: bool,
}

/// 渠道凭据档案映射（前三项与签名页 `PUBLISH_PROFILES` 一致）。
pub fn credential_spec(channel: &str) -> Option<CredentialSpec> {
    match channel.trim() {
        CHANNEL_WECHAT => Some(WECHAT_CRED),
        CHANNEL_ALIPAY => Some(ALIPAY_CRED),
        CHANNEL_DOUYIN => Some(DOUYIN_CRED),
        CHANNEL_QUICKAPP => Some(QUICKAPP_CRED),
        CHANNEL_OEM => Some(OEM_CRED),
        _ => None,
    }
}

/// 渠道可用性矩阵：禁用渠道给出稳定错误码与是否走 web 控制台指引。
pub fn channel_state(target: &str, channel: &str) -> ChannelState {
    let channel = channel.trim();
    let base = |kind: ChannelKind| ChannelState {
        target: target.to_string(),
        channel: channel.to_string(),
        kind,
        submit_enabled: false,
        dry_run_enabled: false,
        reason_code: None,
        credential: None,
        requires_api_base: false,
        metadata_platform: None,
        console_guidance: false,
    };
    match channel {
        "" => ChannelState {
            reason_code: Some(E_PUBLISH_0001),
            ..base(ChannelKind::Unsupported)
        },
        CHANNEL_WECHAT | CHANNEL_ALIPAY | CHANNEL_DOUYIN => ChannelState {
            kind: ChannelKind::Submittable,
            submit_enabled: true,
            dry_run_enabled: true,
            credential: credential_spec(channel),
            metadata_platform: Platform::from_channel(channel),
            ..base(ChannelKind::Submittable)
        },
        CHANNEL_QUICKAPP => ChannelState {
            kind: ChannelKind::QuickAppConsole,
            dry_run_enabled: true,
            reason_code: Some(E_PUBLISH_0002),
            credential: credential_spec(channel),
            requires_api_base: true,
            console_guidance: true,
            ..base(ChannelKind::QuickAppConsole)
        },
        CHANNEL_OEM => ChannelState {
            kind: ChannelKind::OemPlaceholder,
            dry_run_enabled: true,
            reason_code: Some(E_PUB_0006),
            credential: credential_spec(channel),
            ..base(ChannelKind::OemPlaceholder)
        },
        _ => ChannelState {
            reason_code: Some(E_PUBLISH_0002),
            console_guidance: true,
            ..base(ChannelKind::Unsupported)
        },
    }
}

// ------------------------------------------------------------------ 声明渠道推导

/// 合并目标声明的发布渠道与工程 `[publish].stores`（去空、去重、保序）。
pub fn declared_channels(target_publish: &[String], stores: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for channel in target_publish.iter().chain(stores.iter()) {
        let channel = channel.trim();
        if !channel.is_empty() && !out.iter().any(|existing| existing == channel) {
            out.push(channel.to_string());
        }
    }
    out
}

/// 读取工程配置 `[publish].stores`（缺失 / 解析失败按空处理）。
pub fn publish_stores(config_path: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(config_path) else {
        return Vec::new();
    };
    let Ok(value) = text.parse::<toml::Value>() else {
        return Vec::new();
    };
    value
        .get("publish")
        .and_then(|publish| publish.get("stores"))
        .and_then(toml::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::trim))
                .filter(|item| !item.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// 某目标可声明的渠道 = 目标在目录里的 `publish` 声明 ∪ `[publish].stores`。
pub fn channels_for_target(
    catalog: Option<&TargetsCatalog>,
    target: &str,
    stores: &[String],
) -> Vec<String> {
    let target_publish: &[String] = catalog
        .and_then(|catalog| catalog.targets.iter().find(|info| info.id == target))
        .map(|info| info.publish.as_slice())
        .unwrap_or(&[]);
    declared_channels(target_publish, stores)
}

/// 目标下拉候选：优先工程声明目标（且目录已知），否则目录里带发布声明的目标。
pub fn target_choices(
    catalog: Option<&TargetsCatalog>,
    declared_targets: &[String],
) -> Vec<String> {
    if !declared_targets.is_empty() {
        let mut out = Vec::new();
        for target in declared_targets {
            let target = target.trim();
            if target.is_empty() {
                continue;
            }
            let known = catalog.is_none()
                || catalog
                    .is_some_and(|catalog| catalog.targets.iter().any(|info| info.id == target));
            if known && !out.iter().any(|existing| existing == target) {
                out.push(target.to_string());
            }
        }
        if !out.is_empty() {
            return out;
        }
    }
    catalog
        .map(|catalog| {
            catalog
                .targets
                .iter()
                .filter(|info| !info.publish.is_empty())
                .map(|info| info.id.clone())
                .collect()
        })
        .unwrap_or_default()
}

/// 默认目标：候选里有 quickapp 优先（CLI 默认），否则取第一个。
pub fn default_target(choices: &[String]) -> Option<String> {
    if choices.iter().any(|choice| choice == TARGET_QUICKAPP) {
        return Some(TARGET_QUICKAPP.to_string());
    }
    choices.first().cloned()
}

// ------------------------------------------------------------------ 代码包定位

/// 自动定位 / 手动选择的代码包信息。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageCandidate {
    pub path: PathBuf,
    pub bytes: Option<u64>,
    pub is_dir: bool,
    /// 自动定位时未被选中的其他 `.rpk`（名序靠前；非空即多份告警）。
    pub others: Vec<PathBuf>,
}

/// CLI / 打包器约定的产物目录 `<root>/.polypack/packages/<target>/miniapp/dist`。
pub fn dist_dir(root: &Path, target: &str) -> PathBuf {
    root.join(".polypack")
        .join("packages")
        .join(target)
        .join("miniapp")
        .join("dist")
}

fn rpk_files(dist: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dist) else {
        return Vec::new();
    };
    let mut rpks: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "rpk"))
        .collect();
    rpks.sort();
    rpks
}

fn dir_candidate(path: &Path) -> Option<PackageCandidate> {
    if path.is_dir() && path.join("app.json").is_file() {
        return Some(PackageCandidate {
            path: path.to_path_buf(),
            bytes: None,
            is_dir: true,
            others: Vec::new(),
        });
    }
    None
}

fn rpk_candidate(rpks: &[PathBuf]) -> Option<PackageCandidate> {
    let last = rpks.last()?;
    let bytes = std::fs::metadata(last).ok().map(|meta| meta.len());
    Some(PackageCandidate {
        path: last.clone(),
        bytes,
        is_dir: false,
        others: rpks[..rpks.len() - 1].to_vec(),
    })
}

/// 自动定位代码包（quickapp 优先 `.rpk`，其余平台优先带 `app.json` 的 `dist` 目录）。
pub fn locate_package(root: &Path, target: &str) -> Option<PackageCandidate> {
    let dist = dist_dir(root, target);
    if !dist.is_dir() {
        return None;
    }
    let rpks = rpk_files(&dist);
    let as_rpk = rpk_candidate(&rpks);
    let as_dir = dir_candidate(&dist);
    if target == TARGET_QUICKAPP {
        as_rpk.or(as_dir)
    } else {
        as_dir.or(as_rpk)
    }
}

/// 校验手动选择的路径（文件给字节数，目录给 `None`；不存在返回 `None`）。
pub fn inspect_package(path: &Path) -> Option<PackageCandidate> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.is_file() {
        Some(PackageCandidate {
            path: path.to_path_buf(),
            bytes: Some(meta.len()),
            is_dir: false,
            others: Vec::new(),
        })
    } else if meta.is_dir() {
        Some(PackageCandidate {
            path: path.to_path_buf(),
            bytes: None,
            is_dir: true,
            others: Vec::new(),
        })
    } else {
        None
    }
}

/// 多份 `.rpk` 的显式告警（与 CLI 同名序取尾口径一致）。
pub fn locate_warning(candidate: &PackageCandidate) -> Option<String> {
    if candidate.others.is_empty() {
        return None;
    }
    let parent = candidate
        .path
        .parent()
        .map(|path| path.display().to_string())
        .unwrap_or_default();
    let others = candidate
        .others
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>()
        .join(" / ");
    Some(format!(
        "{parent} 下有 {} 个 .rpk，按名序取尾 {}（其余：{others}）",
        candidate.others.len() + 1,
        candidate.path.display()
    ))
}

/// 字节数 → 紧凑可读文本。
pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    let bytes_f = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes_f < KIB * KIB {
        format!("{:.1} KiB", bytes_f / KIB)
    } else {
        format!("{:.1} MiB", bytes_f / (KIB * KIB))
    }
}
