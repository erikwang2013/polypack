//! 校验页的运行控制：构造参数、启动流式 sidecar、事件折叠与结束收尾。

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;
use serde_json::Value;

use crate::sidecar::{CancelHandle, StreamOutcome};
use crate::ui::stream::{self, StreamSpec};
use crate::ui::task_gate::TaskToken;
use crate::ui::{Ctx, widgets};
use crate::verify::{VerifyOptions, VerifyScope, VerifyUiState, build_args};

use super::verify_output::{PageWidgets, refresh_output};

pub(crate) struct Running {
    pub(crate) active: bool,
    pub(crate) cancelling: bool,
    pub(crate) cancel: Option<CancelHandle>,
}

#[derive(Clone)]
pub(crate) struct Request {
    pub(crate) args: Vec<String>,
    pub(crate) cwd: PathBuf,
}

#[derive(Clone)]
pub(crate) struct Shared {
    pub(crate) ctx: Ctx,
    pub(crate) page: PageWidgets,
    pub(crate) checkboxes: Rc<RefCell<Vec<(String, gtk::CheckButton)>>>,
    pub(crate) repro_check: gtk::CheckButton,
    pub(crate) allow_check: gtk::CheckButton,
    pub(crate) selected_member: Rc<RefCell<Option<String>>>,
    pub(crate) rendered_ids: Rc<RefCell<Vec<String>>>,
    pub(crate) rendered_scope: Rc<RefCell<String>>,
    pub(crate) rendered_members: Rc<RefCell<Vec<String>>>,
    pub(crate) suppress_scope: Rc<Cell<bool>>,
    pub(crate) running: Rc<RefCell<Running>>,
    pub(crate) ui_state: Rc<RefCell<VerifyUiState>>,
    pub(crate) last_log: Rc<RefCell<String>>,
    pub(crate) last_request: Rc<RefCell<Option<Request>>>,
    pub(crate) current_sbom_dir: Rc<RefCell<Option<PathBuf>>>,
    pub(crate) update_controls: Rc<dyn Fn()>,
}

pub(crate) fn run_clicked(shared: &Shared, with_sbom: bool) {
    if shared.running.borrow().active {
        return;
    }
    let has_project = shared.ctx.state.borrow().project.is_some();
    if !has_project {
        let heading = shared.ctx.tr("error.title");
        shared.ctx.show_message(
            &heading,
            &shared.ctx.t_or(
                "verify.no_project",
                "请先打开工程。",
                "Open a project first.",
            ),
        );
        return;
    }
    let Some(request) = build_request(shared, with_sbom) else {
        return;
    };
    *shared.last_request.borrow_mut() = Some(request.clone());
    start_verify(shared, request);
}

fn build_request(shared: &Shared, with_sbom: bool) -> Option<Request> {
    let project = shared.ctx.state.borrow().project.clone()?;
    let options = VerifyOptions {
        reproducible: shared.repro_check.is_active(),
        allow_skipped: shared.allow_check.is_active(),
        sbom: with_sbom,
    };
    let (scope, targets) = if project.summary.is_workspace {
        let scope = match shared.selected_member.borrow().clone() {
            Some(id) => VerifyScope::Member(id),
            None => VerifyScope::Workspace,
        };
        (scope, Vec::new())
    } else {
        let targets: Vec<String> = shared
            .checkboxes
            .borrow()
            .iter()
            .filter(|(_, check)| check.is_active())
            .map(|(id, _)| id.clone())
            .collect();
        if targets.is_empty() {
            return None;
        }
        (VerifyScope::Single, targets)
    };
    let args = build_args(&project.config_path, &scope, &targets, &options);
    Some(Request {
        args,
        cwd: project.root,
    })
}

fn on_event(shared: &Shared, value: Value, generation: u64) {
    if !shared.ctx.project_is_current(generation) {
        return;
    }
    {
        let mut ui = shared.ui_state.borrow_mut();
        ui.apply(&value);
        let r = shared.running.borrow();
        refresh_output(
            &shared.ctx,
            &shared.page,
            &ui,
            r.active,
            r.cancelling,
            &shared.last_log,
        );
    }
    (shared.update_controls)();
}

fn on_done(shared: &Shared, stream: StreamOutcome, generation: u64, token: TaskToken) {
    let cancelled = stream.cancelled;
    let current = shared.ctx.project_is_current(generation);
    if current {
        {
            let mut ui = shared.ui_state.borrow_mut();
            ui.finish(
                stream.success && !cancelled,
                stream.code,
                &stream.stderr,
                cancelled,
            );
        }
    } else {
        *shared.ui_state.borrow_mut() = VerifyUiState::new();
        shared.last_log.borrow_mut().clear();
        widgets::set_buffer_text(&shared.page.log_view, "");
        widgets::clear_box(&shared.page.result_box);
    }
    {
        let mut r = shared.running.borrow_mut();
        r.active = false;
        r.cancelling = false;
        r.cancel = None;
    }
    shared.ctx.end_task(&token);
    if current {
        let ui = shared.ui_state.borrow();
        let r = shared.running.borrow();
        refresh_output(
            &shared.ctx,
            &shared.page,
            &ui,
            r.active,
            r.cancelling,
            &shared.last_log,
        );
    }
    (shared.update_controls)();
    shared.ctx.refresh();
}

pub(crate) fn start_verify(shared: &Shared, request: Request) {
    if shared.running.borrow().active {
        return;
    }
    let ctx = &shared.ctx;
    if ctx.state.borrow().project.is_none() {
        return;
    }
    if !ctx.require_saved_project() {
        return;
    }
    let sidecar = match ctx.sidecar() {
        Ok(sidecar) => sidecar,
        Err(err) => {
            shared.page.status_label.set_text(&ctx.tr("state.failed"));
            let heading = ctx.tr("error.title");
            ctx.show_message(&heading, &err);
            return;
        }
    };
    let Some(token) = ctx.begin_task("polypack verify") else {
        return;
    };
    let generation = ctx.project_generation();

    *shared.ui_state.borrow_mut() = VerifyUiState::new();
    shared.last_log.borrow_mut().clear();
    widgets::set_buffer_text(&shared.page.log_view, "");
    widgets::clear_box(&shared.page.result_box);
    {
        let mut r = shared.running.borrow_mut();
        r.active = true;
        r.cancelling = false;
        r.cancel = None;
    }
    {
        let ui = shared.ui_state.borrow();
        let r = shared.running.borrow();
        refresh_output(
            ctx,
            &shared.page,
            &ui,
            r.active,
            r.cancelling,
            &shared.last_log,
        );
    }
    (shared.update_controls)();

    let (env, path) = ctx.env_and_path();
    let spec = StreamSpec {
        args: &request.args,
        cwd: Some(&request.cwd),
        env: &env,
        extra_path: &path,
    };
    let on_event_shared = shared.clone();
    let on_done_shared = shared.clone();
    let token_done = token.clone();
    let result = stream::start_stream(
        &ctx.cancels,
        &sidecar,
        spec,
        move |value| on_event(&on_event_shared, value, generation),
        move |outcome| on_done(&on_done_shared, outcome, generation, token_done),
    );
    match result {
        Ok(handle) => {
            shared.running.borrow_mut().cancel = Some(handle);
            (shared.update_controls)();
        }
        Err(err) => {
            ctx.end_task(&token);
            {
                let mut r = shared.running.borrow_mut();
                r.active = false;
                r.cancel = None;
            }
            shared.page.status_label.set_text(&ctx.tr("state.failed"));
            shared.page.result_box.append(&widgets::error_label(&err));
            (shared.update_controls)();
        }
    }
}
