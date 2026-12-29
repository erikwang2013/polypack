//! `polypack farm` 事件解析：submit 的 worker 生命周期 + 结果，worker 日志行/任务计数与失败。
//!
//! worker 的 `--json` 流没有结构化注册事件（只有 `warning` / `failed` 日志行与全局 `failed`），
//! 因此这里只从 CLI 真实输出的文本里解析注册信息与任务完成计数，不发明字段。

use serde::Deserialize;
use serde_json::Value;

use crate::error_codes::parse_stderr_diagnostic;
use crate::sidecar::StreamOutcome;

const WORKER_LOG_LIMIT: usize = 500;

/// 失败事件（全局 `failed` 或阶段 `failed`）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FarmFailure {
    pub stage: Option<String>,
    pub code: Option<String>,
    pub message: String,
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct RawFailure {
    command: Option<String>,
    stage: Option<String>,
    code: Option<String>,
    message: String,
    hint: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct RawWarning {
    stage: String,
    message: String,
}

/// `farm-worker` 生命周期事件。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct FarmWorkerEvent {
    pub action: String,
    pub worker_id: String,
    pub host: String,
    pub triple: String,
    pub job_id: Option<String>,
}

/// 单个任务的执行结果行。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct FarmJob {
    pub job_id: String,
    pub target: String,
    pub worker_id: String,
    pub ok: bool,
    pub code: Option<String>,
}

/// 合并后的产物记录（无本地路径，只有名字/字节/摘要）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct FarmArtifact {
    pub name: String,
    pub bytes: u64,
    pub digest: String,
}

/// `farm-result` 事件。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct FarmResult {
    pub job_id: String,
    pub cache: String,
    pub workers: Vec<String>,
    pub jobs: Vec<FarmJob>,
    pub artifacts: Vec<FarmArtifact>,
}

/// 告警（`warning` 事件，带 stage）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FarmWarning {
    pub stage: String,
    pub message: String,
}

/// submit 事件流累积结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FarmSubmitEvents {
    pub workers: Vec<FarmWorkerEvent>,
    pub warnings: Vec<FarmWarning>,
    pub result: Option<FarmResult>,
    pub failure: Option<FarmFailure>,
    pub other_events: usize,
}

fn parse_failure(value: &Value) -> Option<(bool, FarmFailure)> {
    let raw = serde_json::from_value::<RawFailure>(value.clone()).ok()?;
    let failure = FarmFailure {
        stage: raw.stage.filter(|stage| !stage.trim().is_empty()),
        code: raw.code.filter(|code| !code.trim().is_empty()),
        message: raw.message.trim().to_string(),
        hint: raw.hint.filter(|hint| !hint.trim().is_empty()),
    };
    Some((raw.command.is_some(), failure))
}

fn fallback_failure(stderr: &str, code: Option<i32>) -> FarmFailure {
    if let Some(diag) = parse_stderr_diagnostic(stderr) {
        return FarmFailure {
            stage: None,
            code: Some(diag.code),
            message: diag.message,
            hint: None,
        };
    }
    let tail = stderr.trim();
    FarmFailure {
        stage: None,
        code: None,
        message: if tail.is_empty() {
            format!("polypack 退出码 {code:?}")
        } else {
            tail.to_string()
        },
        hint: None,
    }
}

/// 解析 submit 事件流（未知事件只计数）。
pub fn parse_submit_events(events: &[Value]) -> FarmSubmitEvents {
    let mut out = FarmSubmitEvents::default();
    let mut global_failure: Option<FarmFailure> = None;
    let mut stage_failure: Option<FarmFailure> = None;
    for value in events {
        let name = value.get("event").and_then(Value::as_str).unwrap_or("");
        match name {
            "farm-worker" => {
                if let Ok(event) = serde_json::from_value::<FarmWorkerEvent>(value.clone())
                    && !event.action.trim().is_empty()
                    && !event.worker_id.trim().is_empty()
                {
                    out.workers.push(event);
                } else {
                    out.other_events += 1;
                }
            }
            "farm-result" => {
                if let Ok(result) = serde_json::from_value::<FarmResult>(value.clone())
                    && !result.job_id.trim().is_empty()
                {
                    out.result = Some(result);
                } else {
                    out.other_events += 1;
                }
            }
            "warning" => {
                if let Ok(warning) = serde_json::from_value::<RawWarning>(value.clone()) {
                    let message = warning.message.trim();
                    if !message.is_empty() {
                        out.warnings.push(FarmWarning {
                            stage: warning.stage.trim().to_string(),
                            message: message.to_string(),
                        });
                    }
                }
            }
            "failed" => {
                if let Some((is_global, failure)) = parse_failure(value) {
                    if is_global {
                        global_failure = Some(failure);
                    } else if stage_failure.is_none() {
                        stage_failure = Some(failure);
                    }
                }
            }
            _ => out.other_events += 1,
        }
    }
    out.failure = global_failure.or(stage_failure);
    out
}

/// submit 终态收敛结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FarmSubmitFinished {
    pub success: bool,
    pub cancelled: bool,
    pub code: Option<i32>,
    pub stderr: String,
    pub events: FarmSubmitEvents,
    pub failure: Option<FarmFailure>,
}

impl FarmSubmitFinished {
    pub fn ok(&self) -> bool {
        self.success && !self.cancelled && self.failure.is_none()
    }
}

/// 由 submit 进程终态与事件流收敛；无 `failed` 事件但非零退出时用 stderr 兜底。
pub fn finish_submit_events(outcome: StreamOutcome, events: &[Value]) -> FarmSubmitFinished {
    let parsed = parse_submit_events(events);
    let cancelled = outcome.cancelled;
    let mut failure = parsed.failure.clone();
    let exit_ok = outcome.success && outcome.code.unwrap_or(0) == 0;
    if failure.is_none() && !cancelled && !exit_ok {
        failure = Some(fallback_failure(&outcome.stderr, outcome.code));
    }
    FarmSubmitFinished {
        success: exit_ok && !cancelled && failure.is_none(),
        cancelled,
        code: outcome.code,
        stderr: outcome.stderr,
        events: parsed,
        failure,
    }
}

// ------------------------------------------------------------------ worker 日志流

/// worker 注册确认（由 CLI 的注册告警行解析）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkerRegistration {
    pub worker_id: String,
    pub triple: String,
    pub host: String,
    pub declared_targets: usize,
    /// `None` = CLI 报告「不限」。
    pub max_jobs: Option<usize>,
}

fn parse_usize_token(text: &str) -> Option<usize> {
    text.trim().parse::<usize>().ok()
}

/// 解析 CLI 注册告警行：
/// `worker <id> 已注册（<triple>，宿主 <Host>，可构建 <n> 个目标，本次最多接 <cap|不限> 个任务）`。
pub fn parse_registration_message(message: &str) -> Option<WorkerRegistration> {
    let rest = message.trim().strip_prefix("worker ")?;
    let (id, rest) = rest.split_once(" 已注册（")?;
    let inner = rest.trim_end().strip_suffix('）')?;
    let (triple, rest) = inner.split_once("，宿主 ")?;
    let (host, rest) = rest.split_once("，可构建 ")?;
    let (targets, rest) = rest.split_once(" 个目标，本次最多接 ")?;
    let cap = rest.strip_suffix(" 个任务")?;
    let worker_id = id.trim();
    let triple = triple.trim();
    let host = host.trim();
    if worker_id.is_empty() || triple.is_empty() || host.is_empty() {
        return None;
    }
    let declared_targets = parse_usize_token(targets)?;
    let max_jobs = if cap.trim() == "不限" {
        None
    } else {
        Some(parse_usize_token(cap)?)
    };
    Some(WorkerRegistration {
        worker_id: worker_id.to_string(),
        triple: triple.to_string(),
        host: host.to_string(),
        declared_targets,
        max_jobs,
    })
}

fn is_job_completed(message: &str) -> bool {
    message.starts_with("任务 ") && message.contains(" 完成：")
}

/// worker 实时状态（从累积事件流解析；等待队列长度 CLI 未上报）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FarmWorkerStatus {
    pub registered: bool,
    pub worker_id: Option<String>,
    pub triple: Option<String>,
    pub host: Option<String>,
    pub declared_targets: Option<usize>,
    /// `None` = 不限（注册行解析成功后有效）。
    pub max_jobs: Option<usize>,
    pub completed_jobs: usize,
    pub failed_jobs: usize,
    pub warnings: Vec<FarmWarning>,
    pub logs: Vec<String>,
    pub job_failures: Vec<FarmFailure>,
    /// 全局 `failed`（生命周期错误；非任务失败）。
    pub fatal_failure: Option<FarmFailure>,
    pub other_events: usize,
}

fn push_log(logs: &mut Vec<String>, line: String) {
    if logs.len() >= WORKER_LOG_LIMIT {
        logs.remove(0);
    }
    logs.push(line);
}

fn failure_log_line(failure: &FarmFailure) -> String {
    let mut line = String::new();
    if let Some(code) = &failure.code {
        line.push_str(&format!("[{code}] "));
    }
    if let Some(stage) = &failure.stage {
        line.push_str(&format!("({stage}) "));
    }
    line.push_str(&failure.message);
    if let Some(hint) = &failure.hint {
        line.push_str(&format!("｜提示：{hint}"));
    }
    line
}

/// 解析 worker 事件流；任务失败不会让 worker 退出，只有全局 `failed` 才是致命失败。
pub fn parse_worker_events(events: &[Value]) -> FarmWorkerStatus {
    let mut out = FarmWorkerStatus::default();
    for value in events {
        let name = value.get("event").and_then(Value::as_str).unwrap_or("");
        match name {
            "warning" => {
                if let Ok(warning) = serde_json::from_value::<RawWarning>(value.clone()) {
                    let message = warning.message.trim();
                    if message.is_empty() {
                        continue;
                    }
                    out.warnings.push(FarmWarning {
                        stage: warning.stage.trim().to_string(),
                        message: message.to_string(),
                    });
                    push_log(&mut out.logs, message.to_string());
                    if let Some(reg) = parse_registration_message(message) {
                        out.registered = true;
                        out.worker_id = Some(reg.worker_id);
                        out.triple = Some(reg.triple);
                        out.host = Some(reg.host);
                        out.declared_targets = Some(reg.declared_targets);
                        out.max_jobs = reg.max_jobs;
                    } else if is_job_completed(message) {
                        out.completed_jobs += 1;
                    }
                }
            }
            "failed" => {
                if let Some((is_global, failure)) = parse_failure(value) {
                    push_log(&mut out.logs, failure_log_line(&failure));
                    if is_global {
                        out.fatal_failure = Some(failure);
                    } else {
                        let is_job = failure.stage.as_deref().is_some_and(|stage| {
                            stage.starts_with("farm/") && stage != "farm/isolation"
                        });
                        if is_job {
                            out.failed_jobs += 1;
                        }
                        out.job_failures.push(failure);
                    }
                }
            }
            _ => out.other_events += 1,
        }
    }
    out
}

/// worker 终态收敛结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FarmWorkerFinished {
    pub success: bool,
    pub cancelled: bool,
    pub code: Option<i32>,
    pub stderr: String,
    pub status: FarmWorkerStatus,
    pub failure: Option<FarmFailure>,
}

impl FarmWorkerFinished {
    pub fn ok(&self) -> bool {
        self.success && !self.cancelled && self.failure.is_none()
    }
}

/// 由 worker 进程终态与事件流收敛；退出码 0（空闲超时 / goodbye / 任务用尽）是正常停止。
pub fn finish_worker_events(outcome: StreamOutcome, events: &[Value]) -> FarmWorkerFinished {
    let status = parse_worker_events(events);
    let cancelled = outcome.cancelled;
    let exit_ok = outcome.success && outcome.code.unwrap_or(0) == 0;
    let mut failure = status.fatal_failure.clone();
    if failure.is_none() && !cancelled && !exit_ok {
        failure = Some(fallback_failure(&outcome.stderr, outcome.code));
    }
    FarmWorkerFinished {
        success: exit_ok && !cancelled && failure.is_none(),
        cancelled,
        code: outcome.code,
        stderr: outcome.stderr,
        status,
        failure,
    }
}
