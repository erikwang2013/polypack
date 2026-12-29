//! 项目编辑页动作：校验后保存、重新加载、表单 ↔ 原始 TOML 切换与脏确认。

use adw::gio;
use adw::prelude::*;
use libadwaita as adw;

use crate::project::{open_config, validate_config};
use crate::project_edit::{ProjectDoc, SaveError, SaveIssue, ValidationReport, save_validated};
use crate::ui::project_form::FormView;
use crate::ui::project_raw::RawView;
use crate::ui::project_state::{Editor, PendingAfterSave};
use crate::ui::save_gate::{SaveKind, SaveTicket};
use crate::ui::{run_validation, spawn_job, widgets};

/// 发起保存：写临时文件 → sidecar 校验 → 原子替换；单任务防并发。
pub fn request_save(editor: &Editor, form: &FormView, raw: &RawView, pending: PendingAfterSave) {
    let ctx = editor.ctx.clone();
    let (path, candidate) = {
        let state = editor.state.borrow();
        if state.saving {
            return;
        }
        let Some(doc) = &state.doc else {
            return;
        };
        let candidate = if state.raw_mode {
            raw.text()
        } else {
            doc.to_text()
        };
        (doc.path.clone(), candidate)
    };
    let ticket = {
        let mut app = ctx.state.borrow_mut();
        app.project_save.begin(SaveKind::Project, &path)
    };
    let Some(ticket) = ticket else {
        return;
    };
    {
        let mut state = editor.state.borrow_mut();
        state.pending_after_save = pending;
        state.save_issues.clear();
        state.save_failure = None;
    }
    editor.clear_field_errors();
    editor.set_form_error("");
    editor.set_status(None);
    editor.set_saving(true);

    let sidecar = match ctx.sidecar() {
        Ok(sidecar) => sidecar,
        Err(err) => {
            fail_before_job(editor, &ticket, &err);
            return;
        }
    };
    let (env, extra_path) = ctx.env_and_path();
    let work_candidate = candidate.clone();
    let work_path = ticket.path.clone();
    let editor_done = editor.clone();
    let form_done = form.clone();
    let raw_done = raw.clone();
    let editor_fail = editor.clone();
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
        move |result| match result {
            Ok(()) => on_save_success(
                &editor_done,
                &form_done,
                &raw_done,
                &ticket_done,
                &candidate,
            ),
            Err(err) => on_save_error(&editor_done, &form_done, &raw_done, &ticket_done, err),
        },
        move || {
            fail_before_job(
                &editor_fail,
                &ticket_fail,
                &editor_fail.ctx.t_or(
                    "job.failed",
                    "后台任务异常中断",
                    "Background task failed unexpectedly",
                ),
            );
        },
    );
}

/// 仅当前令牌的保存可完成并释放锁；过期结果被忽略，且在没有新项目保存时清理卡住的编辑器状态。
fn claim_finish(editor: &Editor, ticket: &SaveTicket) -> bool {
    let (current, clear_editor) = {
        let mut app = editor.ctx.state.borrow_mut();
        if app.project_save.finish(ticket) {
            (true, false)
        } else {
            (
                false,
                app.project_save.active_kind() != Some(SaveKind::Project),
            )
        }
    };
    if !current && clear_editor && editor.state.borrow().saving {
        editor.state.borrow_mut().saving = false;
        editor.ctx.refresh();
    }
    current
}

fn fail_before_job(editor: &Editor, ticket: &SaveTicket, message: &str) {
    if !claim_finish(editor, ticket) {
        return;
    }
    editor.state.borrow_mut().save_failure = Some(message.to_string());
    editor.state.borrow_mut().save_issues.clear();
    editor.set_saving(false);
    editor.set_form_error(message);
}

fn on_save_success(
    editor: &Editor,
    form: &FormView,
    raw: &RawView,
    ticket: &SaveTicket,
    candidate: &str,
) {
    if !claim_finish(editor, ticket) {
        return;
    }
    let ctx = editor.ctx.clone();
    let path = ticket.path.clone();
    let reloaded = ProjectDoc::load(&path);
    {
        let mut state = editor.state.borrow_mut();
        state.saving = false;
        state.saved_text = candidate.to_string();
        state.raw_error = None;
        state.save_issues.clear();
        state.save_failure = None;
        state.status = None;
        match reloaded {
            Ok(doc) => state.doc = Some(doc),
            Err(err) => {
                state.save_failure = Some(err);
            }
        }
        if state.pending_after_save == PendingAfterSave::Raw {
            state.raw_mode = true;
        }
        state.pending_after_save = PendingAfterSave::None;
    }
    {
        let mut app = ctx.state.borrow_mut();
        app.project_dirty = false;
        if let Ok(opened) = open_config(&path) {
            app.project = Some(opened);
        }
    }
    editor.sync_dirty_label(false);
    editor.set_form_error("");
    editor.clear_field_errors();
    let success = ctx.t_or(
        "project.saved_ok",
        "已保存并通过校验",
        "Saved and validated",
    );
    editor.set_status(Some(success));
    let raw_mode = editor.state.borrow().raw_mode;
    if raw_mode {
        raw.clear_error();
        raw.set_text_suppressed(candidate);
        raw.render_error();
    } else {
        form.reload();
    }
    ctx.refresh();
    run_validation(&ctx);
}

fn on_save_error(
    editor: &Editor,
    _form: &FormView,
    raw: &RawView,
    ticket: &SaveTicket,
    err: SaveError,
) {
    if !claim_finish(editor, ticket) {
        return;
    }
    let raw_mode = editor.state.borrow().raw_mode;
    let (form_error, issues_for_focus) = match &err {
        SaveError::Invalid(issues) => {
            {
                let mut state = editor.state.borrow_mut();
                state.save_issues = issues.clone();
                state.save_failure = None;
            }
            (
                editor.ctx.t_or(
                    "project.save_invalid",
                    "保存被阻止：配置校验未通过，原文件未被修改。",
                    "Save blocked: validation failed; the original file was not modified.",
                ),
                Some(issues.clone()),
            )
        }
        SaveError::Parse(parse_err) => {
            if raw_mode {
                editor.state.borrow_mut().raw_error = Some(parse_err.clone());
            } else {
                editor.state.borrow_mut().save_failure = Some(err.to_string());
            }
            editor.state.borrow_mut().save_issues.clear();
            (
                if raw_mode {
                    editor.format_raw_error(parse_err)
                } else {
                    err.to_string()
                },
                None,
            )
        }
        SaveError::Validation(message) | SaveError::Io(message) => {
            let mut state = editor.state.borrow_mut();
            state.save_failure = Some(message.clone());
            state.save_issues.clear();
            drop(state);
            (message.clone(), None)
        }
    };
    editor.set_saving(false);
    if let Some(issues) = issues_for_focus {
        if raw_mode {
            raw.render_error();
        } else {
            editor.flag_issues(&issues);
        }
    }
    if raw_mode {
        raw.render_error();
    }
    editor.set_form_error(&form_error);
}

/// 从磁盘重新加载配置（放弃未保存修改）。
pub fn reload_from_disk(editor: &Editor, form: &FormView, raw: &RawView) {
    if editor.ctx.state.borrow().project_save.saving() {
        return;
    }
    let ctx = editor.ctx.clone();
    let path = editor
        .state
        .borrow()
        .doc
        .as_ref()
        .map(|doc| doc.path.clone())
        .or_else(|| {
            ctx.state
                .borrow()
                .project
                .as_ref()
                .map(|project| project.config_path.clone())
        });
    let Some(path) = path else {
        return;
    };
    match ProjectDoc::load(&path) {
        Ok(doc) => {
            let saved = doc.original.clone();
            {
                let mut state = editor.state.borrow_mut();
                state.doc = Some(doc);
                state.loaded_path = Some(path.clone());
                state.saved_text = saved.clone();
                state.dirty = false;
                state.raw_mode = false;
                state.raw_error = None;
                state.save_issues.clear();
                state.save_failure = None;
                state.status = None;
                state.pending_after_save = PendingAfterSave::None;
            }
            {
                let mut app = ctx.state.borrow_mut();
                app.project_dirty = false;
                if let Ok(opened) = open_config(&path) {
                    app.project = Some(opened);
                }
            }
            editor.sync_dirty_label(false);
            editor.set_form_error("");
            editor.clear_field_errors();
            raw.clear_error();
            raw.set_text_suppressed(&saved);
            form.reload();
            editor.set_status(Some(ctx.t_or(
                "project.reloaded",
                "已从磁盘重新加载",
                "Reloaded from disk",
            )));
            ctx.refresh();
        }
        Err(err) => {
            editor.set_form_error(&err);
            ctx.refresh();
        }
    }
}

/// 表单（干净）→ 原始 TOML。
fn enter_raw_mode(editor: &Editor, raw: &RawView) {
    let text = editor
        .state
        .borrow()
        .doc
        .as_ref()
        .map(ProjectDoc::to_text)
        .unwrap_or_default();
    let saved = editor.state.borrow().saved_text.clone();
    {
        let mut state = editor.state.borrow_mut();
        state.raw_mode = true;
        state.raw_error = None;
        state.save_issues.clear();
        state.save_failure = None;
    }
    raw.clear_error();
    raw.set_text_suppressed(&text);
    editor.set_dirty(text != saved);
    editor.set_form_error("");
    editor.ctx.refresh();
}

/// 原始 TOML → 表单：先解析；语法错误则留在原始模式且不覆盖表单文档。
fn switch_raw_to_form(editor: &Editor, form: &FormView, raw: &RawView) {
    let path = match editor.state.borrow().doc.as_ref() {
        Some(doc) => doc.path.clone(),
        None => return,
    };
    let text = raw.text();
    match ProjectDoc::from_text(&path, &text) {
        Ok(mut doc) => {
            let saved = editor.state.borrow().saved_text.clone();
            doc.original = saved.clone();
            {
                let mut state = editor.state.borrow_mut();
                state.doc = Some(doc);
                state.raw_mode = false;
                state.raw_error = None;
                state.save_issues.clear();
                state.save_failure = None;
            }
            raw.clear_error();
            form.reload();
            editor.set_dirty(text != saved);
            editor.set_form_error("");
            editor.ctx.refresh();
        }
        Err(err) => {
            let message = editor.format_raw_error(&err);
            editor.state.borrow_mut().raw_error = Some(err);
            raw.render_error();
            editor.set_form_error(&message);
            editor.ctx.refresh();
        }
    }
}

/// 切换模式按钮：表单→原始在脏时弹三选一（取消 / 放弃 / 保存后切换）。
pub fn request_toggle_mode(editor: &Editor, form: &FormView, raw: &RawView) {
    if editor.ctx.state.borrow().project_save.saving() {
        return;
    }
    let (raw_mode, dirty) = {
        let state = editor.state.borrow();
        (state.raw_mode, state.dirty)
    };
    if raw_mode {
        switch_raw_to_form(editor, form, raw);
        return;
    }
    if !dirty {
        enter_raw_mode(editor, raw);
        return;
    }
    let ctx = editor.ctx.clone();
    let heading = ctx.t_or(
        "project.switch_dirty_title",
        "有未保存的修改",
        "Unsaved changes",
    );
    let body = ctx.t_or(
        "project.switch_dirty_body",
        "切换到原始 TOML 前，要先保存还是放弃表单中的修改？",
        "Before switching to Raw TOML, save or discard your form changes?",
    );
    let dialog = adw::AlertDialog::new(Some(&heading), Some(&body));
    let cancel_label = ctx.tr("common.cancel");
    let discard_label = ctx.t_or("project.discard_changes", "放弃修改", "Discard changes");
    let save_label = ctx.tr("common.save");
    dialog.add_response("cancel", &cancel_label);
    dialog.add_response("discard", &discard_label);
    dialog.add_response("save", &save_label);
    dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
    dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("save"));
    dialog.set_close_response("cancel");
    let editor = editor.clone();
    let form = form.clone();
    let raw = raw.clone();
    dialog.choose(
        Some(&ctx.window),
        None::<&gio::Cancellable>,
        move |response| match response.as_str() {
            "discard" => {
                reload_from_disk(&editor, &form, &raw);
                if editor.state.borrow().raw_mode {
                    return;
                }
                enter_raw_mode(&editor, &raw);
            }
            "save" => request_save(&editor, &form, &raw, PendingAfterSave::Raw),
            _ => {}
        },
    );
}

/// 取消 / 重新加载按钮：有未保存修改时先确认。
pub fn request_reload(editor: &Editor, form: &FormView, raw: &RawView) {
    if editor.ctx.state.borrow().project_save.saving() {
        return;
    }
    let dirty = editor.state.borrow().dirty;
    if !dirty {
        reload_from_disk(editor, form, raw);
        return;
    }
    let ctx = editor.ctx.clone();
    let heading = ctx.t_or(
        "project.reload_dirty_title",
        "放弃未保存的修改？",
        "Discard unsaved changes?",
    );
    let body = ctx.t_or(
        "project.reload_dirty_body",
        "重新加载会丢弃当前尚未保存的修改。",
        "Reloading will discard the current unsaved changes.",
    );
    let confirm_label = ctx.t_or("project.reload", "重新加载", "Reload");
    let cancel_label = ctx.tr("common.cancel");
    let editor = editor.clone();
    let form = form.clone();
    let raw = raw.clone();
    widgets::confirm(
        &ctx.window,
        &heading,
        &body,
        &confirm_label,
        &cancel_label,
        true,
        move || reload_from_disk(&editor, &form, &raw),
    );
}
