//! 项目配置写回：加载最新 TOML → 应用编辑 → 展示差异并确认 → `config validate` 校验闸门原子替换。

use std::path::PathBuf;
use std::rc::Rc;

use crate::plugins::{line_diff, read_plugins};
use crate::project::{open_config, validate_config};
use crate::project_edit::{ProjectDoc, SaveError, SaveIssue, ValidationReport, save_validated};
use crate::ui::save_gate::{SaveKind, SaveTicket};
use crate::ui::{Ctx, diagnostics, run_validation, spawn_job, widgets};

use super::{Notice, PluginsShared, dialogs};

pub(crate) fn set_notice(shared: &Rc<PluginsShared>, error: bool, message: impl Into<String>) {
    shared.edit_state.borrow_mut().notice = Some(Notice {
        error,
        message: message.into(),
    });
    shared.ctx.refresh();
}

fn describe_save_error(ctx: &Ctx, err: &SaveError) -> String {
    let text = match err {
        SaveError::Parse(parse_err) => format!(
            "{}: {parse_err}",
            ctx.t_or("plugins.save_parse", "TOML 语法错误", "TOML syntax error")
        ),
        SaveError::Invalid(issues) => {
            let mut lines = vec![ctx.t_or(
                "plugins.save_invalid",
                "保存被阻止：配置校验未通过，原文件未被修改。",
                "Save blocked: validation failed; the original file was not modified.",
            )];
            for issue in issues {
                let title = ctx.describe(&issue.code).map(|info| info.title);
                match title {
                    Some(title) => {
                        lines.push(format!("[{}] {title}: {}", issue.code, issue.message))
                    }
                    None => lines.push(format!("[{}] {}", issue.code, issue.message)),
                }
                if let Some(hint) = &issue.hint
                    && !hint.trim().is_empty()
                {
                    lines.push(format!("  {}: {hint}", ctx.tr("error.hint")));
                }
            }
            lines.join("\n")
        }
        SaveError::Validation(message) | SaveError::Io(message) => message.clone(),
    };
    diagnostics::scrub(ctx, &text)
}

fn fail_edit(shared: &Rc<PluginsShared>, message: String) {
    shared.edit_state.borrow_mut().notice = Some(Notice {
        error: true,
        message: message.clone(),
    });
    shared.ctx.refresh();
    let heading = shared
        .ctx
        .t_or("plugins.edit_failed", "无法修改配置", "Cannot edit config");
    shared.ctx.show_message(&heading, &message);
}

/// 应用编辑并在确认后写回；`open_grants_after` 用于「启用到项目」后直接进入授权编辑。
pub(crate) fn request_edit(
    shared: &Rc<PluginsShared>,
    heading: &str,
    summary: String,
    destructive: bool,
    op: impl FnOnce(&mut ProjectDoc) -> Result<(), String> + 'static,
    open_grants_after: Option<String>,
) {
    if shared.edit_state.borrow().saving || shared.ctx.state.borrow().project_save.saving() {
        return;
    }
    let Some(config_path) = shared
        .ctx
        .state
        .borrow()
        .project
        .as_ref()
        .map(|project| project.config_path.clone())
    else {
        let heading = shared.ctx.t_or(
            "plugins.need_project",
            "请先打开工程",
            "Open a project first",
        );
        let body = shared.ctx.t_or(
            "plugins.need_project_body",
            "编辑插件配置需要先打开工程（polypack.toml）。",
            "Open a project (polypack.toml) before editing plugin configuration.",
        );
        shared.ctx.show_message(&heading, &body);
        return;
    };
    let mut doc = match ProjectDoc::load(&config_path) {
        Ok(doc) => doc,
        Err(err) => {
            fail_edit(shared, err);
            return;
        }
    };
    let before = doc.to_text();
    if let Err(err) = op(&mut doc) {
        fail_edit(shared, err);
        return;
    }
    let candidate = doc.to_text();
    let diff = line_diff(&before, &candidate);
    if diff.is_empty() {
        set_notice(
            shared,
            false,
            shared.ctx.t_or(
                "plugins.no_change",
                "配置没有变化，未写入。",
                "No config changes; nothing written.",
            ),
        );
        return;
    }
    let ctx = shared.ctx.clone();
    let body = format!(
        "{summary}\n\n{}:\n{diff}",
        ctx.t_or("plugins.config_diff", "配置差异", "Config diff")
    );
    let confirm_label = ctx.tr("common.save");
    let cancel_label = ctx.tr("common.cancel");
    let heading = heading.to_string();
    let shared_confirm = shared.clone();
    widgets::confirm(
        &ctx.window,
        &heading,
        &body,
        &confirm_label,
        &cancel_label,
        destructive,
        move || run_save(&shared_confirm, config_path, candidate, open_grants_after),
    );
}

fn run_save(
    shared: &Rc<PluginsShared>,
    path: PathBuf,
    candidate: String,
    open_grants_after: Option<String>,
) {
    let ctx = shared.ctx.clone();
    let sidecar = match ctx.sidecar() {
        Ok(sidecar) => sidecar,
        Err(err) => {
            fail_edit(shared, err);
            return;
        }
    };
    let ticket = {
        let mut app = ctx.state.borrow_mut();
        app.project_save.begin(SaveKind::Plugin, &path)
    };
    let Some(ticket) = ticket else {
        set_notice(
            shared,
            true,
            ctx.t_or(
                "plugins.save_busy",
                "已有保存任务进行中，请稍候。",
                "Another save is in progress; please wait.",
            ),
        );
        return;
    };
    {
        let mut edit = shared.edit_state.borrow_mut();
        edit.saving = true;
        edit.notice = None;
    }
    ctx.refresh();
    let (env, extra_path) = ctx.env_and_path();
    let work_path = ticket.path.clone();
    let work_candidate = candidate.clone();
    let shared_done = shared.clone();
    let ctx_done = ctx.clone();
    let shared_fail = shared.clone();
    let ctx_fail = ctx.clone();
    let ticket_done = ticket.clone();
    let ticket_fail = ticket;
    spawn_job(
        move || {
            save_validated(&work_path, &work_candidate, |temp| {
                let validation = validate_config(&sidecar, temp, &env, &extra_path)?;
                if validation.valid {
                    Ok(ValidationReport::Valid)
                } else if validation.errors.is_empty() {
                    Err("config validate 返回无效但未给出诊断".to_string())
                } else {
                    Ok(ValidationReport::Invalid(
                        validation.errors.into_iter().map(SaveIssue::from).collect(),
                    ))
                }
            })
        },
        move |result| {
            if !finish_plugin_save(&ctx_done, &shared_done, &ticket_done) {
                return;
            }
            match result {
                Ok(()) => {
                    {
                        let mut app = ctx_done.state.borrow_mut();
                        app.project_dirty = false;
                        if let Ok(opened) = open_config(&ticket_done.path) {
                            app.project = Some(opened);
                        }
                    }
                    shared_done.edit_state.borrow_mut().notice = Some(Notice {
                        error: false,
                        message: ctx_done
                            .t_or("plugins.saved", "已保存并通过校验", "Saved and validated")
                            .to_string(),
                    });
                    ctx_done.refresh();
                    run_validation(&ctx_done);
                    if let Some(id) = open_grants_after
                        && let Ok(entries) = read_plugins(&ticket_done.path)
                        && let Some(entry) = entries.iter().find(|entry| entry.id == id)
                    {
                        dialogs::open_grants(&shared_done, entry);
                    }
                }
                Err(err) => {
                    let message = describe_save_error(&ctx_done, &err);
                    shared_done.edit_state.borrow_mut().notice = Some(Notice {
                        error: true,
                        message: message.clone(),
                    });
                    ctx_done.refresh();
                    let heading =
                        ctx_done.t_or("plugins.save_blocked", "保存被阻止", "Save blocked");
                    ctx_done.show_message(&heading, &message);
                }
            }
        },
        move || {
            if !finish_plugin_save(&ctx_fail, &shared_fail, &ticket_fail) {
                return;
            }
            let message = ctx_fail.t_or(
                "job.failed",
                "后台任务异常中断",
                "Background task failed unexpectedly",
            );
            shared_fail.edit_state.borrow_mut().notice = Some(Notice {
                error: true,
                message: message.clone(),
            });
            ctx_fail.refresh();
            let heading = ctx_fail.t_or("plugins.save_blocked", "保存被阻止", "Save blocked");
            ctx_fail.show_message(&heading, &message);
        },
    );
}

/// 释放插件保存锁；过期结果不改动画布，仅在没有新插件保存进行时清理卡住的 saving 状态。
fn finish_plugin_save(ctx: &Ctx, shared: &Rc<PluginsShared>, ticket: &SaveTicket) -> bool {
    let (current, clear_editor) = {
        let mut app = ctx.state.borrow_mut();
        if app.project_save.finish(ticket) {
            (true, false)
        } else {
            (
                false,
                app.project_save.active_kind() != Some(SaveKind::Plugin),
            )
        }
    };
    if !current {
        if clear_editor {
            shared.edit_state.borrow_mut().saving = false;
            ctx.refresh();
        }
        return false;
    }
    shared.edit_state.borrow_mut().saving = false;
    true
}
