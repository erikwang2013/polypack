//! 凭据载荷契约：base64(JSON) 编码/解码、字段表、校验与更新合并。
//!
//! 契约真源：`crates/polypack-sign/src/secret.rs` 与 `crates/polypack-publish/src/secret.rs`。
//! 错误消息与界面只出现字段名与原因，绝不回显字段值。

use std::collections::BTreeMap;

use base64::Engine as _;
use serde_json::{Map, Value};

pub use super::fields::{CredentialKind, FieldSource, FieldSpec, fields};
use super::keyring::{PROBE_ACCOUNT, VAULT_TOKEN_ACCOUNT};

fn b64() -> base64::engine::general_purpose::GeneralPurpose {
    base64::engine::general_purpose::STANDARD
}

/// 向导收集到的字段值。
#[derive(Clone, PartialEq, Eq)]
pub enum FieldValue {
    Text(String),
    FileBytes(Vec<u8>),
    FileText(String),
}

impl std::fmt::Debug for FieldValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Text(_) => f.write_str("FieldValue::Text(<redacted>)"),
            Self::FileBytes(_) => f.write_str("FieldValue::FileBytes(<redacted>)"),
            Self::FileText(_) => f.write_str("FieldValue::FileText(<redacted>)"),
        }
    }
}

impl FieldValue {
    fn is_blank(&self) -> bool {
        match self {
            Self::Text(text) | Self::FileText(text) => text.trim().is_empty(),
            Self::FileBytes(bytes) => bytes.is_empty(),
        }
    }
}

/// 载荷错误（只带字段名与原因，不带值）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PayloadError {
    Missing(String),
    Empty(String),
    InvalidBase64(String),
    InvalidType(String),
    InvalidJson,
    InvalidProfile,
    UnknownKind,
}

impl PayloadError {
    pub fn text(&self, lang: &str) -> String {
        let zh = lang == "zh";
        match self {
            Self::Missing(field) => {
                if zh {
                    format!("缺少必填字段：{field}")
                } else {
                    format!("Missing required field: {field}")
                }
            }
            Self::Empty(field) => {
                if zh {
                    format!("字段 {field} 为空")
                } else {
                    format!("Field {field} is empty")
                }
            }
            Self::InvalidBase64(field) => {
                if zh {
                    format!("字段 {field} 不是合法 base64")
                } else {
                    format!("Field {field} is not valid base64")
                }
            }
            Self::InvalidType(field) => {
                if zh {
                    format!("字段 {field} 类型错误（应为字符串）")
                } else {
                    format!("Field {field} has wrong type (expected string)")
                }
            }
            Self::InvalidJson => {
                if zh {
                    "载荷不是合法 base64(JSON)".to_string()
                } else {
                    "Payload is not valid base64(JSON)".to_string()
                }
            }
            Self::InvalidProfile => {
                if zh {
                    "档案名不合法：1–64 位 ASCII 字母、数字、-、_、.，且不能使用保留名".to_string()
                } else {
                    "Invalid profile name: 1-64 ASCII letters, digits, -, _, . (reserved names rejected)".to_string()
                }
            }
            Self::UnknownKind => {
                if zh {
                    "无法识别的凭据载荷".to_string()
                } else {
                    "Unrecognized credential payload".to_string()
                }
            }
        }
    }
}

/// 校验并规范化档案名（trim；拒绝保留名）。
pub fn normalize_profile_name(raw: &str) -> Result<String, PayloadError> {
    let name = raw.trim();
    let valid = !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    if !valid || name == VAULT_TOKEN_ACCOUNT || name == PROBE_ACCOUNT {
        return Err(PayloadError::InvalidProfile);
    }
    Ok(name.to_string())
}

/// 已知档案名对应的凭据类型（未知自定义档案按载荷形态推断）。
pub fn kind_for_profile(profile: &str) -> Option<CredentialKind> {
    match profile {
        "publish-wechat" => Some(CredentialKind::Wechat),
        "publish-alipay" => Some(CredentialKind::Alipay),
        "publish-douyin" => Some(CredentialKind::Douyin),
        "plugin-trust-root" => Some(CredentialKind::TrustRoot),
        "harmonyos-hap-sign" => Some(CredentialKind::HarmonyOs),
        "linux-repo-gpg" | "netbsd-repo-gpg" => Some(CredentialKind::GpgSigning),
        "android-keystore"
        | "windows-authenticode"
        | "tizen-author"
        | "freebsd-repo-pkg"
        | "openbsd-signify" => Some(CredentialKind::AndroidKeystore),
        _ => {
            let lower = profile.to_ascii_lowercase();
            if lower.contains("trust") {
                Some(CredentialKind::TrustRoot)
            } else if lower.contains("harmony") {
                Some(CredentialKind::HarmonyOs)
            } else if lower.contains("gpg") {
                Some(CredentialKind::GpgSigning)
            } else if lower.contains("wechat") {
                Some(CredentialKind::Wechat)
            } else if lower.contains("alipay") {
                Some(CredentialKind::Alipay)
            } else if lower.contains("douyin") {
                Some(CredentialKind::Douyin)
            } else {
                None
            }
        }
    }
}

fn kind_from_map(profile: &str, map: &Map<String, Value>) -> Result<CredentialKind, PayloadError> {
    if map.contains_key("public_key") {
        return Ok(CredentialKind::TrustRoot);
    }
    if map.contains_key("keystore") {
        if map.contains_key("app_cert") || map.contains_key("profile") {
            return Ok(CredentialKind::HarmonyOs);
        }
        if profile.to_ascii_lowercase().contains("gpg") {
            return Ok(CredentialKind::GpgSigning);
        }
        return Ok(CredentialKind::AndroidKeystore);
    }
    if map.contains_key("appid") {
        return Ok(CredentialKind::Wechat);
    }
    if map.contains_key("app_id") {
        return Ok(CredentialKind::Alipay);
    }
    if map.contains_key("access_token") {
        return Ok(CredentialKind::Douyin);
    }
    Err(PayloadError::UnknownKind)
}

/// 解码 base64(JSON) 载荷为 JSON 对象。
pub fn decode_payload(payload: &str) -> Result<Map<String, Value>, PayloadError> {
    let bytes = b64()
        .decode(payload.trim())
        .map_err(|_| PayloadError::InvalidJson)?;
    match serde_json::from_slice::<Value>(&bytes).map_err(|_| PayloadError::InvalidJson)? {
        Value::Object(map) => Ok(map),
        _ => Err(PayloadError::InvalidJson),
    }
}

fn encode_map(map: &Map<String, Value>) -> Result<String, PayloadError> {
    let bytes =
        serde_json::to_vec(&Value::Object(map.clone())).map_err(|_| PayloadError::InvalidJson)?;
    Ok(b64().encode(bytes))
}

fn require_str(
    map: &Map<String, Value>,
    field: &str,
    trim_empty: bool,
) -> Result<String, PayloadError> {
    let Some(value) = map.get(field) else {
        return Err(PayloadError::Missing(field.to_string()));
    };
    let Some(text) = value.as_str() else {
        return Err(PayloadError::InvalidType(field.to_string()));
    };
    let empty = if trim_empty {
        text.trim().is_empty()
    } else {
        text.is_empty()
    };
    if empty {
        return Err(PayloadError::Empty(field.to_string()));
    }
    Ok(text.to_string())
}

fn require_bytes(map: &Map<String, Value>, field: &str) -> Result<Vec<u8>, PayloadError> {
    let text = require_str(map, field, false)?;
    let bytes = b64()
        .decode(&text)
        .map_err(|_| PayloadError::InvalidBase64(field.to_string()))?;
    if bytes.is_empty() {
        return Err(PayloadError::Empty(field.to_string()));
    }
    Ok(bytes)
}

fn check_optional_string(
    map: &Map<String, Value>,
    field: &str,
    base64: bool,
) -> Result<(), PayloadError> {
    let Some(value) = map.get(field) else {
        return Ok(());
    };
    let Some(text) = value.as_str() else {
        return Err(PayloadError::InvalidType(field.to_string()));
    };
    if base64 {
        let bytes = b64()
            .decode(text)
            .map_err(|_| PayloadError::InvalidBase64(field.to_string()))?;
        if bytes.is_empty() {
            return Err(PayloadError::Empty(field.to_string()));
        }
    }
    Ok(())
}

fn validate_signing(map: &Map<String, Value>, require_harmony: bool) -> Result<(), PayloadError> {
    require_bytes(map, "keystore")?;
    require_str(map, "store_password", false)?;
    check_optional_string(map, "key_alias", false)?;
    check_optional_string(map, "key_password", false)?;
    check_optional_string(map, "app_cert", true)?;
    check_optional_string(map, "profile", true)?;
    if require_harmony {
        require_bytes(map, "app_cert")?;
        require_bytes(map, "profile")?;
    }
    Ok(())
}

/// 按类型校验载荷 JSON 对象（与 CLI 解码规则一致）。
pub fn validate_map(kind: CredentialKind, map: &Map<String, Value>) -> Result<(), PayloadError> {
    match kind {
        CredentialKind::AndroidKeystore | CredentialKind::GpgSigning => {
            validate_signing(map, false)
        }
        CredentialKind::HarmonyOs => validate_signing(map, true),
        CredentialKind::TrustRoot => {
            require_bytes(map, "public_key")?;
            Ok(())
        }
        CredentialKind::Wechat => {
            require_str(map, "appid", true)?;
            require_str(map, "secret", true)?;
            require_str(map, "private_key", true)?;
            Ok(())
        }
        CredentialKind::Alipay => {
            require_str(map, "app_id", true)?;
            require_str(map, "private_key", true)?;
            check_optional_string(map, "app_auth_token", false)?;
            Ok(())
        }
        CredentialKind::Douyin => {
            require_str(map, "access_token", true)?;
            Ok(())
        }
    }
}

/// 由表单字段构造 base64(JSON) 载荷。
pub fn build_payload(
    kind: CredentialKind,
    values: &BTreeMap<String, FieldValue>,
) -> Result<String, PayloadError> {
    let mut map = Map::new();
    for spec in fields(kind) {
        let Some(value) = values.get(spec.key) else {
            if spec.required {
                return Err(PayloadError::Missing(spec.key.to_string()));
            }
            continue;
        };
        if value.is_blank() {
            if spec.required {
                return Err(PayloadError::Empty(spec.key.to_string()));
            }
            continue;
        }
        let json = match value {
            FieldValue::FileBytes(bytes) => Value::String(b64().encode(bytes)),
            FieldValue::Text(text) | FieldValue::FileText(text) => Value::String(text.clone()),
        };
        map.insert(spec.key.to_string(), json);
    }
    validate_map(kind, &map)?;
    encode_map(&map)
}

/// 判断档案 + 载荷对应的类型（已知档案优先，未知按形态推断并校验可解码）。
pub fn payload_kind(profile: &str, payload: &str) -> Result<CredentialKind, PayloadError> {
    let map = decode_payload(payload)?;
    if let Some(kind) = kind_for_profile(profile) {
        validate_map(kind, &map)?;
        return Ok(kind);
    }
    let kind = kind_from_map(profile, &map)?;
    validate_map(kind, &map)?;
    Ok(kind)
}

/// 测试读取：解码 + 校验必填字段；成功返回识别出的类型。
pub fn test_read_payload(profile: &str, payload: &str) -> Result<CredentialKind, PayloadError> {
    payload_kind(profile, payload)
}

/// 更新已有载荷：非空变更覆盖对应字段，留空字段保留原值；重新校验后编码。
pub fn update_payload(
    profile: &str,
    existing_payload: &str,
    changes: &BTreeMap<String, FieldValue>,
) -> Result<String, PayloadError> {
    let mut map = decode_payload(existing_payload)?;
    let kind = match kind_for_profile(profile) {
        Some(kind) => kind,
        None => kind_from_map(profile, &map)?,
    };
    validate_map(kind, &map)?;
    for (key, value) in changes {
        if value.is_blank() || !fields(kind).iter().any(|spec| spec.key == key.as_str()) {
            continue;
        }
        let json = match value {
            FieldValue::Text(text) | FieldValue::FileText(text) => Value::String(text.clone()),
            FieldValue::FileBytes(bytes) => Value::String(b64().encode(bytes)),
        };
        map.insert(key.clone(), json);
    }
    validate_map(kind, &map)?;
    encode_map(&map)
}
