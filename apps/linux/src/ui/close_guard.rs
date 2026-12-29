//! 关窗保护：仍有任务运行时确认取消退出；工程有未保存修改时确认放弃，并统一取消后台任务。

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use libadwaita as adw;

use crate::ui::{Ctx, widgets};

/// 关窗时需要弹出的确认类型（运行中任务优先于未保存工程）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClosePrompt {
    None,
    RunningTasks,
    UnsavedProject,
}

pub(crate) fn close_prompt(has_active_tasks: bool, project_dirty: bool) -> ClosePrompt {
    if has_active_tasks {
        ClosePrompt::RunningTasks
    } else if project_dirty {
        ClosePrompt::UnsavedProject
    } else {
        ClosePrompt::None
    }
}

/// 关窗忙判定：任务闸门、UI 取消登记表、全局一次性任务与工程保存中都算忙。
pub(crate) fn close_busy(
    gate_active: bool,
    cancels_active: bool,
    oneshots_active: bool,
    project_saving: bool,
) -> bool {
    gate_active || cancels_active || oneshots_active || project_saving
}

fn ctx_busy(ctx: &Ctx) -> bool {
    let state = ctx.state.borrow();
    close_busy(
        state.task_gate.is_active(),
        !ctx.cancels.is_empty(),
        !crate::cancel::oneshot_is_empty(),
        state.project_save.saving(),
    )
}

/// 量取窗口当前尺寸/最大化状态并持久化；失败只记日志（不阻塞关窗）。
fn save_geometry(ctx: &Ctx, window: &adw::ApplicationWindow) {
    let maximized = window.is_maximized();
    let width = window.width();
    let height = window.height();
    let result = ctx.update_settings(|settings| {
        settings.window_maximized = maximized;
        if !maximized && width > 0 && height > 0 {
            settings.window_width = width;
            settings.window_height = height;
        }
    });
    if let Err(err) = result {
        crate::applog::record_gui(&format!("window geometry persist failed: {err}"));
    }
}

pub fn wire_close_guard(ctx: &Ctx, window: &adw::ApplicationWindow) {
    let cancels = ctx.cancels.clone();
    let ctx_close = ctx.clone();
    let window_close = window.clone();
    let force_close = Rc::new(Cell::new(false));
    window.connect_close_request(move |_| {
        if ctx_close.state.borrow().onboarding_active {
            // 引导中关窗按「跳过」处理：标记完成并持久化，下次启动直接进主界面。
            let mut state = ctx_close.state.borrow_mut();
            let settings_path = state.settings_path.clone();
            match crate::onboarding::finish_onboarding(&settings_path, &mut state.settings) {
                Ok(()) => state.onboarding_active = false,
                Err(err) => {
                    drop(state);
                    let heading = ctx_close.tr("error.title");
                    let body = ctx_close
                        .t_or(
                            "settings.persist_failed",
                            "保存设置失败：{err}",
                            "Failed to save settings: {err}",
                        )
                        .replace("{err}", &err);
                    ctx_close.show_message(&heading, &body);
                    return adw::glib::Propagation::Stop;
                }
            }
        }
        if force_close.get() {
            crate::cancel::cancel_all_and_wait(&cancels, Duration::from_secs(1));
            save_geometry(&ctx_close, &window_close);
            return adw::glib::Propagation::Proceed;
        }
        match close_prompt(ctx_busy(&ctx_close), ctx_close.state.borrow().project_dirty) {
            ClosePrompt::RunningTasks => {
                let heading = ctx_close.t_or(
                    "close.running_confirm",
                    "仍有任务在运行，要取消并退出吗？",
                    "Tasks are still running. Cancel and quit?",
                );
                let body = ctx_close.t_or(
                    "close.running_body",
                    "关闭窗口会取消正在运行的任务。",
                    "Closing the window will cancel running tasks.",
                );
                let confirm_label =
                    ctx_close.t_or("common.cancel_and_quit", "取消并退出", "Cancel and quit");
                let cancel_label = ctx_close.tr("common.cancel");
                let cancels_confirm = cancels.clone();
                let window_confirm = window_close.clone();
                let force_confirm = force_close.clone();
                widgets::confirm(
                    &window_close,
                    &heading,
                    &body,
                    &confirm_label,
                    &cancel_label,
                    true,
                    move || {
                        force_confirm.set(true);
                        crate::cancel::cancel_all_and_wait(
                            &cancels_confirm,
                            Duration::from_secs(1),
                        );
                        window_confirm.close();
                    },
                );
                return adw::glib::Propagation::Stop;
            }
            ClosePrompt::UnsavedProject => {
                let heading = ctx_close.t_or(
                    "project.close_dirty_title",
                    "放弃未保存的修改并关闭？",
                    "Discard unsaved changes and close?",
                );
                let body = ctx_close.t_or(
                    "project.close_dirty_body",
                    "当前工程有尚未保存的修改，关闭窗口会丢失这些修改。",
                    "The current project has unsaved changes that will be lost if you close.",
                );
                let confirm_label =
                    ctx_close.t_or("project.close_discard", "放弃并关闭", "Discard and close");
                let cancel_label = ctx_close.tr("common.cancel");
                let cancels_confirm = cancels.clone();
                let window_confirm = window_close.clone();
                let force_confirm = force_close.clone();
                widgets::confirm(
                    &window_close,
                    &heading,
                    &body,
                    &confirm_label,
                    &cancel_label,
                    true,
                    move || {
                        force_confirm.set(true);
                        crate::cancel::cancel_all_and_wait(
                            &cancels_confirm,
                            Duration::from_secs(1),
                        );
                        window_confirm.close();
                    },
                );
                return adw::glib::Propagation::Stop;
            }
            ClosePrompt::None => {}
        }
        crate::cancel::cancel_all_and_wait(&cancels, Duration::from_secs(1));
        save_geometry(&ctx_close, &window_close);
        adw::glib::Propagation::Proceed
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_prompt_prioritizes_running_tasks_over_dirty_project() {
        assert_eq!(close_prompt(false, false), ClosePrompt::None);
        assert_eq!(close_prompt(false, true), ClosePrompt::UnsavedProject);
        assert_eq!(close_prompt(true, false), ClosePrompt::RunningTasks);
        assert_eq!(close_prompt(true, true), ClosePrompt::RunningTasks);
    }

    #[test]
    fn close_busy_covers_gate_cancels_oneshots_and_saving() {
        assert!(!close_busy(false, false, false, false));
        assert!(close_busy(true, false, false, false), "闸门活动");
        assert!(close_busy(false, true, false, false), "UI 取消登记表非空");
        assert!(close_busy(false, false, true, false), "全局一次性任务非空");
        assert!(close_busy(false, false, false, true), "工程保存中");
        assert_eq!(
            close_prompt(close_busy(false, false, false, true), false),
            ClosePrompt::RunningTasks
        );
    }
}
