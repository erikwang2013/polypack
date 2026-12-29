//! `polypack publish --json` 事件解析与收尾折叠：dry-run / metadata-check / published /
//! summary / failed，以及 stderr `publish 告警：` 提取与失败兜底。

use serde::Deserialize;
use serde_json::Value;

use super::metadata::Violation;
use crate::error_codes::parse_stderr_diagnostic;

/// `publish-dry-run` 事件。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct DryRunReport {
    pub channel: String,
    pub target: String,
    pub appid: String,
    pub version: String,
    pub package: String,
    pub package_bytes: Option<u64>,
    pub package_carrier: String,
    pub package_digest: String,
    pub receipt_key: String,
    pub credential_reference: String,
    pub credential_provider: String,
    pub credential_fields: Vec<String>,
    pub api_base: Option<String>,
    pub materials: bool,
    pub materials_locale: Option<String>,
    pub materials_digest: Option<String>,
    pub metadata_warnings: Vec<String>,
    pub note: String,
}

/// `publish-metadata-check` 事件。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct MetadataCheckReport {
    pub platform: String,
    pub channel: String,
    pub metadata_dir: String,
    pub locales: Vec<String>,
    pub ok: bool,
    pub violations: Vec<Violation>,
    pub note: String,
}

/// `published` 事件（BuildEvent::Published）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct PublishedEvent {
    pub channel: String,
    pub submission: String,
}

/// `publish` 汇总事件。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct PublishSummary {
    pub channel: String,
    pub appid: String,
    pub version: String,
    pub digest: String,
    pub materials_digest: Option<String>,
    pub state: String,
    pub runs: u64,
    pub resumed_from: String,
    pub receipt: String,
    pub submission: String,
    pub warnings: Vec<String>,
    pub note: String,
}

/// 失败事件（阶段 `failed` 或全局 `failed`）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct PublishFailure {
    pub stage: Option<String>,
    pub code: Option<String>,
    pub message: String,
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct WarningEvent {
    message: String,
}

/// 一次事件流累积出的结构化结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PublishEvents {
    pub dry_run: Option<DryRunReport>,
    pub metadata_check: Option<MetadataCheckReport>,
    pub published: Option<PublishedEvent>,
    pub summary: Option<PublishSummary>,
    pub event_warnings: Vec<String>,
    pub stage_failure: Option<PublishFailure>,
    pub global_failure: Option<PublishFailure>,
    pub other_events: usize,
}

/// 解析 stdout 事件列表（未知事件只计数，不报错）。
pub fn parse_publish_events(events: &[Value]) -> PublishEvents {
    let mut out = PublishEvents::default();
    for value in events {
        let name = value.get("event").and_then(Value::as_str).unwrap_or("");
        match name {
            "publish-dry-run" => {
                if let Ok(report) = serde_json::from_value(value.clone()) {
                    out.dry_run = Some(report);
                }
            }
            "publish-metadata-check" => {
                if let Ok(report) = serde_json::from_value(value.clone()) {
                    out.metadata_check = Some(report);
                }
            }
            "published" => {
                if let Ok(published) = serde_json::from_value(value.clone()) {
                    out.published = Some(published);
                }
            }
            "publish" => {
                if let Ok(summary) = serde_json::from_value(value.clone()) {
                    out.summary = Some(summary);
                }
            }
            "warning" => {
                if let Ok(warning) = serde_json::from_value::<WarningEvent>(value.clone())
                    && !warning.message.trim().is_empty()
                {
                    out.event_warnings.push(warning.message);
                }
            }
            "failed" => {
                let Ok(failure) = serde_json::from_value::<PublishFailure>(value.clone()) else {
                    continue;
                };
                if value.get("command").is_some() {
                    out.global_failure = Some(failure);
                } else {
                    out.stage_failure = Some(failure);
                }
            }
            _ => out.other_events += 1,
        }
    }
    out
}

/// 从 stderr 提取 `publish 告警：...` 行（原文仍保留给技术详情）。
pub fn extract_stderr_warnings(stderr: &str) -> Vec<String> {
    stderr
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            line.strip_prefix("publish 告警：")
                .or_else(|| line.strip_prefix("publish 告警:"))
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_string)
        })
        .collect()
}

fn push_unique(out: &mut Vec<String>, warning: &str) {
    let warning = warning.trim();
    if !warning.is_empty() && !out.iter().any(|existing| existing == warning) {
        out.push(warning.to_string());
    }
}

/// 合并事件内与 stderr 的告警（去重保序）。
pub fn collect_warnings(events: &PublishEvents, stderr: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(dry_run) = &events.dry_run {
        for warning in &dry_run.metadata_warnings {
            push_unique(&mut out, warning);
        }
    }
    if let Some(summary) = &events.summary {
        for warning in &summary.warnings {
            push_unique(&mut out, warning);
        }
    }
    for warning in &events.event_warnings {
        push_unique(&mut out, warning);
    }
    for warning in extract_stderr_warnings(stderr) {
        push_unique(&mut out, &warning);
    }
    out
}

fn merge_failures(events: &PublishEvents) -> Option<PublishFailure> {
    match (&events.global_failure, &events.stage_failure) {
        (Some(global), Some(stage)) => {
            let mut merged = global.clone();
            if merged.stage.is_none() {
                merged.stage = stage.stage.clone();
            }
            if merged.message.trim().is_empty() {
                merged.message = stage.message.clone();
            }
            if merged.hint.is_none() {
                merged.hint = stage.hint.clone();
            }
            Some(merged)
        }
        (Some(global), None) => Some(global.clone()),
        (None, Some(stage)) => Some(stage.clone()),
        (None, None) => None,
    }
}

fn fallback_failure(stderr: &str, code: Option<i32>) -> PublishFailure {
    if let Some(diag) = parse_stderr_diagnostic(stderr) {
        return PublishFailure {
            stage: None,
            code: Some(diag.code),
            message: diag.message,
            hint: None,
        };
    }
    let tail = stderr.trim();
    PublishFailure {
        stage: None,
        code: None,
        message: if tail.is_empty() {
            format!("polypack 退出码 {:?}", code)
        } else {
            tail.to_string()
        },
        hint: None,
    }
}

/// 一次发布运行收尾后的确定结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishFinished {
    pub success: bool,
    pub cancelled: bool,
    pub code: Option<i32>,
    pub stderr: String,
    pub events: PublishEvents,
    pub warnings: Vec<String>,
    pub failure: Option<PublishFailure>,
}

/// 折叠事件、stderr 告警与退出状态；失败时优先取 CLI 失败事件，其次 stderr 诊断。
pub fn finish_publish(
    events: &[Value],
    success: bool,
    cancelled: bool,
    code: Option<i32>,
    stderr: &str,
) -> PublishFinished {
    let parsed = parse_publish_events(events);
    let warnings = collect_warnings(&parsed, stderr);
    let failure = if cancelled {
        None
    } else if success {
        merge_failures(&parsed)
    } else {
        Some(merge_failures(&parsed).unwrap_or_else(|| fallback_failure(stderr, code)))
    };
    PublishFinished {
        success: success && !cancelled && failure.is_none(),
        cancelled,
        code,
        stderr: stderr.to_string(),
        events: parsed,
        warnings,
        failure,
    }
}
