//! 校验与 SBOM 页：作用域/目标选择、开关、流式校验事件、取消与结果渲染。

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::ui::{Ctx, widgets};
use crate::verify::{VerifyUiState, member_id, sbom_output_dir};

use super::build_output::desired_targets;
use super::verify_output::{PageWidgets, refresh_output};
use super::verify_run::{Request, Running, Shared, run_clicked, start_verify};

pub fn verify(ctx: &Ctx) -> gtk::Widget {
    let root = widgets::vbox(12);
    root.set_margin_top(24);
    root.set_margin_bottom(24);
    root.set_margin_start(24);
    root.set_margin_end(24);

    let title = widgets::heading(&ctx.tr("verify.title"));
    ctx.bind_text(&title, "verify.title");
    root.append(&title);
    let intro = widgets::dim("");
    ctx.bind_text_or(
        &intro,
        "verify.intro",
        "运行目标声明的校验器、可复现二跑比对，并按需生成 SBOM。",
        "Run declared target checkers, reproducible double-run comparison, and SBOM generation.",
    );
    root.append(&intro);
    let empty_label = widgets::wrap("");
    empty_label.set_visible(false);
    root.append(&empty_label);

    let scope_box = widgets::hbox(8);
    let scope_label = widgets::dim("");
    ctx.bind_text_or(&scope_label, "verify.scope_label", "校验范围", "Scope");
    let scope_dropdown = gtk::DropDown::from_strings(&["…"]);
    scope_box.append(&scope_label);
    scope_box.append(&scope_dropdown);
    scope_box.set_visible(false);
    root.append(&scope_box);

    let choose_label = widgets::section("");
    ctx.bind_text_or(
        &choose_label,
        "verify.choose_targets",
        "选择目标",
        "Targets",
    );
    root.append(&choose_label);
    let target_hint = widgets::dim("");
    root.append(&target_hint);
    let checks_box = widgets::vbox(4);
    root.append(&checks_box);

    let repro_check = gtk::CheckButton::with_label("");
    ctx.bind_text(&repro_check, "verify.reproducible");
    let repro_hint = widgets::dim("");
    ctx.bind_text(&repro_hint, "verify.reproducible_hint");
    let allow_check = gtk::CheckButton::with_label("");
    ctx.bind_text(&allow_check, "verify.allow_skipped");
    let allow_hint = widgets::dim("");
    ctx.bind_text_or(
        &allow_hint,
        "verify.allow_skipped_hint",
        "全部目标都跳过时仍以 0 退出（CI 用；跳过原因仍逐条列出）。",
        "Treat all-skipped as success (for CI; skip reasons are still listed).",
    );
    let sbom_note = widgets::dim("");
    ctx.bind_text(&sbom_note, "verify.sbom_note");
    root.append(&repro_check);
    root.append(&repro_hint);
    root.append(&allow_check);
    root.append(&allow_hint);
    root.append(&sbom_note);

    let controls = widgets::hbox(8);
    let run_btn = gtk::Button::with_label("");
    run_btn.add_css_class("suggested");
    let sbom_btn = gtk::Button::with_label("");
    let cancel_btn = gtk::Button::with_label(&ctx.tr("common.cancel"));
    ctx.bind_text(&cancel_btn, "common.cancel");
    cancel_btn.add_css_class("destructive");
    cancel_btn.set_sensitive(false);
    let rerun_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &rerun_btn,
        "verify.rerun",
        "重新校验",
        "Re-run verification",
    );
    rerun_btn.set_visible(false);
    let open_sbom_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &open_sbom_btn,
        "verify.open_sbom_dir",
        "打开 SBOM 目录",
        "Open SBOM folder",
    );
    open_sbom_btn.set_visible(false);
    controls.append(&run_btn);
    controls.append(&sbom_btn);
    controls.append(&cancel_btn);
    controls.append(&rerun_btn);
    controls.append(&open_sbom_btn);
    root.append(&controls);

    let status_label = widgets::title("");
    root.append(&status_label);
    let meta_label = widgets::dim("");
    root.append(&meta_label);
    let sbom_dir_label = widgets::dim("");
    sbom_dir_label.set_visible(false);
    root.append(&sbom_dir_label);
    let result_box = widgets::vbox(6);
    root.append(&result_box);

    let event_stream = widgets::section(&ctx.tr("build.event_stream"));
    ctx.bind_text(&event_stream, "build.event_stream");
    root.append(&event_stream);
    let log_view = widgets::text_view(true);
    let log_scroll = widgets::scrolled_text(&log_view, 160);
    root.append(&log_scroll);

    let page = PageWidgets {
        run_btn,
        sbom_btn,
        rerun_btn,
        cancel_btn,
        open_sbom_btn,
        empty_label,
        scope_box,
        scope_dropdown,
        choose_label,
        checks_box,
        target_hint,
        status_label,
        meta_label,
        sbom_dir_label,
        result_box,
        log_view,
    };
    let checkboxes: Rc<RefCell<Vec<(String, gtk::CheckButton)>>> =
        Rc::new(RefCell::new(Vec::new()));
    let selected_member: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let rendered_ids: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let rendered_scope: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    let rendered_members: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let suppress_scope = Rc::new(Cell::new(false));
    let running: Rc<RefCell<Running>> = Rc::new(RefCell::new(Running {
        active: false,
        cancelling: false,
        cancel: None,
    }));
    let ui_state: Rc<RefCell<VerifyUiState>> = Rc::new(RefCell::new(VerifyUiState::new()));
    let last_log: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    let last_request: Rc<RefCell<Option<Request>>> = Rc::new(RefCell::new(None));
    let current_sbom_dir: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));

    let update_controls: Rc<dyn Fn()> = {
        let ctx = ctx.clone();
        let page = page.clone();
        let checkboxes = checkboxes.clone();
        let repro_check = repro_check.clone();
        let allow_check = allow_check.clone();
        let selected_member = selected_member.clone();
        let running = running.clone();
        let ui_state = ui_state.clone();
        let last_request = last_request.clone();
        let current_sbom_dir = current_sbom_dir.clone();
        Rc::new(move || {
            let state = ctx.state.borrow();
            let active = running.borrow().active;
            let cancelling = running.borrow().cancelling;
            let (is_workspace, members, root) = match &state.project {
                Some(project) => (
                    project.summary.is_workspace,
                    project.summary.workspace_members.clone(),
                    Some(project.root.clone()),
                ),
                None => (false, Vec::new(), None),
            };
            let has_project = root.is_some();
            let selected = selected_member.borrow().clone();
            let count = if is_workspace {
                usize::from(has_project)
            } else {
                checkboxes
                    .borrow()
                    .iter()
                    .filter(|(_, check)| check.is_active())
                    .count()
            };
            let run_base = state.tr("verify.run");
            let run_label = if is_workspace {
                match &selected {
                    Some(id) => format!("{run_base} ({id})"),
                    None => run_base,
                }
            } else if count > 0 {
                format!("{run_base} ({count})")
            } else {
                run_base
            };
            page.run_btn.set_label(&run_label);
            page.sbom_btn.set_label(&state.tr("verify.sbom_generate"));
            let can_run = has_project && !active && (is_workspace || count > 0);
            page.run_btn.set_sensitive(can_run);
            page.sbom_btn.set_sensitive(can_run);
            page.rerun_btn
                .set_sensitive(has_project && !active && last_request.borrow().is_some());
            page.rerun_btn.set_visible(last_request.borrow().is_some());
            page.cancel_btn.set_sensitive(active && !cancelling);
            page.scope_dropdown.set_sensitive(!active);
            repro_check.set_sensitive(!active);
            allow_check.set_sensitive(!active);
            for (_, check) in checkboxes.borrow().iter() {
                check.set_sensitive(!active);
            }
            let sbom_targets: Vec<String> = ui_state
                .borrow()
                .targets
                .iter()
                .filter(|target| target.has_sbom())
                .map(|target| target.id.clone())
                .collect();
            let dir = root
                .as_ref()
                .and_then(|root| sbom_output_dir(root, &members, &sbom_targets));
            let dir_exists = dir.as_ref().is_some_and(|path| path.is_dir());
            page.open_sbom_btn.set_visible(dir.is_some());
            page.open_sbom_btn.set_sensitive(dir_exists && !active);
            if let Some(path) = &dir {
                page.sbom_dir_label.set_text(&format!(
                    "{}: {}",
                    state.t_or("verify.sbom_dir", "SBOM 目录", "SBOM folder"),
                    path.display()
                ));
            }
            page.sbom_dir_label.set_visible(dir.is_some());
            *current_sbom_dir.borrow_mut() = dir;
        })
    };

    let shared = Shared {
        ctx: ctx.clone(),
        page,
        checkboxes,
        repro_check,
        allow_check,
        selected_member,
        rendered_ids,
        rendered_scope,
        rendered_members,
        suppress_scope,
        running,
        ui_state,
        last_log,
        last_request,
        current_sbom_dir,
        update_controls,
    };

    // 作用域下拉
    {
        let shared_dd = shared.clone();
        shared
            .page
            .scope_dropdown
            .connect_selected_notify(move |dd| {
                if shared_dd.suppress_scope.get() {
                    return;
                }
                let index = dd.selected() as usize;
                if index == 0 {
                    *shared_dd.selected_member.borrow_mut() = None;
                } else {
                    *shared_dd.selected_member.borrow_mut() =
                        shared_dd.rendered_members.borrow().get(index - 1).cloned();
                }
                (shared_dd.update_controls)();
            });
    }

    // 校验 / 生成 SBOM / 重新校验 / 取消 / 打开 SBOM 目录
    {
        let shared_btn = shared.clone();
        let btn = shared.page.run_btn.clone();
        btn.connect_clicked(move |_| run_clicked(&shared_btn, false));
    }
    {
        let shared_btn = shared.clone();
        let btn = shared.page.sbom_btn.clone();
        btn.connect_clicked(move |_| run_clicked(&shared_btn, true));
    }
    {
        let shared_btn = shared.clone();
        let btn = shared.page.rerun_btn.clone();
        btn.connect_clicked(move |_| {
            if shared_btn.running.borrow().active {
                return;
            }
            if let Some(request) = shared_btn.last_request.borrow().clone() {
                start_verify(&shared_btn, request);
            }
        });
    }
    {
        let shared_btn = shared.clone();
        let btn = shared.page.cancel_btn.clone();
        btn.clone().connect_clicked(move |_| {
            let handle = shared_btn.running.borrow().cancel.clone();
            if let Some(handle) = handle {
                handle.cancel();
            }
            shared_btn.running.borrow_mut().cancelling = true;
            btn.set_sensitive(false);
            shared_btn.ctx.refresh();
        });
    }
    {
        let shared_btn = shared.clone();
        let btn = shared.page.open_sbom_btn.clone();
        btn.connect_clicked(move |_| {
            if let Some(dir) = shared_btn.current_sbom_dir.borrow().clone()
                && dir.is_dir()
            {
                widgets::open_directory(&shared_btn.ctx, &dir);
            }
        });
    }

    // 页面刷新：作用域、目标列表、输出重绘
    {
        let shared = shared.clone();
        ctx.register(move |state| {
            let page = &shared.page;
            let is_workspace = state
                .project
                .as_ref()
                .is_some_and(|project| project.summary.is_workspace);
            let has_project = state.project.is_some();
            page.empty_label.set_visible(!has_project);
            page.empty_label.set_text(&state.t_or(
                "verify.no_project",
                "请先打开工程。",
                "Open a project first.",
            ));

            let mut members: Vec<String> = Vec::new();
            if is_workspace && let Some(project) = &state.project {
                for raw in &project.summary.workspace_members {
                    if crate::workspace::resolve_member(&project.root, raw).is_err() {
                        continue;
                    }
                    let id = member_id(raw);
                    if !id.is_empty() && !members.contains(&id) {
                        members.push(id);
                    }
                }
            }
            {
                let mut selected = shared.selected_member.borrow_mut();
                if selected.as_ref().is_some_and(|id| !members.contains(id)) {
                    *selected = None;
                }
            }
            let selected = shared.selected_member.borrow().clone();
            let scope_sig = format!("{}|{}", state.lang(), members.join("\u{1f}"));
            if *shared.rendered_scope.borrow() != scope_sig {
                *shared.rendered_scope.borrow_mut() = scope_sig;
                *shared.rendered_members.borrow_mut() = members.clone();
                let all_label = state.t_or(
                    "verify.scope_all",
                    "全部成员（--workspace）",
                    "All members (--workspace)",
                );
                let mut labels: Vec<&str> = vec![all_label.as_str()];
                labels.extend(members.iter().map(String::as_str));
                shared.suppress_scope.set(true);
                page.scope_dropdown
                    .set_model(Some(&gtk::StringList::new(&labels)));
                let index = selected
                    .as_ref()
                    .and_then(|id| members.iter().position(|member| member == id))
                    .map(|index| index as u32 + 1)
                    .unwrap_or(0);
                page.scope_dropdown.set_selected(index);
                shared.suppress_scope.set(false);
            }
            page.scope_box.set_visible(is_workspace);

            let (ids, from_catalog, raw_hint) = desired_targets(state);
            if !is_workspace && *shared.rendered_ids.borrow() != ids {
                widgets::clear_box(&page.checks_box);
                shared.checkboxes.borrow_mut().clear();
                for (index, id) in ids.iter().enumerate() {
                    let check = gtk::CheckButton::with_label(id);
                    check.set_active(!from_catalog || index == 0);
                    let update = shared.update_controls.clone();
                    check.connect_toggled(move |_| update());
                    page.checks_box.append(&check);
                    shared.checkboxes.borrow_mut().push((id.clone(), check));
                }
                *shared.rendered_ids.borrow_mut() = ids;
            }
            page.choose_label.set_visible(has_project && !is_workspace);
            page.checks_box.set_visible(has_project && !is_workspace);
            page.target_hint.set_visible(has_project);
            if is_workspace {
                page.target_hint.set_text(&state.t_or(
                    "verify.workspace_hint",
                    "工作区模式：由一个成员或全部成员配置声明目标。",
                    "Workspace mode: targets come from one member or all members.",
                ));
            } else {
                page.target_hint.set_text(&raw_hint);
            }

            {
                let ui = shared.ui_state.borrow();
                let r = shared.running.borrow();
                refresh_output(
                    &shared.ctx,
                    page,
                    &ui,
                    r.active,
                    r.cancelling,
                    &shared.last_log,
                );
            }
            (shared.update_controls)();
        });
    }

    widgets::scrolled(&root, true).upcast()
}
