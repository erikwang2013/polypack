//! 用 `apps/shared/fixtures/*.jsonl` 校验构建状态机终态（sidecar-protocol.md §7）。

use polypack_gui_gtk::build_state::{
    BuildUiState, StageStatus, TargetPhase, TaskStatus, stage_label_key,
};

fn fold(jsonl: &str) -> BuildUiState {
    let mut state = BuildUiState::new();
    for line in jsonl.lines() {
        state.apply_line(line);
    }
    state
}

fn apply(state: &mut BuildUiState, jsonl: &str) {
    for line in jsonl.lines() {
        state.apply_line(line);
    }
}

#[test]
fn success_fixture_is_clean_done() {
    let mut state = fold(include_str!("../../shared/fixtures/success.jsonl"));
    let outcome = state.finish(true, Some(0), "", false);
    assert_eq!(outcome.status, TaskStatus::Done);
    assert!(outcome.error.is_none());
    assert_eq!(state.targets_planned, vec!["linux".to_string()]);
    assert!(state.targets_excluded.is_empty());
    assert_eq!(state.probes_found, vec!["rust".to_string()]);
    assert_eq!(state.probes_missing.len(), 7);
    assert_eq!((state.cached_hits, state.cached_misses), (0, 2));
    assert_eq!(state.warnings.len(), 0);
    assert_eq!(state.artifacts.len(), 1);
    assert_eq!(state.artifacts[0].target, "linux");
    assert_eq!(state.artifacts[0].format, "appimage");
    assert_eq!(state.artifacts[0].bytes, 18_432_000);
    assert_eq!(state.verified.len(), 2);
    assert!(state.verified.iter().all(|result| result.ok));
    assert_eq!(state.plugins.len(), 1);
    assert_eq!(state.plugins[0].plugin, "acme.audit");
    assert_eq!(state.plugins[0].fs_read, vec!["assets".to_string()]);
    // 唯一目标：linux 全阶段通过，签名为阶段级跳过。
    let linux = &state.targets[0];
    assert_eq!(linux.id, "linux");
    assert_eq!(linux.phase, TargetPhase::Done);
    assert_eq!(linux.compile_cached, Some(false));
    assert_eq!(linux.bundle_cached, Some(false));
    assert_eq!(linux.format.as_deref(), Some("appimage"));
    assert_eq!(linux.verify_results.len(), 2);
    assert!(linux.budget.as_ref().is_some_and(|b| !b.exceeded()));
    assert_eq!(state.stages["plan"], StageStatus::Done);
    assert_eq!(state.stages["probe"], StageStatus::Done);
    assert_eq!(state.stages["compile"], StageStatus::Done);
    assert_eq!(state.stages["bundle"], StageStatus::Done);
    assert_eq!(state.stages["package"], StageStatus::Done);
    assert_eq!(state.stages["sign"], StageStatus::Skipped);
    assert_eq!(state.stages["verify"], StageStatus::Done);
    assert_eq!(stage_label_key("bundle"), "build.stage_bundle");
    assert!(state.logs.len() >= 11);
}

#[test]
fn cached_fixture_counts_hits_and_marks_chips() {
    let mut state = fold(include_str!("../../shared/fixtures/cached.jsonl"));
    let outcome = state.finish(true, Some(0), "", false);
    assert_eq!(outcome.status, TaskStatus::Done);
    assert_eq!((state.cached_hits, state.cached_misses), (2, 0));
    let linux = &state.targets[0];
    assert_eq!(linux.phase, TargetPhase::Done);
    assert_eq!(linux.compile_cached, Some(true));
    assert_eq!(linux.bundle_cached, Some(true));
    assert_eq!(linux.verify_results.len(), 2);
}

#[test]
fn warning_fixture_is_done_with_warnings_and_budget_exceeded() {
    let mut state = fold(include_str!("../../shared/fixtures/warning.jsonl"));
    let outcome = state.finish(true, Some(0), "", false);
    assert_eq!(outcome.status, TaskStatus::Warning);
    assert!(outcome.error.is_none());
    assert_eq!(state.warnings.len(), 6);
    assert_eq!(state.targets_excluded.len(), 1);
    assert!(state.targets_excluded[0].starts_with("macos"));
    assert_eq!(state.artifacts.len(), 1);
    let linux = &state.targets[0];
    // 目标 linux 有 packaged 产物，「目标 linux 未签名」告警不得把它判为 skipped。
    assert_eq!(linux.phase, TargetPhase::Done);
    assert!(linux.skipped_reason.is_none());
    let budget = linux.budget.as_ref().expect("预算记录");
    assert!(budget.exceeded());
    assert_eq!(budget.policy, "warn");
    assert_eq!(budget.code.as_deref(), Some("polypack::E_BUDGET_0001"));
    assert_eq!(state.budgets.len(), 1);
    assert_eq!(state.stages["compile"], StageStatus::Warning);
    assert_eq!(state.stages["bundle"], StageStatus::Warning);
    assert_eq!(state.stages["package"], StageStatus::Warning);
    assert_eq!(state.stages["sign"], StageStatus::Warning);
    assert_eq!(state.stages["verify"], StageStatus::Warning);
    assert_eq!(state.verified.len(), 2);
    let warning_stages: Vec<&str> = state.warnings.iter().map(|w| w.stage.as_str()).collect();
    assert_eq!(
        warning_stages,
        vec!["compile", "bundle", "package", "sign", "verify", "verify"]
    );
    assert!(state.warnings.iter().all(|w| w.skipped_target.is_none()));
}

#[test]
fn skip_fixture_marks_android_skipped_and_keeps_linux_done() {
    let mut state = fold(include_str!("../../shared/fixtures/skip.jsonl"));
    let outcome = state.finish(true, Some(0), "", false);
    assert_eq!(outcome.status, TaskStatus::Warning);
    assert_eq!(state.warnings.len(), 1);
    assert_eq!(state.artifacts.len(), 1);
    assert_eq!(state.artifacts[0].target, "linux");
    assert_eq!(state.verified.len(), 2);
    let linux = &state.targets[0];
    let android = &state.targets[1];
    assert_eq!(linux.id, "linux");
    assert_eq!(linux.phase, TargetPhase::Done);
    assert_eq!(linux.format.as_deref(), Some("appimage"));
    assert_eq!(android.id, "android");
    assert_eq!(android.phase, TargetPhase::Skipped);
    assert!(android.format.is_none());
    assert!(
        android
            .skipped_reason
            .as_deref()
            .is_some_and(|reason| reason.starts_with("目标 android 未打包："))
    );
    assert_eq!(state.warnings[0].skipped_target.as_deref(), Some("android"));
    assert_eq!(state.stages["package"], StageStatus::Warning);
    assert_eq!(state.stages["verify"], StageStatus::Done);
    assert_eq!(state.stages["sign"], StageStatus::Skipped);
}

#[test]
fn failed_fixture_uses_event_diagnostic() {
    let mut state = fold(include_str!("../../shared/fixtures/failed.jsonl"));
    let outcome = state.finish(false, Some(1), "", false);
    assert_eq!(outcome.status, TaskStatus::Failed);
    let error = outcome.error.expect("失败信息");
    assert_eq!(error.stage, "compile");
    assert_eq!(error.code.as_deref(), Some("polypack::E_COMPILE_0001"));
    assert!(
        error
            .hint
            .as_deref()
            .is_some_and(|hint| hint.contains("修复编译错误"))
    );
    assert!(!error.message.is_empty());
    assert_eq!(
        state.failed.as_ref().map(|f| f.code.as_deref()),
        Some(Some("polypack::E_COMPILE_0001"))
    );
    assert_eq!(state.stages["compile"], StageStatus::Failed);
    assert_eq!(state.targets[0].phase, TargetPhase::Failed);
    assert_eq!(
        state.targets[0]
            .failure
            .as_ref()
            .and_then(|f| f.code.as_deref()),
        Some("polypack::E_COMPILE_0001")
    );
    assert_eq!((state.cached_hits, state.cached_misses), (0, 1));
}

#[test]
fn failed_event_message_prefers_matching_stderr_diagnostic() {
    let mut state = fold(include_str!("../../shared/fixtures/failed.jsonl"));
    let stderr = "noise\n[polypack::E_COMPILE_0001] 核心 crate 编译失败（修复提示：修复编译错误（缺 linker / SDK 时先装齐）后重试；stderr 尾部: error[E0425]: cannot find value `missing` in this scope）\n";
    let outcome = state.finish(false, Some(1), stderr, false);
    assert_eq!(outcome.status, TaskStatus::Failed);
    assert_eq!(
        outcome.error.unwrap().message,
        "核心 crate 编译失败（修复提示：修复编译错误（缺 linker / SDK 时先装齐）后重试；stderr 尾部: error[E0425]: cannot find value `missing` in this scope）"
    );
    assert_eq!(outcome.stderr_tail.lines().count(), 2);
}

#[test]
fn cancelled_fixture_is_cancelled_only_when_client_cancelled() {
    let mut state = fold(include_str!("../../shared/fixtures/cancelled.jsonl"));
    assert!(state.outcome.is_none());
    let outcome = state.finish(false, None, "", true);
    assert_eq!(outcome.status, TaskStatus::Cancelled);
    assert!(outcome.error.is_none());
    assert_eq!(state.targets[0].phase, TargetPhase::Cancelled);
    assert_eq!(state.stages["compile"], StageStatus::Cancelled);
    assert_eq!(state.stages["package"], StageStatus::Cancelled);
    assert_eq!(state.stages["plan"], StageStatus::Done);

    // 同一截断流若不是客户端取消（非零退出）→ 走 §2.2 规则 5 判 failed。
    let mut truncated = fold(include_str!("../../shared/fixtures/cancelled.jsonl"));
    let outcome = truncated.finish(false, Some(1), "error: build aborted\n", false);
    assert_eq!(outcome.status, TaskStatus::Failed);
    let error = outcome.error.unwrap();
    assert_eq!(error.stage, "compile");
    assert!(error.code.is_none());
    assert_eq!(error.message, "error: build aborted");
    assert_eq!(truncated.targets[0].phase, TargetPhase::Failed);
}

#[test]
fn nonzero_exit_without_failed_parses_stderr_code() {
    let mut state = fold(include_str!("../../shared/fixtures/cancelled.jsonl"));
    let stderr = "junk\n[polypack::E_BUNDLE_0007] UI 打包失败\n";
    let outcome = state.finish(false, Some(1), stderr, false);
    assert_eq!(outcome.status, TaskStatus::Failed);
    let error = outcome.error.unwrap();
    assert_eq!(error.code.as_deref(), Some("polypack::E_BUNDLE_0007"));
    assert_eq!(error.message, "UI 打包失败");
    assert_eq!(error.stage, "compile");
}

#[test]
fn exit_zero_with_skipped_target_only_is_warning_even_without_warnings_list() {
    // 手动构造：警告列表为空但预算超限 / 校验失败时仍按带告警成功处理。
    let mut state = BuildUiState::new();
    apply(
        &mut state,
        r#"{"event":"planned","targets":["linux"],"excluded":[]}
{"event":"probed","found":["rust"],"missing":[]}
{"event":"packaged","format":"appimage","bytes":10}
{"event":"budgeted","target":"linux","format":"appimage","bytes":10,"limit":5,"policy":"warn","code":"polypack::E_BUDGET_0001"}
{"event":"verified","checker":"appimage-structure","ok":false}
"#,
    );
    let outcome = state.finish(true, Some(0), "", false);
    assert_eq!(outcome.status, TaskStatus::Warning);
    assert_eq!(state.verify_failures, 1);
    assert_eq!(state.stages["verify"], StageStatus::Warning);
    let linux = &state.targets[0];
    assert_eq!(linux.phase, TargetPhase::Done);
    assert_eq!(linux.verify_results.len(), 1);
    assert!(!linux.verify_results[0].ok);
}

#[test]
fn unknown_events_and_bad_lines_are_ignored_safely() {
    let mut state = BuildUiState::new();
    assert!(!state.apply_line("not json"));
    assert!(state.apply_line(r#"{"event":"future_thing","x":1}"#));
    apply(
        &mut state,
        r#"{"event":"planned","targets":["linux"],"excluded":[]}
{"event":"compiled","crate_name":"c","triple":"t"}
{"event":"ui_bundled","adapter":"react-dom"}
{"event":"signed","profile":"release"}
{"event":"published","channel":"stable","submission":"sub-1"}
"#,
    );
    assert_eq!(state.signed.len(), 1);
    assert_eq!(state.signed[0].profile, "release");
    assert_eq!(state.published.len(), 1);
    assert_eq!(state.targets[0].phase, TargetPhase::Signed);
    let outcome = state.finish(true, Some(0), "", false);
    assert_eq!(outcome.status, TaskStatus::Done);
    assert_eq!(state.targets[0].phase, TargetPhase::Done);
    assert!(state.warnings.is_empty());
}
