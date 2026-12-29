//! 校验页输出渲染：按目标分组的结果卡片、告警/SBOM 摘要与错误卡片。

use std::cell::RefCell;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::build_state::{Failure, TaskStatus};
use crate::ui::diagnostics;
use crate::ui::{Ctx, widgets};
use crate::verify::{TargetVerifyState, VerifyUiState, VerifyVerdict};

#[derive(Clone)]
pub(crate) struct PageWidgets {
    pub(crate) run_btn: gtk::Button,
    pub(crate) sbom_btn: gtk::Button,
    pub(crate) rerun_btn: gtk::Button,
    pub(crate) cancel_btn: gtk::Button,
    pub(crate) open_sbom_btn: gtk::Button,
    pub(crate) empty_label: gtk::Label,
    pub(crate) scope_box: gtk::Box,
    pub(crate) scope_dropdown: gtk::DropDown,
    pub(crate) choose_label: gtk::Label,
    pub(crate) checks_box: gtk::Box,
    pub(crate) target_hint: gtk::Label,
    pub(crate) status_label: gtk::Label,
    pub(crate) meta_label: gtk::Label,
    pub(crate) sbom_dir_label: gtk::Label,
    pub(crate) result_box: gtk::Box,
    pub(crate) log_view: gtk::TextView,
}

fn badge(text: &str, class: &str) -> gtk::Label {
    let label = widgets::label(text);
    label.add_css_class(class);
    label.set_xalign(0.0);
    label
}

fn verdict_badge(ctx: &Ctx, target: &TargetVerifyState, running: bool) -> gtk::Label {
    match target.verdict() {
        VerifyVerdict::Passed => badge(&ctx.tr("verify.pass"), "success"),
        VerifyVerdict::Failed => badge(&ctx.tr("verify.fail"), "error"),
        VerifyVerdict::Skipped => badge(&ctx.tr("state.skipped"), "warning"),
        VerifyVerdict::Pending => {
            let text = if running {
                ctx.tr("state.running")
            } else {
                ctx.tr("state.idle")
            };
            badge(&text, "dim-label")
        }
    }
}

fn check_line(ctx: &Ctx, checker: &str, ok: bool) -> gtk::Box {
    let row = widgets::hbox(6);
    row.append(&widgets::wrap(checker));
    let text = if ok {
        ctx.tr("verify.pass")
    } else {
        ctx.tr("verify.fail")
    };
    row.append(&badge(&text, if ok { "success" } else { "error" }));
    row
}

fn append_target_card(ctx: &Ctx, box_: &gtk::Box, target: &TargetVerifyState, running: bool) {
    let card = widgets::vbox(6);
    card.add_css_class("card");
    card.set_margin_top(4);
    card.set_margin_bottom(4);
    card.set_margin_start(4);
    card.set_margin_end(4);

    let header = widgets::hbox(8);
    let name = widgets::section(&target.id);
    header.append(&name);
    header.append(&verdict_badge(ctx, target, running));
    card.append(&header);

    let normal: Vec<_> = target.checks.iter().filter(|c| !c.is_sbom()).collect();
    for check in normal {
        card.append(&check_line(ctx, &check.checker, check.ok));
    }
    let sbom_checks: Vec<_> = target.checks.iter().filter(|c| c.is_sbom()).collect();
    if !sbom_checks.is_empty() {
        card.append(&widgets::dim(&ctx.t_or(
            "verify.sbom_checks",
            "SBOM 校验器",
            "SBOM checkers",
        )));
        for check in sbom_checks {
            card.append(&check_line(ctx, &check.checker, check.ok));
        }
    }

    for repro in &target.repro {
        let row = widgets::hbox(6);
        let title = ctx.t_or("verify.repro_title", "可复现比对", "Reproducible check");
        row.append(&widgets::wrap(&format!(
            "{title} · {} ({})",
            repro.format, repro.kind
        )));
        if repro.matched {
            row.append(&badge(
                &ctx.t_or("verify.repro_match", "二跑一致", "Match"),
                "success",
            ));
        } else {
            row.append(&badge(
                &ctx.t_or("verify.repro_mismatch", "二跑不一致", "Mismatch"),
                "error",
            ));
        }
        card.append(&row);
        if let Some(digest) = &repro.digest {
            card.append(&widgets::wrap(&format!(
                "{}: {digest}",
                ctx.t_or("verify.digest", "摘要", "Digest")
            )));
        }
        for file in &repro.files {
            card.append(&widgets::dim(&format!(
                "  {}",
                diagnostics::scrub(ctx, file)
            )));
        }
        for problem in &repro.mismatches {
            card.append(&widgets::error_label(&format!(
                "  {}",
                diagnostics::scrub(ctx, problem)
            )));
        }
    }

    for reason in &target.skipped_reasons {
        let reason = diagnostics::scrub(ctx, reason);
        card.append(&widgets::dim(&format!(
            "{}: {reason}",
            ctx.t_or("verify.skipped_reason", "跳过原因", "Skipped")
        )));
    }
    if let Some(failure) = &target.failure {
        let mut text = diagnostics::scrub(ctx, &failure.message);
        if let Some(code) = &failure.code {
            text = format!("{code} — {text}");
        }
        card.append(&widgets::error_label(&text));
    }
    box_.append(&card);
}

fn failure_title(ctx: &Ctx, failure: &Failure) -> String {
    failure
        .code
        .as_deref()
        .and_then(|code| ctx.describe(code))
        .map(|info| info.title)
        .unwrap_or_else(|| ctx.t_or("error.generic", "校验失败", "Verification failed"))
}

fn append_failure_card(ctx: &Ctx, box_: &gtk::Box, failure: &Failure, stderr_tail: &str) {
    let title = failure_title(ctx, failure);
    box_.append(&widgets::title(&title));
    let info = failure.code.as_deref().and_then(|code| ctx.describe(code));
    if let Some(code) = &failure.code {
        box_.append(&widgets::wrap(&format!("{}: {code}", ctx.tr("error.code"))));
    }
    if let Some(info) = &info {
        let action = widgets::action_text(ctx, &info.action);
        if !action.is_empty() && action != info.action {
            box_.append(&widgets::wrap(&format!(
                "{}: {action}",
                ctx.t_or("error.suggested_action", "建议动作", "Suggested action")
            )));
        }
    }
    if failure
        .code
        .as_deref()
        .is_some_and(|code| code.contains("E_VERIFY_0002"))
    {
        box_.append(&widgets::wrap(&ctx.t_or(
            "verify.e0002_guidance",
            "没有可校验产物：先运行一次构建生成暂存产物；或改用「可复现比对」，或勾选「全部跳过仍视为通过」。",
            "Nothing to verify: run a build first, use reproducible check, or allow all-skipped.",
        )));
    }
    let (message, hint, stderr) =
        diagnostics::scrub_parts(ctx, &failure.message, failure.hint.as_deref(), stderr_tail);
    let has_raw = !message.is_empty()
        || hint.as_deref().is_some_and(|hint| !hint.is_empty())
        || !stderr.is_empty();
    if !has_raw {
        return;
    }
    let expander = gtk::Expander::new(Some(&ctx.tr("error.technical_details")));
    expander.set_expanded(false);
    let details = widgets::vbox(6);
    if !message.is_empty() {
        details.append(&widgets::wrap(&message));
    }
    if let Some(hint) = &hint
        && !hint.is_empty()
    {
        details.append(&widgets::wrap(&format!("{}: {hint}", ctx.tr("error.hint"))));
    }
    if !stderr.is_empty() {
        let view = widgets::text_view(true);
        widgets::set_buffer_text(&view, &stderr);
        let scroller = widgets::scrolled_text(&view, 60);
        scroller.set_max_content_height(160);
        details.append(&scroller);
    }
    expander.set_child(Some(&details));
    box_.append(&expander);
}

fn meta_text(ctx: &Ctx, ui: &VerifyUiState) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !ui.targets.is_empty() {
        let passed = ui
            .targets
            .iter()
            .filter(|t| t.verdict() == VerifyVerdict::Passed)
            .count();
        let failed = ui
            .targets
            .iter()
            .filter(|t| t.verdict() == VerifyVerdict::Failed)
            .count();
        let skipped = ui
            .targets
            .iter()
            .filter(|t| t.verdict() == VerifyVerdict::Skipped)
            .count();
        parts.push(format!(
            "{} {} · {} {} · {} {} · {} {}",
            ctx.t_or("verify.meta_targets", "目标", "Targets"),
            ui.targets.len(),
            ctx.tr("verify.pass"),
            passed,
            ctx.tr("verify.fail"),
            failed,
            ctx.tr("state.skipped"),
            skipped,
        ));
    }
    let checks: Vec<_> = ui.targets.iter().flat_map(|t| t.checks.iter()).collect();
    if !checks.is_empty() {
        let ok = checks.iter().filter(|c| c.ok).count();
        parts.push(format!(
            "{} {ok}/{}",
            ctx.t_or("verify.meta_checkers", "校验器", "Checkers"),
            checks.len()
        ));
    }
    let repro: Vec<_> = ui.targets.iter().flat_map(|t| t.repro.iter()).collect();
    if !repro.is_empty() {
        let matched = repro.iter().filter(|r| r.matched).count();
        parts.push(format!(
            "{} {matched}/{}",
            ctx.t_or("verify.meta_repro", "可复现一致", "Reproducible match"),
            repro.len()
        ));
    }
    let sbom = ui.targets.iter().filter(|t| t.has_sbom()).count();
    if sbom > 0 {
        parts.push(format!("SBOM {sbom}"));
    }
    if !ui.warnings.is_empty() {
        parts.push(format!("{} {}", ctx.tr("state.warning"), ui.warnings.len()));
    }
    parts.join(" · ")
}

pub(crate) fn refresh_output(
    ctx: &Ctx,
    page: &PageWidgets,
    ui: &VerifyUiState,
    running: bool,
    cancelling: bool,
    last_log: &Rc<RefCell<String>>,
) {
    let joined = diagnostics::scrub(ctx, &ui.logs.join("\n"));
    if *last_log.borrow() != joined {
        widgets::set_buffer_text(&page.log_view, &joined);
        *last_log.borrow_mut() = joined;
    }

    let status = if let Some(outcome) = &ui.outcome {
        match outcome.status {
            TaskStatus::Done => ctx.tr("state.succeeded"),
            TaskStatus::Warning => ctx.tr("state.warning"),
            TaskStatus::Failed => ctx.tr("state.failed"),
            TaskStatus::Cancelled => ctx.tr("state.cancelled"),
        }
    } else if running {
        if cancelling {
            ctx.tr("state.cancelled")
        } else {
            ctx.t_or("verify.running", "正在校验…", "Verifying…")
        }
    } else {
        ctx.tr("state.idle")
    };
    page.status_label.set_text(&status);
    page.meta_label.set_text(&meta_text(ctx, ui));

    widgets::clear_box(&page.result_box);
    for target in &ui.targets {
        append_target_card(ctx, &page.result_box, target, running);
    }

    if !ui.warnings.is_empty() {
        page.result_box.append(&widgets::section(&ctx.t_or(
            "verify.warnings",
            "告警",
            "Warnings",
        )));
        for warning in &ui.warnings {
            page.result_box.append(&widgets::wrap(&format!(
                "- {}",
                diagnostics::scrub(ctx, warning)
            )));
        }
    }
    if !ui.sbom_notes.is_empty() {
        page.result_box.append(&widgets::section(&ctx.t_or(
            "verify.sbom_section",
            "SBOM",
            "SBOM",
        )));
        for note in &ui.sbom_notes {
            page.result_box.append(&widgets::wrap(&format!(
                "- {}",
                diagnostics::scrub(ctx, note)
            )));
        }
    }
    if ui
        .targets
        .iter()
        .any(|target| !target.skipped_reasons.is_empty())
    {
        page.result_box
            .append(&widgets::dim(&ctx.tr("verify.skipped_note")));
    }

    let outcome = ui.outcome.as_ref();
    let failure = outcome
        .and_then(|outcome| outcome.error.as_ref())
        .or(if running { ui.failure.as_ref() } else { None });
    if let Some(failure) = failure {
        let stderr_tail = outcome.map(|o| o.stderr_tail.as_str()).unwrap_or("");
        append_failure_card(ctx, &page.result_box, failure, stderr_tail);
    } else if outcome.is_some_and(|o| o.status == TaskStatus::Cancelled) {
        page.result_box.append(&widgets::dim(&ctx.t_or(
            "verify.cancelled_hint",
            "已取消校验。",
            "Verification cancelled.",
        )));
    }
}
