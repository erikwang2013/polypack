//! 构建事件流状态机：把 `polypack build --json` 的 `BuildEvent` 折叠为 UI 状态与终态。
//!
//! 规则真源：`apps/shared/sidecar-protocol.md` §2.2–§2.5。

use std::collections::BTreeMap;

use serde_json::Value;

use crate::error_codes::parse_stderr_diagnostic;

/// 阶段展示状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageStatus {
    Pending,
    Running,
    Done,
    Warning,
    Failed,
    Skipped,
    Cancelled,
}

/// 单个目标在流水线中的阶段（顺序即推进方向，末尾三项为终态）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetPhase {
    Planned,
    Probed,
    Compiled,
    UiBundled,
    Packaged,
    Signed,
    Verified,
    Done,
    Skipped,
    Cancelled,
    Failed,
}

impl TargetPhase {
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            TargetPhase::Done | TargetPhase::Skipped | TargetPhase::Cancelled | TargetPhase::Failed
        )
    }

    /// 阶段对应的 `state.*` 文案键（未知阶段给 `state.running`）。
    pub fn label_key(self) -> &'static str {
        match self {
            TargetPhase::Planned => "build.stage_plan",
            TargetPhase::Probed => "build.stage_probe",
            TargetPhase::Compiled => "build.stage_compile",
            TargetPhase::UiBundled => "build.stage_bundle",
            TargetPhase::Packaged => "build.stage_package",
            TargetPhase::Signed => "build.stage_sign",
            TargetPhase::Verified => "build.stage_verify",
            TargetPhase::Done => "state.succeeded",
            TargetPhase::Skipped => "state.skipped",
            TargetPhase::Cancelled => "state.cancelled",
            TargetPhase::Failed => "state.failed",
        }
    }
}

/// 阶段名（协议固定顺序）与 `build.stage_*` 文案键。
pub const STAGE_ORDER: [&str; 7] = [
    "plan", "probe", "compile", "bundle", "package", "sign", "verify",
];

pub fn stage_label_key(stage: &str) -> &'static str {
    match stage {
        "plan" => "build.stage_plan",
        "probe" => "build.stage_probe",
        "compile" => "build.stage_compile",
        "bundle" => "build.stage_bundle",
        "package" => "build.stage_package",
        "sign" => "build.stage_sign",
        "verify" => "build.stage_verify",
        "budget" => "build.stage_budget",
        _ => "state.running",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginGrant {
    pub plugin: String,
    pub fs_read: Vec<String>,
    pub fs_write: Vec<String>,
    pub net: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WarningItem {
    pub stage: String,
    pub message: String,
    /// 若该告警把某目标标为 skipped，记录目标 id。
    pub skipped_target: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetInfo {
    pub target: String,
    pub format: String,
    pub bytes: u64,
    pub limit: u64,
    pub policy: String,
    pub code: Option<String>,
}

impl BudgetInfo {
    pub fn exceeded(&self) -> bool {
        self.code.is_some() || self.bytes > self.limit
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactItem {
    pub target: String,
    pub format: String,
    pub bytes: u64,
    /// `packaged` 事件携带的产物路径（旧流 / 缺省时为 None）。
    pub path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedItem {
    pub target: String,
    pub profile: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyResult {
    pub checker: String,
    pub ok: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishedItem {
    pub channel: String,
    pub submission: String,
}

/// 失败信息：`stage` / `code` / `hint` 来自事件或 stderr 兜底，`message` 为原始消息。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub stage: String,
    pub code: Option<String>,
    pub hint: Option<String>,
    pub message: String,
}

/// 每目标状态卡片。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetState {
    pub id: String,
    pub phase: TargetPhase,
    pub compile_cached: Option<bool>,
    pub bundle_cached: Option<bool>,
    pub format: Option<String>,
    pub bytes: Option<u64>,
    pub budget: Option<BudgetInfo>,
    pub signed_profile: Option<String>,
    pub verify_results: Vec<VerifyResult>,
    pub skipped_reason: Option<String>,
    pub failure: Option<Failure>,
}

impl TargetState {
    fn new(id: &str) -> Self {
        Self {
            id: id.to_string(),
            phase: TargetPhase::Planned,
            compile_cached: None,
            bundle_cached: None,
            format: None,
            bytes: None,
            budget: None,
            signed_profile: None,
            verify_results: Vec::new(),
            skipped_reason: None,
            failure: None,
        }
    }

    fn has_output(&self) -> bool {
        self.format.is_some() || self.signed_profile.is_some() || !self.verify_results.is_empty()
    }

    fn advance(&mut self, phase: TargetPhase) {
        if !self.phase.is_terminal() && phase > self.phase {
            self.phase = phase;
        }
    }
}

/// 整体终态：`Warning` 表示「带告警的成功」。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskStatus {
    Done,
    Warning,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildOutcome {
    pub status: TaskStatus,
    pub exit_code: Option<i32>,
    pub error: Option<Failure>,
    pub stderr_tail: String,
}

/// 构建 UI 状态（事件折叠结果）。
#[derive(Debug, Clone)]
pub struct BuildUiState {
    pub targets_planned: Vec<String>,
    pub targets_excluded: Vec<String>,
    pub targets: Vec<TargetState>,
    pub probes_found: Vec<String>,
    pub probes_missing: Vec<String>,
    pub cached_hits: usize,
    pub cached_misses: usize,
    pub stages: BTreeMap<String, StageStatus>,
    pub warnings: Vec<WarningItem>,
    pub artifacts: Vec<ArtifactItem>,
    pub budgets: Vec<BudgetInfo>,
    pub failed: Option<Failure>,
    pub signed: Vec<SignedItem>,
    pub verified: Vec<VerifyResult>,
    pub published: Vec<PublishedItem>,
    pub plugins: Vec<PluginGrant>,
    pub logs: Vec<String>,
    pub verify_failures: usize,
    pub outcome: Option<BuildOutcome>,
    compile_branch_done: bool,
}

impl Default for BuildUiState {
    fn default() -> Self {
        let mut stages = BTreeMap::new();
        for stage in STAGE_ORDER {
            stages.insert(stage.to_string(), StageStatus::Pending);
        }
        Self {
            targets_planned: Vec::new(),
            targets_excluded: Vec::new(),
            targets: Vec::new(),
            probes_found: Vec::new(),
            probes_missing: Vec::new(),
            cached_hits: 0,
            cached_misses: 0,
            stages,
            warnings: Vec::new(),
            artifacts: Vec::new(),
            budgets: Vec::new(),
            failed: None,
            signed: Vec::new(),
            verified: Vec::new(),
            published: Vec::new(),
            plugins: Vec::new(),
            logs: Vec::new(),
            verify_failures: 0,
            outcome: None,
            compile_branch_done: false,
        }
    }
}

fn synthesize_failure(stage: &str, exit_code: Option<i32>, stderr: &str) -> Failure {
    let (code, message) = match parse_stderr_diagnostic(stderr) {
        Some(diag) => (Some(diag.code), diag.message),
        None => {
            let tail = stderr
                .lines()
                .rev()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .unwrap_or("")
                .to_string();
            let message = if tail.is_empty() {
                match exit_code {
                    Some(code) => format!("进程异常退出（退出码 {code}）"),
                    None => "进程被信号终止".to_string(),
                }
            } else {
                tail
            };
            (None, message)
        }
    };
    Failure {
        stage: stage.to_string(),
        code,
        hint: None,
        message,
    }
}

fn skip_target_for_message<'a>(message: &str, planned: &'a [String]) -> Option<&'a str> {
    for id in planned {
        let prefixes = [
            format!("目标 {id} 未打包："),
            format!("目标 {id} 未签名："),
            format!("目标 {id} 未校验："),
            format!("目标 {id} 的这些校验器未接入："),
        ];
        if prefixes.iter().any(|prefix| message.starts_with(prefix)) {
            return Some(id.as_str());
        }
    }
    None
}

fn str_field(event: &Value, key: &str) -> Option<String> {
    event
        .get(key)
        .and_then(Value::as_str)
        .map(|text| text.to_string())
        .filter(|text| !text.is_empty())
}

fn str_vec(event: &Value, key: &str) -> Vec<String> {
    event
        .get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

mod apply;
