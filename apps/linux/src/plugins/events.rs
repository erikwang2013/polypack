//! `plugin new/check/digest/add/search` 事件解析与终态收敛（`--json` 事件流）。

use serde::Deserialize;
use serde_json::Value;

use crate::error_codes::parse_stderr_diagnostic;
use crate::sidecar::StreamOutcome;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PluginNewReport {
    pub id: String,
    pub dir: String,
    #[serde(default)]
    pub files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PluginCheckReport {
    pub dir: String,
    pub files_ok: bool,
    pub wit_synced: bool,
    pub artifact: bool,
    #[serde(default)]
    pub digest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PluginDigestReport {
    pub path: String,
    pub digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PluginAddReport {
    pub id: String,
    pub version: String,
    pub path: String,
    pub entry: String,
    pub sri: String,
    pub publisher: String,
    #[serde(default)]
    pub index_sequence: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PluginSearchResult {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub summary: String,
    pub version: String,
    pub sri: String,
    #[serde(default)]
    pub publisher: String,
    #[serde(default)]
    pub publisher_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PluginSearchReport {
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub index_sequence: u64,
    #[serde(default)]
    pub results: Vec<PluginSearchResult>,
}

/// 失败事件（`failed`）或 stderr 兜底诊断。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginFailure {
    pub code: Option<String>,
    pub message: String,
    pub hint: Option<String>,
}

/// 一次 `plugin ...` 调用解析出的事件汇总。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PluginEvents {
    pub new: Option<PluginNewReport>,
    pub check: Option<PluginCheckReport>,
    pub digest: Option<PluginDigestReport>,
    pub add: Option<PluginAddReport>,
    pub search: Option<PluginSearchReport>,
    pub warnings: Vec<String>,
    pub failure: Option<PluginFailure>,
    pub other: usize,
}

/// 调用终态：进程结果 + 事件流 + 归一化失败信息。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginFinished {
    pub success: bool,
    pub cancelled: bool,
    pub code: Option<i32>,
    pub stderr: String,
    pub events: PluginEvents,
    pub failure: Option<PluginFailure>,
}

impl PluginFinished {
    /// 真正成功：退出码 0、未取消、没有 `failed` 事件。
    pub fn ok(&self) -> bool {
        self.success && !self.cancelled && self.failure.is_none()
    }
}

fn parse_failure(value: &Value) -> Option<PluginFailure> {
    let code = value
        .get("code")
        .and_then(Value::as_str)
        .filter(|code| !code.trim().is_empty())
        .map(str::to_string);
    let message = value
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let hint = value
        .get("hint")
        .and_then(Value::as_str)
        .filter(|hint| !hint.trim().is_empty())
        .map(str::to_string);
    Some(PluginFailure {
        code,
        message,
        hint,
    })
}

/// 解析事件数组（不认识的事件计入 `other`）。
pub fn parse_plugin_events(events: &[Value]) -> PluginEvents {
    let mut parsed = PluginEvents::default();
    for event in events {
        let kind = event.get("event").and_then(Value::as_str).unwrap_or("");
        match kind {
            "plugin-new" => {
                if let Ok(report) = serde_json::from_value(event.clone()) {
                    parsed.new = Some(report);
                } else {
                    parsed.other += 1;
                }
            }
            "plugin-check" => {
                if let Ok(report) = serde_json::from_value(event.clone()) {
                    parsed.check = Some(report);
                } else {
                    parsed.other += 1;
                }
            }
            "plugin-digest" => {
                if let Ok(report) = serde_json::from_value(event.clone()) {
                    parsed.digest = Some(report);
                } else {
                    parsed.other += 1;
                }
            }
            "plugin_add" => {
                if let Ok(report) = serde_json::from_value(event.clone()) {
                    parsed.add = Some(report);
                } else {
                    parsed.other += 1;
                }
            }
            "plugin_search" => {
                if let Ok(report) = serde_json::from_value(event.clone()) {
                    parsed.search = Some(report);
                } else {
                    parsed.other += 1;
                }
            }
            "warning" => {
                if let Some(message) = event
                    .get("message")
                    .and_then(Value::as_str)
                    .filter(|message| !message.trim().is_empty())
                {
                    parsed.warnings.push(message.to_string());
                }
            }
            "failed" => {
                if let Some(failure) = parse_failure(event) {
                    parsed.failure = Some(failure);
                }
            }
            _ => parsed.other += 1,
        }
    }
    parsed
}

fn fallback_failure(stderr: &str, code: Option<i32>) -> PluginFailure {
    if let Some(diag) = parse_stderr_diagnostic(stderr) {
        return PluginFailure {
            code: Some(diag.code),
            message: diag.message,
            hint: None,
        };
    }
    let tail = stderr.trim();
    let message = if tail.is_empty() {
        format!("polypack 退出码 {code:?}")
    } else {
        tail.to_string()
    };
    PluginFailure {
        code: None,
        message,
        hint: None,
    }
}

/// 由进程终态与事件流收敛出最终结果；无 `failed` 事件但非零退出时用 stderr 兜底。
pub fn finish_plugin_events(outcome: StreamOutcome, events: &[Value]) -> PluginFinished {
    let parsed = parse_plugin_events(events);
    let cancelled = outcome.cancelled;
    let mut failure = parsed.failure.clone();
    let exit_ok = outcome.success && outcome.code.unwrap_or(0) == 0;
    if failure.is_none() && !cancelled && !exit_ok {
        failure = Some(fallback_failure(&outcome.stderr, outcome.code));
    }
    PluginFinished {
        success: exit_ok && !cancelled && failure.is_none(),
        cancelled,
        code: outcome.code,
        stderr: outcome.stderr,
        events: parsed,
        failure,
    }
}
