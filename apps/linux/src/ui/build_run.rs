//! 构建执行：launch 参数、事件轮询、结果收敛、终态通知与启动失败诊断。

use std::sync::mpsc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use libadwaita as adw;
use serde_json::Value;

use crate::build_plan::build_args;
use crate::build_state::{BuildOutcome, BuildUiState, Failure, TaskStatus};
use crate::project::OpenedProject;
use crate::sidecar::StreamOutcome;
use crate::ui::{POLL_MS, widgets};

use super::build::BuildShared;
use super::build_output::refresh_output;

impl BuildShared {
    pub(crate) fn start_build(&self) {
        if self.running.borrow().active {
            return;
        }
        let ctx = &self.ctx;
        let Some(project) = ctx.state.borrow().project.clone() else {
            let heading = ctx.tr("error.title");
            ctx.show_message(
                &heading,
                &ctx.t_or(
                    "build.no_project",
                    "请先打开工程。",
                    "Open a project first.",
                ),
            );
            return;
        };
        if !ctx.require_saved_project() {
            return;
        }
        let sidecar = match ctx.sidecar() {
            Ok(sidecar) => sidecar,
            Err(err) => {
                self.fail_launch(&project, &err);
                return;
            }
        };
        let Some(plan) = self.current_plan() else {
            return;
        };
        if !plan.workspace && !plan.all_reachable && plan.targets.is_empty() {
            let heading = ctx.tr("error.title");
            ctx.show_message(
                &heading,
                &ctx.t_or(
                    "build.no_targets_selected",
                    "请至少选择一个目标",
                    "Select at least one target",
                ),
            );
            return;
        }
        let Some(token) = ctx.begin_task("polypack build") else {
            return;
        };
        let generation = ctx.project_generation();
        let args = build_args(&plan);
        *self.ui_state.borrow_mut() = BuildUiState::new();
        self.last_log.borrow_mut().clear();
        self.durations.borrow_mut().clear();
        self.digests.borrow_mut().clear();
        widgets::set_buffer_text(&self.page.log_view, "");
        widgets::clear_box(&self.page.result_box);
        {
            let mut r = self.running.borrow_mut();
            r.active = true;
            r.cancelling = false;
            r.cancel = None;
        }
        {
            let ui = self.ui_state.borrow().clone();
            refresh_output(self, &ui, true, false, true);
        }
        self.update_controls();

        let (env, path) = ctx.env_and_path();
        let (process, rx) = match sidecar.spawn_stream(&args, Some(&project.root), &env, &path) {
            Ok(started) => started,
            Err(err) => {
                ctx.end_task(&token);
                {
                    let mut r = self.running.borrow_mut();
                    r.active = false;
                    r.cancel = None;
                }
                self.fail_launch(&project, &err);
                return;
            }
        };
        let cancel_handle = process.cancel_handle();
        ctx.cancels
            .register_labeled("polypack build", cancel_handle.clone());
        self.running.borrow_mut().cancel = Some(cancel_handle);

        let (done_tx, done_rx) = mpsc::channel::<StreamOutcome>();
        std::thread::spawn(move || {
            let outcome = process.wait();
            let _ = done_tx.send(outcome);
        });

        let shared = self.clone();
        let started = Instant::now();
        adw::glib::timeout_add_local(Duration::from_millis(POLL_MS), move || {
            let ctx_p = shared.ctx.clone();
            let current = ctx_p.project_is_current(generation);
            let mut changed = false;
            let elapsed_ms = started.elapsed().as_millis() as u64;
            let mut ui = shared.ui_state.borrow_mut();
            for value in rx.try_iter() {
                if !current {
                    continue;
                }
                record_packaged_duration(&shared, &value, elapsed_ms);
                ui.apply(&value);
                changed = true;
            }
            match done_rx.try_recv() {
                Ok(stream) => {
                    let handle = shared.running.borrow().cancel.clone();
                    let cancelled = stream.cancelled
                        || handle
                            .as_ref()
                            .is_some_and(crate::sidecar::CancelHandle::is_cancelled);
                    if let Some(handle) = &handle {
                        ctx_p.cancels.release(handle);
                    }
                    let current = ctx_p.project_is_current(generation);
                    for value in rx.try_iter() {
                        if !current {
                            continue;
                        }
                        record_packaged_duration(&shared, &value, elapsed_ms);
                        ui.apply(&value);
                    }
                    if !current {
                        drop(ui);
                        ctx_p.end_task(&token);
                        shared.reset_stale();
                        shared.update_controls();
                        ctx_p.refresh();
                        return adw::glib::ControlFlow::Break;
                    }
                    let ok = stream.success && !cancelled;
                    ui.finish(ok, stream.code, &stream.stderr, cancelled);
                    let total_ms = started.elapsed().as_millis() as u64;
                    // shortcut: 事件无时间戳，目标耗时取 packaged 轮询时刻，缺失时回退整体耗时。
                    {
                        let mut durations = shared.durations.borrow_mut();
                        for target in &ui.targets {
                            durations.entry(target.id.clone()).or_insert(total_ms);
                        }
                        for artifact in &ui.artifacts {
                            if !artifact.target.is_empty() {
                                durations.entry(artifact.target.clone()).or_insert(total_ms);
                            }
                        }
                    }
                    drop(ui);
                    ctx_p.end_task(&token);
                    {
                        let mut r = shared.running.borrow_mut();
                        r.active = false;
                        r.cancelling = false;
                        r.cancel = None;
                    }
                    let finished = shared.ui_state.borrow().clone();
                    refresh_output(&shared, &finished, false, false, true);
                    shared.update_controls();
                    shared.notify_result(&project, &finished);
                    ctx_p.refresh();
                    adw::glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => {
                    drop(ui);
                    if changed {
                        let snapshot = shared.ui_state.borrow().clone();
                        let cancelling = shared.running.borrow().cancelling;
                        refresh_output(&shared, &snapshot, true, cancelling, false);
                    }
                    adw::glib::ControlFlow::Continue
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    let handle = shared.running.borrow().cancel.clone();
                    let cancelled = shared.running.borrow().cancelling
                        || handle
                            .as_ref()
                            .is_some_and(crate::sidecar::CancelHandle::is_cancelled);
                    if let Some(handle) = &handle {
                        ctx_p.cancels.release(handle);
                    }
                    let current = ctx_p.project_is_current(generation);
                    for value in rx.try_iter() {
                        if !current {
                            continue;
                        }
                        record_packaged_duration(&shared, &value, elapsed_ms);
                        ui.apply(&value);
                    }
                    if !current {
                        drop(ui);
                        ctx_p.end_task(&token);
                        shared.reset_stale();
                        shared.update_controls();
                        ctx_p.refresh();
                        return adw::glib::ControlFlow::Break;
                    }
                    ui.finish(
                        false,
                        None,
                        &ctx_p.t_or(
                            "job.failed",
                            "后台任务异常中断",
                            "Background task failed unexpectedly",
                        ),
                        cancelled,
                    );
                    drop(ui);
                    ctx_p.end_task(&token);
                    {
                        let mut r = shared.running.borrow_mut();
                        r.active = false;
                        r.cancelling = false;
                        r.cancel = None;
                    }
                    let finished = shared.ui_state.borrow().clone();
                    refresh_output(&shared, &finished, false, false, true);
                    shared.update_controls();
                    shared.notify_result(&project, &finished);
                    ctx_p.refresh();
                    adw::glib::ControlFlow::Break
                }
            }
        });
    }

    fn reset_stale(&self) {
        *self.ui_state.borrow_mut() = BuildUiState::new();
        self.last_log.borrow_mut().clear();
        widgets::set_buffer_text(&self.page.log_view, "");
        widgets::clear_box(&self.page.result_box);
        let mut r = self.running.borrow_mut();
        r.active = false;
        r.cancelling = false;
        r.cancel = None;
    }

    fn fail_launch(&self, project: &OpenedProject, err: &str) {
        {
            let mut ui = self.ui_state.borrow_mut();
            ui.failed = Some(Failure {
                stage: "plan".to_string(),
                code: None,
                hint: None,
                message: err.to_string(),
            });
            ui.outcome = Some(BuildOutcome {
                status: TaskStatus::Failed,
                exit_code: None,
                error: Some(Failure {
                    stage: "plan".to_string(),
                    code: None,
                    hint: None,
                    message: err.to_string(),
                }),
                stderr_tail: String::new(),
            });
        }
        let finished = self.ui_state.borrow().clone();
        refresh_output(self, &finished, false, false, true);
        self.update_controls();
        self.notify_result(project, &finished);
    }

    fn notify_result(&self, project: &OpenedProject, ui: &BuildUiState) {
        if !self.ctx.state.borrow().settings.notifications || self.ctx.window.is_active() {
            return;
        }
        let Some(outcome) = &ui.outcome else {
            return;
        };
        let failed = match outcome.status {
            TaskStatus::Failed => true,
            TaskStatus::Done | TaskStatus::Warning => false,
            TaskStatus::Cancelled => return,
        };
        let title = if failed {
            self.ctx
                .t_or("notification.build_failed", "构建失败", "Build failed")
        } else {
            self.ctx
                .t_or("notification.build_done", "构建完成", "Build completed")
        };
        let app_name = if !project.summary.package_name.is_empty() {
            project.summary.package_name.clone()
        } else {
            project
                .root
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| "PolyPack".to_string())
        };
        let mut targets: Vec<String> = ui.targets.iter().map(|t| t.id.clone()).collect();
        if targets.is_empty() {
            targets = ui.targets_planned.clone();
        }
        let mut body = app_name;
        if !targets.is_empty() {
            body.push_str(&format!(" · {}", targets.join(", ")));
        }
        if failed
            && let Some(code) = outcome
                .error
                .as_ref()
                .and_then(|failure| failure.code.clone())
        {
            body.push_str(&format!(" · {code}"));
        }
        let notification = adw::gio::Notification::new(&title);
        notification.set_body(Some(&body));
        if failed {
            notification.set_priority(adw::gio::NotificationPriority::High);
        }
        if let Some(app) = self.ctx.window.application() {
            let gio_app = app.upcast_ref::<adw::gio::Application>();
            gio_app.send_notification(Some("build-result"), &notification);
        }
    }
}

fn record_packaged_duration(shared: &BuildShared, value: &Value, elapsed_ms: u64) {
    if value.get("event").and_then(Value::as_str) != Some("packaged") {
        return;
    }
    let target = value
        .get("target")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !target.is_empty() {
        shared
            .durations
            .borrow_mut()
            .entry(target.to_string())
            .or_insert(elapsed_ms);
    }
}
