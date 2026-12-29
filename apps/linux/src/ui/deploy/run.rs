//! 部署页交互：配置/目录选择、运行 dry-run 校验（未保存先保存、缺配置/缺目录本地拦截）。

use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::deploy::{
    DEFAULT_STATIC_DIR, build_deploy_args, default_config_path, finish_deploy, resolve_project_path,
};
use crate::ui::release::LocalError;
use crate::ui::spawn_job;
use crate::ui::task_gate::TaskToken;

use super::{
    DeployShared, E_DEPLOY_0001, OutputView, apply_template, config_path, load_from_disk,
    mark_dirty, project_root, save_config, switch_to_form, switch_to_raw,
};

fn choose_config(shared: &Rc<DeployShared>) {
    let chooser = gtk::FileDialog::new();
    chooser.set_title(&shared.ctx.t_or(
        "deploy.choose_config_title",
        "选择 LIFF 配置",
        "Choose LIFF config",
    ));
    chooser.set_modal(true);
    let shared_pick = shared.clone();
    chooser.open(
        Some(&shared.ctx.window),
        None::<&adw::gio::Cancellable>,
        move |result| {
            if let Ok(file) = result
                && let Some(path) = file.path()
            {
                shared_pick.suppress.set(true);
                shared_pick
                    .page
                    .config_entry
                    .set_text(&path.display().to_string());
                shared_pick.suppress.set(false);
                load_from_disk(&shared_pick);
                shared_pick.ctx.refresh();
            }
        },
    );
}

pub(crate) fn choose_dir(shared: &Rc<DeployShared>, auto_run: bool) {
    let chooser = gtk::FileDialog::new();
    chooser.set_title(&shared.ctx.tr("deploy.static_dir"));
    chooser.set_modal(true);
    let shared_pick = shared.clone();
    chooser.select_folder(
        Some(&shared.ctx.window),
        None::<&adw::gio::Cancellable>,
        move |result| {
            if let Ok(file) = result
                && let Some(path) = file.path()
            {
                let text = match project_root(&shared_pick.ctx) {
                    Some(root) => path
                        .strip_prefix(&root)
                        .map(|rel| rel.display().to_string())
                        .unwrap_or_else(|_| path.display().to_string()),
                    None => path.display().to_string(),
                };
                shared_pick.page.dir_entry.set_text(&text);
                if auto_run {
                    run_clicked(&shared_pick);
                }
            }
        },
    );
}

pub(crate) fn run_clicked(shared: &Rc<DeployShared>) {
    if shared.running.get() {
        return;
    }
    let ctx = shared.ctx.clone();
    *shared.output.borrow_mut() = None;
    let Some(root) = project_root(&ctx) else {
        *shared.output.borrow_mut() = Some(OutputView::Local(LocalError::new(
            E_DEPLOY_0001,
            "请先打开工程。",
            "Open a project first.",
        )));
        ctx.refresh();
        return;
    };
    if !ctx.require_saved_project() {
        return;
    }
    if shared.dirty.get() && !save_config(shared) {
        ctx.refresh();
        return;
    }
    let config = config_path(shared, &root);
    if !config.is_file() {
        *shared.output.borrow_mut() = Some(OutputView::MissingConfig(config));
        ctx.refresh();
        return;
    }
    let dir_text = shared.page.dir_entry.text().trim().to_string();
    let dir = if dir_text.is_empty() {
        root.join(DEFAULT_STATIC_DIR)
    } else {
        resolve_project_path(&root, &dir_text)
    };
    if !dir.is_dir() {
        *shared.output.borrow_mut() = Some(OutputView::MissingDir(dir));
        ctx.refresh();
        return;
    }
    let sidecar = match ctx.sidecar() {
        Ok(sidecar) => sidecar,
        Err(err) => {
            *shared.output.borrow_mut() = Some(OutputView::Local(LocalError::new(
                E_DEPLOY_0001,
                format!("无法定位 sidecar：{err}"),
                format!("Cannot locate sidecar: {err}"),
            )));
            ctx.refresh();
            return;
        }
    };
    let Some(token) = ctx.begin_task("polypack deploy") else {
        return;
    };
    let generation = ctx.project_generation();
    let args = build_deploy_args(&dir, &config);
    let (env, extra_path) = ctx.env_and_path();
    shared.running.set(true);
    ctx.refresh();
    let shared_done = shared.clone();
    let shared_failed = shared.clone();
    let ctx_failed = ctx.clone();
    let token_done = token.clone();
    let token_failed: TaskToken = token;
    spawn_job(
        move || sidecar.run_json(&args, Some(&root), &env, &extra_path),
        move |result| {
            shared_done.running.set(false);
            if ctx.project_is_current(generation) {
                let view = match result {
                    Ok(output) => OutputView::Run(Box::new(finish_deploy(
                        &output.events,
                        output.success,
                        false,
                        output.code,
                        &output.stderr,
                    ))),
                    Err(err) => OutputView::Local(LocalError::new(
                        E_DEPLOY_0001,
                        format!("无法运行 polypack deploy：{err}"),
                        format!("Cannot run polypack deploy: {err}"),
                    )),
                };
                *shared_done.output.borrow_mut() = Some(view);
            }
            ctx.end_task(&token_done);
            shared_done.ctx.refresh();
        },
        move || {
            shared_failed.running.set(false);
            if ctx_failed.project_is_current(generation) {
                *shared_failed.output.borrow_mut() = Some(OutputView::Local(LocalError::new(
                    E_DEPLOY_0001,
                    "部署后台任务失败。",
                    "Deploy background task failed.",
                )));
            }
            ctx_failed.end_task(&token_failed);
            ctx_failed.refresh();
        },
    );
}

pub(super) fn wire(shared: &Rc<DeployShared>) {
    {
        let shared_btn = shared.clone();
        shared.page.save_btn.connect_clicked(move |_| {
            save_config(&shared_btn);
            shared_btn.ctx.refresh();
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.reset_btn.connect_clicked(move |_| {
            if let Some(root) = project_root(&shared_btn.ctx) {
                shared_btn.suppress.set(true);
                shared_btn
                    .page
                    .config_entry
                    .set_text(&default_config_path(&root).display().to_string());
                shared_btn.page.dir_entry.set_text(DEFAULT_STATIC_DIR);
                shared_btn.suppress.set(false);
                load_from_disk(&shared_btn);
            }
            *shared_btn.output.borrow_mut() = None;
            shared_btn.ctx.refresh();
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.template_btn.connect_clicked(move |_| {
            apply_template(&shared_btn);
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.config_btn.connect_clicked(move |_| {
            choose_config(&shared_btn);
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.config_entry.connect_activate(move |_| {
            load_from_disk(&shared_btn);
            shared_btn.ctx.refresh();
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.raw_toggle.connect_toggled(move |btn| {
            if btn.is_active() && !shared_btn.raw_mode.get() {
                switch_to_raw(&shared_btn);
            }
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.form_toggle.connect_toggled(move |btn| {
            if btn.is_active() && shared_btn.raw_mode.get() {
                switch_to_form(&shared_btn);
            }
        });
    }
    for entry in [
        shared.page.liff_id_entry.clone(),
        shared.page.endpoint_entry.clone(),
        shared.page.channel_id_entry.clone(),
        shared.page.scopes_entry.clone(),
    ] {
        let shared_edit = shared.clone();
        entry.connect_changed(move |_| {
            mark_dirty(&shared_edit);
        });
    }
    {
        let shared_edit = shared.clone();
        shared.page.raw_view.buffer().connect_changed(move |_| {
            mark_dirty(&shared_edit);
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.dir_btn.connect_clicked(move |_| {
            choose_dir(&shared_btn, false);
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.run_btn.connect_clicked(move |_| {
            run_clicked(&shared_btn);
        });
    }
}
