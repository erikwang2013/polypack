//! 事件折叠与终态收敛（`apply` / `finish`），由 `BuildUiState` 在 `mod.rs` 中定义。

use serde_json::Value;

use super::*;

impl BuildUiState {
    pub fn new() -> Self {
        Self::default()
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

    /// 折叠单条事件；未知 `event` 只记日志。
    pub fn apply(&mut self, event: &Value) {
        let event_name = str_field(event, "event").unwrap_or_default();
        self.logs
            .push(serde_json::to_string(event).unwrap_or_else(|_| format!("<{}>", event_name)));
        match event_name.as_str() {
            "plugin_granted" => self.on_plugin_granted(event),
            "planned" => self.on_planned(event),
            "probed" => self.on_probed(event),
            "cached" => self.on_cached(event),
            "compiled" => self.on_compiled(),
            "ui_bundled" => self.on_ui_bundled(),
            "packaged" => self.on_packaged(event),
            "budgeted" => self.on_budgeted(event),
            "signed" => self.on_signed(event),
            "verified" => self.on_verified(event),
            "published" => self.on_published(event),
            "failed" => self.on_failed(event),
            "warning" => self.on_warning(event),
            "skipped" => self.on_skipped(event),
            _ => {}
        }
    }

    fn active_indices(&self) -> Vec<usize> {
        self.targets
            .iter()
            .enumerate()
            .filter(|(_, target)| !target.phase.is_terminal())
            .map(|(index, _)| index)
            .collect()
    }

    fn advance_active(&mut self, phase: TargetPhase) {
        for index in self.active_indices() {
            self.targets[index].advance(phase);
        }
    }

    fn set_stage(&mut self, stage: &str, status: StageStatus) {
        let entry = self
            .stages
            .entry(stage.to_string())
            .or_insert(StageStatus::Pending);
        if !matches!(*entry, StageStatus::Failed | StageStatus::Warning) {
            *entry = status;
        }
    }

    fn mark_warning_stage(&mut self, stage: &str) {
        let entry = self
            .stages
            .entry(stage.to_string())
            .or_insert(StageStatus::Pending);
        if *entry != StageStatus::Failed {
            *entry = StageStatus::Warning;
        }
    }

    fn on_plugin_granted(&mut self, event: &Value) {
        self.plugins.push(PluginGrant {
            plugin: str_field(event, "plugin").unwrap_or_default(),
            fs_read: str_vec(event, "fs_read"),
            fs_write: str_vec(event, "fs_write"),
            net: str_vec(event, "net"),
        });
    }

    fn on_planned(&mut self, event: &Value) {
        self.targets_planned = str_vec(event, "targets");
        self.targets_excluded = str_vec(event, "excluded");
        self.targets = self
            .targets_planned
            .iter()
            .map(|id| TargetState::new(id))
            .collect();
        self.set_stage("plan", StageStatus::Done);
    }

    fn on_probed(&mut self, event: &Value) {
        self.probes_found = str_vec(event, "found");
        self.probes_missing = str_vec(event, "missing");
        self.set_stage("probe", StageStatus::Done);
        self.advance_active(TargetPhase::Probed);
    }

    fn on_cached(&mut self, event: &Value) {
        let hit = event.get("hit").and_then(Value::as_bool).unwrap_or(false);
        if hit {
            self.cached_hits += 1;
        } else {
            self.cached_misses += 1;
        }
        // 显式 branch 优先；bridge 在 UI 无独立支线标记，沿用旧推断。
        let bundle_branch = match str_field(event, "branch").as_deref() {
            Some("compile") => false,
            Some("bundle") => true,
            _ => self.compile_branch_done,
        };
        let stage = if bundle_branch { "bundle" } else { "compile" };
        if matches!(self.stages.get(stage), Some(StageStatus::Pending)) {
            self.set_stage(stage, StageStatus::Running);
        }
        let indices: Vec<usize> = match str_field(event, "target") {
            Some(id) => self
                .targets
                .iter()
                .position(|target| target.id == id)
                .into_iter()
                .collect(),
            None => self.active_indices(),
        };
        for index in indices {
            let target = &mut self.targets[index];
            if bundle_branch {
                target.bundle_cached = Some(hit);
            } else {
                target.compile_cached = Some(hit);
            }
        }
    }

    fn on_compiled(&mut self) {
        self.compile_branch_done = true;
        self.set_stage("compile", StageStatus::Done);
        self.advance_active(TargetPhase::Compiled);
    }

    fn on_ui_bundled(&mut self) {
        self.set_stage("bundle", StageStatus::Done);
        self.advance_active(TargetPhase::UiBundled);
    }

    fn on_packaged(&mut self, event: &Value) {
        let format = str_field(event, "format").unwrap_or_default();
        let bytes = event.get("bytes").and_then(Value::as_u64).unwrap_or(0);
        let path = str_field(event, "path");
        let explicit = str_field(event, "target")
            .and_then(|id| self.targets.iter().position(|target| target.id == id));
        let active = self.active_indices();
        let index = explicit.or_else(|| {
            active
                .iter()
                .copied()
                .find(|&i| self.targets[i].format.is_none())
                .or_else(|| {
                    // 无目标字段：落到第一个尚未打包的目标；若已被标 skipped 则恢复（如先收到误报式告警）。
                    self.targets
                        .iter()
                        .position(|target| target.format.is_none())
                })
        });
        let target_id = match index {
            Some(i) => {
                let target = &mut self.targets[i];
                if target.phase == TargetPhase::Skipped {
                    target.skipped_reason = None;
                    target.phase = TargetPhase::Packaged;
                } else {
                    target.advance(TargetPhase::Packaged);
                }
                target.format = Some(format.clone());
                target.bytes = Some(bytes);
                target.id.clone()
            }
            None => String::new(),
        };
        self.artifacts.push(ArtifactItem {
            target: target_id,
            format,
            bytes,
            path,
        });
        if matches!(self.stages.get("package"), Some(StageStatus::Pending)) {
            self.set_stage("package", StageStatus::Running);
        }
        let all_packaged = !self.targets.is_empty()
            && self
                .targets
                .iter()
                .filter(|target| {
                    !matches!(
                        target.phase,
                        TargetPhase::Skipped | TargetPhase::Failed | TargetPhase::Cancelled
                    )
                })
                .all(|target| target.format.is_some());
        if all_packaged {
            self.set_stage("package", StageStatus::Done);
        }
    }

    fn on_budgeted(&mut self, event: &Value) {
        let info = BudgetInfo {
            target: str_field(event, "target").unwrap_or_default(),
            format: str_field(event, "format").unwrap_or_default(),
            bytes: event.get("bytes").and_then(Value::as_u64).unwrap_or(0),
            limit: event.get("limit").and_then(Value::as_u64).unwrap_or(0),
            policy: str_field(event, "policy").unwrap_or_default(),
            code: str_field(event, "code"),
        };
        let exceeded = info.exceeded();
        if let Some(target) = self.targets.iter_mut().find(|t| t.id == info.target) {
            target.budget = Some(info.clone());
        }
        self.budgets.push(info);
        if exceeded {
            self.mark_warning_stage("package");
        }
    }

    fn on_signed(&mut self, event: &Value) {
        let profile = str_field(event, "profile").unwrap_or_default();
        let explicit = str_field(event, "target")
            .and_then(|id| self.targets.iter().position(|target| target.id == id));
        let index = explicit.or_else(|| {
            self.active_indices()
                .into_iter()
                .find(|&i| self.targets[i].signed_profile.is_none())
        });
        let target_id = match index {
            Some(i) => {
                let target = &mut self.targets[i];
                target.signed_profile = Some(profile.clone());
                if !target.phase.is_terminal() {
                    target.advance(TargetPhase::Signed);
                }
                target.id.clone()
            }
            None => String::new(),
        };
        self.signed.push(SignedItem {
            target: target_id,
            profile,
        });
        self.set_stage("sign", StageStatus::Done);
    }

    fn on_verified(&mut self, event: &Value) {
        let result = VerifyResult {
            checker: str_field(event, "checker").unwrap_or_default(),
            ok: event.get("ok").and_then(Value::as_bool).unwrap_or(false),
        };
        self.verified.push(result.clone());
        let explicit = str_field(event, "target")
            .and_then(|id| self.targets.iter().position(|target| target.id == id));
        let indices = match explicit {
            Some(index) => vec![index],
            None => self.active_indices(),
        };
        for index in indices {
            let target = &mut self.targets[index];
            target.verify_results.push(result.clone());
            if result.ok && !target.phase.is_terminal() {
                target.advance(TargetPhase::Verified);
            }
        }
        if result.ok {
            self.set_stage("verify", StageStatus::Done);
        } else {
            self.verify_failures += 1;
            self.mark_warning_stage("verify");
        }
    }

    fn on_published(&mut self, event: &Value) {
        self.published.push(PublishedItem {
            channel: str_field(event, "channel").unwrap_or_default(),
            submission: str_field(event, "submission").unwrap_or_default(),
        });
    }

    fn on_failed(&mut self, event: &Value) {
        let failure = Failure {
            stage: str_field(event, "stage").unwrap_or_default(),
            code: str_field(event, "code"),
            hint: str_field(event, "hint"),
            message: str_field(event, "message").unwrap_or_default(),
        };
        self.failed = Some(failure.clone());
        if !failure.stage.is_empty() {
            self.stages
                .insert(failure.stage.clone(), StageStatus::Failed);
        }
        let explicit = str_field(event, "target")
            .and_then(|id| self.targets.iter().position(|target| target.id == id));
        let indices = match explicit {
            Some(index) => vec![index],
            None => self.active_indices(),
        };
        for index in indices {
            let target = &mut self.targets[index];
            target.phase = TargetPhase::Failed;
            target.failure = Some(failure.clone());
        }
    }

    fn on_warning(&mut self, event: &Value) {
        let stage = str_field(event, "stage").unwrap_or_default();
        let message = str_field(event, "message").unwrap_or_default();
        let candidate =
            skip_target_for_message(&message, &self.targets_planned).map(str::to_string);
        let mut skipped_target = None;
        if let Some(id) = candidate
            && let Some(target) = self.targets.iter_mut().find(|t| t.id == id)
        {
            // 已产出 packaged/signed/verified 的目标不被「未签名/未校验」说明误标 skipped。
            if !target.phase.is_terminal() && !target.has_output() {
                target.skipped_reason = Some(message.clone());
                target.phase = TargetPhase::Skipped;
                skipped_target = Some(id);
            }
        }
        self.warnings.push(WarningItem {
            stage: stage.clone(),
            message,
            skipped_target,
        });
        self.mark_warning_stage(&stage);
    }

    fn on_skipped(&mut self, event: &Value) {
        let stage = str_field(event, "stage").unwrap_or_default();
        let target_id = str_field(event, "target").unwrap_or_default();
        let reason = str_field(event, "reason").unwrap_or_default();
        if let Some(target) = self
            .targets
            .iter_mut()
            .find(|target| target.id == target_id)
        {
            // 旧告警路径可能已标 skipped 并保留中文前缀原因；不覆盖已有终态与已产出目标。
            if !target.phase.is_terminal() && !target.has_output() {
                target.skipped_reason = Some(reason);
                target.phase = TargetPhase::Skipped;
            }
        }
        if !stage.is_empty() {
            self.mark_warning_stage(&stage);
        }
    }

    /// 事件流结束：按退出码 / 取消 / stderr 兜底收敛终态（§2.2）。
    pub fn finish(
        &mut self,
        exit_ok: bool,
        exit_code: Option<i32>,
        stderr: &str,
        cancelled: bool,
    ) -> BuildOutcome {
        let stderr_tail = stderr.trim().to_string();
        let outcome = if cancelled {
            for index in self.active_indices() {
                if self.targets[index].phase < TargetPhase::Done {
                    self.targets[index].phase = TargetPhase::Cancelled;
                }
            }
            for status in self.stages.values_mut() {
                if matches!(status, StageStatus::Running | StageStatus::Pending) {
                    *status = StageStatus::Cancelled;
                }
            }
            BuildOutcome {
                status: TaskStatus::Cancelled,
                exit_code,
                error: None,
                stderr_tail,
            }
        } else if let Some(mut failure) = self.failed.clone() {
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
            self.failed = Some(failure.clone());
            if !failure.stage.is_empty() {
                self.stages
                    .insert(failure.stage.clone(), StageStatus::Failed);
            }
            for index in self.active_indices() {
                let target = &mut self.targets[index];
                target.phase = TargetPhase::Failed;
                target.failure = Some(failure.clone());
            }
            BuildOutcome {
                status: TaskStatus::Failed,
                exit_code,
                error: Some(failure),
                stderr_tail,
            }
        } else if exit_ok {
            for stage in STAGE_ORDER {
                if let Some(status) = self.stages.get_mut(stage) {
                    match status {
                        StageStatus::Pending => *status = StageStatus::Skipped,
                        StageStatus::Running => *status = StageStatus::Done,
                        _ => {}
                    }
                }
            }
            for index in self.active_indices() {
                self.targets[index].advance(TargetPhase::Done);
            }
            let has_warnings = !self.warnings.is_empty()
                || self.targets.iter().any(|t| t.phase == TargetPhase::Skipped)
                || self.budgets.iter().any(BudgetInfo::exceeded)
                || self.verify_failures > 0;
            BuildOutcome {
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
            let stage = self
                .stages
                .iter()
                .rev()
                .find(|(_, status)| **status == StageStatus::Running)
                .map(|(name, _)| name.clone())
                .unwrap_or_else(|| "unknown".to_string());
            let failure = synthesize_failure(&stage, exit_code, &stderr_tail);
            self.failed = Some(failure.clone());
            if !failure.stage.is_empty() && failure.stage != "unknown" {
                self.stages
                    .insert(failure.stage.clone(), StageStatus::Failed);
            }
            for index in self.active_indices() {
                let target = &mut self.targets[index];
                target.phase = TargetPhase::Failed;
                target.failure = Some(failure.clone());
            }
            BuildOutcome {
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
