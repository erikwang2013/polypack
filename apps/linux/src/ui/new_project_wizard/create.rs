//! 新建项目向导 · 创建动作：校验、异步 `init`、结果页与失败提示。

use std::path::PathBuf;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::new_project::{self, InitReport};
use crate::toolbox::{self, CliFailure};
use crate::ui::toolbox::common;
use crate::ui::{Ctx, spawn_job, widgets};

use super::{FormState, OnCreated};

pub(super) struct CreateUi {
    pub ctx: Ctx,
    pub state: Rc<FormState>,
    pub dialog: adw::glib::WeakRef<adw::Dialog>,
    pub name_entry: gtk::Entry,
    pub version_entry: gtk::Entry,
    pub force_check: gtk::CheckButton,
    pub status_label: gtk::Label,
    pub error_box: gtk::Box,
    pub refresh: Rc<dyn Fn()>,
    pub stack: gtk::Stack,
    pub result_box: gtk::Box,
    pub on_created: OnCreated,
    pub create_btn: gtk::Button,
}

pub(super) fn wire(ui: CreateUi) {
    let CreateUi {
        ctx,
        state,
        dialog: dialog_weak,
        name_entry,
        version_entry,
        force_check,
        status_label,
        error_box,
        refresh,
        stack,
        result_box,
        on_created,
        create_btn,
    } = ui;
    create_btn.connect_clicked(move |_| {
        if state.running.get() || state.completed.get() {
            return;
        }
        let raw_name = name_entry.text().to_string();
        let raw_version = version_entry.text().to_string();
        if new_project::validate_name(&raw_name).is_err()
            || new_project::validate_version(&raw_version).is_err()
        {
            refresh();
            return;
        }
        let name = raw_name.trim().to_string();
        let version = raw_version.trim().to_string();
        let Some(dir) = state.dir.borrow().clone() else {
            refresh();
            return;
        };
        if new_project::check_target_dir(&dir).is_err() {
            refresh();
            return;
        }
        let template = state.template.get();
        let force = force_check.is_active();
        if !new_project::conflicts(&dir, template).is_empty() && !force {
            refresh();
            return;
        }
        let sidecar = match ctx.sidecar() {
            Ok(sidecar) => sidecar,
            Err(err) => {
                widgets::clear_box(&error_box);
                common::append_failure(
                    &ctx,
                    &error_box,
                    "创建失败",
                    "Create failed",
                    &CliFailure {
                        message: err,
                        ..Default::default()
                    },
                    None,
                );
                return;
            }
        };
        let args = new_project::init_args(template, &name, &version, &dir, force);
        let (env, path) = ctx.env_and_path();
        widgets::clear_box(&error_box);
        status_label.set_text(&ctx.t_or(
            "new_project.running",
            "正在创建项目…",
            "Creating project…",
        ));
        state.running.set(true);
        refresh();

        let ctx_done = ctx.clone();
        let ctx_fail = ctx.clone();
        let state_done = state.clone();
        let state_fail = state.clone();
        let status_done = status_label.clone();
        let status_fail = status_label.clone();
        let error_done = error_box.clone();
        let error_fail = error_box.clone();
        let refresh_done = refresh.clone();
        let refresh_fail = refresh.clone();
        let dialog_done = dialog_weak.clone();
        let stack_done = stack.clone();
        let result_done = result_box.clone();
        let on_created_done = on_created.clone();
        let dir_done = dir.clone();
        spawn_job(
            move || sidecar.run_json(&args, None, &env, &path),
            move |result| {
                state_done.running.set(false);
                status_done.set_text("");
                match result {
                    Ok(output) if output.success => {
                        let report = InitReport::from_output(&output);
                        let root = report
                            .as_ref()
                            .map(|report| PathBuf::from(&report.root))
                            .filter(|path| !path.as_os_str().is_empty())
                            .unwrap_or_else(|| dir_done.clone());
                        let files = report
                            .as_ref()
                            .map(|report| report.files.clone())
                            .unwrap_or_default();
                        state_done.completed.set(true);
                        render_result(
                            &ctx_done,
                            &result_done,
                            &stack_done,
                            &dialog_done,
                            &on_created_done,
                            root,
                            files,
                        );
                        refresh_done();
                    }
                    Ok(output) => {
                        let failure =
                            toolbox::failure_from(&output.events, &output.stderr, output.code);
                        widgets::clear_box(&error_done);
                        common::append_failure(
                            &ctx_done,
                            &error_done,
                            "创建失败",
                            "Create failed",
                            &failure,
                            None,
                        );
                        refresh_done();
                    }
                    Err(err) => {
                        widgets::clear_box(&error_done);
                        common::append_failure(
                            &ctx_done,
                            &error_done,
                            "创建失败",
                            "Create failed",
                            &CliFailure {
                                message: err,
                                ..Default::default()
                            },
                            None,
                        );
                        refresh_done();
                    }
                }
            },
            move || {
                state_fail.running.set(false);
                status_fail.set_text("");
                widgets::clear_box(&error_fail);
                common::append_failure(
                    &ctx_fail,
                    &error_fail,
                    "创建失败",
                    "Create failed",
                    &common::job_failed(&ctx_fail),
                    None,
                );
                refresh_fail();
            },
        );
    });
}

fn render_result(
    ctx: &Ctx,
    result_box: &gtk::Box,
    stack: &gtk::Stack,
    dialog: &adw::glib::WeakRef<adw::Dialog>,
    on_created: &OnCreated,
    root: PathBuf,
    files: Vec<String>,
) {
    widgets::clear_box(result_box);
    result_box.append(&widgets::heading(&ctx.t_or(
        "new_project.done_title",
        "项目已创建",
        "Project created",
    )));
    result_box.append(&widgets::wrap(&format!(
        "{}: {}",
        ctx.t_or("new_project.location", "保存位置", "Location"),
        root.display()
    )));
    result_box.append(&widgets::title(&ctx.t_or(
        "new_project.files_title",
        "已创建文件",
        "Created files",
    )));
    let view = widgets::text_view(true);
    widgets::set_buffer_text(&view, &files.join("\n"));
    result_box.append(&widgets::scrolled_text(&view, 140));
    let enter_btn =
        gtk::Button::with_label(&ctx.t_or("new_project.enter", "进入项目", "Open project"));
    enter_btn.add_css_class("suggested");
    enter_btn.set_halign(gtk::Align::End);
    let dialog_enter = dialog.clone();
    let root_enter = root;
    let on_created_enter = on_created.clone();
    let ctx_enter = ctx.clone();
    enter_btn.connect_clicked(move |_| {
        if let Some(dialog) = dialog_enter.upgrade() {
            dialog.close();
        }
        on_created_enter(&ctx_enter, &root_enter);
    });
    result_box.append(&enter_btn);
    stack.set_visible_child_name("result");
}
