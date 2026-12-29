//! `release` / `update` JSON 事件解析与收尾折叠：报告、告警、失败事件与 stderr 兜底。

use serde::Deserialize;
use serde_json::Value;

use crate::error_codes::parse_stderr_diagnostic;

/// CLI 失败事件（全局 `failed` 或阶段 `failed`）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct CommandFailure {
    pub stage: Option<String>,
    pub code: Option<String>,
    pub message: String,
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
struct WarningEvent {
    message: String,
}

// ------------------------------------------------------------------ release

/// 产物条目（`release-dry-run` 事件与回执共用）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ReleaseArtifact {
    pub name: String,
    pub bytes: u64,
    pub digest: String,
}

/// 发布结果类别。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReleaseKind {
    #[default]
    DryRun,
    Published,
    Skipped,
}

/// 单个目标的 release 事件（dry-run / published / skipped 统一形态）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ReleaseReport {
    #[serde(skip)]
    pub kind: ReleaseKind,
    pub target: String,
    pub version: String,
    pub repo: String,
    pub repo_kind: String,
    pub manifest_digest: String,
    pub receipt: String,
    pub artifact_count: usize,
    pub artifacts: Vec<ReleaseArtifact>,
    pub cache_hit: bool,
    pub credential_given: bool,
    pub runs: u64,
    pub cache_key: String,
    pub key_source: String,
    pub reason: String,
    pub note: String,
}

/// 一次 `polypack release` 事件流累积结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReleaseEvents {
    pub reports: Vec<ReleaseReport>,
    pub event_warnings: Vec<String>,
    pub stage_failure: Option<CommandFailure>,
    pub global_failure: Option<CommandFailure>,
    pub other_events: usize,
}

fn global_or_stage(
    value: &Value,
    global: &mut Option<CommandFailure>,
    stage: &mut Option<CommandFailure>,
) {
    let Ok(failure) = serde_json::from_value::<CommandFailure>(value.clone()) else {
        return;
    };
    if value.get("command").is_some() {
        *global = Some(failure);
    } else {
        *stage = Some(failure);
    }
}

fn push_warning(value: &Value, out: &mut Vec<String>) {
    if let Ok(warning) = serde_json::from_value::<WarningEvent>(value.clone())
        && !warning.message.trim().is_empty()
    {
        out.push(warning.message.trim().to_string());
    }
}

/// 解析 release 事件（`published` 仅接受 `kind == "release"`；未知事件只计数）。
pub fn parse_release_events(events: &[Value]) -> ReleaseEvents {
    let mut out = ReleaseEvents::default();
    for value in events {
        let name = value.get("event").and_then(Value::as_str).unwrap_or("");
        match name {
            "release-dry-run" => {
                if let Ok(mut report) = serde_json::from_value::<ReleaseReport>(value.clone()) {
                    report.kind = ReleaseKind::DryRun;
                    out.reports.push(report);
                }
            }
            "published" => {
                if value.get("kind").and_then(Value::as_str) == Some("release")
                    && let Ok(mut report) = serde_json::from_value::<ReleaseReport>(value.clone())
                {
                    report.kind = ReleaseKind::Published;
                    out.reports.push(report);
                } else {
                    out.other_events += 1;
                }
            }
            "release-skipped" => {
                if let Ok(mut report) = serde_json::from_value::<ReleaseReport>(value.clone()) {
                    report.kind = ReleaseKind::Skipped;
                    out.reports.push(report);
                }
            }
            "warning" => push_warning(value, &mut out.event_warnings),
            "failed" => global_or_stage(value, &mut out.global_failure, &mut out.stage_failure),
            _ => out.other_events += 1,
        }
    }
    out
}

/// `release` 运行收尾结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseFinished {
    pub success: bool,
    pub cancelled: bool,
    pub code: Option<i32>,
    pub stderr: String,
    pub events: ReleaseEvents,
    pub warnings: Vec<String>,
    pub failure: Option<CommandFailure>,
}

fn merge_failures(
    global: &Option<CommandFailure>,
    stage: &Option<CommandFailure>,
) -> Option<CommandFailure> {
    match (global, stage) {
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

fn fallback_failure(stderr: &str, code: Option<i32>) -> CommandFailure {
    if let Some(diag) = parse_stderr_diagnostic(stderr) {
        return CommandFailure {
            stage: None,
            code: Some(diag.code),
            message: diag.message,
            hint: None,
        };
    }
    let tail = stderr.trim();
    CommandFailure {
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

fn finish_failure(
    global: &Option<CommandFailure>,
    stage: &Option<CommandFailure>,
    success: bool,
    cancelled: bool,
    code: Option<i32>,
    stderr: &str,
) -> (bool, Option<CommandFailure>) {
    let failure = if cancelled {
        None
    } else if success {
        merge_failures(global, stage)
    } else {
        Some(merge_failures(global, stage).unwrap_or_else(|| fallback_failure(stderr, code)))
    };
    let ok = success && !cancelled && failure.is_none();
    (ok, failure)
}

/// 折叠 release 事件、退出状态与 stderr；失败时优先失败事件，其次 stderr 诊断。
pub fn finish_release(
    events: &[Value],
    success: bool,
    cancelled: bool,
    code: Option<i32>,
    stderr: &str,
) -> ReleaseFinished {
    let parsed = parse_release_events(events);
    let (ok, failure) = finish_failure(
        &parsed.global_failure,
        &parsed.stage_failure,
        success,
        cancelled,
        code,
        stderr,
    );
    ReleaseFinished {
        success: ok,
        cancelled,
        code,
        stderr: stderr.to_string(),
        warnings: parsed.event_warnings.clone(),
        events: parsed,
        failure,
    }
}

// ------------------------------------------------------------------ update

/// `update_manifest` 事件。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct UpdateManifestReport {
    pub channel: String,
    pub version: String,
    pub platform: String,
    pub manifest: String,
    pub signature: String,
    pub versioned: String,
    pub versioned_signature: String,
}

/// `update_check` 事件（`signature_verified` 如实反映是否执行了验签）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct UpdateCheckReport {
    pub manifest: String,
    pub version: String,
    pub signature_verified: bool,
}

/// 一次 `polypack update` 事件流累积结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateEvents {
    pub manifest: Option<UpdateManifestReport>,
    pub check: Option<UpdateCheckReport>,
    pub event_warnings: Vec<String>,
    pub stage_failure: Option<CommandFailure>,
    pub global_failure: Option<CommandFailure>,
    pub other_events: usize,
}

/// 解析 update 事件（未知事件只计数）。
pub fn parse_update_events(events: &[Value]) -> UpdateEvents {
    let mut out = UpdateEvents::default();
    for value in events {
        match value.get("event").and_then(Value::as_str).unwrap_or("") {
            "update_manifest" => {
                if let Ok(report) = serde_json::from_value::<UpdateManifestReport>(value.clone()) {
                    out.manifest = Some(report);
                }
            }
            "update_check" => {
                if let Ok(report) = serde_json::from_value::<UpdateCheckReport>(value.clone()) {
                    out.check = Some(report);
                }
            }
            "warning" => push_warning(value, &mut out.event_warnings),
            "failed" => global_or_stage(value, &mut out.global_failure, &mut out.stage_failure),
            _ => out.other_events += 1,
        }
    }
    out
}

/// `update manifest` / `update check` 运行收尾结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateFinished {
    pub success: bool,
    pub cancelled: bool,
    pub code: Option<i32>,
    pub stderr: String,
    pub events: UpdateEvents,
    pub warnings: Vec<String>,
    pub failure: Option<CommandFailure>,
}

/// 折叠 update 事件、退出状态与 stderr。
pub fn finish_update(
    events: &[Value],
    success: bool,
    cancelled: bool,
    code: Option<i32>,
    stderr: &str,
) -> UpdateFinished {
    let parsed = parse_update_events(events);
    let (ok, failure) = finish_failure(
        &parsed.global_failure,
        &parsed.stage_failure,
        success,
        cancelled,
        code,
        stderr,
    );
    UpdateFinished {
        success: ok,
        cancelled,
        code,
        stderr: stderr.to_string(),
        warnings: parsed.event_warnings.clone(),
        events: parsed,
        failure,
    }
}
