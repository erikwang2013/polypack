//! 商店提审运行控制：本地校验、确认框、凭据注入、流式运行与取消。

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::Value;

use crate::publish::{
    E_PUBLISH_0001, build_check_metadata_args, channel_state, find_existing_receipt,
    finish_publish, load_system_credential_env, with_credential_env,
};
use crate::ui::stream::{self, StreamSpec};
use crate::ui::task_gate::TaskToken;
use crate::ui::{Ctx, spawn_job, widgets};

use super::run_input::build_last_run;
use super::{LastRun, LocalError, MaterialsChoice, OutputView, RunKind, Shared};

pub(crate) fn run_dry_run(shared: &Shared) {
    if shared.running.borrow().active || !shared.ctx.require_saved_project() {
        return;
    }
    match build_last_run(shared, true) {
        Ok(last) => start_flow(shared, last),
        Err(err) => show_local_error(shared, err),
    }
}

pub(crate) fn run_submit_clicked(shared: &Shared) {
    if shared.running.borrow().active || !shared.ctx.require_saved_project() {
        return;
    }
    match build_last_run(shared, false) {
        Ok(last) => confirm_and_start(shared, last),
        Err(err) => show_local_error(shared, err),
    }
}

pub(crate) fn confirm_and_start(shared: &Shared, last: LastRun) {
    let ctx = shared.ctx.clone();
    let heading = ctx.t_or(
        "publish.confirm_title",
        "确认提交提审？",
        "Submit for review?",
    );
    let body = confirm_body(&ctx, &last);
    let confirm_label = ctx.tr("publish.submit");
    let cancel_label = ctx.tr("common.cancel");
    let shared_confirm = shared.clone();
    widgets::confirm(
        &ctx.window,
        &heading,
        &body,
        &confirm_label,
        &cancel_label,
        false,
        move || start_flow(&shared_confirm, last.clone()),
    );
}

fn confirm_body(ctx: &Ctx, last: &LastRun) -> String {
    let mut lines = vec![
        format!(
            "{}: {} · {}: {} · {}: {}",
            ctx.tr("publish.channel"),
            last.channel,
            ctx.tr("publish.appid"),
            last.appid,
            ctx.tr("publish.version"),
            last.version
        ),
        ctx.t_or(
            "publish.confirm_idempotent",
            "已受理会续走轮询，不会重复提交。",
            "Accepted submissions resume polling and are not submitted twice.",
        ),
        ctx.tr("publish.idempotent_note"),
    ];
    match find_existing_receipt(&last.root, &last.channel, &last.appid, &last.version) {
        Some(record) => {
            let receipt = &record.receipt;
            let lang = ctx.state.borrow().lang().to_string();
            let state = super::output::state_text(&lang, &receipt.state);
            let submission = receipt.submission_id.as_deref().unwrap_or("—");
            lines.push(format!(
                "{}: {}",
                ctx.t_or("publish.existing_receipt", "既有回执", "Existing receipt"),
                record.path.display()
            ));
            lines.push(format!(
                "{}: {} (raw={}) · runs {} · submission {submission} · resumed_from={state}",
                ctx.t_or("publish.existing_state", "既有状态", "Existing state"),
                state,
                receipt.state,
                receipt.runs,
            ));
        }
        None => lines.push(ctx.t_or(
            "publish.no_existing_receipt",
            "未发现既有回执：确认后会新建回执并提交。",
            "No existing receipt: a new receipt will be created and submitted.",
        )),
    }
    lines.join("\n")
}

fn show_local_error(shared: &Shared, err: LocalError) {
    *shared.output.borrow_mut() = Some(OutputView::Local(err));
    shared.ctx.refresh();
}

fn reset_running(shared: &Shared) {
    let mut r = shared.running.borrow_mut();
    r.active = false;
    r.cancelling = false;
    r.cancel = None;
}

pub(crate) fn start_flow(shared: &Shared, last: LastRun) {
    if shared.running.borrow().active {
        return;
    }
    if shared.ctx.state.borrow().project.is_none() {
        return;
    }
    if !shared.ctx.require_saved_project() {
        return;
    }
    *shared.last_request.borrow_mut() = Some(last.clone());
    let ctx = shared.ctx.clone();
    let sidecar = match ctx.sidecar() {
        Ok(sidecar) => sidecar,
        Err(err) => {
            show_local_error(
                shared,
                LocalError::new(
                    E_PUBLISH_0001,
                    format!("无法定位 sidecar：{err}"),
                    format!("Cannot locate sidecar: {err}"),
                ),
            );
            return;
        }
    };
    let Some(token) = ctx.begin_task("polypack publish") else {
        return;
    };
    let generation = ctx.project_generation();
    {
        let mut r = shared.running.borrow_mut();
        r.active = true;
        r.cancelling = false;
        r.cancel = None;
    }
    ctx.refresh();
    let shared_done = shared.clone();
    let ctx_failed = ctx.clone();
    let shared_failed_guard = shared.clone();
    let profile = last.profile.clone();
    let token_done = token.clone();
    let token_failed = token.clone();
    spawn_job(
        move || load_system_credential_env(&profile),
        move |result| {
            if !ctx.project_is_current(generation) {
                reset_running(&shared_done);
                ctx.end_task(&token_done);
                return;
            }
            match result {
                Ok(credential) => start_stream_run(
                    &shared_done,
                    &ctx,
                    &sidecar,
                    &last,
                    credential,
                    generation,
                    token_done,
                ),
                Err(err) => {
                    reset_running(&shared_done);
                    *shared_done.output.borrow_mut() = Some(OutputView::Credential(err));
                    ctx.end_task(&token_done);
                    ctx.refresh();
                }
            }
        },
        move || {
            reset_running(&shared_failed_guard);
            if ctx_failed.project_is_current(generation) {
                *shared_failed_guard.output.borrow_mut() =
                    Some(OutputView::Local(LocalError::new(
                        E_PUBLISH_0001,
                        "读取系统钥匙串的后台任务失败。",
                        "Background keychain task failed.",
                    )));
            }
            ctx_failed.end_task(&token_failed);
            ctx_failed.refresh();
        },
    );
}

fn start_stream_run(
    shared: &Shared,
    ctx: &Ctx,
    sidecar: &crate::sidecar::Sidecar,
    last: &LastRun,
    credential: (String, String),
    generation: u64,
    token: TaskToken,
) {
    let (base_env, extra_path) = ctx.env_and_path();
    let env = with_credential_env(base_env, credential);
    let kind = last.kind;
    let events: Rc<RefCell<Vec<Value>>> = Rc::new(RefCell::new(Vec::new()));
    let events_event = events.clone();
    let ctx_event = ctx.clone();
    let shared_done = shared.clone();
    let ctx_done = ctx.clone();
    let spec = StreamSpec {
        args: &last.args,
        cwd: Some(&last.cwd),
        env: &env,
        extra_path: &extra_path,
    };
    let token_done = token.clone();
    let result = stream::start_stream(
        &ctx.cancels,
        sidecar,
        spec,
        move |value| {
            if ctx_event.project_is_current(generation) {
                events_event.borrow_mut().push(value);
            }
        },
        move |outcome| {
            let current = ctx_done.project_is_current(generation);
            reset_running(&shared_done);
            if current {
                let finished = finish_publish(
                    &events.borrow(),
                    outcome.success,
                    outcome.cancelled,
                    outcome.code,
                    &outcome.stderr,
                );
                *shared_done.output.borrow_mut() = Some(OutputView::Run {
                    kind,
                    finished: Box::new(finished),
                });
            }
            ctx_done.end_task(&token_done);
            ctx_done.refresh();
        },
    );
    match result {
        Ok(handle) => {
            shared.running.borrow_mut().cancel = Some(handle);
            ctx.refresh();
        }
        Err(err) => {
            reset_running(shared);
            if ctx.project_is_current(generation) {
                *shared.output.borrow_mut() = Some(OutputView::Local(LocalError::new(
                    E_PUBLISH_0001,
                    format!("无法启动 polypack publish：{err}"),
                    format!("Cannot start polypack publish: {err}"),
                )));
            }
            ctx.end_task(&token);
            ctx.refresh();
        }
    }
}

pub(crate) fn run_check_metadata(shared: &Shared) {
    if shared.running.borrow().active || !shared.ctx.require_saved_project() {
        return;
    }
    let project = shared.ctx.state.borrow().project.clone();
    let Some(project) = project else {
        show_local_error(
            shared,
            LocalError::new(E_PUBLISH_0001, "请先打开工程。", "Open a project first."),
        );
        return;
    };
    let target = shared.selected_target.borrow().clone().unwrap_or_default();
    let Some(channel) = shared
        .selected_channel
        .borrow()
        .clone()
        .filter(|value| !value.trim().is_empty())
    else {
        show_local_error(
            shared,
            LocalError::new(E_PUBLISH_0001, "请选择渠道。", "Choose a channel."),
        );
        return;
    };
    let cs = channel_state(&target, &channel);
    if cs.metadata_platform.is_none() {
        show_local_error(
            shared,
            LocalError::new(
                E_PUBLISH_0001,
                "只校验材料仅支持微信 / 支付宝渠道。",
                "Materials check supports WeChat / Alipay channels only.",
            ),
        );
        return;
    }
    if *shared.selected_materials.borrow() != MaterialsChoice::MetadataDir {
        show_local_error(
            shared,
            LocalError::new(
                E_PUBLISH_0001,
                "只校验材料需要选择商店材料目录模式。",
                "Materials check requires the store metadata directory mode.",
            ),
        );
        return;
    }
    let ctx = shared.ctx.clone();
    let sidecar = match ctx.sidecar() {
        Ok(sidecar) => sidecar,
        Err(err) => {
            show_local_error(
                shared,
                LocalError::new(
                    E_PUBLISH_0001,
                    format!("无法定位 sidecar：{err}"),
                    format!("Cannot locate sidecar: {err}"),
                ),
            );
            return;
        }
    };
    let Some(token) = ctx.begin_task("polypack publish --check-metadata") else {
        return;
    };
    let generation = ctx.project_generation();
    {
        let mut r = shared.running.borrow_mut();
        r.active = true;
        r.cancelling = false;
        r.cancel = None;
    }
    ctx.refresh();
    let metadata_root = project.root.join("store").join("metadata");
    let args = build_check_metadata_args(&project.config_path, &channel, &metadata_root);
    let cwd = project.root;
    let (env, extra_path) = ctx.env_and_path();
    let shared_done = shared.clone();
    let ctx_done = ctx.clone();
    let shared_failed = shared.clone();
    let ctx_failed = ctx.clone();
    let token_done = token.clone();
    let token_failed = token.clone();
    spawn_job(
        move || sidecar.run_json(&args, Some(&cwd), &env, &extra_path),
        move |result| {
            let current = ctx_done.project_is_current(generation);
            reset_running(&shared_done);
            if current {
                match result {
                    Ok(output) => {
                        let finished = finish_publish(
                            &output.events,
                            output.success,
                            false,
                            output.code,
                            &output.stderr,
                        );
                        *shared_done.output.borrow_mut() = Some(OutputView::Run {
                            kind: RunKind::CheckMetadata,
                            finished: Box::new(finished),
                        });
                    }
                    Err(err) => {
                        *shared_done.output.borrow_mut() =
                            Some(OutputView::Local(LocalError::new(
                                E_PUBLISH_0001,
                                format!("无法运行 publish --check-metadata：{err}"),
                                format!("Cannot run publish --check-metadata: {err}"),
                            )));
                    }
                }
            }
            ctx_done.end_task(&token_done);
            ctx_done.refresh();
        },
        move || {
            reset_running(&shared_failed);
            if ctx_failed.project_is_current(generation) {
                *shared_failed.output.borrow_mut() = Some(OutputView::Local(LocalError::new(
                    E_PUBLISH_0001,
                    "材料校验后台任务失败。",
                    "Materials check background task failed.",
                )));
            }
            ctx_failed.end_task(&token_failed);
            ctx_failed.refresh();
        },
    );
}
