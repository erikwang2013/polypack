//! `deploy` 事件解析与收尾（`deploy_dry_run`、失败事件、stderr 诊断回退）。

use serde::Deserialize;
use serde_json::Value;

use crate::error_codes::parse_stderr_diagnostic;

// ------------------------------------------------------------------ 事件

/// `deploy_dry_run` 事件。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct DeployReport {
    pub mode: String,
    pub config: String,
    pub dir: String,
    pub liff_id: String,
    pub channel_id: String,
    pub endpoint: String,
    pub scopes: Vec<String>,
    pub dry_run: bool,
    pub network: bool,
    pub target_spec: bool,
    pub steps: Vec<String>,
}

/// 部署失败事件（全局 `failed` 或阶段 `failed`）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct DeployFailure {
    pub code: Option<String>,
    pub message: String,
    pub hint: Option<String>,
}

/// 一次 `polypack deploy` 事件流累积结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeployEvents {
    pub report: Option<DeployReport>,
    pub event_warnings: Vec<String>,
    pub stage_failure: Option<DeployFailure>,
    pub global_failure: Option<DeployFailure>,
    pub other_events: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
struct WarningEvent {
    message: String,
}

/// 解析 deploy 事件（未知事件只计数）。
pub fn parse_deploy_events(events: &[Value]) -> DeployEvents {
    let mut out = DeployEvents::default();
    for value in events {
        match value.get("event").and_then(Value::as_str).unwrap_or("") {
            "deploy_dry_run" => {
                if let Ok(report) = serde_json::from_value::<DeployReport>(value.clone()) {
                    out.report = Some(report);
                }
            }
            "warning" => {
                if let Ok(warning) = serde_json::from_value::<WarningEvent>(value.clone())
                    && !warning.message.trim().is_empty()
                {
                    out.event_warnings.push(warning.message.trim().to_string());
                }
            }
            "failed" => {
                let Ok(failure) = serde_json::from_value::<DeployFailure>(value.clone()) else {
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

/// 一次 `polypack deploy` 运行收尾结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeployFinished {
    pub success: bool,
    pub cancelled: bool,
    pub code: Option<i32>,
    pub stderr: String,
    pub events: DeployEvents,
    pub warnings: Vec<String>,
    pub failure: Option<DeployFailure>,
}

fn merge_failures(events: &DeployEvents) -> Option<DeployFailure> {
    match (&events.global_failure, &events.stage_failure) {
        (Some(global), Some(stage)) => {
            let mut merged = global.clone();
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

fn fallback_failure(stderr: &str, code: Option<i32>) -> DeployFailure {
    if let Some(diag) = parse_stderr_diagnostic(stderr) {
        return DeployFailure {
            code: Some(diag.code),
            message: diag.message,
            hint: None,
        };
    }
    let tail = stderr.trim();
    DeployFailure {
        code: None,
        message: if tail.is_empty() {
            format!("polypack 退出码 {:?}", code)
        } else {
            tail.to_string()
        },
        hint: None,
    }
}

/// 折叠 deploy 事件、退出状态与 stderr；失败时优先失败事件，其次 stderr 诊断。
pub fn finish_deploy(
    events: &[Value],
    success: bool,
    cancelled: bool,
    code: Option<i32>,
    stderr: &str,
) -> DeployFinished {
    let parsed = parse_deploy_events(events);
    let failure = if cancelled {
        None
    } else if success {
        merge_failures(&parsed)
    } else {
        Some(merge_failures(&parsed).unwrap_or_else(|| fallback_failure(stderr, code)))
    };
    DeployFinished {
        success: success && !cancelled && failure.is_none(),
        cancelled,
        code,
        stderr: stderr.to_string(),
        warnings: parsed.event_warnings.clone(),
        events: parsed,
        failure,
    }
}
