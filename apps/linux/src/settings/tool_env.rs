//! 设置页「环境与工具路径」元数据：已知非机密环境键、值校验与 PATH 来源格式化。

use std::path::Path;

use super::{is_secret_env_key, is_valid_env_key};

/// 已知工具覆盖值的类型（决定文件选择器与校验规则）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    Dir,
    File,
    Text,
    Epoch,
}

/// 已知工具环境变量的展示元数据。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolEnvKey {
    pub key: &'static str,
    pub kind: ValueKind,
    pub zh: &'static str,
    pub en: &'static str,
}

/// 结构化「工具路径覆盖」列表（全部非机密，持久化到 settings.json）。
pub const TOOL_ENV_KEYS: &[ToolEnvKey] = &[
    ToolEnvKey {
        key: "ANDROID_HOME",
        kind: ValueKind::Dir,
        zh: "Android SDK 根目录（Android 构建）。",
        en: "Android SDK root (Android builds).",
    },
    ToolEnvKey {
        key: "ANDROID_SDK_ROOT",
        kind: ValueKind::Dir,
        zh: "Android SDK 根目录（旧式兼容变量）。",
        en: "Android SDK root (legacy alias).",
    },
    ToolEnvKey {
        key: "ANDROID_NDK_HOME",
        kind: ValueKind::Dir,
        zh: "Android NDK 根目录。",
        en: "Android NDK root.",
    },
    ToolEnvKey {
        key: "HARMONYOS_TOOLS",
        kind: ValueKind::Dir,
        zh: "HarmonyOS command-line-tools 根目录。",
        en: "HarmonyOS command-line-tools root.",
    },
    ToolEnvKey {
        key: "EMSDK",
        kind: ValueKind::Dir,
        zh: "Emscripten SDK 根目录（Web / WASM）。",
        en: "Emscripten SDK root (Web / WASM).",
    },
    ToolEnvKey {
        key: "QNX_SDP_ROOT",
        kind: ValueKind::Dir,
        zh: "QNX SDP 根目录。",
        en: "QNX SDP root.",
    },
    ToolEnvKey {
        key: "QNX_HOST",
        kind: ValueKind::Dir,
        zh: "QNX host 工具目录（<root>/host/<os>/<arch>）。",
        en: "QNX host tools directory (<root>/host/<os>/<arch>).",
    },
    ToolEnvKey {
        key: "QNX_TARGET",
        kind: ValueKind::Dir,
        zh: "QNX target 目录（<root>/target/<ver>）。",
        en: "QNX target directory (<root>/target/<ver>).",
    },
    ToolEnvKey {
        key: "POLYPACK_APKSIGNER",
        kind: ValueKind::File,
        zh: "apksigner 可执行文件路径。",
        en: "apksigner executable path.",
    },
    ToolEnvKey {
        key: "POLYPACK_HAP_SIGN_TOOL",
        kind: ValueKind::File,
        zh: "HarmonyOS HAP 签名工具路径。",
        en: "HarmonyOS HAP signing tool path.",
    },
    ToolEnvKey {
        key: "POLYPACK_BUNDLETOOL",
        kind: ValueKind::File,
        zh: "bundletool JAR / 可执行文件路径。",
        en: "bundletool jar/executable path.",
    },
    ToolEnvKey {
        key: "POLYPACK_WGT_LINT",
        kind: ValueKind::File,
        zh: "Tizen wgt-lint 可执行文件路径。",
        en: "Tizen wgt-lint executable path.",
    },
    ToolEnvKey {
        key: "POLYPACK_ARES_PACKAGE",
        kind: ValueKind::File,
        zh: "webOS ares-package 可执行文件路径。",
        en: "webOS ares-package executable path.",
    },
    ToolEnvKey {
        key: "WR_CC",
        kind: ValueKind::File,
        zh: "Wind River 编译器（wr-cc）路径。",
        en: "Wind River compiler (wr-cc) path.",
    },
    ToolEnvKey {
        key: "ZEPHYR_BASE",
        kind: ValueKind::Dir,
        zh: "Zephyr 源码根目录（west 工程）。",
        en: "Zephyr source root (west workspace).",
    },
    ToolEnvKey {
        key: "ZEPHYR_SDK_INSTALL_DIR",
        kind: ValueKind::Dir,
        zh: "Zephyr SDK 安装目录。",
        en: "Zephyr SDK install directory.",
    },
    ToolEnvKey {
        key: "POLYPACK_FREERTOS_KERNEL_DIR",
        kind: ValueKind::Dir,
        zh: "FreeRTOS 内核目录（离线校验）。",
        en: "FreeRTOS kernel directory (offline checks).",
    },
    ToolEnvKey {
        key: "CIQ_MONKEYC",
        kind: ValueKind::File,
        zh: "Garmin Connect IQ monkeyc 编译器路径。",
        en: "Garmin Connect IQ monkeyc compiler path.",
    },
    ToolEnvKey {
        key: "CIQ_DEVKEY",
        kind: ValueKind::File,
        zh: "Garmin Connect IQ 开发者密钥文件路径。",
        en: "Garmin Connect IQ developer key file path.",
    },
    ToolEnvKey {
        key: "SOURCE_DATE_EPOCH",
        kind: ValueKind::Epoch,
        zh: "可复现构建时间戳（Unix 秒；留空 = 不设）。",
        en: "Reproducible build timestamp (Unix seconds; empty = unset).",
    },
    ToolEnvKey {
        key: "POLYPACK_IOS_IDENTITY",
        kind: ValueKind::Text,
        zh: "iOS 签名身份名称。",
        en: "iOS signing identity name.",
    },
    ToolEnvKey {
        key: "POLYPACK_IOS_TEAM_ID",
        kind: ValueKind::Text,
        zh: "Apple 开发者 Team ID。",
        en: "Apple developer team ID.",
    },
    ToolEnvKey {
        key: "POLYPACK_IOS_EXPORT_METHOD",
        kind: ValueKind::Text,
        zh: "iOS 导出方式（如 app-store / ad-hoc）。",
        en: "iOS export method (e.g. app-store / ad-hoc).",
    },
    ToolEnvKey {
        key: "VAULT_ADDR",
        kind: ValueKind::Text,
        zh: "Vault 服务地址（URL，非机密）。",
        en: "Vault server address (URL, non-secret).",
    },
    ToolEnvKey {
        key: "VAULT_CACERT",
        kind: ValueKind::File,
        zh: "Vault 服务端 CA 证书路径。",
        en: "Vault CA certificate path.",
    },
    ToolEnvKey {
        key: "POLYPACK_OPENBSD_SIGNIFY_KEY",
        kind: ValueKind::File,
        zh: "OpenBSD signify 签名公钥路径。",
        en: "OpenBSD signify public key path.",
    },
];

/// 按键名查元数据（未知键返回 `None`，仍可作为通用非机密覆盖编辑）。
pub fn tool_env_meta(key: &str) -> Option<&'static ToolEnvKey> {
    TOOL_ENV_KEYS.iter().find(|meta| meta.key == key)
}

/// 是否为结构化列表中的已知环境键。
pub fn is_known_tool_key(key: &str) -> bool {
    tool_env_meta(key).is_some()
}

/// 是否为已知路径型工具键（Dir/File，注入前展开 `~`）。
pub fn is_tool_path_key(key: &str) -> bool {
    tool_env_meta(key).is_some_and(|meta| matches!(meta.kind, ValueKind::Dir | ValueKind::File))
}

/// 展开开头 `~` / `~/` 为 `home`；无 HOME 或非 `~` 开头时原样返回。
pub fn expand_tilde(value: &str, home: Option<&str>) -> String {
    let Some(home) = home.map(str::trim).filter(|home| !home.is_empty()) else {
        return value.to_string();
    };
    let base = home.trim_end_matches('/');
    let base = if base.is_empty() { "/" } else { base };
    if value == "~" {
        return base.to_string();
    }
    if let Some(rest) = value.strip_prefix("~/") {
        return if base == "/" {
            format!("/{rest}")
        } else {
            format!("{base}/{rest}")
        };
    }
    value.to_string()
}

/// 结构化覆盖值校验错误。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvValueError {
    SecretKey,
    InvalidKey,
    Empty,
    InvalidChars,
    NotAbsolutePath,
    InvalidEpoch,
}

impl EnvValueError {
    pub fn message(self, lang: &str, key: &str) -> String {
        if lang == "zh" {
            match self {
                Self::SecretKey => {
                    format!(
                        "{key} 是机密类变量名，不会写入 settings.json；请使用凭据 / 钥匙串设置。"
                    )
                }
                Self::InvalidKey => {
                    format!("{key} 不是合法的环境变量名（需 UPPER_SNAKE 形式）。")
                }
                Self::Empty => {
                    format!("{key} 的覆盖值不能为空；要恢复继承请点「恢复默认」。")
                }
                Self::InvalidChars => format!("{key} 的值不能包含换行或控制字符。"),
                Self::NotAbsolutePath => {
                    format!("{key} 需要绝对路径（或以 ~ 开头的路径）。")
                }
                Self::InvalidEpoch => "SOURCE_DATE_EPOCH 需为非负整数（Unix 秒）。".to_string(),
            }
        } else {
            match self {
                Self::SecretKey => format!(
                    "{key} looks like a secret key and is never written to settings.json; use credentials/keychain instead."
                ),
                Self::InvalidKey => format!("{key} is not a valid environment key (UPPER_SNAKE)."),
                Self::Empty => {
                    format!("{key} cannot be empty; use Reset to inherit instead.")
                }
                Self::InvalidChars => {
                    format!("{key} must not contain newlines or control characters.")
                }
                Self::NotAbsolutePath => {
                    format!("{key} must be an absolute path (or start with ~).")
                }
                Self::InvalidEpoch => {
                    "SOURCE_DATE_EPOCH must be a non-negative integer (Unix seconds).".to_string()
                }
            }
        }
    }
}

/// 校验一个工具覆盖值：禁止机密键、非法键、空值与按类型的格式问题。
pub fn validate_tool_value(key: &str, value: &str) -> Result<(), EnvValueError> {
    if is_secret_env_key(key) {
        return Err(EnvValueError::SecretKey);
    }
    if !is_valid_env_key(key) {
        return Err(EnvValueError::InvalidKey);
    }
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(EnvValueError::Empty);
    }
    if trimmed.chars().any(char::is_control) {
        return Err(EnvValueError::InvalidChars);
    }
    match tool_env_meta(key).map(|meta| meta.kind) {
        Some(ValueKind::Dir | ValueKind::File) => {
            if !(Path::new(trimmed).is_absolute() || trimmed.starts_with('~')) {
                return Err(EnvValueError::NotAbsolutePath);
            }
        }
        Some(ValueKind::Epoch) => {
            if !trimmed.chars().all(|ch| ch.is_ascii_digit()) || trimmed.parse::<u64>().is_err() {
                return Err(EnvValueError::InvalidEpoch);
            }
        }
        Some(ValueKind::Text) | None => {}
    }
    Ok(())
}

/// sidecar 生效 PATH 的目录顺序：应用补全（前置）→ 继承基线 PATH。
pub fn effective_path_dirs(baseline: &str, extra: &[String]) -> Vec<String> {
    let mut dirs: Vec<String> = extra
        .iter()
        .map(|dir| dir.trim())
        .filter(|dir| !dir.is_empty())
        .map(str::to_string)
        .collect();
    dirs.extend(
        std::env::split_paths(baseline)
            .map(|dir| dir.to_string_lossy().trim().to_string())
            .filter(|dir| !dir.is_empty()),
    );
    dirs
}

/// 生效 PATH 字符串（`:` 分隔），用于复制。
pub fn effective_path_string(baseline: &str, extra: &[String]) -> String {
    let dirs = effective_path_dirs(baseline, extra);
    std::env::join_paths(dirs.iter())
        .map(|joined| joined.to_string_lossy().to_string())
        .unwrap_or_else(|_| dirs.join(":"))
}

/// 生效 PATH 来源（只读展示 / 诊断）：每行标明 `[补全]` 或 `[继承]`。
pub fn format_path_sources(baseline: &str, extra: &[String], lang: &str) -> String {
    let zh = lang == "zh";
    let mut lines = Vec::new();
    for dir in extra
        .iter()
        .map(|dir| dir.trim())
        .filter(|dir| !dir.is_empty())
    {
        lines.push(if zh {
            format!("[补全] {dir}")
        } else {
            format!("[prepended] {dir}")
        });
    }
    let base: Vec<String> = std::env::split_paths(baseline)
        .map(|dir| dir.to_string_lossy().trim().to_string())
        .filter(|dir| !dir.is_empty())
        .collect();
    if base.is_empty() {
        lines.push(if zh {
            "[继承] （基线 PATH 为空）".to_string()
        } else {
            "[inherited] (baseline PATH is empty)".to_string()
        });
    } else {
        for dir in base {
            lines.push(if zh {
                format!("[继承] {dir}")
            } else {
                format!("[inherited] {dir}")
            });
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expand_tilde_only_expands_leading_home_forms() {
        assert_eq!(
            expand_tilde("~/bin", Some("/home/alice")),
            "/home/alice/bin"
        );
        assert_eq!(expand_tilde("~", Some("/home/alice/")), "/home/alice");
        assert_eq!(
            expand_tilde("~/a/b", Some("/home/alice/")),
            "/home/alice/a/b"
        );
        assert_eq!(
            expand_tilde("~other/bin", Some("/home/alice")),
            "~other/bin"
        );
        assert_eq!(expand_tilde("/abs/~/x", Some("/home/alice")), "/abs/~/x");
        assert_eq!(expand_tilde("~/bin", None), "~/bin");
        assert_eq!(expand_tilde("~/bin", Some("  ")), "~/bin");
        assert!(is_tool_path_key("ANDROID_HOME"));
        assert!(is_tool_path_key("POLYPACK_APKSIGNER"));
        assert!(!is_tool_path_key("SOURCE_DATE_EPOCH"));
        assert!(!is_tool_path_key("CUSTOM_FLAG"));
    }
}
