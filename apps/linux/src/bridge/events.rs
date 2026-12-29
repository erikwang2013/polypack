//! `polypack bridge` JSON 事件解析与终态收敛：计划/产物报告、告警、失败与 stderr 兜底。

use std::path::Path;

use serde::Deserialize;
use serde_json::Value;

use crate::error_codes::parse_stderr_diagnostic;
use crate::sidecar::StreamOutcome;

/// 失败事件（全局 `failed` 或阶段 `failed`）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BridgeFailure {
    pub code: Option<String>,
    pub message: String,
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct RawFailure {
    command: Option<String>,
    code: Option<String>,
    message: String,
    hint: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct RawWarning {
    message: String,
}

/// `bridge generate --dry-run` 的计划事件。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct BridgePlan {
    pub schema: String,
    pub udl: Vec<String>,
    pub interface: String,
    pub langs: Vec<String>,
}

/// 单个绑定语言的生成产物。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct BridgeOutput {
    pub lang: String,
    pub dir: String,
    pub files: Vec<String>,
}

/// `bridge-generated` 事件。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct BridgeGenerated {
    pub schema: String,
    pub outputs: Vec<BridgeOutput>,
}

/// `bridge-aar` 事件（命中时无 `bytes` / `classes_jar`）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct BridgeAar {
    pub schema: String,
    pub cached: bool,
    pub key: Option<String>,
    pub aar: String,
    pub bytes: Option<u64>,
    pub classes_jar: Option<String>,
    pub abi: Vec<String>,
}

/// `bridge-ohos` 事件。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct BridgeOhos {
    pub schema: String,
    pub sdk: String,
    pub glue: String,
    pub modules: Vec<String>,
    pub abi: Vec<String>,
}

/// wasm-opt 裁剪记录（`bridge-wasm.size.wasm_opt`）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct WasmOptInfo {
    pub applied: bool,
    pub tool: Option<String>,
    pub args: String,
    pub before: u64,
    pub after: u64,
    pub note: Option<String>,
}

/// `bridge-wasm.size` 体积元数据。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct WasmSizeInfo {
    pub wasm_bytes: u64,
    pub wasm_opt: WasmOptInfo,
}

/// `bridge-wasm` 事件（缓存命中时 `functions` / `size` 可能缺省）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct BridgeWasm {
    pub schema: String,
    pub sandbox: String,
    pub cached: bool,
    pub key: Option<String>,
    pub dir: String,
    pub files: Vec<String>,
    pub functions: Option<usize>,
    pub size: Option<WasmSizeInfo>,
}

/// 一次 `polypack bridge` 事件流累积结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BridgeEvents {
    pub plan: Option<BridgePlan>,
    pub generated: Option<BridgeGenerated>,
    pub aar: Option<BridgeAar>,
    pub ohos: Option<BridgeOhos>,
    pub wasm: Option<BridgeWasm>,
    pub warnings: Vec<String>,
    pub failure: Option<BridgeFailure>,
    pub other_events: usize,
}

fn join_artifact(dir: &str, file: &str) -> String {
    let file = file.trim();
    if file.is_empty() {
        return String::new();
    }
    if Path::new(file).is_absolute() {
        return file.to_string();
    }
    format!(
        "{}/{}",
        dir.trim_end_matches('/'),
        file.trim_start_matches('/')
    )
}

impl BridgeEvents {
    /// 提取本次命令返回的所有产物路径（文件优先；无文件清单时退回目录）。
    pub fn artifact_paths(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(generated) = &self.generated {
            for output in &generated.outputs {
                if output.files.is_empty() {
                    out.push(output.dir.clone());
                } else {
                    for file in &output.files {
                        out.push(join_artifact(&output.dir, file));
                    }
                }
            }
        }
        if let Some(aar) = &self.aar {
            out.push(aar.aar.clone());
            if let Some(jar) = &aar.classes_jar {
                out.push(jar.clone());
            }
        }
        if let Some(ohos) = &self.ohos {
            out.push(ohos.glue.clone());
            out.extend(ohos.modules.iter().cloned());
        }
        if let Some(wasm) = &self.wasm {
            if wasm.files.is_empty() {
                out.push(wasm.dir.clone());
            } else {
                for file in &wasm.files {
                    out.push(join_artifact(&wasm.dir, file));
                }
            }
        }
        out.retain(|path| !path.trim().is_empty());
        out
    }
}

fn parse_failure(value: &Value) -> Option<(bool, BridgeFailure)> {
    let raw = serde_json::from_value::<RawFailure>(value.clone()).ok()?;
    let failure = BridgeFailure {
        code: raw.code.filter(|code| !code.trim().is_empty()),
        message: raw.message.trim().to_string(),
        hint: raw.hint.filter(|hint| !hint.trim().is_empty()),
    };
    let is_global = raw.command.is_some();
    Some((is_global, failure))
}

/// 解析 bridge 事件（未知事件只计数）。
pub fn parse_bridge_events(events: &[Value]) -> BridgeEvents {
    let mut out = BridgeEvents::default();
    let mut global_failure: Option<BridgeFailure> = None;
    let mut stage_failure: Option<BridgeFailure> = None;
    for value in events {
        let name = value.get("event").and_then(Value::as_str).unwrap_or("");
        match name {
            "bridge-plan" => match serde_json::from_value(value.clone()) {
                Ok(plan) => out.plan = Some(plan),
                Err(_) => out.other_events += 1,
            },
            "bridge-generated" => match serde_json::from_value(value.clone()) {
                Ok(generated) => out.generated = Some(generated),
                Err(_) => out.other_events += 1,
            },
            "bridge-aar" => match serde_json::from_value(value.clone()) {
                Ok(aar) => out.aar = Some(aar),
                Err(_) => out.other_events += 1,
            },
            "bridge-ohos" => match serde_json::from_value(value.clone()) {
                Ok(ohos) => out.ohos = Some(ohos),
                Err(_) => out.other_events += 1,
            },
            "bridge-wasm" => match serde_json::from_value(value.clone()) {
                Ok(wasm) => out.wasm = Some(wasm),
                Err(_) => out.other_events += 1,
            },
            "warning" => {
                if let Ok(warning) = serde_json::from_value::<RawWarning>(value.clone()) {
                    let message = warning.message.trim();
                    if !message.is_empty() {
                        out.warnings.push(message.to_string());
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

fn fallback_failure(stderr: &str, code: Option<i32>) -> BridgeFailure {
    if let Some(diag) = parse_stderr_diagnostic(stderr) {
        return BridgeFailure {
            code: Some(diag.code),
            message: diag.message,
            hint: None,
        };
    }
    let tail = stderr.trim();
    BridgeFailure {
        code: None,
        message: if tail.is_empty() {
            format!("polypack 退出码 {code:?}")
        } else {
            tail.to_string()
        },
        hint: None,
    }
}

/// 终态收敛结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BridgeFinished {
    pub success: bool,
    pub cancelled: bool,
    pub code: Option<i32>,
    pub stderr: String,
    pub events: BridgeEvents,
    pub failure: Option<BridgeFailure>,
}

impl BridgeFinished {
    pub fn ok(&self) -> bool {
        self.success && !self.cancelled && self.failure.is_none()
    }
}

/// 由进程终态与事件流收敛出最终结果；无 `failed` 事件但非零退出时用 stderr 兜底。
pub fn finish_bridge_events(outcome: StreamOutcome, events: &[Value]) -> BridgeFinished {
    let parsed = parse_bridge_events(events);
    let cancelled = outcome.cancelled;
    let mut failure = parsed.failure.clone();
    let exit_ok = outcome.success && outcome.code.unwrap_or(0) == 0;
    if failure.is_none() && !cancelled && !exit_ok {
        failure = Some(fallback_failure(&outcome.stderr, outcome.code));
    }
    BridgeFinished {
        success: exit_ok && !cancelled && failure.is_none(),
        cancelled,
        code: outcome.code,
        stderr: outcome.stderr,
        events: parsed,
        failure,
    }
}
