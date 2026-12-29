//! 工具箱 · 开发预览：长驻 `polypack dev --json` 流、打开浏览器与取消。

use std::cell::RefCell;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::sidecar::StreamOutcome;
use crate::toolbox::dev::{
    DEFAULT_HOST, DEFAULT_PORT, DevEvent, build_dev_args, is_launchable_url, parse_dev_event,
    validate_dev_config,
};
use crate::toolbox::{CliFailure, failure_from};
use crate::ui::{Ctx, diagnostics, stream, widgets};

use super::common;

const LOG_LIMIT: usize = 80;

#[derive(Default)]
struct DevState {
    running: bool,
    cancelling: bool,
    url: Option<String>,
    ui: Option<String>,
    core: Option<String>,
    build: Option<u64>,
    rebuilt_ui: bool,
    rebuilt_core: bool,
    logs: Vec<String>,
    failure: Option<CliFailure>,
    status: Option<String>,
    handle: Option<crate::sidecar::CancelHandle>,
}

fn push_log(logs: &mut Vec<String>, line: String) {
    if logs.len() >= LOG_LIMIT {
        let excess = logs.len() + 1 - LOG_LIMIT;
        logs.drain(..excess);
    }
    logs.push(line);
}

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let root = widgets::vbox(12);
    root.set_margin_top(12);
    root.set_margin_bottom(12);
    root.set_margin_start(12);
    root.set_margin_end(12);
    root.set_hexpand(true);

    let title = widgets::heading("");
    ctx.bind_text_or(&title, "toolbox.dev_preview", "开发预览", "Dev preview");
    root.append(&title);
    let intro = widgets::dim("");
    ctx.bind_text_or(
        &intro,
        "toolbox.dev_intro",
        "启动内建开发服务器（长驻 `polypack dev --config <abs> --host … --port …`），显示 dev_started / dev_rebuilt 事件与最近日志。先打开工程以提供 polypack.toml。",
        "Starts the built-in dev server (long-running `polypack dev --config <abs> --host … --port …`) and shows dev_started / dev_rebuilt events plus recent logs. Open a project first so polypack.toml is available.",
    );
    root.append(&intro);

    let form = widgets::hbox(12);
    let host_label = widgets::wrap("");
    ctx.bind_text_or(&host_label, "toolbox.dev_host", "监听地址", "Host");
    let host_entry = gtk::Entry::new();
    host_entry.set_text(DEFAULT_HOST);
    host_entry.set_width_chars(16);
    let port_label = widgets::wrap("");
    ctx.bind_text_or(&port_label, "toolbox.dev_port", "端口", "Port");
    let port_entry = gtk::Entry::new();
    port_entry.set_text(&DEFAULT_PORT.to_string());
    port_entry.set_width_chars(8);
    form.append(&host_label);
    form.append(&host_entry);
    form.append(&port_label);
    form.append(&port_entry);
    root.append(&form);

    let buttons = widgets::hbox(8);
    let start_btn = gtk::Button::with_label("");
    ctx.bind_text_or(&start_btn, "toolbox.dev_start", "启动预览", "Start preview");
    let stop_btn = gtk::Button::with_label("");
    ctx.bind_text_or(&stop_btn, "toolbox.dev_stop", "停止", "Stop");
    let browser_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &browser_btn,
        "toolbox.dev_open_browser",
        "打开浏览器",
        "Open browser",
    );
    buttons.append(&start_btn);
    buttons.append(&stop_btn);
    buttons.append(&browser_btn);
    root.append(&buttons);

    let status_label = widgets::wrap("");
    root.append(&status_label);
    let url_label = widgets::wrap("");
    url_label.set_selectable(true);
    root.append(&url_label);
    let build_label = widgets::wrap("");
    root.append(&build_label);
    let dirs_label = widgets::dim("");
    root.append(&dirs_label);

    let logs_title = widgets::section("");
    ctx.bind_text_or(
        &logs_title,
        "toolbox.dev_logs",
        "最近日志",
        "Recent log lines",
    );
    root.append(&logs_title);
    let logs_view = widgets::text_view(true);
    let logs_scroller = widgets::scrolled_text(&logs_view, 160);
    logs_scroller.set_max_content_height(280);
    root.append(&logs_scroller);
    let results = widgets::vbox(8);
    root.append(&results);

    let state = Rc::new(RefCell::new(DevState::default()));

    {
        let ctx_btn = ctx.clone();
        let state = state.clone();
        let host = host_entry.clone();
        let port = port_entry.clone();
        start_btn.connect_clicked(move |_| {
            if state.borrow().running {
                return;
            }
            let host_text = host.text().to_string();
            let port_text = port.text().to_string();
            start_dev(&ctx_btn, &state, &host_text, &port_text);
        });
    }
    {
        let ctx_btn = ctx.clone();
        let state = state.clone();
        stop_btn.connect_clicked(move |_| {
            let handle = state.borrow().handle.clone();
            if let Some(handle) = handle {
                state.borrow_mut().cancelling = true;
                handle.cancel();
                ctx_btn.refresh();
            }
        });
    }
    {
        let ctx_btn = ctx.clone();
        let state = state.clone();
        browser_btn.connect_clicked(move |_| {
            let url = state.borrow().url.clone();
            if let Some(url) = url
                && is_launchable_url(&url)
            {
                common::open_uri(&ctx_btn, &url);
            }
        });
    }

    let ctx_render = ctx.clone();
    let state_render = state.clone();
    ctx.register(move |app| {
        let snapshot = state_render.borrow();
        start_btn.set_sensitive(!snapshot.running);
        stop_btn.set_sensitive(snapshot.running && !snapshot.cancelling);
        browser_btn.set_sensitive(snapshot.url.as_deref().is_some_and(is_launchable_url));

        let status_text = if snapshot.running {
            if snapshot.cancelling {
                app.t_or("toolbox.dev_stopping", "正在停止…", "Stopping…")
            } else {
                app.t_or("toolbox.dev_running", "运行中", "Running")
            }
        } else {
            match snapshot.status.as_deref() {
                Some("stopped") => app.t_or("toolbox.dev_stopped", "已停止", "Stopped"),
                Some("exited") => app.t_or(
                    "toolbox.dev_exited",
                    "开发服务器已退出",
                    "Dev server exited",
                ),
                Some("failed") => app.t_or(
                    "toolbox.dev_failed_status",
                    "启动失败或异常退出",
                    "Failed to start or exited with an error",
                ),
                _ => app.t_or("toolbox.dev_idle", "未启动", "Not started"),
            }
        };
        status_label.set_text(&format!(
            "{}: {status_text}",
            app.t_or("toolbox.status", "状态", "Status")
        ));
        url_label.set_text(&match &snapshot.url {
            Some(url) => format!("URL: {url}"),
            None => String::new(),
        });
        build_label.set_text(&dev_build_text(app, &snapshot));
        let root_path = app.project.as_ref().map(|project| project.root.as_path());
        dirs_label.set_text(&dirs_text(&snapshot, root_path));
        let logs_text = if snapshot.logs.is_empty() {
            app.t_or(
                "toolbox.dev_no_logs",
                "尚无 dev 事件。",
                "No dev events yet.",
            )
        } else {
            diagnostics::scrub_state(app, &snapshot.logs.join("\n"))
        };
        widgets::set_buffer_text(&logs_view, &logs_text);
        let buffer = logs_view.buffer();
        let mut iter = buffer.end_iter();
        logs_view.scroll_to_iter(&mut iter, 0.0, true, 0.0, 1.0);

        widgets::clear_box(&results);
        if let Some(failure) = &snapshot.failure {
            common::append_failure(
                &ctx_render,
                &results,
                "开发预览失败",
                "Dev preview failed",
                failure,
                None,
            );
        }
        drop(snapshot);
    });

    root.upcast()
}

fn start_dev(ctx: &Ctx, state: &Rc<RefCell<DevState>>, host: &str, port: &str) {
    let config_path = ctx
        .state
        .borrow()
        .project
        .as_ref()
        .map(|project| project.config_path.clone());
    let project_root = ctx
        .state
        .borrow()
        .project
        .as_ref()
        .map(|project| project.root.clone());
    let Some(config_path) = config_path else {
        fail_local(ctx, state, "请先打开工程（需要 polypack.toml）");
        return;
    };
    if !ctx.require_saved_project() {
        return;
    }
    let config = match validate_dev_config(host, port) {
        Ok(config) => config,
        Err(err) => {
            fail_local(ctx, state, &err);
            return;
        }
    };
    let args = match build_dev_args(&config_path, &config) {
        Ok(args) => args,
        Err(err) => {
            fail_local(ctx, state, &err);
            return;
        }
    };
    let sidecar = match ctx.sidecar() {
        Ok(sidecar) => sidecar,
        Err(err) => {
            fail_local(ctx, state, &err);
            return;
        }
    };
    let Some(token) = ctx.begin_task("polypack dev") else {
        return;
    };
    let generation = ctx.project_generation();
    let (env, extra_path) = ctx.env_and_path();
    crate::applog::record_gui("toolbox: dev preview start");
    let spec = stream::StreamSpec {
        args: &args,
        cwd: project_root.as_deref(),
        env: &env,
        extra_path: &extra_path,
    };
    let state_event = state.clone();
    let ctx_event = ctx.clone();
    let on_event = move |value: serde_json::Value| {
        if !ctx_event.project_is_current(generation) {
            return;
        }
        let mut slot = state_event.borrow_mut();
        match parse_dev_event(&value) {
            Some(DevEvent::Started { url, ui, core }) => {
                slot.url = Some(url.clone());
                slot.ui = Some(ui);
                slot.core = Some(core);
                slot.failure = None;
                push_log(&mut slot.logs, format!("dev_started {url}"));
            }
            Some(DevEvent::Rebuilt { build, ui, core }) => {
                slot.build = Some(build);
                slot.rebuilt_ui = ui;
                slot.rebuilt_core = core;
                push_log(
                    &mut slot.logs,
                    format!("dev_rebuilt #{build} ui={ui} core={core}"),
                );
            }
            None => {
                if let Some(name) = value.get("event").and_then(serde_json::Value::as_str) {
                    push_log(&mut slot.logs, name.to_string());
                }
            }
        }
        drop(slot);
        ctx_event.refresh();
    };
    let state_done = state.clone();
    let ctx_done = ctx.clone();
    let token_done = token.clone();
    let on_done = move |outcome: StreamOutcome| {
        let current = ctx_done.project_is_current(generation);
        {
            let mut slot = state_done.borrow_mut();
            slot.running = false;
            slot.cancelling = false;
            slot.handle = None;
            slot.url = None;
            if !current {
                slot.ui = None;
                slot.core = None;
                slot.build = None;
                slot.rebuilt_ui = false;
                slot.rebuilt_core = false;
                slot.logs.clear();
                slot.failure = None;
                slot.status = None;
            } else if outcome.cancelled {
                slot.status = Some("stopped".to_string());
                slot.failure = None;
                push_log(&mut slot.logs, "dev stopped (cancelled)".to_string());
            } else if outcome.success {
                slot.status = Some("exited".to_string());
                slot.failure = None;
                push_log(&mut slot.logs, "dev exited".to_string());
            } else {
                slot.status = Some("failed".to_string());
                slot.failure = Some(failure_from(&[], &outcome.stderr, outcome.code));
                push_log(&mut slot.logs, "dev failed".to_string());
            }
        }
        ctx_done.end_task(&token_done);
        ctx_done.refresh();
    };
    match stream::start_stream(&ctx.cancels, &sidecar, spec, on_event, on_done) {
        Ok(handle) => {
            let mut slot = state.borrow_mut();
            slot.running = true;
            slot.cancelling = false;
            slot.status = None;
            slot.failure = None;
            slot.build = None;
            slot.ui = None;
            slot.core = None;
            slot.logs.clear();
            slot.handle = Some(handle);
            drop(slot);
            ctx.refresh();
        }
        Err(err) => {
            fail_local(ctx, state, &format!("无法启动开发预览：{err}"));
            ctx.end_task(&token);
        }
    }
}

fn fail_local(ctx: &Ctx, state: &Rc<RefCell<DevState>>, message: &str) {
    {
        let mut slot = state.borrow_mut();
        slot.failure = Some(common::local_failure(message.to_string()));
    }
    ctx.refresh();
}

fn dev_build_text(app: &crate::ui::AppState, state: &DevState) -> String {
    let flag = |changed: bool| {
        if changed {
            app.t_or("toolbox.rebuilt_yes", "已重建", "rebuilt")
        } else {
            app.t_or("toolbox.rebuilt_no", "未变化", "unchanged")
        }
    };
    match state.build {
        Some(build) => format!(
            "{}: build {build}（UI: {}，core: {}）",
            app.t_or("toolbox.dev_build", "最近重建", "Latest rebuild"),
            flag(state.rebuilt_ui),
            flag(state.rebuilt_core)
        ),
        None if state.running => app.t_or(
            "toolbox.dev_waiting",
            "等待首次 dev_rebuilt 事件…",
            "Waiting for the first dev_rebuilt event…",
        ),
        None => String::new(),
    }
}

fn dirs_text(state: &DevState, root: Option<&std::path::Path>) -> String {
    let ui = state
        .ui
        .as_deref()
        .map(|path| crate::applog::scrub_text(path, root));
    let core = state
        .core
        .as_deref()
        .map(|path| crate::applog::scrub_text(path, root));
    match (ui, core) {
        (None, None) => String::new(),
        (ui, core) => format!(
            "UI: {} · core: {}",
            ui.unwrap_or_else(|| "—".to_string()),
            core.unwrap_or_else(|| "—".to_string())
        ),
    }
}
