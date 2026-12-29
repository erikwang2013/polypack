//! 商店 metadata 编辑器服务：`store/metadata/<platform>/<locale>.toml` 读写与本地校验。
//!
//! 规则镜像 `crates/polypack-publish/src/metadata.rs`（schema=1，CJK/全角计 2）；
//! 最终真值仍以 CLI `publish --check-metadata` 为准。

use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use toml_edit::{Array, DocumentMut, Item, Value};

/// metadata schema 版本（`schema = 1`）。
pub const SCHEMA_VERSION: i64 = 1;
/// 默认 locale 文件名（不含 `.toml`）。
pub const DEFAULT_LOCALE: &str = "default";

/// 有独立 metadata 规则的平台（目录名与 CLI 渠道一致）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Wechat,
    Alipay,
}

impl Platform {
    pub fn id(self) -> &'static str {
        match self {
            Self::Wechat => "wechat",
            Self::Alipay => "alipay",
        }
    }

    pub fn from_channel(channel: &str) -> Option<Self> {
        match channel {
            "wechat-open-platform" => Some(Self::Wechat),
            "alipay-open-platform" => Some(Self::Alipay),
            _ => None,
        }
    }

    pub fn rules(self) -> &'static PlatformRules {
        match self {
            Self::Wechat => &WECHAT_RULES,
            Self::Alipay => &ALIPAY_RULES,
        }
    }
}

impl fmt::Display for Platform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

/// 平台字段长度规则（length_units 口径，闭区间）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlatformRules {
    pub title: (usize, usize),
    pub short_description: (usize, usize),
    pub full_description: (usize, usize),
    pub keyword_items: (usize, usize),
    pub keyword_units: (usize, usize),
    pub screenshots_required: bool,
    pub screenshots_min: usize,
    pub screenshots_max: usize,
    pub screenshot_extensions: &'static [&'static str],
}

static WECHAT_RULES: PlatformRules = PlatformRules {
    title: (4, 30),
    short_description: (4, 120),
    full_description: (4, 2000),
    keyword_items: (1, 10),
    keyword_units: (1, 20),
    screenshots_required: false,
    screenshots_min: 0,
    screenshots_max: 10,
    screenshot_extensions: &["png", "jpg", "jpeg", "gif"],
};

static ALIPAY_RULES: PlatformRules = PlatformRules {
    title: (3, 20),
    short_description: (10, 32),
    full_description: (20, 500),
    keyword_items: (1, 10),
    keyword_units: (1, 20),
    screenshots_required: true,
    screenshots_min: 2,
    screenshots_max: 5,
    screenshot_extensions: &["png", "jpg", "jpeg"],
};

/// 一条 metadata 违规（码与 CLI 稳定码同口径）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Violation {
    pub code: String,
    pub locale: String,
    pub field: String,
    pub message: String,
}

/// 一个 locale 文件的编辑态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataDoc {
    pub schema: Option<i64>,
    pub title: String,
    pub short_description: String,
    pub full_description: String,
    pub keywords: Vec<String>,
    pub screenshots: Vec<String>,
    pub privacy_url: String,
    pub support_url: String,
}

impl Default for MetadataDoc {
    fn default() -> Self {
        Self {
            schema: Some(SCHEMA_VERSION),
            title: String::new(),
            short_description: String::new(),
            full_description: String::new(),
            keywords: Vec::new(),
            screenshots: Vec::new(),
            privacy_url: String::new(),
            support_url: String::new(),
        }
    }
}

/// 严格解析结果：缺失的文本 / URL 字段单独记录，供目录校验给出 `field_missing`。
#[derive(Debug, Clone)]
pub(crate) struct ParsedDoc {
    pub doc: MetadataDoc,
    pub missing_fields: Vec<&'static str>,
}

/// 严格按 TOML 类型解析字段：语法错误或类型不符直接报错，绝不静默回落默认值。
pub(crate) fn parse_doc_checked(text: &str) -> Result<ParsedDoc, String> {
    let document = text
        .parse::<DocumentMut>()
        .map_err(|err| format!("TOML 解析失败：{err}"))?;
    let table = document.as_table();
    let mut missing_fields = Vec::new();
    let mut text_field = |key: &'static str| -> Result<String, String> {
        match table.get(key) {
            None => {
                missing_fields.push(key);
                Ok(String::new())
            }
            Some(item) => item
                .as_str()
                .map(str::to_string)
                .ok_or_else(|| format!("字段 {key} 类型错误：应为字符串")),
        }
    };
    let list_field = |key: &str| -> Result<Vec<String>, String> {
        match table.get(key) {
            None => Ok(Vec::new()),
            Some(item) => {
                let array = item
                    .as_array()
                    .ok_or_else(|| format!("字段 {key} 类型错误：应为字符串数组"))?;
                array
                    .iter()
                    .map(|value| {
                        value
                            .as_str()
                            .map(str::to_string)
                            .ok_or_else(|| format!("字段 {key} 类型错误：数组元素应为字符串"))
                    })
                    .collect()
            }
        }
    };
    let schema = match table.get("schema") {
        None => None,
        Some(item) => Some(
            item.as_integer()
                .ok_or_else(|| "字段 schema 类型错误：应为整数".to_string())?,
        ),
    };
    let doc = MetadataDoc {
        schema,
        title: text_field("title")?,
        short_description: text_field("short_description")?,
        full_description: text_field("full_description")?,
        keywords: list_field("keywords")?,
        screenshots: list_field("screenshots")?,
        privacy_url: text_field("privacy_url")?,
        support_url: text_field("support_url")?,
    };
    Ok(ParsedDoc {
        doc,
        missing_fields,
    })
}

impl MetadataDoc {
    /// 从 TOML 文本读取字段（保留原文件由 [`save_doc`] 处理）；类型错误直接返回 `Err`。
    pub fn from_toml_text(text: &str) -> Result<Self, String> {
        parse_doc_checked(text).map(|parsed| parsed.doc)
    }
}

/// 保存失败原因（校验违规时不写盘）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetadataSaveError {
    InvalidLocale(String),
    Invalid(Vec<Violation>),
    Io(String),
}

impl MetadataSaveError {
    pub fn text(&self, lang: &str) -> String {
        let zh = lang == "zh";
        match self {
            Self::InvalidLocale(locale) => {
                if zh {
                    format!("locale 名不合法：{locale}（只允许字母、数字、-、_）")
                } else {
                    format!("Invalid locale name: {locale} (letters, digits, -, _ only)")
                }
            }
            Self::Invalid(violations) => {
                if zh {
                    format!("材料校验失败（{} 项）", violations.len())
                } else {
                    format!("Metadata validation failed ({} issue(s))", violations.len())
                }
            }
            Self::Io(err) => err.clone(),
        }
    }
}

/// 平台长度口径：CJK / 全角字符计 2，其余计 1（与 CLI 同表）。
pub fn length_units(text: &str) -> usize {
    text.chars().map(|ch| if is_wide(ch) { 2 } else { 1 }).sum()
}

fn is_wide(ch: char) -> bool {
    matches!(
        ch as u32,
        0x1100..=0x115F
            | 0x2E80..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x20000..=0x3FFFD
    )
}

/// locale 归一：trim、`_`→`-`、小写。
pub fn normalize_locale(locale: &str) -> String {
    locale.trim().replace('_', "-").to_ascii_lowercase()
}

/// 新 locale 输入只允许 ASCII 字母数字、`-`、`_`（归一后非空且仅 `[a-z0-9-]`）。
pub fn valid_locale_input(locale: &str) -> bool {
    let normalized = normalize_locale(locale);
    !normalized.is_empty()
        && normalized.len() <= 32
        && normalized
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
}

/// `store/metadata/<platform>` 平台目录。
pub fn platform_dir(metadata_root: &Path, platform: Platform) -> PathBuf {
    metadata_root.join(platform.id())
}

fn locale_file_stem(path: &Path) -> Option<String> {
    if !path.is_file() || path.extension().and_then(|ext| ext.to_str()) != Some("toml") {
        return None;
    }
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .map(normalize_locale)
}

/// 已有文件按归一 locale 匹配，否则落到 `<normalized>.toml`。
pub fn resolve_doc_path(metadata_root: &Path, platform: Platform, locale: &str) -> PathBuf {
    let dir = platform_dir(metadata_root, platform);
    let key = normalize_locale(locale);
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let mut matches: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| locale_file_stem(path).as_deref() == Some(key.as_str()))
            .collect();
        matches.sort();
        if let Some(path) = matches.into_iter().next() {
            return path;
        }
    }
    dir.join(format!("{key}.toml"))
}

/// 读取 locale 文件；不存在返回 `None`。
pub fn load_locale_doc(
    metadata_root: &Path,
    platform: Platform,
    locale: &str,
) -> Result<Option<MetadataDoc>, String> {
    let path = resolve_doc_path(metadata_root, platform, locale);
    if !path.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|err| format!("无法读取 {}：{err}", path.display()))?;
    MetadataDoc::from_toml_text(&text).map(Some)
}

/// 平台目录下已有 locale 文件（归一、去重、升序）。
pub fn locale_files(metadata_root: &Path, platform: Platform) -> Vec<String> {
    let dir = platform_dir(metadata_root, platform);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut locales: Vec<String> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter_map(|path| locale_file_stem(&path))
        .collect();
    locales.sort();
    locales.dedup();
    locales
}

/// locale 下拉候选：常用预设 + 目录里已有的其他 locale。
pub fn locale_choices(metadata_root: &Path, platform: Platform) -> Vec<String> {
    let mut choices = vec![
        DEFAULT_LOCALE.to_string(),
        "zh-CN".to_string(),
        "en-US".to_string(),
    ];
    for locale in locale_files(metadata_root, platform) {
        if !choices
            .iter()
            .any(|existing| normalize_locale(existing) == locale)
        {
            choices.push(locale);
        }
    }
    choices
}

/// 请求 locale 缺失但存在 default → 显式告警文案（与 CLI 同口径）。
pub fn fallback_warning(requested: &str, available: &[String]) -> Option<String> {
    let key = normalize_locale(requested);
    if available
        .iter()
        .any(|locale| normalize_locale(locale) == key)
    {
        return None;
    }
    if available
        .iter()
        .any(|locale| normalize_locale(locale) == DEFAULT_LOCALE)
    {
        Some(format!(
            "metadata locale {requested} 缺失，已回退 default（显式告警，不静默）"
        ))
    } else {
        None
    }
}

fn set_value(document: &mut DocumentMut, key: &str, new_value: Value) {
    let table = document.as_table_mut();
    if let Some(existing) = table.get_mut(key).and_then(Item::as_value_mut) {
        let decor = existing.decor().clone();
        *existing = new_value;
        *existing.decor_mut() = decor;
    } else {
        table.insert(key, Item::Value(new_value));
    }
}

fn set_string(document: &mut DocumentMut, key: &str, value: &str) {
    set_value(document, key, Value::from(value));
}

fn set_array(document: &mut DocumentMut, key: &str, items: &[String]) {
    let mut array = Array::new();
    for item in items {
        array.push(item.as_str());
    }
    set_value(document, key, Value::Array(array));
}

/// 写 TOML（尽量保留原注释 / 键序，经同目录临时文件原子替换）。
/// 既有文件不可读或无法解析时拒绝覆盖，保留原文件。
pub fn save_doc(path: &Path, doc: &MetadataDoc) -> Result<(), String> {
    let mut document = match std::fs::symlink_metadata(path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => DocumentMut::new(),
        Err(err) => return Err(format!("无法检查 {}：{err}", path.display())),
        Ok(meta) if meta.is_dir() => {
            return Err(format!("{} 是目录，无法写入 metadata", path.display()));
        }
        Ok(_) => {
            let text = std::fs::read_to_string(path)
                .map_err(|err| format!("无法读取 {}：{err}", path.display()))?;
            text.parse::<DocumentMut>()
                .map_err(|err| format!("{} 解析失败，拒绝覆盖既有文件：{err}", path.display()))?
        }
    };
    set_value(
        &mut document,
        "schema",
        Value::from(doc.schema.unwrap_or(SCHEMA_VERSION)),
    );
    set_string(&mut document, "title", &doc.title);
    set_string(&mut document, "short_description", &doc.short_description);
    set_string(&mut document, "full_description", &doc.full_description);
    set_array(&mut document, "keywords", &doc.keywords);
    set_array(&mut document, "screenshots", &doc.screenshots);
    set_string(&mut document, "privacy_url", &doc.privacy_url);
    set_string(&mut document, "support_url", &doc.support_url);
    atomic_write(path, document.to_string().as_bytes())
}

/// 校验通过才写盘；违规返回 [`MetadataSaveError::Invalid`]。
pub fn save_validated(
    metadata_root: &Path,
    platform: Platform,
    locale: &str,
    doc: &MetadataDoc,
) -> Result<PathBuf, MetadataSaveError> {
    if !valid_locale_input(locale) {
        return Err(MetadataSaveError::InvalidLocale(locale.to_string()));
    }
    let violations =
        super::metadata_set::validate_set(metadata_root, platform, Some((locale, doc)));
    if !violations.is_empty() {
        return Err(MetadataSaveError::Invalid(violations));
    }
    let path = resolve_doc_path(metadata_root, platform, locale);
    save_doc(&path, doc).map_err(MetadataSaveError::Io)?;
    Ok(path)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if path.parent().is_none() {
        return Err(format!("无效路径：{}", path.display()));
    }
    crate::fsutil::write_atomic(path, bytes, None)
        .map_err(|err| format!("无法写入 {}：{err}", path.display()))
}
