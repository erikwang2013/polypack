//! 工具箱 · 密钥扫描：目录选择、历史开关、命中列表、pre-commit 钩子状态与安装。

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::toolbox::scan::{self as scan_svc, HookStatus, ScanQuery, ScanReport};
use crate::toolbox::{CliFailure, failure_from};
use crate::ui::{Ctx, spawn_job, widgets};

use super::common;

mod render;

#[derive(Default)]
struct ScanState {
    running: bool,
    installing: bool,
    report: Option<ScanReport>,
    failure: Option<CliFailure>,
    notice: Option<String>,
}

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let root = widgets::vbox(12);
    root.set_margin_top(12);
    root.set_margin_bottom(12);
    root.set_margin_start(12);
    root.set_margin_end(12);
    root.set_hexpand(true);

    let title = widgets::heading("");
    ctx.bind_text_or(&title, "toolbox.scan", "密钥扫描", "Secret scan");
    root.append(&title);
    let intro = widgets::dim("");
    ctx.bind_text_or(
        &intro,
        "toolbox.scan_intro",
        "扫描目录中疑似密钥材料；命中时 CLI 以退出码 1 返回 E_SCAN_0001，结果仍会列出（上下文由 CLI 脱敏）。",
        "Scan a directory for potential secret material; hits exit with code 1 / E_SCAN_0001 and are still listed (excerpts are redacted by the CLI).",
    );
    root.append(&intro);

    let dir_row = widgets::hbox(8);
    let dir_label = widgets::wrap("");
    ctx.bind_text_or(&dir_label, "toolbox.scan_dir", "扫描目录", "Scan directory");
    let dir_entry = gtk::Entry::new();
    dir_entry.set_hexpand(true);
    dir_entry.set_placeholder_text(Some("/path/to/project"));
    let choose_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &choose_btn,
        "common.choose_folder",
        "选择文件夹",
        "Choose folder",
    );
    {
        let ctx_btn = ctx.clone();
        let entry = dir_entry.clone();
        choose_btn.connect_clicked(move |_| {
            let title = ctx_btn.t_or("common.choose_folder", "选择文件夹", "Choose folder");
            crate::ui::plugins::pick_folder(&ctx_btn, &title, &entry);
        });
    }
    dir_row.append(&dir_label);
    dir_row.append(&dir_entry);
    dir_row.append(&choose_btn);
    root.append(&dir_row);

    let history_check = gtk::CheckButton::with_label("");
    ctx.bind_text_or(
        &history_check,
        "toolbox.scan_history",
        "扫描 Git 历史（--history）",
        "Scan Git history (--history)",
    );
    root.append(&history_check);
    let flags_note = widgets::dim("");
    ctx.bind_text_or(
        &flags_note,
        "toolbox.scan_flags_note",
        "CLI 仅提供 --dir / --history / --install-hook，没有 workspace 开关；扫描整个工作区请选择其根目录。",
        "The CLI only offers --dir / --history / --install-hook; there is no workspace flag. Point --dir at the workspace root to scan a whole workspace.",
    );
    root.append(&flags_note);

    let buttons = widgets::hbox(8);
    let scan_btn = gtk::Button::with_label("");
    ctx.bind_text_or(&scan_btn, "toolbox.scan_start", "开始扫描", "Start scan");
    let copy_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &copy_btn,
        "toolbox.copy_report",
        "复制扫描报告",
        "Copy scan report",
    );
    buttons.append(&scan_btn);
    buttons.append(&copy_btn);
    root.append(&buttons);

    let status = widgets::dim("");
    root.append(&status);
    let results = widgets::vbox(10);
    root.append(&results);

    let state = Rc::new(RefCell::new(ScanState::default()));
    let initial_root = ctx
        .state
        .borrow()
        .project
        .as_ref()
        .map(|project| project.root.clone());
    if let Some(dir) = &initial_root {
        dir_entry.set_text(&dir.to_string_lossy());
    }
    let last_default: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(initial_root));

    {
        let ctx_btn = ctx.clone();
        let state = state.clone();
        let entry = dir_entry.clone();
        let history = history_check.clone();
        scan_btn.connect_clicked(move |_| {
            if state.borrow().running || state.borrow().installing {
                return;
            }
            let query = ScanQuery {
                dir: entry.text().trim().to_string(),
                history: history.is_active(),
            };
            crate::applog::record_gui("toolbox: scan");
            start_scan(&ctx_btn, &state, query);
        });
    }
    {
        let ctx_btn = ctx.clone();
        let state = state.clone();
        copy_btn.connect_clicked(move |_| {
            let report = state.borrow().report.clone();
            if let Some(report) = report {
                ctx_btn
                    .window
                    .clipboard()
                    .set_text(&scan_svc::format_report(&report));
            }
        });
    }

    let ctx_render = ctx.clone();
    let state_render = state.clone();
    let entry_render = dir_entry.clone();
    let scan_btn_render = scan_btn.clone();
    let copy_btn_render = copy_btn.clone();
    ctx.register(move |app| {
        if let Some(current) = app.project.as_ref().map(|project| project.root.clone()) {
            let changed = last_default.borrow().as_ref() != Some(&current);
            if changed {
                let text = entry_render.text().to_string();
                let old_default = last_default.borrow().clone();
                if text.trim().is_empty()
                    || old_default
                        .as_ref()
                        .is_some_and(|old| text == old.to_string_lossy())
                {
                    entry_render.set_text(&current.to_string_lossy());
                }
                *last_default.borrow_mut() = Some(current);
            }
        }
        let snapshot = state_render.borrow();
        scan_btn_render.set_sensitive(!snapshot.running && !snapshot.installing);
        copy_btn_render.set_sensitive(snapshot.report.is_some());
        if snapshot.running {
            status.set_text(&app.t_or("toolbox.scanning", "正在扫描…", "Scanning…"));
            status.set_visible(true);
        } else if snapshot.installing {
            status.set_text(&app.t_or(
                "toolbox.hook_installing",
                "正在安装提交钩子…",
                "Installing commit hook…",
            ));
            status.set_visible(true);
        } else {
            status.set_text("");
            status.set_visible(false);
        }
        widgets::clear_box(&results);
        if let Some(notice) = &snapshot.notice {
            common::append_notice(&ctx_render, &results, "", notice);
        }
        if let Some(failure) = &snapshot.failure {
            common::append_failure(
                &ctx_render,
                &results,
                "密钥扫描失败",
                "Secret scan failed",
                failure,
                None,
            );
        }
        if let Some(report) = &snapshot.report {
            render::render_report(&ctx_render, &results, app, report, &state_render);
        }
        drop(snapshot);
    });

    root.upcast()
}

fn start_scan(ctx: &Ctx, state: &Rc<RefCell<ScanState>>, query: ScanQuery) {
    let sidecar = match ctx.sidecar() {
        Ok(sidecar) => sidecar,
        Err(err) => {
            let mut slot = state.borrow_mut();
            slot.failure = Some(common::local_failure(err));
            slot.report = None;
            drop(slot);
            ctx.refresh();
            return;
        }
    };
    let Some(token) = ctx.begin_task("polypack scan") else {
        return;
    };
    let generation = ctx.project_generation();
    {
        let mut slot = state.borrow_mut();
        slot.running = true;
        slot.failure = None;
        slot.notice = None;
    }
    ctx.refresh();
    let (env, extra_path) = ctx.env_and_path();
    let ctx_done = ctx.clone();
    let state_done = state.clone();
    let ctx_fail = ctx.clone();
    let state_fail = state.clone();
    let token_done = token.clone();
    let token_fail = token.clone();
    spawn_job(
        move || scan_svc::run_scan(&sidecar, &query, &env, &extra_path),
        move |result| {
            let current = ctx_done.project_is_current(generation);
            {
                let mut slot = state_done.borrow_mut();
                slot.running = false;
                if !current {
                    slot.report = None;
                    slot.failure = None;
                    slot.notice = None;
                } else {
                    match result {
                        Ok(run) => {
                            if let Some(report) = run.report {
                                slot.report = Some(report);
                                slot.failure = None;
                            } else {
                                slot.report = None;
                                slot.failure = Some(failure_from(
                                    &run.output.events,
                                    &run.output.stderr,
                                    run.output.code,
                                ));
                            }
                        }
                        Err(err) => {
                            slot.report = None;
                            slot.failure = Some(common::local_failure(err));
                        }
                    }
                }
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

fn install_hook(ctx: &Ctx, state: &Rc<RefCell<ScanState>>, dir: String) {
    if state.borrow().installing || state.borrow().running {
        return;
    }
    let heading = ctx.t_or(
        "toolbox.install_hook",
        "安装提交钩子",
        "Install commit hook",
    );
    let body = ctx.t_or(
        "toolbox.hook_confirm_body",
        "将写入 .git/hooks/pre-commit：每次提交前运行 polypack 密钥扫描。若找不到可执行 polypack，钩子 fail-open（放行提交并告警）。卸载方式：删除 .git/hooks/pre-commit。确认安装？",
        "This writes .git/hooks/pre-commit to run a polypack secret scan before each commit. If the polypack binary is missing or not executable, the hook fails open (allows the commit with a warning). To uninstall, delete .git/hooks/pre-commit. Install now?",
    );
    let confirm_label = ctx.t_or(
        "toolbox.install_hook",
        "安装提交钩子",
        "Install commit hook",
    );
    let cancel_label = ctx.tr("common.cancel");
    let ctx_confirm = ctx.clone();
    let state_confirm = state.clone();
    widgets::confirm(
        &ctx.window,
        &heading,
        &body,
        &confirm_label,
        &cancel_label,
        false,
        move || {
            let sidecar = match ctx_confirm.sidecar() {
                Ok(sidecar) => sidecar,
                Err(err) => {
                    {
                        let mut slot = state_confirm.borrow_mut();
                        slot.failure = Some(common::local_failure(err));
                    }
                    ctx_confirm.refresh();
                    return;
                }
            };
            {
                let mut slot = state_confirm.borrow_mut();
                slot.installing = true;
                slot.failure = None;
                slot.notice = None;
            }
            crate::applog::record_gui("toolbox: install scan hook");
            ctx_confirm.refresh();
            let (env, extra_path) = ctx_confirm.env_and_path();
            let ctx_done = ctx_confirm.clone();
            let state_done = state_confirm.clone();
            let ctx_fail = ctx_confirm.clone();
            let state_fail = state_confirm.clone();
            spawn_job(
                move || scan_svc::run_install_hook(&sidecar, &dir, &env, &extra_path),
                move |result| {
                    {
                        let mut slot = state_done.borrow_mut();
                        slot.installing = false;
                        match result {
                            Ok(install) => {
                                if let Some(installed) = install.installed {
                                    if let Some(report) = slot.report.as_mut() {
                                        report.hook = HookStatus {
                                            installed: true,
                                            managed: true,
                                            path: installed,
                                        };
                                    }
                                    slot.notice = Some(ctx_done.t_or(
                                        "toolbox.hook_installed",
                                        "已安装提交钩子：.git/hooks/pre-commit",
                                        "Commit hook installed: .git/hooks/pre-commit",
                                    ));
                                    slot.failure = None;
                                } else {
                                    slot.failure = Some(failure_from(
                                        &install.output.events,
                                        &install.output.stderr,
                                        install.output.code,
                                    ));
                                }
                            }
                            Err(err) => {
                                slot.failure = Some(common::local_failure(err));
                            }
                        }
                    }
                    ctx_done.refresh();
                },
                move || {
                    {
                        let mut slot = state_fail.borrow_mut();
                        slot.installing = false;
                        slot.failure = Some(common::job_failed(&ctx_fail));
                    }
                    ctx_fail.refresh();
                },
            );
        },
    );
}
