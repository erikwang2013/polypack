//! 工具箱 · 清理与存储总览：`.polypack/` 分类占用、dry-run 预演与确认清理。

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::toolbox::clean::{
    self as clean_svc, CleanReport, CleanSelection, StorageOverview, build_clean_args,
    parse_clean_report, storage_overview,
};
use crate::toolbox::{CliFailure, failure_from};
use crate::ui::{Ctx, spawn_job, widgets};

use super::common;

mod render;

#[derive(Default)]
struct CleanState {
    overview: Option<StorageOverview>,
    overview_loading: bool,
    overview_error: Option<String>,
    report: Option<CleanReport>,
    failure: Option<CliFailure>,
    running: bool,
}

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let root = widgets::vbox(12);
    root.set_margin_top(12);
    root.set_margin_bottom(12);
    root.set_margin_start(12);
    root.set_margin_end(14);
    root.set_hexpand(true);

    let title = widgets::heading("");
    ctx.bind_text_or(
        &title,
        "toolbox.clean_title",
        "清理与存储总览",
        "Cleanup and storage overview",
    );
    root.append(&title);

    // 存储总览
    let overview_header = widgets::hbox(12);
    let overview_title = widgets::section("");
    ctx.bind_text_or(
        &overview_title,
        "toolbox.storage_overview",
        "存储总览（.polypack/）",
        "Storage overview (.polypack/)",
    );
    overview_title.set_hexpand(true);
    let overview_btn = gtk::Button::with_label("");
    ctx.bind_text(&overview_btn, "common.refresh");
    overview_header.append(&overview_title);
    overview_header.append(&overview_btn);
    root.append(&overview_header);
    let overview_summary = widgets::wrap("");
    root.append(&overview_summary);
    let overview_box = widgets::vbox(6);
    root.append(&overview_box);

    // 清理表单
    let clean_title = widgets::section("");
    ctx.bind_text_or(&clean_title, "toolbox.clean", "清理", "Clean");
    root.append(&clean_title);

    let cache_check = gtk::CheckButton::with_label("");
    ctx.bind_text_or(
        &cache_check,
        "toolbox.clean_cache",
        "缓存（.polypack/cache）",
        "Cache (.polypack/cache)",
    );
    cache_check.set_active(true);
    let artifacts_check = gtk::CheckButton::with_label("");
    ctx.bind_text_or(
        &artifacts_check,
        "toolbox.clean_artifacts",
        "构建产物（.polypack/artifacts）",
        "Artifacts (.polypack/artifacts)",
    );
    artifacts_check.set_active(true);
    let packages_check = gtk::CheckButton::with_label("");
    ctx.bind_text_or(
        &packages_check,
        "toolbox.clean_packages",
        "打包产物（.polypack/packages）",
        "Packages (.polypack/packages)",
    );
    packages_check.set_active(true);
    let all_check = gtk::CheckButton::with_label("");
    ctx.bind_text_or(
        &all_check,
        "toolbox.clean_all",
        "全部（--all：缓存 + 产物 + 打包产物）",
        "All (--all: cache + artifacts + packages)",
    );
    root.append(&cache_check);
    root.append(&artifacts_check);
    root.append(&packages_check);
    root.append(&all_check);
    {
        let cache = cache_check.clone();
        let artifacts = artifacts_check.clone();
        let packages = packages_check.clone();
        all_check.connect_toggled(move |all| {
            let active = !all.is_active();
            cache.set_sensitive(active);
            artifacts.set_sensitive(active);
            packages.set_sensitive(active);
        });
    }
    let clean_note = widgets::dim("");
    ctx.bind_text_or(
        &clean_note,
        "toolbox.clean_note",
        "CLI 没有单独的 --packages 开关：--artifacts 会同时清理 .polypack/artifacts 与 .polypack/packages。--all 等价于同时清缓存与产物（同样含打包产物）；sbom / publish / repo / plugin-index 不在 clean 范围。默认先 dry-run，确认后才加 --yes。",
        "The CLI has no separate --packages flag: --artifacts clears both .polypack/artifacts and .polypack/packages. --all clears cache and artifacts (packages included); sbom / publish / repo / plugin-index are outside clean's scope. Runs dry-run first and only adds --yes after confirmation.",
    );
    root.append(&clean_note);

    let buttons = widgets::hbox(8);
    let dry_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &dry_btn,
        "toolbox.clean_dry_run",
        "预演列表",
        "Preview list",
    );
    let exec_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &exec_btn,
        "toolbox.clean_execute",
        "确认执行清理",
        "Confirm cleanup",
    );
    buttons.append(&dry_btn);
    buttons.append(&exec_btn);
    root.append(&buttons);
    let status = widgets::dim("");
    root.append(&status);
    let results = widgets::vbox(10);
    root.append(&results);

    let state = Rc::new(RefCell::new(CleanState::default()));
    let last_root: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));

    {
        let ctx_btn = ctx.clone();
        let state = state.clone();
        overview_btn.connect_clicked(move |_| {
            let root = ctx_btn
                .state
                .borrow()
                .project
                .as_ref()
                .map(|project| project.root.clone());
            if let Some(root) = root {
                start_overview(&ctx_btn, &state, root);
                ctx_btn.refresh();
            }
        });
    }
    {
        let ctx_btn = ctx.clone();
        let state = state.clone();
        let cache = cache_check.clone();
        let artifacts = artifacts_check.clone();
        let packages = packages_check.clone();
        let all = all_check.clone();
        dry_btn.connect_clicked(move |_| {
            if state.borrow().running {
                return;
            }
            let selection = selection_of(&cache, &artifacts, &packages, &all);
            if let Err(err) = build_clean_args(&selection, false) {
                fail_local(&ctx_btn, &state, err);
                return;
            }
            run_clean_action(&ctx_btn, &state, selection, false);
        });
    }
    {
        let ctx_btn = ctx.clone();
        let state = state.clone();
        let cache = cache_check.clone();
        let artifacts = artifacts_check.clone();
        let packages = packages_check.clone();
        let all = all_check.clone();
        exec_btn.connect_clicked(move |_| {
            if state.borrow().running {
                return;
            }
            let selection = selection_of(&cache, &artifacts, &packages, &all);
            let args = match build_clean_args(&selection, true) {
                Ok(args) => args,
                Err(err) => {
                    fail_local(&ctx_btn, &state, err);
                    return;
                }
            };
            let heading = ctx_btn.t_or(
                "toolbox.clean_execute",
                "确认执行清理",
                "Confirm cleanup",
            );
            let body = if ctx_btn.state.borrow().lang() == "zh" {
                format!(
                    "将执行 `polypack {}`（--yes 会实际删除所选范围，不可恢复；包含打包产物时由 --artifacts 一并清除）。",
                    args.join(" ")
                )
            } else {
                format!(
                    "This runs `polypack {}` (--yes deletes the selected scope immediately; --artifacts also clears package outputs).",
                    args.join(" ")
                )
            };
            let confirm_label =
                ctx_btn.t_or("toolbox.clean_confirm_yes", "确认清理", "Clean now");
            let cancel_label = ctx_btn.tr("common.cancel");
            let ctx_confirm = ctx_btn.clone();
            let state_confirm = state.clone();
            widgets::confirm(
                &ctx_btn.window,
                &heading,
                &body,
                &confirm_label,
                &cancel_label,
                true,
                move || {
                    run_clean_action(&ctx_confirm, &state_confirm, selection, true);
                },
            );
        });
    }

    let ctx_render = ctx.clone();
    let state_render = state.clone();
    let dry_render = dry_btn.clone();
    let exec_render = exec_btn.clone();
    ctx.register(move |app| {
        let root = app.project.as_ref().map(|project| project.root.clone());
        if *last_root.borrow() != root {
            *last_root.borrow_mut() = root.clone();
            match root {
                Some(root) => start_overview(&ctx_render, &state_render, root),
                None => {
                    let mut slot = state_render.borrow_mut();
                    slot.overview = None;
                    slot.overview_loading = false;
                    slot.overview_error = None;
                }
            }
        }
        let snapshot = state_render.borrow();
        dry_render.set_sensitive(!snapshot.running);
        exec_render.set_sensitive(!snapshot.running);
        status.set_text(&if snapshot.running {
            app.t_or("toolbox.clean_running", "正在执行…", "Working…")
        } else {
            String::new()
        });
        render::render_overview(
            &ctx_render,
            &overview_summary,
            &overview_box,
            app,
            &snapshot,
        );
        widgets::clear_box(&results);
        if let Some(failure) = &snapshot.failure {
            common::append_failure(
                &ctx_render,
                &results,
                "清理失败",
                "Cleanup failed",
                failure,
                None,
            );
        }
        if let Some(report) = &snapshot.report {
            render::render_report(&ctx_render, &results, app, report);
        }
        drop(snapshot);
    });

    root.upcast()
}

fn selection_of(
    cache: &gtk::CheckButton,
    artifacts: &gtk::CheckButton,
    packages: &gtk::CheckButton,
    all: &gtk::CheckButton,
) -> CleanSelection {
    CleanSelection {
        cache: cache.is_active(),
        artifacts: artifacts.is_active(),
        packages: packages.is_active(),
        all: all.is_active(),
    }
}

fn start_overview(ctx: &Ctx, state: &Rc<RefCell<CleanState>>, root: PathBuf) {
    let generation = ctx.project_generation();
    {
        let mut slot = state.borrow_mut();
        slot.overview = None;
        slot.overview_loading = true;
        slot.overview_error = None;
    }
    let ctx_done = ctx.clone();
    let state_done = state.clone();
    let ctx_fail = ctx.clone();
    let state_fail = state.clone();
    spawn_job(
        move || storage_overview(&root),
        move |overview| {
            if !ctx_done.project_is_current(generation) {
                return;
            }
            {
                let mut slot = state_done.borrow_mut();
                slot.overview = Some(overview);
                slot.overview_loading = false;
                slot.overview_error = None;
            }
            ctx_done.refresh();
        },
        move || {
            if !ctx_fail.project_is_current(generation) {
                return;
            }
            {
                let mut slot = state_fail.borrow_mut();
                slot.overview_loading = false;
                slot.overview_error = Some(ctx_fail.t_or(
                    "job.failed",
                    "后台任务异常中断",
                    "Background task failed unexpectedly",
                ));
            }
            ctx_fail.refresh();
        },
    );
}

fn fail_local(ctx: &Ctx, state: &Rc<RefCell<CleanState>>, message: String) {
    {
        let mut slot = state.borrow_mut();
        slot.failure = Some(common::local_failure(message));
    }
    ctx.refresh();
}

fn run_clean_action(
    ctx: &Ctx,
    state: &Rc<RefCell<CleanState>>,
    selection: CleanSelection,
    yes: bool,
) {
    let root = ctx
        .state
        .borrow()
        .project
        .as_ref()
        .map(|project| project.root.clone());
    let Some(root) = root else {
        fail_local(
            ctx,
            state,
            "请先打开工程（clean 以工程根目录为当前目录）".to_string(),
        );
        return;
    };
    let sidecar = match ctx.sidecar() {
        Ok(sidecar) => sidecar,
        Err(err) => {
            fail_local(ctx, state, err);
            return;
        }
    };
    if let Err(err) = build_clean_args(&selection, yes) {
        fail_local(ctx, state, err);
        return;
    }
    let Some(token) = ctx.begin_task("polypack clean") else {
        return;
    };
    let generation = ctx.project_generation();
    {
        let mut slot = state.borrow_mut();
        slot.running = true;
        slot.failure = None;
    }
    ctx.refresh();
    let (env, extra_path) = ctx.env_and_path();
    crate::applog::record_gui(if yes {
        "toolbox: clean execute"
    } else {
        "toolbox: clean dry-run"
    });
    let ctx_done = ctx.clone();
    let state_done = state.clone();
    let ctx_fail = ctx.clone();
    let state_fail = state.clone();
    let root_job = root.clone();
    let token_done = token.clone();
    let token_fail = token.clone();
    spawn_job(
        move || clean_svc::run_clean(&sidecar, &selection, yes, &root_job, &env, &extra_path),
        move |result| {
            let current = ctx_done.project_is_current(generation);
            let mut cleaned = false;
            {
                let mut slot = state_done.borrow_mut();
                slot.running = false;
                if !current {
                    slot.report = None;
                    slot.failure = None;
                } else {
                    match result {
                        Ok(output) if output.success => {
                            if let Some(report) = parse_clean_report(&output.events) {
                                slot.report = Some(report);
                                slot.failure = None;
                                cleaned = yes;
                            } else {
                                slot.failure =
                                    Some(failure_from(&output.events, &output.stderr, output.code));
                            }
                        }
                        Ok(output) => {
                            slot.failure =
                                Some(failure_from(&output.events, &output.stderr, output.code));
                        }
                        Err(err) => {
                            slot.failure = Some(common::local_failure(err));
                        }
                    }
                }
            }
            if cleaned {
                start_overview(&ctx_done, &state_done, root.clone());
            }
            ctx_done.end_task(&token_done);
            ctx_done.refresh();
        },
        move || {
            {
                let mut slot = state_fail.borrow_mut();
                slot.running = false;
                if ctx_fail.project_is_current(generation) {
                    slot.failure = Some(common::job_failed(&ctx_fail));
                }
            }
            ctx_fail.end_task(&token_fail);
            ctx_fail.refresh();
        },
    );
}
