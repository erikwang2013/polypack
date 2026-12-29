//! 工具箱 · 设备预览（仅计划）：设备表达式列表、超时 / 起点与 dry-run 计划 JSON。

use std::cell::RefCell;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::toolbox::preview::{
    self as preview_svc, DEFAULT_AT, DEFAULT_TIMEOUT, PlanView, build_preview_args,
    parse_preview_inputs,
};
use crate::toolbox::{CliFailure, failure_from};
use crate::ui::{Ctx, spawn_job, widgets};

use super::common;

#[derive(Default)]
struct PreviewState {
    running: bool,
    plan: Option<PlanView>,
    failure: Option<CliFailure>,
}

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let root = widgets::vbox(12);
    root.set_margin_top(12);
    root.set_margin_bottom(12);
    root.set_margin_start(12);
    root.set_margin_end(12);
    root.set_hexpand(true);

    let title = widgets::heading("");
    ctx.bind_text_or(
        &title,
        "toolbox.device_preview",
        "设备预览（仅计划）",
        "Device preview (plan only)",
    );
    root.append(&title);

    let notice = common::card_box();
    let notice_title = widgets::title("");
    ctx.bind_text_or(
        &notice_title,
        "toolbox.device_preview_note",
        "dry-run：只生成租约计划，不租真实设备。",
        "Dry-run: generates a lease plan without reserving real devices.",
    );
    notice.append(&notice_title);
    let notice_detail = widgets::dim("");
    ctx.bind_text_or(
        &notice_detail,
        "toolbox.device_preview_detail",
        "调用 `polypack preview --dry-run --device … --timeout … --at …`，不会联系任何云测试平台或租用真实设备。",
        "Calls `polypack preview --dry-run --device … --timeout … --at …`; no cloud test lab is contacted and no real device is leased.",
    );
    notice.append(&notice_detail);
    root.append(&notice);

    let devices_title = widgets::section("");
    ctx.bind_text_or(
        &devices_title,
        "toolbox.preview_devices",
        "设备表达式",
        "Device expressions",
    );
    root.append(&devices_title);
    let devices_note = widgets::dim("");
    ctx.bind_text_or(
        &devices_note,
        "toolbox.preview_devices_note",
        "格式 <provider>/<device-id>/<os>[/<target>]（可多条；provider 支持 firebase-test-lab / browserstack-app-automate / aws-device-farm / self-hosted 及简写 firebase / browserstack / aws / self）。",
        "Format <provider>/<device-id>/<os>[/<target>] (repeatable; providers: firebase-test-lab / browserstack-app-automate / aws-device-farm / self-hosted and aliases firebase / browserstack / aws / self).",
    );
    root.append(&devices_note);
    let rows = widgets::vbox(6);
    root.append(&rows);
    let entries: Rc<RefCell<Vec<gtk::Entry>>> = Rc::new(RefCell::new(Vec::new()));
    add_device_row(ctx, &rows, &entries);
    let add_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &add_btn,
        "toolbox.preview_add_device",
        "添加设备",
        "Add device",
    );
    {
        let ctx_btn = ctx.clone();
        let rows = rows.clone();
        let entries = entries.clone();
        add_btn.connect_clicked(move |_| add_device_row(&ctx_btn, &rows, &entries));
    }
    root.append(&add_btn);

    let options = widgets::hbox(12);
    let timeout_label = widgets::wrap("");
    ctx.bind_text_or(
        &timeout_label,
        "toolbox.preview_timeout",
        "租约时长（秒）",
        "Lease timeout (s)",
    );
    let timeout_entry = gtk::Entry::new();
    timeout_entry.set_text(&DEFAULT_TIMEOUT.to_string());
    timeout_entry.set_width_chars(10);
    let at_label = widgets::wrap("");
    ctx.bind_text_or(
        &at_label,
        "toolbox.preview_at",
        "计划起点（--at，秒）",
        "Plan start (--at, s)",
    );
    let at_entry = gtk::Entry::new();
    at_entry.set_text(&DEFAULT_AT.to_string());
    at_entry.set_width_chars(10);
    options.append(&timeout_label);
    options.append(&timeout_entry);
    options.append(&at_label);
    options.append(&at_entry);
    root.append(&options);

    let generate_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &generate_btn,
        "toolbox.preview_generate",
        "生成租约计划（dry-run）",
        "Generate lease plan (dry-run)",
    );
    root.append(&generate_btn);
    let status_label = widgets::dim("");
    root.append(&status_label);
    let results = widgets::vbox(10);
    root.append(&results);

    let state = Rc::new(RefCell::new(PreviewState::default()));
    {
        let ctx_btn = ctx.clone();
        let state = state.clone();
        let entries = entries.clone();
        let timeout_entry = timeout_entry.clone();
        let at_entry = at_entry.clone();
        generate_btn.connect_clicked(move |_| {
            if state.borrow().running {
                return;
            }
            let devices: Vec<String> = entries
                .borrow()
                .iter()
                .map(|entry| entry.text().to_string())
                .collect();
            generate(
                &ctx_btn,
                &state,
                devices,
                &timeout_entry.text(),
                &at_entry.text(),
            );
        });
    }

    let ctx_render = ctx.clone();
    let state_render = state.clone();
    let generate_render = generate_btn.clone();
    ctx.register(move |app| {
        let snapshot = state_render.borrow();
        generate_render.set_sensitive(!snapshot.running);
        status_label.set_text(&if snapshot.running {
            app.t_or(
                "toolbox.preview_running",
                "正在生成计划…",
                "Generating plan…",
            )
        } else {
            String::new()
        });
        widgets::clear_box(&results);
        if let Some(failure) = &snapshot.failure {
            let title_override = failure
                .code
                .as_deref()
                .and_then(|code| preview_svc::localize_code(code, app.lang()))
                .map(str::to_string);
            common::append_failure(
                &ctx_render,
                &results,
                "设备预览失败",
                "Device preview failed",
                failure,
                title_override,
            );
        }
        if let Some(plan) = &snapshot.plan {
            render_plan(&ctx_render, &results, app, plan);
        }
        drop(snapshot);
    });

    root.upcast()
}

fn add_device_row(ctx: &Ctx, rows: &gtk::Box, entries: &Rc<RefCell<Vec<gtk::Entry>>>) {
    let row = widgets::hbox(6);
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("<provider>/<device-id>/<os>[/<target>]"));
    entry.set_hexpand(true);
    let remove = gtk::Button::with_label("");
    ctx.bind_text_or(&remove, "common.remove", "移除", "Remove");
    {
        let rows_c = rows.clone();
        let entries_c = entries.clone();
        let row_c = row.clone();
        let entry_c = entry.clone();
        remove.connect_clicked(move |_| {
            rows_c.remove(&row_c);
            entries_c.borrow_mut().retain(|item| item != &entry_c);
        });
    }
    row.append(&entry);
    row.append(&remove);
    rows.append(&row);
    entries.borrow_mut().push(entry);
}

fn generate(
    ctx: &Ctx,
    state: &Rc<RefCell<PreviewState>>,
    devices: Vec<String>,
    timeout: &str,
    at: &str,
) {
    let query = match parse_preview_inputs(&devices, timeout, at) {
        Ok(query) => query,
        Err(err) => {
            fail_local(ctx, state, err);
            return;
        }
    };
    if let Err(err) = build_preview_args(&query) {
        fail_local(ctx, state, err);
        return;
    }
    if !ctx.require_saved_project() {
        return;
    }
    let sidecar = match ctx.sidecar() {
        Ok(sidecar) => sidecar,
        Err(err) => {
            fail_local(ctx, state, err);
            return;
        }
    };
    let cwd = ctx
        .state
        .borrow()
        .project
        .as_ref()
        .map(|project| project.root.clone());
    let Some(token) = ctx.begin_task("polypack preview") else {
        return;
    };
    let generation = ctx.project_generation();
    {
        let mut slot = state.borrow_mut();
        slot.running = true;
        slot.failure = None;
        slot.plan = None;
    }
    ctx.refresh();
    let (env, extra_path) = ctx.env_and_path();
    crate::applog::record_gui("toolbox: preview plan");
    let ctx_done = ctx.clone();
    let state_done = state.clone();
    let ctx_fail = ctx.clone();
    let state_fail = state.clone();
    let token_done = token.clone();
    let token_fail = token;
    spawn_job(
        move || preview_svc::run_plan(&sidecar, &query, cwd.as_deref(), &env, &extra_path),
        move |result| {
            let current = ctx_done.project_is_current(generation);
            {
                let mut slot = state_done.borrow_mut();
                slot.running = false;
                if current {
                    match result {
                        Ok(output) => {
                            if let Some(plan) = preview_svc::extract_plan(&output.events) {
                                slot.plan = Some(plan);
                                slot.failure = None;
                            } else {
                                slot.plan = None;
                                slot.failure =
                                    Some(failure_from(&output.events, &output.stderr, output.code));
                            }
                        }
                        Err(err) => {
                            slot.plan = None;
                            slot.failure = Some(common::local_failure(err));
                        }
                    }
                } else {
                    slot.plan = None;
                    slot.failure = None;
                }
            }
            ctx_done.end_task(&token_done);
            ctx_done.refresh();
        },
        move || {
            let current = ctx_fail.project_is_current(generation);
            {
                let mut slot = state_fail.borrow_mut();
                slot.running = false;
                if !current {
                    slot.plan = None;
                }
                slot.failure = current.then(|| common::job_failed(&ctx_fail));
            }
            ctx_fail.end_task(&token_fail);
            ctx_fail.refresh();
        },
    );
}

fn fail_local(ctx: &Ctx, state: &Rc<RefCell<PreviewState>>, message: String) {
    {
        let mut slot = state.borrow_mut();
        slot.plan = None;
        slot.failure = Some(common::local_failure(message));
    }
    ctx.refresh();
}

fn render_plan(ctx: &Ctx, box_: &gtk::Box, app: &crate::ui::AppState, plan: &PlanView) {
    let summary = format!(
        "protocol {} · farm_protocol {} · job_kind {} · {} {} · {} {}",
        plan.protocol,
        plan.farm_protocol,
        plan.job_kind,
        app.tr("state.dry_run"),
        plan.dry_run,
        app.t_or("toolbox.leases", "租约", "leases"),
        plan.lease_count
    );
    box_.append(&widgets::wrap(&summary));
    if !plan.leases.is_empty() {
        let list = widgets::vbox(4);
        for lease in &plan.leases {
            let line = format!(
                "{} · {} · {} · {}/{} · {}s · {}→{}",
                lease.lease_id,
                lease.provider,
                lease.device_id,
                lease.os,
                lease.target,
                lease.timeout_secs,
                lease.acquired_at,
                lease.expires_at
            );
            let label = common::wrap_word(&line);
            label.set_selectable(true);
            list.append(&label);
        }
        box_.append(&list);
    }
    let json_title = widgets::section(&app.t_or("toolbox.plan_json", "计划 JSON", "Plan JSON"));
    box_.append(&json_title);
    let view = widgets::text_view(true);
    widgets::set_buffer_text(&view, &plan.pretty);
    let scroller = widgets::scrolled_text(&view, 180);
    scroller.set_max_content_height(340);
    box_.append(&scroller);
    box_.append(&common::copy_button(
        ctx,
        plan.pretty.clone(),
        "toolbox.copy_json",
        "复制计划 JSON",
        "Copy plan JSON",
    ));
}
