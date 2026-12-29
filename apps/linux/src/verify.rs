//! `polypack verify` 服务层：参数构造、事件流折叠、终态收敛与 SBOM 目录定位。

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::build_state::{Failure, TaskStatus};
use crate::error_codes::parse_stderr_diagnostic;

/// SBOM 相对工程根的输出目录（`<root>/.polypack/sbom/<target>/`）。
pub const SBOM_DIR: &str = ".polypack/sbom";

/// 校验作用域：单应用 / 工作区全部成员 / 指定成员。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyScope {
    Single,
    Workspace,
    Member(String),
}

/// 校验页开关。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VerifyOptions {
    pub reproducible: bool,
    pub allow_skipped: bool,
    pub sbom: bool,
}

/// 工作区成员声明路径（如 `apps/demo`）→ 成员 id（目录名）。
pub fn member_id(member: &str) -> String {
    let trimmed = member.trim().trim_end_matches('/');
    Path::new(trimmed)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| trimmed.to_string())
}

/// 构造 `polypack verify` 参数（不含自动追加的 `--json`）。
pub fn build_args(
    config: &Path,
    scope: &VerifyScope,
    targets: &[String],
    options: &VerifyOptions,
) -> Vec<String> {
    let mut args = vec![
        "verify".to_string(),
        "--config".to_string(),
        config.display().to_string(),
    ];
    match scope {
        VerifyScope::Single => {
            for id in targets {
                args.push("--target".to_string());
                args.push(id.clone());
            }
        }
        VerifyScope::Workspace => args.push("--workspace".to_string()),
        VerifyScope::Member(id) => {
            args.push("--app".to_string());
            args.push(id.clone());
        }
    }
    if options.reproducible {
        args.push("--reproducible".to_string());
    }
    if options.allow_skipped {
        args.push("--allow-skipped".to_string());
    }
    if options.sbom {
        args.push("--sbom".to_string());
    }
    args
}

/// 单个校验器结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckResult {
    pub checker: String,
    pub ok: bool,
}

impl CheckResult {
    pub fn is_sbom(&self) -> bool {
        self.checker.starts_with("sbom-")
    }
}

/// 可复现比对结果（`verify-reproducible` 事件）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReproResult {
    pub target: String,
    pub format: String,
    pub kind: String,
    pub digest: Option<String>,
    pub files: Vec<String>,
    pub mismatches: Vec<String>,
    pub matched: bool,
}

/// 单目标结论。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyVerdict {
    Passed,
    Failed,
    Skipped,
    Pending,
}

/// 每目标校验状态卡片数据。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetVerifyState {
    pub id: String,
    pub checks: Vec<CheckResult>,
    pub skipped_reasons: Vec<String>,
    pub repro: Vec<ReproResult>,
    pub failure: Option<Failure>,
}

impl TargetVerifyState {
    fn new(id: &str) -> Self {
        Self {
            id: id.to_string(),
            checks: Vec::new(),
            skipped_reasons: Vec::new(),
            repro: Vec::new(),
            failure: None,
        }
    }

    pub fn verdict(&self) -> VerifyVerdict {
        let failed = self.failure.is_some()
            || self.checks.iter().any(|check| !check.ok)
            || self.repro.iter().any(|repro| !repro.matched);
        if failed {
            VerifyVerdict::Failed
        } else if !self.checks.is_empty() {
            VerifyVerdict::Passed
        } else if !self.skipped_reasons.is_empty() {
            VerifyVerdict::Skipped
        } else {
            VerifyVerdict::Pending
        }
    }

    /// 该目标是否已生成 SBOM（存在 `sbom-*` 校验器结果）。
    pub fn has_sbom(&self) -> bool {
        self.checks.iter().any(CheckResult::is_sbom)
    }
}

/// 运行终态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyOutcome {
    pub status: TaskStatus,
    pub exit_code: Option<i32>,
    pub error: Option<Failure>,
    pub stderr_tail: String,
}

/// 校验页状态（事件折叠结果）。
#[derive(Debug, Clone)]
pub struct VerifyUiState {
    pub targets: Vec<TargetVerifyState>,
    pub warnings: Vec<String>,
    pub sbom_notes: Vec<String>,
    pub failure: Option<Failure>,
    pub logs: Vec<String>,
    pub outcome: Option<VerifyOutcome>,
}

impl Default for VerifyUiState {
    fn default() -> Self {
        Self::new()
    }
}

fn str_field(event: &Value, key: &str) -> Option<String> {
    event
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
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

fn synthesize_failure(exit_code: Option<i32>, stderr: &str) -> Failure {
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
        stage: "verify".to_string(),
        code,
        hint: None,
        message,
    }
}

impl VerifyUiState {
    pub fn new() -> Self {
        Self {
            targets: Vec::new(),
            warnings: Vec::new(),
            sbom_notes: Vec::new(),
            failure: None,
            logs: Vec::new(),
            outcome: None,
        }
    }

    /// 解析一行 JSONL 并折叠（非 JSON 行忽略）。
    pub fn apply_line(&mut self, line: &str) -> bool {
        match serde_json::from_str::<Value>(line.trim()) {
            Ok(value) => {
                self.apply(&value);
                true
            }
            Err(_) => false,
        }
    }

    fn ensure_target(&mut self, id: &str) -> &mut TargetVerifyState {
        if let Some(index) = self.targets.iter().position(|target| target.id == id) {
            return &mut self.targets[index];
        }
        self.targets.push(TargetVerifyState::new(id));
        self.targets.last_mut().expect("刚插入目标")
    }

    fn target_id_for(&self, event: &Value) -> String {
        match str_field(event, "target") {
            Some(id) => id,
            None if self.targets.len() == 1 => self.targets[0].id.clone(),
            None => String::new(),
        }
    }

    /// 折叠单条事件；未知 `event` 只记日志。
    pub fn apply(&mut self, event: &Value) {
        let event_name = str_field(event, "event").unwrap_or_default();
        self.logs
            .push(serde_json::to_string(event).unwrap_or_else(|_| format!("<{event_name}>")));
        match event_name.as_str() {
            "verified" => self.on_verified(event),
            "skipped" => self.on_skipped(event),
            "warning" => self.on_warning(event),
            "verify-reproducible" => self.on_reproducible(event),
            "failed" => self.on_failed(event),
            _ => {}
        }
    }

    fn on_verified(&mut self, event: &Value) {
        let target = self.target_id_for(event);
        let checker = str_field(event, "checker").unwrap_or_default();
        let ok = event.get("ok").and_then(Value::as_bool).unwrap_or(false);
        self.ensure_target(&target)
            .checks
            .push(CheckResult { checker, ok });
    }

    fn on_skipped(&mut self, event: &Value) {
        if let Some(stage) = str_field(event, "stage")
            && stage != "verify"
        {
            return;
        }
        let target = self.target_id_for(event);
        let reason = str_field(event, "reason").unwrap_or_default();
        let state = self.ensure_target(&target);
        if !reason.is_empty() && !state.skipped_reasons.contains(&reason) {
            state.skipped_reasons.push(reason);
        }
    }

    fn on_warning(&mut self, event: &Value) {
        let message = str_field(event, "message").unwrap_or_default();
        if message.is_empty() {
            return;
        }
        if message.contains("SBOM") {
            if !self.sbom_notes.contains(&message) {
                self.sbom_notes.push(message);
            }
        } else if !self.warnings.contains(&message) {
            self.warnings.push(message);
        }
    }

    fn on_reproducible(&mut self, event: &Value) {
        let target = self.target_id_for(event);
        let result = ReproResult {
            target: target.clone(),
            format: str_field(event, "format").unwrap_or_default(),
            kind: str_field(event, "kind").unwrap_or_default(),
            digest: str_field(event, "digest"),
            files: str_vec(event, "files"),
            mismatches: str_vec(event, "mismatches"),
            matched: event.get("match").and_then(Value::as_bool).unwrap_or(false),
        };
        self.ensure_target(&target).repro.push(result);
    }

    fn on_failed(&mut self, event: &Value) {
        let failure = Failure {
            stage: str_field(event, "stage").unwrap_or_else(|| "verify".to_string()),
            code: str_field(event, "code"),
            hint: str_field(event, "hint"),
            message: str_field(event, "message").unwrap_or_default(),
        };
        self.failure = Some(failure.clone());
        if let Some(target) = str_field(event, "target") {
            self.ensure_target(&target).failure = Some(failure);
        }
    }

    /// 事件流结束：按退出码 / 取消 / stderr 兜底收敛终态。
    pub fn finish(
        &mut self,
        exit_ok: bool,
        exit_code: Option<i32>,
        stderr: &str,
        cancelled: bool,
    ) -> VerifyOutcome {
        let stderr_tail = stderr.trim().to_string();
        let outcome = if cancelled {
            VerifyOutcome {
                status: TaskStatus::Cancelled,
                exit_code,
                error: None,
                stderr_tail,
            }
        } else if let Some(mut failure) = self.failure.clone() {
            if let Some(diag) = parse_stderr_diagnostic(stderr) {
                if failure.code.is_none() {
                    failure.code = Some(diag.code);
                }
                if failure.message.is_empty() {
                    failure.message = diag.message;
                }
            }
            if failure.message.is_empty() {
                failure.message = failure.hint.clone().unwrap_or_default();
            }
            self.failure = Some(failure.clone());
            VerifyOutcome {
                status: TaskStatus::Failed,
                exit_code,
                error: Some(failure),
                stderr_tail,
            }
        } else if exit_ok {
            let has_warnings = !self.warnings.is_empty()
                || !self.sbom_notes.is_empty()
                || self.targets.iter().any(|target| {
                    target.verdict() == VerifyVerdict::Skipped
                        || target.verdict() == VerifyVerdict::Failed
                });
            VerifyOutcome {
                status: if has_warnings {
                    TaskStatus::Warning
                } else {
                    TaskStatus::Done
                },
                exit_code,
                error: None,
                stderr_tail,
            }
        } else {
            let failure = synthesize_failure(exit_code, &stderr_tail);
            self.failure = Some(failure.clone());
            VerifyOutcome {
                status: TaskStatus::Failed,
                exit_code,
                error: Some(failure),
                stderr_tail,
            }
        };
        self.outcome = Some(outcome.clone());
        outcome
    }
}

/// `<root>/.polypack/sbom`。
pub fn sbom_root(root: &Path) -> PathBuf {
    root.join(".polypack").join("sbom")
}

/// `<root>/.polypack/sbom/<target>/`。
pub fn sbom_dir(root: &Path, target: &str) -> PathBuf {
    sbom_root(root).join(target)
}

fn common_ancestor(paths: &[PathBuf]) -> Option<PathBuf> {
    let mut prefix: Vec<std::path::Component<'_>> = paths.first()?.components().collect();
    for path in &paths[1..] {
        let components: Vec<_> = path.components().collect();
        let keep = prefix
            .iter()
            .zip(components.iter())
            .take_while(|(a, b)| a == b)
            .count();
        prefix.truncate(keep);
    }
    let mut result = PathBuf::new();
    for component in prefix {
        result.push(component.as_os_str());
    }
    Some(result)
}

/// 打开 SBOM 按钮应指向的目录：单应用为 `.polypack/sbom`，工作区按已生成目录定位。
pub fn sbom_output_dir(
    root: &Path,
    workspace_members: &[String],
    targets: &[String],
) -> Option<PathBuf> {
    if targets.is_empty() {
        return None;
    }
    if workspace_members.is_empty() {
        return Some(sbom_root(root));
    }
    let mut found: Vec<PathBuf> = Vec::new();
    for base in crate::workspace::member_dirs(root, workspace_members) {
        for target in targets {
            let dir = base.join(".polypack").join("sbom").join(target);
            if dir.is_dir() && !found.contains(&dir) {
                found.push(dir);
            }
        }
    }
    match found.len() {
        0 => Some(root.to_path_buf()),
        1 => found.pop(),
        _ => Some(common_ancestor(&found).unwrap_or_else(|| root.to_path_buf())),
    }
}
