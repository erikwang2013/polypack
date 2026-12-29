//! 仓库发布运行控制：输入校验、确认框、Vault 注入、流式运行与取消。

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use libadwaita as adw;
use serde_json::Value;

use crate::release::{
    E_PLAN_0002, ReleaseArgsInput, build_release_args, finish_release, load_system_vault_env,
    with_vault_env,
};
use crate::ui::stream::{self, StreamSpec};
use crate::ui::task_gate::TaskToken;
use crate::ui::{Ctx, spawn_job, widgets};

use super::{LocalError, ReleaseOutput, ReleaseShared};

const E_RELEASE_0001: &str = "polypack::E_RELEASE_0001";

pub(crate) fn run_dry_run(shared: &Rc<ReleaseShared>) {
    if shared.running.borrow().active || !shared.ctx.require_saved_project() {
        return;
    }
    match build_input(shared, true) {
        Ok(input) => start_flow(shared, input),
        Err(err) => show_local_error(shared, err),
    }
}

pub(crate) fn run_release_clicked(shared: &Rc<ReleaseShared>) {
    if shared.running.borrow().active || !shared.ctx.require_saved_project() {
        return;
    }
    match build_input(shared, false) {
        Ok(input) => {
            let ctx = shared.ctx.clone();
            let heading = ctx.t_or(
                "release.confirm_title",
                "确认发布到仓库？",
                "Publish to repository?",
            );
            let body = confirm_body(&ctx, &input);
            let confirm_label = ctx.t_or(
                "release.publish_button",
                "发布到仓库",
                "Publish to repository",
            );
            let cancel_label = ctx.tr("common.cancel");
            let shared_confirm = shared.clone();
            widgets::confirm(
                &ctx.window,
                &heading,
                &body,
                &confirm_label,
                &cancel_label,
                false,
                move || start_flow(&shared_confirm, input.clone()),
            );
        }
        Err(err) => show_local_error(shared, err),
    }
}

fn confirm_body(ctx: &Ctx, input: &ReleaseArgsInput) -> String {
    let repo = if input.repo.trim().is_empty() {
        crate::release::DEFAULT_REPO_DIR
    } else {
        input.repo.trim()
    };
    let mut lines = vec![
        format!(
            "{}: {}",
            ctx.t_or("release.targets", "发布目标", "Release targets"),
            input.targets.join(", ")
        ),
        format!(
            "{}: {repo}",
            ctx.t_or("release.repo_dir", "仓库目录", "Repository directory")
        ),
        format!(
            "{}: {}",
            ctx.t_or("release.changed_only", "只发布变更目标", "Changed only"),
            if input.changed {
                ctx.t_or("common.yes", "是", "yes")
            } else {
                ctx.t_or("common.no", "否", "no")
            }
        ),
    ];
    if !input.global_credential.trim().is_empty() {
        lines.push(format!(
            "{}: {}",
            ctx.t_or(
                "release.credential_global",
                "全局凭据引用",
                "Global credential reference"
            ),
            input.global_credential.trim()
        ));
    }
    for (target, reference) in &input.target_credentials {
        lines.push(format!("{target}={reference}"));
    }
    lines.push(ctx.t_or(
        "release.confirm_note",
        "发布不会重新构建；产物需先就绪。正式发布会写入仓库并生成回执文件。",
        "Publishing does not rebuild; artifacts must already exist. A real release writes to the repository and creates receipt files.",
    ));
    lines.join("\n")
}

fn build_input(shared: &Rc<ReleaseShared>, dry_run: bool) -> Result<ReleaseArgsInput, LocalError> {
    let project = shared.ctx.state.borrow().project.clone();
    let Some(project) = project else {
        return Err(LocalError::new(
            E_RELEASE_0001,
            "请先打开工程。",
            "Open a project first.",
        ));
    };
    let targets = shared.selected.borrow().clone();
    if targets.is_empty() {
        return Err(LocalError::new(
            E_RELEASE_0001,
            "请至少勾选一个发布目标。",
            "Select at least one release target.",
        )
        .with_hint(
            "仓库发布只支持 deb / rpm / pkg / pkgsrc 目标，且产物需已构建。",
            "Repository release supports deb / rpm / pkg / pkgsrc targets only, and artifacts must be built.",
        ));
    }
    let page = &shared.page;
    let mut target_credentials = Vec::new();
    for row in shared.overrides.borrow().iter() {
        let target = row.target.text().trim().to_string();
        let reference = row.reference.text().trim().to_string();
        if target.is_empty() && reference.is_empty() {
            continue;
        }
        if target.is_empty() || reference.is_empty() {
            return Err(LocalError::new(
                E_PLAN_0002,
                "按目标凭据覆盖需要同时填写目标与引用（TARGET=REF）。",
                "Per-target credential overrides need both target and reference (TARGET=REF).",
            )
            .with_hint(
                "例如目标 ubuntu、引用 env:LINUX_REPO_GPG 或 vault:repo-signing。",
                "For example target ubuntu with env:LINUX_REPO_GPG or vault:repo-signing.",
            ));
        }
        target_credentials.push((target, reference));
    }
    Ok(ReleaseArgsInput {
        config: project.config_path,
        targets,
        repo: page.repo_entry.text().trim().to_string(),
        global_credential: page.cred_entry.text().trim().to_string(),
        target_credentials,
        dry_run,
        changed: page.changed_check.is_active(),
    })
}

pub(crate) fn show_local_error(shared: &Rc<ReleaseShared>, err: LocalError) {
    *shared.output.borrow_mut() = Some(ReleaseOutput::Local(err));
    shared.ctx.refresh();
}

fn reset_running(shared: &Rc<ReleaseShared>) {
    let mut running = shared.running.borrow_mut();
    running.active = false;
    running.cancelling = false;
    running.cancel = None;
}

fn start_flow(shared: &Rc<ReleaseShared>, input: ReleaseArgsInput) {
    if shared.running.borrow().active {
        return;
    }
    let project = shared.ctx.state.borrow().project.clone();
    let Some(_project) = project else {
        return;
    };
    if !shared.ctx.require_saved_project() {
        return;
    }
    let ctx = shared.ctx.clone();
    let sidecar = match ctx.sidecar() {
        Ok(sidecar) => sidecar,
        Err(err) => {
            show_local_error(
                shared,
                LocalError::new(
                    E_RELEASE_0001,
                    format!("无法定位 sidecar：{err}"),
                    format!("Cannot locate sidecar: {err}"),
                ),
            );
            return;
        }
    };
    let Some(token) = ctx.begin_task("polypack release") else {
        return;
    };
    let generation = ctx.project_generation();
    {
        let mut running = shared.running.borrow_mut();
        running.active = true;
        running.cancelling = false;
        running.cancel = None;
    }
    ctx.refresh();
    let mut refs = Vec::new();
    if !input.global_credential.trim().is_empty() {
        refs.push(input.global_credential.clone());
    }
    for (_, reference) in &input.target_credentials {
        refs.push(reference.clone());
    }
    let shared_done = shared.clone();
    let shared_failed = shared.clone();
    let ctx_failed = ctx.clone();
    let token_done = token.clone();
    let token_failed = token.clone();
    spawn_job(
        move || load_system_vault_env(&refs),
        move |result| {
            if !ctx.project_is_current(generation) {
                reset_running(&shared_done);
                ctx.end_task(&token_done);
                return;
            }
            match result {
                Ok(vault) => {
                    start_stream_run(
                        &shared_done,
                        &ctx,
                        &sidecar,
                        &input,
                        vault,
                        generation,
                        token_done,
                    );
                }
                Err(err) => {
                    reset_running(&shared_done);
                    *shared_done.output.borrow_mut() = Some(ReleaseOutput::Vault(err));
                    ctx.end_task(&token_done);
                    ctx.refresh();
                }
            }
        },
        move || {
            reset_running(&shared_failed);
            if ctx_failed.project_is_current(generation) {
                *shared_failed.output.borrow_mut() = Some(ReleaseOutput::Local(LocalError::new(
                    E_RELEASE_0001,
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
    shared: &Rc<ReleaseShared>,
    ctx: &Ctx,
    sidecar: &crate::sidecar::Sidecar,
    input: &ReleaseArgsInput,
    vault: Option<(String, String)>,
    generation: u64,
    token: TaskToken,
) {
    let root = ctx
        .state
        .borrow()
        .project
        .as_ref()
        .map(|project| project.root.clone());
    let args = build_release_args(input);
    let (base_env, extra_path) = ctx.env_and_path();
    let env = with_vault_env(base_env, vault);
    let events: Rc<RefCell<Vec<Value>>> = Rc::new(RefCell::new(Vec::new()));
    let events_event = events.clone();
    let ctx_event = ctx.clone();
    let shared_done = shared.clone();
    let ctx_done = ctx.clone();
    let spec = StreamSpec {
        args: &args,
        cwd: root.as_deref().or_else(|| input.config.parent()),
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
                let finished = finish_release(
                    &events.borrow(),
                    outcome.success,
                    outcome.cancelled,
                    outcome.code,
                    &outcome.stderr,
                );
                *shared_done.output.borrow_mut() = Some(ReleaseOutput::Run(Box::new(finished)));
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
                *shared.output.borrow_mut() = Some(ReleaseOutput::Local(LocalError::new(
                    E_RELEASE_0001,
                    format!("无法启动 polypack release：{err}"),
                    format!("Cannot start polypack release: {err}"),
                )));
            }
            ctx.end_task(&token);
            ctx.refresh();
        }
    }
}
