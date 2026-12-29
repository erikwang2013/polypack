//! 农场命令启动、参数收集、取消与子进程生命周期接线。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;
use serde_json::Value;

use crate::farm::{
    CredentialMapping, DEFAULT_FARM_DIR, FarmFailure, FarmSubmitFinished, FarmWorkerFinished,
    SubmitInput, WorkerInput, build_submit_args, build_worker_args, credential_process_env,
    finish_submit_events, finish_worker_events, normalize_cache, parse_credential_mapping,
    parse_worker_events, s3_process_env,
};
use crate::ui::stream::{self, StreamSpec};
use crate::ui::task_gate::TaskToken;

use super::FarmShared;

fn parse_targets(raw: &str) -> Vec<String> {
    raw.split(|ch: char| ch == ',' || ch == '，' || ch.is_whitespace())
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

fn profile_at(dropdown: &gtk::DropDown) -> String {
    if dropdown.selected() == 1 {
        "ci".to_string()
    } else {
        "local".to_string()
    }
}

/// worker 缓存模式：0 = local，1 = 共享目录，2 = s3://。
fn worker_cache_arg(mode: u32, entry: &str) -> Result<String, String> {
    match mode {
        0 => Ok("local".to_string()),
        1 => {
            let raw = entry.trim();
            if raw.is_empty() {
                return Err("共享缓存模式需填写共享目录路径（或切换到 local / s3://）".to_string());
            }
            if raw.to_ascii_lowercase().starts_with("s3://") || raw.contains("://") {
                return Err("共享目录模式只接受本地路径；s3:// 请切换到 s3:// 模式".to_string());
            }
            normalize_cache(raw)
        }
        _ => {
            let raw = entry.trim();
            if !raw.to_ascii_lowercase().starts_with("s3://") {
                return Err("s3:// 模式需填写 s3://<bucket>[/<prefix>]".to_string());
            }
            normalize_cache(raw)
        }
    }
}

fn resolve_farm_dir(base: Option<&Path>, raw: &str) -> PathBuf {
    let value = raw.trim();
    let relative = if value.is_empty() {
        DEFAULT_FARM_DIR
    } else {
        value
    };
    let path = PathBuf::from(relative);
    if path.is_absolute() {
        path
    } else if let Some(base) = base {
        base.join(path)
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(&path))
            .unwrap_or(path)
    }
}

/// 应用进程环境转发：设置页 env_overrides 优先，未设置的才从进程环境取。
fn merge_env(env: &mut BTreeMap<String, String>, extra: BTreeMap<String, String>) {
    for (key, value) in extra {
        env.entry(key).or_insert(value);
    }
}

fn local_farm_failure(message: String) -> FarmFailure {
    FarmFailure {
        stage: None,
        code: None,
        message,
        hint: None,
    }
}

fn local_worker_failure(message: String) -> FarmWorkerFinished {
    FarmWorkerFinished {
        success: false,
        cancelled: false,
        code: None,
        stderr: String::new(),
        status: Default::default(),
        failure: Some(local_farm_failure(message)),
    }
}

fn local_submit_failure(message: String) -> FarmSubmitFinished {
    FarmSubmitFinished {
        success: false,
        cancelled: false,
        code: None,
        stderr: String::new(),
        events: Default::default(),
        failure: Some(local_farm_failure(message)),
    }
}

fn set_worker_error(shared: &Rc<FarmShared>, message: String) {
    shared.worker_state.borrow_mut().error = Some(message);
    shared.ctx.refresh();
}

fn set_submit_error(shared: &Rc<FarmShared>, message: String) {
    shared.submit_state.borrow_mut().error = Some(message);
    shared.ctx.refresh();
}

pub(super) fn start_worker(shared: Rc<FarmShared>) {
    if shared.worker_running.borrow().active {
        return;
    }
    let page = &shared.page;
    let cache = match worker_cache_arg(
        page.worker.cache_mode.selected(),
        &page.worker.cache_entry.text(),
    ) {
        Ok(cache) => cache,
        Err(err) => {
            set_worker_error(&shared, err);
            return;
        }
    };
    let cred_raw: Vec<String> = page
        .worker
        .cred_entries
        .borrow()
        .iter()
        .map(|entry| entry.text().trim().to_string())
        .filter(|value| !value.is_empty())
        .collect();
    let mappings: Result<Vec<CredentialMapping>, String> = cred_raw
        .iter()
        .map(|raw| parse_credential_mapping(raw))
        .collect();
    let mappings = match mappings {
        Ok(mappings) => mappings,
        Err(err) => {
            set_worker_error(&shared, err);
            return;
        }
    };
    let input = WorkerInput {
        dir: page.worker.dir.text().trim().to_string(),
        id: page.worker.id.text().trim().to_string(),
        targets: parse_targets(&page.worker.targets.text()),
        jobs: page.worker.jobs.text().trim().to_string(),
        idle_secs: page.worker.idle_secs.text().trim().to_string(),
        cache: cache.clone(),
        work_dir: page.worker.work_dir.text().trim().to_string(),
        credentials: cred_raw,
    };
    let args = match build_worker_args(&input) {
        Ok(args) => args,
        Err(err) => {
            set_worker_error(&shared, err);
            return;
        }
    };
    let project = shared.ctx.state.borrow().project.clone();
    let cwd = project.as_ref().map(|project| project.root.clone());
    let (mut env, extra_path) = shared.ctx.env_and_path();
    if cache.starts_with("s3://") {
        merge_env(&mut env, s3_process_env());
    }
    if !mappings.is_empty() {
        merge_env(&mut env, credential_process_env(&mappings));
    }
    {
        let mut st = shared.worker_state.borrow_mut();
        st.started = true;
        st.configured_id = input.id.trim().to_string();
        st.status = Default::default();
        st.finished = None;
        st.error = None;
    }
    launch_worker(shared, args, cwd, env, extra_path);
}

fn launch_worker(
    shared: Rc<FarmShared>,
    args: Vec<String>,
    cwd: Option<PathBuf>,
    env: BTreeMap<String, String>,
    extra_path: Vec<String>,
) {
    {
        let mut slot = shared.worker_running.borrow_mut();
        if slot.active {
            return;
        }
        slot.active = true;
        slot.cancelling = false;
        slot.cancel = None;
    }
    shared.ctx.refresh();

    let sidecar = match shared.ctx.sidecar() {
        Ok(sidecar) => sidecar,
        Err(err) => {
            finish_worker_local(&shared, err, None);
            return;
        }
    };
    let Some(token) = shared.ctx.begin_task("polypack farm worker") else {
        finish_worker_local(&shared, String::new(), None);
        return;
    };
    let generation = shared.ctx.project_generation();
    let events: Rc<RefCell<Vec<Value>>> = Rc::new(RefCell::new(Vec::new()));
    let feed = events.clone();
    let event_shared = shared.clone();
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
            let ctx = event_shared.ctx.clone();
            if !ctx.project_is_current(generation) {
                return;
            }
            let kind = event
                .get("event")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            feed.borrow_mut().push(event);
            if kind == "warning" || kind == "failed" {
                let parsed = parse_worker_events(&feed.borrow());
                {
                    let mut st = event_shared.worker_state.borrow_mut();
                    if st.finished.is_none() {
                        st.status = parsed;
                    }
                }
                event_shared.ctx.refresh();
            }
        },
        move |outcome| {
            let current = done_shared.ctx.project_is_current(generation);
            {
                let mut slot = done_shared.worker_running.borrow_mut();
                slot.active = false;
                slot.cancelling = false;
                slot.cancel = None;
            }
            if current {
                let finished = finish_worker_events(outcome, &events.borrow());
                {
                    let mut st = done_shared.worker_state.borrow_mut();
                    st.started = true;
                    st.status = finished.status.clone();
                    st.finished = Some(finished);
                }
            }
            done_shared.ctx.end_task(&token_done);
            done_shared.ctx.refresh();
        },
    );
    match result {
        Ok(handle) => shared.worker_running.borrow_mut().cancel = Some(handle),
        Err(err) => finish_worker_local(&shared, err, Some(token)),
    }
}

fn finish_worker_local(shared: &Rc<FarmShared>, err: String, token: Option<TaskToken>) {
    {
        let mut slot = shared.worker_running.borrow_mut();
        slot.active = false;
        slot.cancelling = false;
        slot.cancel = None;
    }
    if !err.is_empty() {
        let mut st = shared.worker_state.borrow_mut();
        st.started = true;
        st.error = None;
        st.status = Default::default();
        st.finished = Some(local_worker_failure(err));
    } else {
        shared.worker_state.borrow_mut().started = false;
    }
    if let Some(token) = token {
        shared.ctx.end_task(&token);
    }
    shared.ctx.refresh();
}

pub(super) fn stop_worker(shared: &Rc<FarmShared>) {
    let handle = shared.worker_running.borrow().cancel.clone();
    if let Some(handle) = handle {
        handle.cancel();
        shared.worker_running.borrow_mut().cancelling = true;
        shared.ctx.refresh();
    }
}

pub(super) fn start_submit(shared: Rc<FarmShared>) {
    if shared.submit_running.borrow().active {
        return;
    }
    if shared.ctx.state.borrow().project.is_some() && !shared.ctx.require_saved_project() {
        return;
    }
    let page = &shared.page;
    let cache = match normalize_cache(&page.submit.cache.text()) {
        Ok(cache) => cache,
        Err(err) => {
            set_submit_error(&shared, err);
            return;
        }
    };
    let project = shared.ctx.state.borrow().project.clone();
    let config = project
        .as_ref()
        .map(|project| project.config_path.to_string_lossy().to_string())
        .unwrap_or_default();
    let input = SubmitInput {
        config,
        dir: page.submit.dir.text().trim().to_string(),
        targets: parse_targets(&page.submit.targets.text()),
        profile: profile_at(&page.submit.profile),
        wait_secs: page.submit.wait_secs.text().trim().to_string(),
        retries: page.submit.retries.text().trim().to_string(),
        project_dir: page.submit.project_dir.text().trim().to_string(),
        cache: cache.clone(),
    };
    let args = match build_submit_args(&input) {
        Ok(args) => args,
        Err(err) => {
            set_submit_error(&shared, err);
            return;
        }
    };
    let project_root = project.as_ref().map(|project| project.root.clone());
    let farm_dir = resolve_farm_dir(project_root.as_deref(), &input.dir);
    let (mut env, extra_path) = shared.ctx.env_and_path();
    if cache.starts_with("s3://") {
        merge_env(&mut env, s3_process_env());
    }
    {
        let mut st = shared.submit_state.borrow_mut();
        st.error = None;
        st.finished = None;
        st.farm_dir = Some(farm_dir);
    }
    launch_submit(shared, args, project_root, env, extra_path);
}

fn launch_submit(
    shared: Rc<FarmShared>,
    args: Vec<String>,
    cwd: Option<PathBuf>,
    env: BTreeMap<String, String>,
    extra_path: Vec<String>,
) {
    {
        let mut slot = shared.submit_running.borrow_mut();
        if slot.active {
            return;
        }
        slot.active = true;
        slot.cancelling = false;
        slot.cancel = None;
    }
    shared.ctx.refresh();

    let sidecar = match shared.ctx.sidecar() {
        Ok(sidecar) => sidecar,
        Err(err) => {
            finish_submit_local(&shared, err, None);
            return;
        }
    };
    let Some(token) = shared.ctx.begin_task("polypack farm submit") else {
        finish_submit_local(&shared, String::new(), None);
        return;
    };
    let generation = shared.ctx.project_generation();
    let events: Rc<RefCell<Vec<Value>>> = Rc::new(RefCell::new(Vec::new()));
    let feed = events.clone();
    let event_shared = shared.clone();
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
            if event_shared.ctx.project_is_current(generation) {
                feed_event(&feed, event);
            }
        },
        move |outcome| {
            let current = done_shared.ctx.project_is_current(generation);
            {
                let mut slot = done_shared.submit_running.borrow_mut();
                slot.active = false;
                slot.cancelling = false;
                slot.cancel = None;
            }
            if current {
                let finished = finish_submit_events(outcome, &events.borrow());
                done_shared.submit_state.borrow_mut().finished = Some(finished);
            }
            done_shared.ctx.end_task(&token_done);
            done_shared.ctx.refresh();
        },
    );
    match result {
        Ok(handle) => shared.submit_running.borrow_mut().cancel = Some(handle),
        Err(err) => finish_submit_local(&shared, err, Some(token)),
    }
}

fn feed_event(events: &Rc<RefCell<Vec<Value>>>, event: Value) {
    events.borrow_mut().push(event);
}

fn finish_submit_local(shared: &Rc<FarmShared>, err: String, token: Option<TaskToken>) {
    {
        let mut slot = shared.submit_running.borrow_mut();
        slot.active = false;
        slot.cancelling = false;
        slot.cancel = None;
    }
    if !err.is_empty() {
        let mut st = shared.submit_state.borrow_mut();
        st.error = None;
        st.finished = Some(local_submit_failure(err));
    }
    if let Some(token) = token {
        shared.ctx.end_task(&token);
    }
    shared.ctx.refresh();
}

pub(super) fn cancel_submit(shared: &Rc<FarmShared>) {
    let handle = shared.submit_running.borrow().cancel.clone();
    if let Some(handle) = handle {
        handle.cancel();
        shared.submit_running.borrow_mut().cancelling = true;
        shared.ctx.refresh();
    }
}
