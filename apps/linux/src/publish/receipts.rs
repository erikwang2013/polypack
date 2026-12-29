//! 发布回执读取：`.polypack/publish/<channel>/<key>.json` 历史、过滤与防御性脱敏。
//!
//! 回执 schema v2 与 `crates/polypack-publish/src/archive.rs` 对齐；CLI 已脱敏的原始响应
//! 读入后再按敏感键兜底脱敏，界面绝不展示凭据值。

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

/// 回执 schema 版本（CLI 侧 `SCHEMA_VERSION`）。
pub const RECEIPT_SCHEMA_VERSION: u32 = 2;
/// 脱敏占位符。
pub const REDACTED: &str = "<脱敏>";

const SENSITIVE_KEY_PARTS: [&str; 13] = [
    "secret",
    "password",
    "passwd",
    "token",
    "private_key",
    "privatekey",
    "authorization",
    "cookie",
    "session",
    "credential",
    "api_key",
    "apikey",
    "access_key",
];

/// 一次轮询流水。
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct PollEntry {
    pub at_unix: u64,
    pub state: String,
    pub reason: Option<String>,
    pub raw: Value,
}

/// 发布回执（一个渠道 + appid + 版本 + 内容摘要一份）。
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct PublishReceipt {
    pub schema_version: u32,
    pub channel: String,
    pub appid: String,
    pub version: String,
    pub digest: String,
    pub materials_digest: Option<String>,
    pub state: String,
    pub runs: u64,
    pub first_unix: u64,
    pub last_unix: u64,
    pub submission_id: Option<String>,
    pub submitted_unix: Option<u64>,
    pub decided_unix: Option<u64>,
    pub upload: Option<Value>,
    pub submit: Option<Value>,
    pub polls: Vec<PollEntry>,
}

/// 回执及其文件路径。
#[derive(Debug, Clone, PartialEq)]
pub struct ReceiptRecord {
    pub path: PathBuf,
    pub receipt: PublishReceipt,
}

/// 一次历史扫描结果（坏文件只进 errors，不阻断列表）。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReceiptHistory {
    pub records: Vec<ReceiptRecord>,
    pub errors: Vec<String>,
}

/// 回执根目录 `<project root>/.polypack/publish`。
pub fn receipt_root(project_root: &Path) -> PathBuf {
    project_root.join(".polypack").join("publish")
}

fn is_sensitive_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    SENSITIVE_KEY_PARTS.iter().any(|part| lower.contains(part))
}

/// 递归脱敏：敏感键名一律替换为占位符（不改动非敏感结构）。
pub fn redact_value(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (key, item) in map {
                let redacted = if is_sensitive_key(key) {
                    Value::String(REDACTED.to_string())
                } else {
                    redact_value(item)
                };
                out.insert(key.clone(), redacted);
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(redact_value).collect()),
        other => other.clone(),
    }
}

/// 读取单份回执：校验 schema 版本并脱敏原始响应。
pub fn load_receipt(path: &Path) -> Result<PublishReceipt, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|err| format!("回执不可读（{}）：{err}", path.display()))?;
    let mut receipt: PublishReceipt = serde_json::from_str(&text)
        .map_err(|err| format!("回执解析失败（{}）：{err}", path.display()))?;
    if receipt.schema_version != RECEIPT_SCHEMA_VERSION {
        return Err(format!(
            "回执 schema {} 不受支持（支持 {RECEIPT_SCHEMA_VERSION}）：{}",
            receipt.schema_version,
            path.display()
        ));
    }
    receipt.upload = receipt.upload.take().map(|value| redact_value(&value));
    receipt.submit = receipt.submit.take().map(|value| redact_value(&value));
    for poll in &mut receipt.polls {
        poll.raw = redact_value(&poll.raw);
    }
    Ok(receipt)
}

/// 扫描全部渠道回执，按最近执行时间倒序（同时间按路径）；跳过 `.submit.json`。
pub fn read_receipts(project_root: &Path) -> ReceiptHistory {
    let root = receipt_root(project_root);
    let mut history = ReceiptHistory::default();
    let Ok(channels) = std::fs::read_dir(&root) else {
        return history;
    };
    for channel_entry in channels.flatten() {
        let dir = channel_entry.path();
        if !dir.is_dir() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            if !name.ends_with(".json") || name.ends_with(".submit.json") {
                continue;
            }
            match load_receipt(&path) {
                Ok(receipt) => history.records.push(ReceiptRecord { path, receipt }),
                Err(err) => history.errors.push(err),
            }
        }
    }
    history.records.sort_by(|a, b| {
        b.receipt
            .last_unix
            .cmp(&a.receipt.last_unix)
            .then_with(|| a.path.cmp(&b.path))
    });
    history
}

/// 按 渠道 + appid + 版本 找到最近一份回执（提交前确认框展示既有状态 / 续跑点）。
pub fn find_existing_receipt(
    project_root: &Path,
    channel: &str,
    appid: &str,
    version: &str,
) -> Option<ReceiptRecord> {
    let appid = appid.trim();
    let version = version.trim();
    if channel.trim().is_empty() || appid.is_empty() || version.is_empty() {
        return None;
    }
    read_receipts(project_root)
        .records
        .into_iter()
        .find(|record| {
            record.receipt.channel == channel.trim()
                && record.receipt.appid == appid
                && record.receipt.version == version
        })
}
