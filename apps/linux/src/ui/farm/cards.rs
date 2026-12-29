//! 农场页结果卡片：worker 状态 / 日志 / 任务失败，submit 结果 / 任务表 / 产物与失败诊断。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::farm::FarmFailure;
use crate::ui::{Ctx, diagnostics, widgets};

use super::WorkerState;

pub(super) fn card_box() -> gtk::Box {
    let card = widgets::vbox(6);
    card.add_css_class("card");
    card.set_margin_top(4);
    card.set_margin_bottom(4);
    card.set_margin_start(4);
    card.set_margin_end(4);
    card
}

pub(super) fn wrap_word(text: &str) -> gtk::Label {
    let label = widgets::wrap(text);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label
}

pub(super) fn kv(card: &gtk::Box, ctx: &Ctx, key: &str, zh: &str, en: &str, value: &str) {
    let value = value.trim();
    if value.is_empty() {
        return;
    }
    let value = diagnostics::scrub(ctx, value);
    card.append(&wrap_word(&format!("{}: {value}", ctx.t_or(key, zh, en))));
}

pub(super) fn copy_button(
    ctx: &Ctx,
    text: String,
    key: &'static str,
    zh: &'static str,
    en: &'static str,
) -> gtk::Button {
    let btn = gtk::Button::with_label(&ctx.t_or(key, zh, en));
    let parent = ctx.window.clone();
    btn.connect_clicked(move |_| parent.clipboard().set_text(&text));
    btn
}

pub(super) fn value_row(card: &gtk::Box, ctx: &Ctx, key: &str, zh: &str, en: &str, value: &str) {
    let value = value.trim();
    if value.is_empty() {
        return;
    }
    let row = widgets::hbox(6);
    let label = wrap_word(&format!("{}: {value}", ctx.t_or(key, zh, en)));
    label.set_hexpand(true);
    row.append(&label);
    row.append(&copy_button(
        ctx,
        value.to_string(),
        "farm.copy",
        "复制",
        "Copy",
    ));
    card.append(&row);
}

pub(super) fn append_warnings(ctx: &Ctx, box_: &gtk::Box, warnings: &[String]) {
    if warnings.is_empty() {
        return;
    }
    box_.append(&widgets::section(&ctx.t_or(
        "farm.warnings",
        "告警",
        "Warnings",
    )));
    for warning in warnings {
        box_.append(&wrap_word(&format!(
            "- {}",
            diagnostics::scrub(ctx, warning)
        )));
    }
}

fn stderr_tail(stderr: &str, max_chars: usize) -> String {
    let count = stderr.chars().count();
    if count <= max_chars {
        stderr.to_string()
    } else {
        stderr.chars().skip(count - max_chars).collect()
    }
}

pub(super) fn append_failure(
    ctx: &Ctx,
    box_: &gtk::Box,
    zh_title: &str,
    en_title: &str,
    failure: &FarmFailure,
    stderr: &str,
    warnings: &[String],
) {
    let card = card_box();
    let info = failure.code.as_deref().and_then(|code| ctx.describe(code));
    let title = info
        .as_ref()
        .map(|info| info.title.clone())
        .unwrap_or_else(|| ctx.t_or("farm.failed_title", zh_title, en_title));
    card.append(&widgets::title(&title));
    if let Some(code) = &failure.code {
        let row = widgets::hbox(6);
        let label = widgets::wrap(&format!("{}: {code}", ctx.tr("error.code")));
        label.set_hexpand(true);
        row.append(&label);
        row.append(&copy_button(
            ctx,
            code.clone(),
            "error.copy_code",
            "复制错误码",
            "Copy code",
        ));
        card.append(&row);
    }
    if let Some(stage) = &failure.stage
        && !stage.trim().is_empty()
    {
        kv(&card, ctx, "farm.stage", "阶段", "Stage", stage);
    }
    if let Some(info) = &info {
        let action = widgets::action_text(ctx, &info.action);
        if !action.is_empty() && action != info.action {
            card.append(&widgets::wrap(&format!(
                "{}: {action}",
                ctx.t_or("error.suggested_action", "建议动作", "Suggested action")
            )));
        }
    }
    let scrubbed_stderr = diagnostics::scrub(ctx, stderr);
    let tail = stderr_tail(&scrubbed_stderr, 4000);
    let (message, hint, tail) =
        diagnostics::scrub_parts(ctx, &failure.message, failure.hint.as_deref(), &tail);
    let has_details = !message.trim().is_empty()
        || hint.as_deref().is_some_and(|hint| !hint.trim().is_empty())
        || !warnings.is_empty()
        || !tail.trim().is_empty();
    if has_details {
        let expander = gtk::Expander::new(Some(&ctx.tr("error.technical_details")));
        expander.set_expanded(false);
        let details = widgets::vbox(6);
        if !message.trim().is_empty() {
            details.append(&wrap_word(&message));
        }
        if let Some(hint) = &hint
            && !hint.trim().is_empty()
        {
            details.append(&wrap_word(&format!("{}: {hint}", ctx.tr("error.hint"))));
        }
        append_warnings(ctx, &details, warnings);
        if !tail.trim().is_empty() {
            let view = widgets::text_view(true);
            widgets::set_buffer_text(&view, tail.trim());
            let scroller = widgets::scrolled_text(&view, 60);
            scroller.set_max_content_height(160);
            details.append(&scroller);
        }
        expander.set_child(Some(&details));
        card.append(&expander);
    }
    box_.append(&card);
}

fn failure_line(ctx: &Ctx, failure: &FarmFailure) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(info) = failure.code.as_deref().and_then(|code| ctx.describe(code)) {
        parts.push(info.title);
    }
    if let Some(stage) = &failure.stage
        && !stage.trim().is_empty()
    {
        parts.push(format!("({})", stage.trim()));
    }
    if let Some(code) = &failure.code {
        parts.push(format!("[{code}]"));
    }
    parts.push(failure.message.trim().to_string());
    if let Some(hint) = &failure.hint
        && !hint.trim().is_empty()
    {
        parts.push(format!("{}: {}", ctx.tr("error.hint"), hint.trim()));
    }
    diagnostics::scrub(ctx, &parts.join(" "))
}

pub(crate) fn render_worker(
    ctx: &Ctx,
    box_: &gtk::Box,
    state: &WorkerState,
    running: bool,
    cancelling: bool,
) {
    if !state.started {
        return;
    }
    let status = &state.status;
    let not_reported = ctx.t_or("farm.not_reported", "CLI 未上报", "Not reported by CLI");
    let card = card_box();
    card.append(&widgets::title(&ctx.t_or(
        "farm.worker_status",
        "worker 状态",
        "Worker status",
    )));
    let phase = if running {
        if cancelling {
            ctx.t_or("farm.cancelling", "正在停止…", "Cancelling…")
        } else {
            ctx.t_or("farm.worker_running", "运行中", "Running")
        }
    } else if let Some(finished) = &state.finished {
        if finished.cancelled {
            ctx.t_or(
                "farm.worker_cancelled_short",
                "已停止（用户取消）",
                "Stopped (cancelled)",
            )
        } else if finished.failure.is_some() {
            ctx.t_or("farm.worker_failed_short", "异常退出", "Exited with error")
        } else if finished.success {
            ctx.t_or(
                "farm.worker_stopped_short",
                "已正常停止",
                "Stopped normally",
            )
        } else {
            ctx.t_or(
                "farm.worker_exited_short",
                &format!("已退出（退出码 {:?}）", finished.code),
                &format!("Exited (code {:?})", finished.code),
            )
        }
    } else {
        ctx.t_or("farm.worker_idle_short", "未运行", "Not running")
    };
    kv(&card, ctx, "farm.phase", "状态", "State", &phase);

    let registered = if status.registered {
        ctx.t_or("farm.registered_yes", "是", "Yes")
    } else {
        ctx.t_or(
            "farm.registered_no",
            "否（尚未收到注册行）",
            "No (no registration line yet)",
        )
    };
    kv(
        &card,
        ctx,
        "farm.registered",
        "已注册",
        "Registered",
        &registered,
    );
    let worker_id = match &status.worker_id {
        Some(id) => id.clone(),
        None if !state.configured_id.is_empty() => state.configured_id.clone(),
        None => ctx.t_or(
            "farm.worker_id_default",
            "CLI 缺省（<os>-<pid>）",
            "CLI default (<os>-<pid>)",
        ),
    };
    kv(
        &card,
        ctx,
        "farm.worker_id",
        "worker id",
        "Worker id",
        &worker_id,
    );
    let host_triple = match (&status.host, &status.triple) {
        (Some(host), Some(triple)) => format!("{host} · {triple}"),
        (Some(host), None) => host.clone(),
        (None, Some(triple)) => triple.clone(),
        (None, None) => not_reported.clone(),
    };
    kv(
        &card,
        ctx,
        "farm.host_triple",
        "宿主 / triple",
        "Host / triple",
        &host_triple,
    );
    let declared = status
        .declared_targets
        .map(|n| n.to_string())
        .unwrap_or_else(|| not_reported.clone());
    kv(
        &card,
        ctx,
        "farm.declared_targets",
        "声明目标数",
        "Declared targets",
        &declared,
    );
    let max_jobs = if status.declared_targets.is_none() {
        not_reported.clone()
    } else {
        match status.max_jobs {
            Some(n) => n.to_string(),
            None => ctx.t_or("farm.jobs_unlimited", "不限", "Unlimited"),
        }
    };
    kv(
        &card,
        ctx,
        "farm.max_jobs",
        "最多任务数",
        "Max jobs",
        &max_jobs,
    );
    kv(
        &card,
        ctx,
        "farm.waiting_tasks",
        "等待任务",
        "Waiting tasks",
        &ctx.t_or(
            "farm.waiting_note",
            "CLI 未上报（worker 事件流不含等待队列长度）",
            "Not reported by CLI (the worker event stream has no queue length)",
        ),
    );
    kv(
        &card,
        ctx,
        "farm.completed_jobs",
        "已完成任务",
        "Completed jobs",
        &status.completed_jobs.to_string(),
    );
    kv(
        &card,
        ctx,
        "farm.failed_jobs",
        "失败任务",
        "Failed jobs",
        &status.failed_jobs.to_string(),
    );
    if let Some(code) = state.finished.as_ref().and_then(|finished| finished.code) {
        kv(
            &card,
            ctx,
            "farm.exit_code",
            "退出码",
            "Exit code",
            &code.to_string(),
        );
    }
    box_.append(&card);

    if !status.job_failures.is_empty() {
        box_.append(&widgets::section(&ctx.t_or(
            "farm.job_failures",
            "任务失败",
            "Job failures",
        )));
        for failure in &status.job_failures {
            let line = failure_line(ctx, failure);
            box_.append(&wrap_word(&format!("- {line}")));
        }
    }

    box_.append(&widgets::section(&ctx.t_or(
        "farm.worker_logs",
        "最近日志",
        "Recent logs",
    )));
    if status.logs.is_empty() {
        box_.append(&widgets::dim(&ctx.t_or(
            "farm.worker_logs_empty",
            "暂无日志。",
            "No logs yet.",
        )));
    } else {
        let start = status.logs.len().saturating_sub(80);
        let view = widgets::text_view(true);
        let logs = diagnostics::scrub(ctx, &status.logs[start..].join("\n"));
        widgets::set_buffer_text(&view, &logs);
        let scroller = widgets::scrolled_text(&view, 60);
        scroller.set_max_content_height(180);
        box_.append(&scroller);
    }

    if let Some(finished) = &state.finished {
        if let Some(failure) = &finished.failure {
            append_failure(
                ctx,
                box_,
                "worker 失败",
                "Worker failed",
                failure,
                &finished.stderr,
                &[],
            );
        } else if finished.cancelled {
            box_.append(&widgets::dim(&ctx.t_or(
                "farm.worker_cancelled",
                "已停止（用户取消）；worker 子进程组已终止。",
                "Stopped (cancelled); the worker process group was terminated.",
            )));
        } else if finished.success {
            box_.append(&widgets::dim(&ctx.t_or(
                "farm.worker_stopped_ok",
                "worker 已正常退出（退出码 0）；空闲超时 / goodbye / 达到 --jobs 上限均为正常停止。",
                "Worker exited normally (code 0); idle timeout / goodbye / reaching --jobs are all normal stops.",
            )));
        }
    }
    if status.other_events > 0 {
        box_.append(&widgets::dim(&ctx.t_or(
            "farm.other_events",
            &format!("未识别的其他事件：{}", status.other_events),
            &format!("Other unrecognized events: {}", status.other_events),
        )));
    }
}
