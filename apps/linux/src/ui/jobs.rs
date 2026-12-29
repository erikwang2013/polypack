//! 后台任务与跨页面动作：线程调度、工程打开、体检/目标/版本刷新与配置校验。

use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use adw::glib;
use libadwaita as adw;

use crate::project::{OpenedProject, open_config, open_folder};
use crate::settings as app_settings;
use crate::ui::{AppState, Ctx, POLL_MS, widgets};

mod refresh;
pub use refresh::{reload_cli_version, reload_doctor, reload_targets, run_validation};

/// 在工作线程执行 `work`，完成后回主线程调用 `done`；工作线程 panic 或异常断开时调用 `failed`。
pub fn spawn_job<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(T) + 'static,
    failed: impl FnOnce() + 'static,
) {
    let (tx, rx) = mpsc::channel::<Result<T, ()>>();
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).map_err(|_| ());
        let _ = tx.send(result);
    });
    let mut done = Some(done);
    let mut failed = Some(failed);
    glib::timeout_add_local(Duration::from_millis(POLL_MS), move || {
        match rx.try_recv() {
            Ok(Ok(value)) => {
                if let Some(callback) = done.take() {
                    callback(value);
                }
                glib::ControlFlow::Break
            }
            Ok(Err(())) | Err(mpsc::TryRecvError::Disconnected) => {
                if let Some(callback) = failed.take() {
                    callback();
                }
                glib::ControlFlow::Break
            }
            Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        }
    });
}

pub(super) fn job_failed_text(ctx: &Ctx) -> String {
    ctx.t_or(
        "job.failed",
        "后台任务异常中断",
        "Background task failed unexpectedly",
    )
}

/// 历史状态字符串 → 本地化文案。
pub fn status_text(state: &AppState, status: &str) -> String {
    match status {
        "success" => state.tr("history.status_success"),
        "warning" => state.tr("history.status_warning"),
        "failed" => state.tr("history.status_failed"),
        other => other.to_string(),
    }
}

/// sidecar 失败时的可读描述：优先 stderr 稳定错误码，否则退回 stderr 尾部 / 退出码。
pub fn sidecar_failure_text(ctx: &Ctx, stderr: &str, code: Option<i32>) -> String {
    if let Some(diag) = crate::error_codes::parse_stderr_diagnostic(stderr) {
        let mut lines = Vec::new();
        if let Some(info) = ctx.describe(&diag.code) {
            lines.push(format!("{}（{}）", info.title, diag.code));
            lines.push(format!(
                "{}：{}",
                ctx.t_or("error.suggested_action", "建议动作", "Suggested action"),
                widgets::action_text(ctx, &info.action)
            ));
        } else {
            lines.push(diag.code.clone());
        }
        lines.push(crate::ui::diagnostics::scrub(ctx, &diag.message));
        return lines.join("\n");
    }
    let tail = crate::ui::diagnostics::scrub(ctx, stderr.trim());
    if tail.is_empty() {
        format!("polypack 退出码 {:?}", code)
    } else {
        tail
    }
}

/// 保存进行中时阻止切换工程并提示等待。
fn blocked_by_save(ctx: &Ctx) -> bool {
    if !ctx.state.borrow().project_save.saving() {
        return false;
    }
    let heading = ctx.tr("error.title");
    let body = ctx.t_or(
        "project.open_saving",
        "正在保存当前工程，请等待保存完成后再打开其他工程。",
        "Saving the current project; wait for the save to finish before opening another project.",
    );
    ctx.show_message(&heading, &body);
    true
}

/// 打开工程并切到「项目」页；有未保存修改或活动任务时先确认放弃/取消。
pub fn open_project_path(ctx: &Ctx, path: &Path, from_folder: bool) {
    if blocked_by_save(ctx) {
        return;
    }
    let dirty = ctx.state.borrow().project_dirty;
    let active = ctx.has_active_tasks();
    if dirty || active {
        let path_buf = path.to_path_buf();
        let ctx_confirm = ctx.clone();
        let (heading, body) = if active {
            (
                ctx.t_or(
                    "project.open_active_title",
                    "取消当前任务并切换工程？",
                    "Cancel the running task and switch projects?",
                ),
                ctx.t_or(
                    "project.open_active_body",
                    "切换工程会取消正在运行的任务，且当前工程尚未保存的修改会被丢弃。",
                    "Switching projects cancels the running task and discards any unsaved changes in the current project.",
                ),
            )
        } else {
            (
                ctx.t_or(
                    "project.open_dirty_title",
                    "放弃未保存的修改并打开其他工程？",
                    "Discard unsaved changes and open another project?",
                ),
                ctx.t_or(
                    "project.open_dirty_body",
                    "当前工程有尚未保存的修改，打开其他工程会丢弃这些修改。",
                    "The current project has unsaved changes that will be lost if you open another project.",
                ),
            )
        };
        let confirm_label = ctx.t_or("project.open_discard", "放弃并打开", "Discard and open");
        let cancel_label = ctx.tr("common.cancel");
        widgets::confirm(
            &ctx.window,
            &heading,
            &body,
            &confirm_label,
            &cancel_label,
            true,
            move || open_project_path_force(&ctx_confirm, &path_buf, from_folder),
        );
        return;
    }
    open_project_path_force(ctx, path, from_folder);
}

fn open_project_path_force(ctx: &Ctx, path: &Path, from_folder: bool) {
    if blocked_by_save(ctx) {
        return;
    }
    let opened = if from_folder {
        open_folder(path)
    } else {
        open_config(path)
    };
    match opened {
        Ok(project) => {
            adopt_project(ctx, project, from_folder);
            ctx.navigate("project");
        }
        Err(err) => {
            let heading = ctx.tr("error.title");
            ctx.show_message(&heading, &err);
        }
    }
}

/// 启动恢复：仅在已完成引导且 `startup=restore` 时打开上次工程，返回启动后应导航的页面；失败静默停留首页。
pub fn startup_restore(ctx: &Ctx) -> &'static str {
    let selection = {
        let state = ctx.state.borrow();
        if state.onboarding_active {
            return "home";
        }
        app_settings::startup_selection(&state.settings)
    };
    let Some(entry) = selection else {
        return "home";
    };
    let path = std::path::PathBuf::from(&entry.path);
    let opened = if entry.config {
        open_config(&path)
    } else {
        open_folder(&path)
    };
    match opened {
        Ok(project) => {
            adopt_project(ctx, project, !entry.config);
            "project"
        }
        Err(_) => "home",
    }
}

/// 写入打开的工程（取消活动任务、递增工程代次、记录最近项目并刷新）。
pub fn adopt_project(ctx: &Ctx, project: OpenedProject, from_folder: bool) {
    let recent = if from_folder {
        project.root.to_string_lossy().to_string()
    } else {
        project.config_path.to_string_lossy().to_string()
    };
    ctx.cancels.cancel_all();
    crate::cancel::cancel_all_oneshots();
    {
        let mut state = ctx.state.borrow_mut();
        state.project = Some(project);
        state.project_generation = state.project_generation.wrapping_add(1);
        state.doctor = None;
        state.doctor_error = None;
        state.doctor_loading = false;
        state.validation = None;
        state.validation_error = None;
        state.validation_loading = false;
        state.project_dirty = false;
        state.project_save.invalidate();
    }
    let config = !from_folder;
    let recent_saved = &recent;
    if let Err(err) = ctx.update_settings(move |settings| {
        app_settings::record_recent(settings, recent_saved, config);
        settings.last_project = Some(app_settings::RecentProject {
            path: recent_saved.clone(),
            config,
        });
    }) {
        let heading = ctx.tr("error.title");
        let body = ctx
            .t_or(
                "project.persist_failed",
                "无法保存最近项目：{err}",
                "Cannot save recent project: {err}",
            )
            .replace("{err}", &err);
        ctx.show_message(&heading, &body);
    }
    ctx.refresh();
    run_validation(ctx);
    reload_doctor(ctx);
    reload_targets(ctx, None, false);
}
