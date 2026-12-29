//! 农场 submit 结果卡片：任务明细 / 产物 / worker 生命周期与失败诊断。

use std::path::Path;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::farm::{FarmArtifact, FarmJob, FarmResult, FarmSubmitEvents, FarmWorkerEvent};
use crate::ui::{Ctx, widgets};

use super::SubmitState;
use super::cards::{
    append_failure, append_warnings, card_box, copy_button, kv, value_row, wrap_word,
};

fn action_label(ctx: &Ctx, action: &str) -> String {
    match action {
        "registered" => ctx.t_or("farm.action_registered", "已注册", "registered"),
        "job_done" => ctx.t_or("farm.action_job_done", "任务完成", "job done"),
        "exited" => ctx.t_or("farm.action_exited", "已退出", "exited"),
        other => other.to_string(),
    }
}

fn lifecycle_lines(ctx: &Ctx, box_: &gtk::Box, events: &[FarmWorkerEvent]) {
    if events.is_empty() {
        return;
    }
    box_.append(&widgets::section(&ctx.t_or(
        "farm.worker_lifecycle",
        "worker 生命周期事件",
        "Worker lifecycle events",
    )));
    for event in events {
        let mut line = format!(
            "{} · worker {}",
            action_label(ctx, &event.action),
            event.worker_id
        );
        if let Some(job_id) = &event.job_id
            && !job_id.trim().is_empty()
        {
            line.push_str(&format!(
                " · {} {job_id}",
                ctx.t_or("farm.job_short", "任务", "job")
            ));
        }
        let mut env_parts: Vec<String> = Vec::new();
        if !event.host.trim().is_empty() {
            env_parts.push(event.host.trim().to_string());
        }
        if !event.triple.trim().is_empty() {
            env_parts.push(event.triple.trim().to_string());
        }
        if !env_parts.is_empty() {
            line.push_str(&format!(" · {}", env_parts.join(" · ")));
        }
        box_.append(&wrap_word(&format!("- {line}")));
    }
}

fn jobs_section(ctx: &Ctx, box_: &gtk::Box, jobs: &[FarmJob]) {
    box_.append(&widgets::section(&ctx.t_or(
        "farm.jobs",
        "任务明细",
        "Jobs",
    )));
    if jobs.is_empty() {
        box_.append(&widgets::dim(&ctx.t_or(
            "farm.jobs_empty",
            "无任务记录。",
            "No job records.",
        )));
        return;
    }
    for job in jobs {
        let state_text = if job.ok {
            ctx.t_or("farm.job_ok", "成功", "ok")
        } else {
            ctx.t_or("farm.job_failed", "失败", "failed")
        };
        let mut line = format!(
            "[{state_text}] {} → worker {} · {}",
            job.target, job.worker_id, job.job_id
        );
        if let Some(code) = job.code.as_deref()
            && !code.trim().is_empty()
        {
            match ctx.describe(code) {
                Some(info) => line.push_str(&format!(" · {code}（{}）", info.title)),
                None => line.push_str(&format!(" · {code}")),
            }
        }
        box_.append(&wrap_word(&line));
    }
}

fn open_dir_row(ctx: &Ctx, card: &gtk::Box, dir: &Path) {
    let row = widgets::hbox(6);
    let text = wrap_word(&dir.display().to_string());
    text.set_hexpand(true);
    row.append(&text);
    let btn = gtk::Button::with_label(&ctx.t_or(
        "farm.open_farm_dir",
        "打开农场目录",
        "Open farm directory",
    ));
    let ctx_open = ctx.clone();
    let dir_open = dir.to_path_buf();
    btn.connect_clicked(move |_| widgets::open_directory(&ctx_open, &dir_open));
    row.append(&btn);
    card.append(&row);
}

fn artifact_row(ctx: &Ctx, card: &gtk::Box, artifact: &FarmArtifact) {
    let row = widgets::hbox(6);
    let name = if artifact.name.trim().is_empty() {
        "(unnamed)".to_string()
    } else {
        artifact.name.trim().to_string()
    };
    let label = wrap_word(&format!(
        "{name} · {}",
        widgets::format_bytes(artifact.bytes)
    ));
    label.set_hexpand(true);
    row.append(&label);
    row.append(&copy_button(
        ctx,
        artifact.digest.clone(),
        "farm.copy_digest",
        "复制摘要",
        "Copy digest",
    ));
    card.append(&row);
    if !artifact.digest.trim().is_empty() {
        card.append(&widgets::dim(artifact.digest.trim()));
    }
}

fn result_card(
    ctx: &Ctx,
    box_: &gtk::Box,
    result: &FarmResult,
    events: &FarmSubmitEvents,
    warnings: &[String],
    farm_dir: Option<&Path>,
) {
    let card = card_box();
    card.append(&widgets::title(&ctx.t_or(
        "farm.result_title",
        "任务提交结果",
        "Submit result",
    )));
    value_row(
        &card,
        ctx,
        "farm.job_id",
        "任务 id",
        "Job id",
        &result.job_id,
    );
    kv(
        &card,
        ctx,
        "farm.cache",
        "缓存后端",
        "Cache backend",
        &result.cache,
    );
    let workers = if result.workers.is_empty() {
        ctx.t_or("farm.workers_empty", "（无）", "(none)")
    } else {
        result.workers.join(", ")
    };
    kv(
        &card,
        ctx,
        "farm.workers",
        "参与 worker",
        "Workers",
        &workers,
    );

    jobs_section(ctx, &card, &result.jobs);

    card.append(&widgets::section(&ctx.t_or(
        "farm.artifacts",
        "产物",
        "Artifacts",
    )));
    if result.artifacts.is_empty() {
        card.append(&widgets::dim(&ctx.t_or(
            "farm.artifacts_empty",
            "无产物。",
            "No artifacts.",
        )));
    } else {
        for artifact in &result.artifacts {
            artifact_row(ctx, &card, artifact);
        }
    }
    card.append(&widgets::dim(&ctx.t_or(
        "farm.artifacts_note",
        "farm-result 产物清单只含名称 / 大小 / 摘要（无本地路径）；可打开农场目录或按摘要定位产物。",
        "The farm-result artifact list has names / sizes / digests only (no local paths); open the farm directory or locate artifacts by digest.",
    )));
    if let Some(dir) = farm_dir {
        open_dir_row(ctx, &card, dir);
    }
    lifecycle_lines(ctx, &card, &events.workers);
    append_warnings(ctx, &card, warnings);
    box_.append(&card);
}

pub(crate) fn render_submit(ctx: &Ctx, box_: &gtk::Box, state: &SubmitState) {
    let Some(finished) = &state.finished else {
        return;
    };
    let warnings: Vec<String> = finished
        .events
        .warnings
        .iter()
        .map(|warning| {
            if warning.stage.trim().is_empty() {
                warning.message.clone()
            } else {
                format!("[{}] {}", warning.stage.trim(), warning.message)
            }
        })
        .collect();
    if finished.cancelled {
        box_.append(&widgets::dim(&ctx.t_or(
            "farm.submit_cancelled",
            "已取消。",
            "Cancelled.",
        )));
        append_warnings(ctx, box_, &warnings);
        return;
    }
    if let Some(failure) = &finished.failure {
        append_failure(
            ctx,
            box_,
            "提交失败",
            "Submit failed",
            failure,
            &finished.stderr,
            &warnings,
        );
        return;
    }
    match &finished.events.result {
        Some(result) => result_card(
            ctx,
            box_,
            result,
            &finished.events,
            &warnings,
            state.farm_dir.as_deref(),
        ),
        None => {
            box_.append(&widgets::dim(&ctx.t_or(
                "farm.submit_missing_result",
                "命令成功结束但未返回 farm-result 事件；请检查 CLI 版本。",
                "Command succeeded but returned no farm-result event; check the CLI version.",
            )));
            lifecycle_lines(ctx, box_, &finished.events.workers);
            append_warnings(ctx, box_, &warnings);
        }
    }
}
