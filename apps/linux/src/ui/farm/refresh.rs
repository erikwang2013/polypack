//! 农场页刷新：按钮敏感度、状态文案、环境变量名提示与结果卡片重绘。

use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::farm::S3_ENV_NAMES;
use crate::ui::{AppState, widgets};

use super::{FarmShared, cards, submit_cards};

fn show_error(label: &gtk::Label, error: Option<&String>, state: &AppState) {
    match error {
        Some(err) => {
            label.set_text(&crate::ui::diagnostics::scrub_state(state, err));
            label.set_visible(true);
        }
        None => {
            label.set_text("");
            label.set_visible(false);
        }
    }
}

pub(crate) fn refresh(shared: &Rc<FarmShared>, state: &AppState) {
    let ctx = &shared.ctx;
    let page = &shared.page;

    // 只显示环境变量名，绝不显示值。
    let env_names = S3_ENV_NAMES.join(", ");
    let worker_s3 = state.t_or(
        "farm.s3_note",
        &format!("S3 模式环境变量（只从应用进程环境按名转发，界面 / 日志不显示值）：{env_names}"),
        &format!("S3 mode env vars (forwarded from the app process environment by name only; values never shown in UI / logs): {env_names}"),
    );
    page.worker.s3_note.set_text(&worker_s3);
    let submit_note = state.t_or(
        "farm.submit_note",
        &format!("submit 没有 --credential：凭据由 worker 侧 --credential 映射下发；s3:// 缓存从应用进程环境按名转发这些变量（不显示值）：{env_names}"),
        &format!("submit has no --credential: credentials are dispatched by worker-side --credential mappings; s3:// cache forwards these variables by name from the app process environment (values never shown): {env_names}"),
    );
    page.submit.submit_note.set_text(&submit_note);

    // ---- worker ----
    let (running, cancelling) = {
        let slot = shared.worker_running.borrow();
        (slot.active, slot.cancelling)
    };
    page.worker.start_btn.set_sensitive(!running);
    page.worker.stop_btn.set_sensitive(running && !cancelling);
    let worker_status = if running {
        let base = state.t_or(
            "farm.worker_running_status",
            "worker 运行中：注册 / 任务完成 / 失败实时显示在下方状态卡。",
            "Worker running: registration / job completion / failures appear live in the card below.",
        );
        if cancelling {
            format!(
                "{base} {}",
                state.t_or("farm.cancelling", "正在停止…", "Cancelling…")
            )
        } else {
            base
        }
    } else {
        state.t_or(
            "farm.worker_idle_status",
            "worker 未运行：点击「启动 worker」；退出码 0（空闲超时 / goodbye / 达到上限）视为正常停止。",
            "Worker not running: click \"Start worker\"; exit code 0 (idle timeout / goodbye / jobs limit) is a normal stop.",
        )
    };
    page.worker.status_label.set_text(&worker_status);
    {
        let worker_state = shared.worker_state.borrow();
        show_error(&page.worker.error_label, worker_state.error.as_ref(), state);
        widgets::clear_box(&page.worker.output_box);
        cards::render_worker(
            ctx,
            &page.worker.output_box,
            &worker_state,
            running,
            cancelling,
        );
    }

    // ---- submit ----
    let (s_running, s_cancelling) = {
        let slot = shared.submit_running.borrow();
        (slot.active, slot.cancelling)
    };
    let root = state.project.as_ref().map(|project| project.root.clone());
    let last_root = shared.submit_state.borrow().last_project_root.clone();
    if !s_running && root != last_root {
        if let Some(root) = &root {
            page.submit
                .project_dir
                .set_text(&root.display().to_string());
        }
        shared.submit_state.borrow_mut().last_project_root = root;
    }
    let config_text = match &state.project {
        Some(project) => state.t_or(
            "farm.config",
            &format!("构建地配置（--config）：{}", project.config_path.display()),
            &format!("Build-site config (--config): {}", project.config_path.display()),
        ),
        None => state.t_or(
            "farm.config_none",
            "构建地配置（--config）：未打开工程，使用缺省 polypack.toml（相对当前目录）",
            "Build-site config (--config): no project open, using default polypack.toml (relative to current dir)",
        ),
    };
    page.submit.config_label.set_text(&config_text);
    page.submit.submit_btn.set_sensitive(!s_running);
    page.submit
        .cancel_btn
        .set_sensitive(s_running && !s_cancelling);
    let submit_status = if s_running {
        let base = state.t_or(
            "farm.submit_running_status",
            "正在运行 farm submit…",
            "Running farm submit…",
        );
        if s_cancelling {
            format!(
                "{base} {}",
                state.t_or("farm.cancelling", "正在停止…", "Cancelling…")
            )
        } else {
            base
        }
    } else {
        state.t_or(
            "farm.submit_idle_status",
            "就绪：submit 需要同一农场目录下已有 worker 注册（本机或远端）。",
            "Ready: submit needs a registered worker in the same farm directory (local or remote).",
        )
    };
    page.submit.status_label.set_text(&submit_status);
    {
        let submit_state = shared.submit_state.borrow();
        show_error(&page.submit.error_label, submit_state.error.as_ref(), state);
        widgets::clear_box(&page.submit.output_box);
        submit_cards::render_submit(ctx, &page.submit.output_box, &submit_state);
    }
}
