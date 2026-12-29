//! OTA 回滚：确认框、后台原子复制版本清单与签名为 latest.json / latest.json.sig。

use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use libadwaita as adw;

use crate::release::{DEFAULT_UPDATES_DIR, rollback_selected};
use crate::ui::spawn_job;
use crate::ui::widgets;

use super::ota_ops::reset_running;
use super::ota_run::resolve;
use super::{LocalError, OtaOp, OtaShared, VersionOutput};

const E_UPDATE_0004: &str = "polypack::E_UPDATE_0004";

pub(super) fn rollback_clicked(shared: &Rc<OtaShared>) {
    if shared.running.borrow().active {
        return;
    }
    let Some(version) = shared.selected_version.borrow().clone() else {
        return;
    };
    if version.is_latest || !version.has_signature {
        return;
    }
    let project = shared.ctx.state.borrow().project.clone();
    let Some(project) = project else {
        return;
    };
    let updates_text = shared.page.updates_entry.text().trim().to_string();
    let updates_root = if updates_text.is_empty() {
        project.root.join(DEFAULT_UPDATES_DIR)
    } else {
        resolve(&project.root, &updates_text)
    };
    let manifest = version.manifest.clone();
    let ctx = shared.ctx.clone();
    let heading = ctx.t_or(
        "release.rollback_confirm_title",
        "确认回滚为 latest.json？",
        "Roll back to latest.json?",
    );
    let file_name = manifest
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    let body = format!(
        "{}\n{}\n{}",
        if ctx.state.borrow().lang() == "en" {
            format!(
                "Will copy {} and {}.sig bytes verbatim to latest.json and latest.json.sig (same signature, no re-signing).",
                file_name, file_name
            )
        } else {
            format!(
                "将把 {file_name} 与 {file_name}.sig 的字节原样复制为 latest.json 与 latest.json.sig（签名随字节复用，不重新签名）。"
            )
        },
        ctx.t_or(
            "release.rollback_confirm_downgrade",
            "客户端需允许降级或改用回滚渠道；下次发布请提升 patch 版本。",
            "Clients must allow downgrades or switch channels; bump the patch version on the next release.",
        ),
        ctx.t_or(
            "release.rollback_confirm_upload",
            "latest.json 与 latest.json.sig 需由你手动上传到分发位置。",
            "Upload latest.json and latest.json.sig to your distribution manually.",
        )
    );
    let confirm_label = ctx.t_or(
        "release.ota_rollback",
        "回滚为 latest.json",
        "Roll back to latest.json",
    );
    let cancel_label = ctx.tr("common.cancel");
    let shared_confirm = shared.clone();
    widgets::confirm(
        &ctx.window,
        &heading,
        &body,
        &confirm_label,
        &cancel_label,
        true,
        move || {
            start_rollback(&shared_confirm, updates_root, manifest);
        },
    );
}

fn start_rollback(shared: &Rc<OtaShared>, updates_root: PathBuf, manifest: PathBuf) {
    if shared.running.borrow().active {
        return;
    }
    let Some(token) = shared.ctx.begin_task("polypack update rollback") else {
        return;
    };
    let generation = shared.ctx.project_generation();
    {
        let mut running = shared.running.borrow_mut();
        running.active = true;
        running.op = Some(OtaOp::Rollback);
    }
    shared.ctx.refresh();
    let shared_done = shared.clone();
    let shared_failed = shared.clone();
    let ctx_failed = shared.ctx.clone();
    let token_done = token.clone();
    let token_failed = token;
    spawn_job(
        move || rollback_selected(&updates_root, &manifest),
        move |result| {
            let current = shared_done.ctx.project_is_current(generation);
            reset_running(&shared_done);
            if current {
                let view = match result {
                    Ok(result) => VersionOutput::RolledBack(result),
                    Err(err) => VersionOutput::RollbackFailed(err),
                };
                *shared_done.versions_output.borrow_mut() = Some(view);
            }
            shared_done.ctx.end_task(&token_done);
            shared_done.ctx.refresh();
        },
        move || {
            let current = ctx_failed.project_is_current(generation);
            reset_running(&shared_failed);
            if current {
                *shared_failed.versions_output.borrow_mut() =
                    Some(VersionOutput::Local(LocalError::new(
                        E_UPDATE_0004,
                        "回滚后台任务失败。",
                        "Rollback background task failed.",
                    )));
            }
            ctx_failed.end_task(&token_failed);
            ctx_failed.refresh();
        },
    );
}
