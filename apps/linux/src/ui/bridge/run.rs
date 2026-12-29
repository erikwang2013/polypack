//! 桥接命令启动、参数收集与取消。

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use libadwaita as adw;
use serde_json::Value;

use crate::bridge::{
    AarInput, BridgeFailure, BridgeFinished, WasmInput, build_aar_args, build_generate_args,
    build_ohos_args, build_wasm_args, finish_bridge_events,
};
use crate::ui::stream::{self, StreamSpec};
use crate::ui::task_gate::TaskToken;

use super::{BridgeOutcome, BridgeShared, BridgeTab};

fn profile_at(dropdown: &adw::gtk::DropDown) -> String {
    if dropdown.selected() == 1 {
        "ci".to_string()
    } else {
        "local".to_string()
    }
}

fn selected(checks: &[(String, adw::gtk::CheckButton)]) -> Vec<String> {
    checks
        .iter()
        .filter(|(_, check)| check.is_active())
        .map(|(id, _)| id.clone())
        .collect()
}

fn local_finished(message: String) -> BridgeFinished {
    BridgeFinished {
        success: false,
        cancelled: false,
        code: None,
        stderr: String::new(),
        events: Default::default(),
        failure: Some(BridgeFailure {
            code: None,
            message,
            hint: None,
        }),
    }
}

fn set_error(shared: &Rc<BridgeShared>, message: String) {
    shared.state.borrow_mut().error = Some(message);
    shared.ctx.refresh();
}

pub(super) fn start(shared: Rc<BridgeShared>, tab: BridgeTab) {
    if shared.running.borrow().active {
        return;
    }
    let project = shared.ctx.state.borrow().project.clone();
    let Some(project) = project else {
        set_error(
            &shared,
            shared.ctx.t_or(
                "bridge.no_project",
                "请先打开工程：桥接命令需要工程的 polypack.toml 作为 --config。",
                "Open a project first: bridge commands need the project's polypack.toml as --config.",
            ),
        );
        return;
    };
    if !shared.ctx.require_saved_project() {
        return;
    }
    let config = project.config_path.to_string_lossy().to_string();
    let page = &shared.page;
    let args = match tab {
        BridgeTab::Generate => build_generate_args(
            &config,
            &selected(&page.generate.langs),
            page.generate.dry_run.is_active(),
            page.generate.cache.is_active(),
        ),
        BridgeTab::Aar => build_aar_args(&AarInput {
            config,
            abis: selected(&page.aar.abis),
            min_sdk: page.aar.min_sdk.text().to_string(),
            out: page.aar.out.text().to_string(),
            kotlin: page.aar.kotlin.is_active(),
            profile: profile_at(&page.aar.profile),
            no_cache: page.aar.no_cache.is_active(),
        }),
        BridgeTab::Ohos => build_ohos_args(&config, &selected(&page.ohos.abis)),
        BridgeTab::Wasm => build_wasm_args(&WasmInput {
            config,
            out: page.wasm.out.text().to_string(),
            profile: profile_at(&page.wasm.profile),
            no_cache: page.wasm.no_cache.is_active(),
        }),
    };
    let args = match args {
        Ok(args) => args,
        Err(err) => {
            set_error(&shared, err);
            return;
        }
    };
    launch(shared, tab, args, Some(project.root));
}

fn launch(shared: Rc<BridgeShared>, tab: BridgeTab, args: Vec<String>, cwd: Option<PathBuf>) {
    if shared.running.borrow().active {
        return;
    }
    let sidecar = match shared.ctx.sidecar() {
        Ok(sidecar) => sidecar,
        Err(err) => {
            finish_local(&shared, tab, err, None);
            return;
        }
    };
    let Some(token) = shared.ctx.begin_task("polypack bridge") else {
        return;
    };
    let generation = shared.ctx.project_generation();
    {
        let mut st = shared.state.borrow_mut();
        st.tab = Some(tab);
        st.error = None;
        st.result = None;
    }
    {
        let mut slot = shared.running.borrow_mut();
        slot.active = true;
        slot.cancelling = false;
        slot.cancel = None;
    }
    shared.ctx.refresh();

    let (env, extra_path) = shared.ctx.env_and_path();
    let events: Rc<RefCell<Vec<Value>>> = Rc::new(RefCell::new(Vec::new()));
    let feed = events.clone();
    let ctx_event = shared.ctx.clone();
    let done_shared = shared.clone();
    let token_done = token.clone();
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
            let current = done_shared.ctx.project_is_current(generation);
            {
                let mut slot = done_shared.running.borrow_mut();
                slot.active = false;
                slot.cancelling = false;
                slot.cancel = None;
            }
            if current {
                let finished = finish_bridge_events(outcome, &events.borrow());
                {
                    let mut st = done_shared.state.borrow_mut();
                    st.tab = None;
                    st.result = Some(BridgeOutcome { tab, finished });
                }
            }
            done_shared.ctx.end_task(&token_done);
            done_shared.ctx.refresh();
        },
    );
    match result {
        Ok(handle) => shared.running.borrow_mut().cancel = Some(handle),
        Err(err) => finish_local(&shared, tab, err, Some(token)),
    }
}

fn finish_local(shared: &Rc<BridgeShared>, tab: BridgeTab, err: String, token: Option<TaskToken>) {
    {
        let mut slot = shared.running.borrow_mut();
        slot.active = false;
        slot.cancelling = false;
        slot.cancel = None;
    }
    {
        let mut st = shared.state.borrow_mut();
        st.tab = None;
        st.result = Some(BridgeOutcome {
            tab,
            finished: local_finished(err),
        });
    }
    if let Some(token) = token {
        shared.ctx.end_task(&token);
    }
    shared.ctx.refresh();
}

pub(super) fn cancel(shared: &Rc<BridgeShared>) {
    let handle = shared.running.borrow().cancel.clone();
    if let Some(handle) = handle {
        handle.cancel();
        shared.running.borrow_mut().cancelling = true;
        shared.ctx.refresh();
    }
}
