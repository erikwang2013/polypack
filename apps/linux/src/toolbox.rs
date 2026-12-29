//! 工具箱服务层：密钥扫描、开发预览、设备预览计划、清理与存储总览的纯逻辑与 sidecar 调用。

pub mod clean;
pub mod dev;
pub mod preview;
pub mod scan;

pub use clean::{
    CleanKind, CleanReport, CleanSelection, STORAGE_KINDS, StorageCategory, StorageOverview,
};
pub use dev::{DevConfig, DevEvent};
pub use preview::{PlanView, PreviewQuery};
pub use scan::{HookState, HookStatus, ScanHit, ScanQuery, ScanReport};

use serde_json::Value;

/// sidecar 失败信息：优先全局 `failed` 事件，退回 stderr 稳定错误码 / 退出码。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CliFailure {
    pub code: Option<String>,
    pub message: String,
    pub hint: Option<String>,
    pub stderr: String,
    pub exit_code: Option<i32>,
}

/// 从事件流与 stderr 收敛失败信息。
pub fn failure_from(events: &[Value], stderr: &str, exit_code: Option<i32>) -> CliFailure {
    let mut failure = CliFailure {
        stderr: stderr.to_string(),
        exit_code,
        ..Default::default()
    };
    for event in events {
        if event.get("event").and_then(Value::as_str) != Some("failed") {
            continue;
        }
        let code = event
            .get("code")
            .and_then(Value::as_str)
            .map(str::to_string);
        let message = event
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if code.is_some() || !message.is_empty() {
            failure.code = code;
            failure.message = message;
            failure.hint = event
                .get("hint")
                .and_then(Value::as_str)
                .map(str::to_string);
        }
    }
    if failure.code.is_none()
        && failure.message.is_empty()
        && let Some(diag) = crate::error_codes::parse_stderr_diagnostic(stderr)
    {
        failure.code = Some(diag.code);
        failure.message = diag.message;
    }
    if failure.message.is_empty() {
        let tail = stderr.trim();
        failure.message = if tail.is_empty() {
            format!("polypack 退出码 {:?}", exit_code)
        } else {
            tail.lines().last().unwrap_or(tail).to_string()
        };
    }
    failure
}

/// 事件流里是否出现全局 `failed` 事件。
pub fn has_failed_event(events: &[Value]) -> bool {
    events
        .iter()
        .any(|event| event.get("event").and_then(Value::as_str) == Some("failed"))
}

/// 从说明文本提取第一个 http(s) URL（用于 probe note 的安装提示）。
pub fn extract_url(text: &str) -> Option<String> {
    let start = [text.find("https://"), text.find("http://")]
        .into_iter()
        .flatten()
        .min()?;
    let rest = &text[start..];
    let end = rest
        .char_indices()
        .find(|(_, ch)| {
            ch.is_whitespace()
                || matches!(
                    ch,
                    ')' | ']' | '>' | '"' | '\'' | '，' | '。' | '）' | '；' | '、'
                )
        })
        .map(|(index, _)| index)
        .unwrap_or(rest.len());
    let url = rest[..end].trim_end_matches(['.', ',', ';', ':']);
    let after_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    if after_scheme.is_empty() || after_scheme.starts_with('/') {
        return None;
    }
    Some(url.to_string())
}
