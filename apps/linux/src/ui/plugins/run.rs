//! 插件流式命令运行控制（安装/搜索与工具共用）：启动、事件收集、取消与终态收敛。

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use serde_json::Value;

use crate::plugins::{PluginFailure, PluginFinished, finish_plugin_events};
use crate::ui::stream::{self, StreamSpec};

use super::PluginsShared;

type DoneSlot = Rc<RefCell<Option<Box<dyn FnOnce(PluginFinished)>>>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunKind {
    Install,
    Tools,
}

#[derive(Default)]
pub(crate) struct RunSlot {
    pub(crate) active: bool,
    pub(crate) cancelling: bool,
    pub(crate) cancel: Option<crate::cancel::CancelHandle>,
}

/// 本地校验/启动失败也收敛成统一终态，复用同一套失败卡片。
pub(crate) fn local_finished(message: String) -> PluginFinished {
    PluginFinished {
        success: false,
        cancelled: false,
        code: None,
        stderr: String::new(),
        events: Default::default(),
        failure: Some(PluginFailure {
            code: None,
            message,
            hint: None,
        }),
    }
}

fn launch_cwd(shared: &PluginsShared) -> Option<PathBuf> {
    shared
        .ctx
        .state
        .borrow()
        .project
        .as_ref()
        .map(|project| project.root.clone())
}

/// 在后台流式运行 `args`；运行槽位预先置位以防并发，结束后清空再回调。
pub(crate) fn launch(
    shared: &Rc<PluginsShared>,
    kind: RunKind,
    args: Vec<String>,
    on_done: impl FnOnce(PluginFinished) + 'static,
) {
    let slot = shared.run_slot(kind).clone();
    if slot.borrow().active {
        return;
    }
    let sidecar = match shared.ctx.sidecar() {
        Ok(sidecar) => sidecar,
        Err(err) => {
            on_done(local_finished(err));
            return;
        }
    };
    let Some(token) = shared.ctx.begin_task(&crate::cancel::task_label(&args)) else {
        clear_op(shared, kind);
        shared.ctx.refresh();
        return;
    };
    let generation = shared.ctx.project_generation();
    {
        let mut state = slot.borrow_mut();
        state.active = true;
        state.cancelling = false;
        state.cancel = None;
    }
    shared.ctx.refresh();

    let (env, extra_path) = shared.ctx.env_and_path();
    let cwd = launch_cwd(shared);
    let events: Rc<RefCell<Vec<Value>>> = Rc::new(RefCell::new(Vec::new()));
    let feed = events.clone();
    let ctx_event = shared.ctx.clone();
    let ctx_done = shared.ctx.clone();
    let shared_done = shared.clone();
    let slot_done = slot.clone();
    let token_done = token.clone();
    let done_slot: DoneSlot = Rc::new(RefCell::new(Some(Box::new(on_done))));
    let done_stream = done_slot.clone();
    let result = stream::start_stream(
        &shared.ctx.cancels,
        &sidecar,
        StreamSpec {
            args: &args,
            cwd: cwd.as_deref(),
            env: &env,
            extra_path: &extra_path,
        },
        move |event| {
            if ctx_event.project_is_current(generation) {
                feed.borrow_mut().push(event);
            }
        },
        move |outcome| {
            {
                let mut state = slot_done.borrow_mut();
                state.active = false;
                state.cancelling = false;
                state.cancel = None;
            }
            if ctx_done.project_is_current(generation) {
                let finished = finish_plugin_events(outcome, &events.borrow());
                let callback = done_stream.borrow_mut().take();
                if let Some(callback) = callback {
                    callback(finished);
                }
            } else {
                done_stream.borrow_mut().take();
                clear_op(&shared_done, kind);
            }
            ctx_done.end_task(&token_done);
            ctx_done.refresh();
        },
    );
    match result {
        Ok(handle) => slot.borrow_mut().cancel = Some(handle),
        Err(err) => {
            slot.borrow_mut().active = false;
            shared.ctx.end_task(&token);
            let callback = done_slot.borrow_mut().take();
            if let Some(callback) = callback {
                callback(local_finished(err));
            }
        }
    }
}

fn clear_op(shared: &PluginsShared, kind: RunKind) {
    match kind {
        RunKind::Install => shared.install_state.borrow_mut().op = None,
        RunKind::Tools => shared.tools_state.borrow_mut().op = None,
    }
}

/// 取消当前槽位里的运行（SIGTERM → 宽限 → SIGKILL 由 sidecar 取消句柄负责）。
pub(crate) fn cancel(shared: &Rc<PluginsShared>, kind: RunKind) {
    let slot = shared.run_slot(kind);
    let handle = slot.borrow().cancel.clone();
    if let Some(handle) = handle {
        handle.cancel();
        slot.borrow_mut().cancelling = true;
        shared.ctx.refresh();
    }
}
