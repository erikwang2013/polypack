//! OTA 清单生成与校验运行：本地参数校验、Vault 注入与 `sidecar.run_json`。

use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use libadwaita as adw;

use crate::release::{
    OTA_ARCH, OTA_OS, UpdateCheckInput, UpdateManifestInput, build_update_check_args,
    build_update_manifest_args, finish_update, load_system_vault_env, valid_channel_segment,
    with_vault_env,
};
use crate::ui::spawn_job;

use super::ota_run::resolve;
use super::{LocalError, OtaOp, OtaShared, UpdateOp, UpdateOutput};

const E_UPDATE_0001: &str = "polypack::E_UPDATE_0001";
const E_UPDATE_0002: &str = "polypack::E_UPDATE_0002";
const E_UPDATE_0004: &str = "polypack::E_UPDATE_0004";

fn set_update_output(shared: &OtaShared, op: UpdateOp, view: UpdateOutput) {
    match op {
        UpdateOp::Manifest => *shared.manifest_output.borrow_mut() = Some(view),
        UpdateOp::Check => *shared.check_output.borrow_mut() = Some(view),
    }
}

fn fail_local(shared: &Rc<OtaShared>, op: UpdateOp, err: LocalError) {
    set_update_output(shared, op, UpdateOutput::Local(err));
    shared.ctx.refresh();
}

pub(super) fn reset_running(shared: &Rc<OtaShared>) {
    let mut running = shared.running.borrow_mut();
    running.active = false;
    running.op = None;
}

pub(super) fn generate_clicked(shared: &Rc<OtaShared>) {
    if shared.running.borrow().active {
        return;
    }
    let project = shared.ctx.state.borrow().project.clone();
    let Some(project) = project else {
        fail_local(
            shared,
            UpdateOp::Manifest,
            LocalError::new(E_UPDATE_0001, "请先打开工程。", "Open a project first."),
        );
        return;
    };
    let page = &shared.page;
    let channel = page.channel_entry.text().trim().to_string();
    let version = page.version_entry.text().trim().to_string();
    let base_url = page.base_url_entry.text().trim().to_string();
    let package_text = page.package_entry.text().trim().to_string();
    let artifact = page.artifact_entry.text().trim().to_string();
    if channel.is_empty() || !valid_channel_segment(&channel) {
        fail_local(
            shared,
            UpdateOp::Manifest,
            LocalError::new(
                E_UPDATE_0001,
                format!("渠道名非法或为空：{channel:?}（不得包含 / 或 ..）"),
                format!("Invalid or empty channel: {channel:?} (no / or .. allowed)"),
            ),
        );
        return;
    }
    if version.is_empty() {
        fail_local(
            shared,
            UpdateOp::Manifest,
            LocalError::new(E_UPDATE_0001, "请填写版本。", "Enter a version."),
        );
        return;
    }
    if base_url.is_empty() {
        fail_local(
            shared,
            UpdateOp::Manifest,
            LocalError::new(
                E_UPDATE_0001,
                "请填写下载根地址（--base-url）。",
                "Enter the base URL (--base-url).",
            ),
        );
        return;
    }
    if package_text.is_empty() {
        fail_local(
            shared,
            UpdateOp::Manifest,
            LocalError::new(
                E_UPDATE_0001,
                "请填写包目录（--package-dir）。",
                "Enter the package directory (--package-dir).",
            ),
        );
        return;
    }
    if artifact.contains(['/', '\\']) {
        fail_local(
            shared,
            UpdateOp::Manifest,
            LocalError::new(
                E_UPDATE_0001,
                "产物名（--artifact）只能填文件名，不能包含路径分隔符。",
                "Artifact (--artifact) must be a filename only, without path separators.",
            ),
        );
        return;
    }
    let root = project.root.clone();
    let sig_text = page.artifact_sig_entry.text().trim().to_string();
    let artifact_signature = if sig_text.is_empty() {
        String::new()
    } else {
        resolve(&root, &sig_text).display().to_string()
    };
    let output_text = page.output_entry.text().trim().to_string();
    let output = if output_text.is_empty() {
        String::new()
    } else {
        resolve(&root, &output_text).display().to_string()
    };
    let platform_index = (page.platform_dd.selected() as usize).min(OTA_OS.len() - 1);
    let arch_index = (page.arch_dd.selected() as usize).min(OTA_ARCH.len() - 1);
    let credential = page.cred_entry.text().trim().to_string();
    let input = UpdateManifestInput {
        channel,
        version,
        notes: page.notes_entry.text().trim().to_string(),
        base_url,
        platform: OTA_OS[platform_index].to_string(),
        arch: OTA_ARCH[arch_index].to_string(),
        package_dir: resolve(&root, &package_text),
        artifact,
        artifact_signature,
        output,
        credential: credential.clone(),
        pub_date: page.pub_date_entry.text().trim().to_string(),
    };
    let args = build_update_manifest_args(&input);
    let refs = if credential.is_empty() {
        Vec::new()
    } else {
        vec![credential]
    };
    start_update(shared, UpdateOp::Manifest, args, refs, root);
}

pub(super) fn check_clicked(shared: &Rc<OtaShared>) {
    if shared.running.borrow().active {
        return;
    }
    let project = shared.ctx.state.borrow().project.clone();
    let Some(project) = project else {
        fail_local(
            shared,
            UpdateOp::Check,
            LocalError::new(E_UPDATE_0001, "请先打开工程。", "Open a project first."),
        );
        return;
    };
    let page = &shared.page;
    let manifest_text = page.check_manifest_entry.text().trim().to_string();
    if manifest_text.is_empty() {
        fail_local(
            shared,
            UpdateOp::Check,
            LocalError::new(
                E_UPDATE_0001,
                "请填写清单路径（--manifest）。",
                "Enter the manifest path (--manifest).",
            ),
        );
        return;
    }
    let root = project.root.clone();
    let signature_text = page.check_sig_entry.text().trim().to_string();
    let signature = if signature_text.is_empty() {
        String::new()
    } else {
        resolve(&root, &signature_text).display().to_string()
    };
    let trust_root = page.trust_root_entry.text().trim().to_string();
    if !signature.is_empty() && trust_root.is_empty() {
        fail_local(
            shared,
            UpdateOp::Check,
            LocalError::new(
                E_UPDATE_0002,
                "提供签名路径时必须同时填写信任根引用（--trust-root）。",
                "A trust root reference (--trust-root) is required when a signature path is given.",
            )
            .with_hint(
                "在「签名与凭据」页准备对应凭据引用（如 keyring:... / env:... / vault:...）。",
                "Prepare the matching reference on Signing & Credentials (e.g. keyring:... / env:... / vault:...).",
            ),
        );
        return;
    }
    let input = UpdateCheckInput {
        manifest: resolve(&root, &manifest_text),
        signature,
        trust_root: trust_root.clone(),
    };
    let args = build_update_check_args(&input);
    let refs = if trust_root.is_empty() {
        Vec::new()
    } else {
        vec![trust_root]
    };
    start_update(shared, UpdateOp::Check, args, refs, root);
}

fn start_update(
    shared: &Rc<OtaShared>,
    op: UpdateOp,
    args: Vec<String>,
    refs: Vec<String>,
    cwd: PathBuf,
) {
    if shared.running.borrow().active {
        return;
    }
    let ctx = shared.ctx.clone();
    if !ctx.require_saved_project() {
        return;
    }
    let sidecar = match ctx.sidecar() {
        Ok(sidecar) => sidecar,
        Err(err) => {
            fail_local(
                shared,
                op,
                LocalError::new(
                    E_UPDATE_0004,
                    format!("无法定位 sidecar：{err}"),
                    format!("Cannot locate sidecar: {err}"),
                ),
            );
            return;
        }
    };
    let label = match op {
        UpdateOp::Manifest => "polypack update manifest",
        UpdateOp::Check => "polypack update check",
    };
    let Some(token) = ctx.begin_task(label) else {
        return;
    };
    let generation = ctx.project_generation();
    {
        let mut running = shared.running.borrow_mut();
        running.active = true;
        running.op = Some(match op {
            UpdateOp::Manifest => OtaOp::Manifest,
            UpdateOp::Check => OtaOp::Check,
        });
    }
    ctx.refresh();
    let shared_done = shared.clone();
    let shared_failed = shared.clone();
    let ctx_failed = ctx.clone();
    let ctx_vault = ctx.clone();
    let token_vault = token.clone();
    let token_inner_done = token.clone();
    let token_inner_panic = token.clone();
    let token_failed = token;
    spawn_job(
        move || load_system_vault_env(&refs),
        move |result| {
            if !ctx_vault.project_is_current(generation) {
                reset_running(&shared_done);
                ctx_vault.end_task(&token_vault);
                return;
            }
            match result {
                Ok(vault) => {
                    let (base_env, extra_path) = ctx_vault.env_and_path();
                    let env = with_vault_env(base_env, vault);
                    let shared_run = shared_done.clone();
                    let shared_panic = shared_done.clone();
                    let ctx_done = shared_done.ctx.clone();
                    let ctx_panic = ctx_done.clone();
                    spawn_job(
                        move || sidecar.run_json(&args, Some(&cwd), &env, &extra_path),
                        move |result| {
                            let current = ctx_done.project_is_current(generation);
                            reset_running(&shared_run);
                            if current {
                                let view = match result {
                                    Ok(output) => UpdateOutput::Run {
                                        op,
                                        finished: Box::new(finish_update(
                                            &output.events,
                                            output.success,
                                            false,
                                            output.code,
                                            &output.stderr,
                                        )),
                                    },
                                    Err(err) => UpdateOutput::Local(LocalError::new(
                                        E_UPDATE_0004,
                                        format!("无法运行 polypack update：{err}"),
                                        format!("Cannot run polypack update: {err}"),
                                    )),
                                };
                                set_update_output(&shared_run, op, view);
                            }
                            ctx_done.end_task(&token_inner_done);
                            ctx_done.refresh();
                        },
                        move || {
                            let current = ctx_panic.project_is_current(generation);
                            reset_running(&shared_panic);
                            if current {
                                set_update_output(
                                    &shared_panic,
                                    op,
                                    UpdateOutput::Local(LocalError::new(
                                        E_UPDATE_0004,
                                        "update 后台任务失败。",
                                        "Update background task failed.",
                                    )),
                                );
                            }
                            ctx_panic.end_task(&token_inner_panic);
                            ctx_panic.refresh();
                        },
                    );
                }
                Err(err) => {
                    reset_running(&shared_done);
                    set_update_output(&shared_done, op, UpdateOutput::Vault(err));
                    ctx_vault.end_task(&token_vault);
                    ctx_vault.refresh();
                }
            }
        },
        move || {
            let current = ctx_failed.project_is_current(generation);
            reset_running(&shared_failed);
            if current {
                set_update_output(
                    &shared_failed,
                    op,
                    UpdateOutput::Local(LocalError::new(
                        E_UPDATE_0004,
                        "读取系统钥匙串的后台任务失败。",
                        "Background keychain task failed.",
                    )),
                );
            }
            ctx_failed.end_task(&token_failed);
            ctx_failed.refresh();
        },
    );
}
