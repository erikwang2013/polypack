//! 首页：问候与主操作、最近项目、环境健康摘要、最近构建。

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::history;
use crate::home;
use crate::new_project::Template;
use crate::onboarding;
use crate::ui::new_project_wizard::{self, WizardOptions};
use crate::ui::{Ctx, open_project_path, reload_doctor, status_text, widgets};

use super::home_recent;

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let root = widgets::vbox(18);
    root.set_margin_top(24);
    root.set_margin_bottom(24);
    root.set_margin_start(24);
    root.set_margin_end(24);

    // 顶部：问候 + 唯一主按钮 + 快捷动作
    let top_row = widgets::hbox(12);
    let greeting_box = widgets::vbox(4);
    greeting_box.set_hexpand(true);
    let greeting = widgets::heading(&ctx.t_or("home.greeting", "欢迎回来", "Welcome back"));
    ctx.bind_text_or(&greeting, "home.greeting", "欢迎回来", "Welcome back");
    let greeting_sub = widgets::dim("");
    greeting_box.append(&greeting);
    greeting_box.append(&greeting_sub);
    top_row.append(&greeting_box);

    let primary_btn =
        gtk::Button::with_label(&ctx.t_or("home.new_project", "新建项目", "New project"));
    primary_btn.add_css_class("suggested");
    let env_quick =
        gtk::Button::with_label(&ctx.t_or("toolbox.doctor", "环境体检", "Environment check"));
    env_quick.add_css_class("flat");
    let recheck_btn = gtk::Button::with_label(&ctx.t_or("common.recheck", "重新检测", "Re-check"));
    recheck_btn.add_css_class("flat");
    top_row.append(&primary_btn);
    top_row.append(&env_quick);
    top_row.append(&recheck_btn);
    root.append(&top_row);

    {
        let ctx_btn = ctx.clone();
        primary_btn.connect_clicked(move |_| {
            if ctx_btn.state.borrow().project.is_some() {
                ctx_btn.navigate("build");
                return;
            }
            new_project_wizard::present(
                &ctx_btn,
                WizardOptions::new(Template::App, None),
                move |ctx, root_dir| {
                    open_project_path(ctx, root_dir, true);
                },
            );
        });
    }
    {
        let ctx_btn = ctx.clone();
        env_quick.connect_clicked(move |_| ctx_btn.navigate("toolbox"));
    }
    {
        let ctx_btn = ctx.clone();
        recheck_btn.connect_clicked(move |_| reload_doctor(&ctx_btn));
    }
    {
        let primary_btn = primary_btn.clone();
        let greeting_sub = greeting_sub.clone();
        ctx.register(move |state| {
            if let Some(project) = &state.project {
                primary_btn.set_label(&state.tr("home.continue_build"));
                let name = if project.summary.package_name.trim().is_empty() {
                    project.root.to_string_lossy().to_string()
                } else {
                    project.summary.package_name.clone()
                };
                let text = if state.lang() == "zh" {
                    format!("当前工程：{name}")
                } else {
                    format!("Current project: {name}")
                };
                greeting_sub.set_text(&text);
            } else {
                primary_btn.set_label(&state.tr("home.new_project"));
                greeting_sub.set_text(&state.t_or(
                    "home.greeting_hint",
                    "把同一份代码，打包送到手机、桌面、电视和手表。",
                    "Ship the same code to phones, desktops, TVs, and watches.",
                ));
            }
        });
    }

    // 最近项目
    let recent_title = widgets::section(&ctx.tr("home.recent_projects"));
    ctx.bind_text(&recent_title, "home.recent_projects");
    root.append(&recent_title);
    let recent_list = gtk::ListBox::new();
    recent_list.add_css_class("boxed-list");
    recent_list.set_selection_mode(gtk::SelectionMode::None);
    let recent_entries: Rc<RefCell<Vec<crate::settings::RecentProject>>> =
        Rc::new(RefCell::new(Vec::new()));
    root.append(&recent_list);
    let recent_empty = widgets::dim(&ctx.t_or(
        "home.no_recent",
        "还没有最近项目，点击「新建项目」或右上角「打开项目」。",
        "No recent projects yet. Use New project or Open project in the header.",
    ));
    ctx.bind_text_or(
        &recent_empty,
        "home.no_recent",
        "还没有最近项目，点击「新建项目」或右上角「打开项目」。",
        "No recent projects yet. Use New project or Open project in the header.",
    );
    root.append(&recent_empty);
    {
        let ctx_btn = ctx.clone();
        let entries = recent_entries.clone();
        recent_list.connect_row_activated(move |_, row| {
            let entry = entries.borrow().get(row.index() as usize).cloned();
            if let Some(entry) = entry {
                open_project_path(&ctx_btn, &PathBuf::from(&entry.path), !entry.config);
            }
        });
    }
    {
        let list = recent_list.clone();
        let empty = recent_empty.clone();
        let entries = recent_entries.clone();
        let ctx_state = ctx.clone();
        ctx.register(move |state| {
            widgets::clear_list(&list);
            let mut current = Vec::new();
            for entry in &state.settings.recent_projects {
                let info = home::recent_info(entry);
                list.append(&home_recent::build_row(&ctx_state, state, &info));
                current.push(entry.clone());
            }
            empty.set_visible(current.is_empty());
            *entries.borrow_mut() = current;
        });
    }

    // 环境健康
    let env_title_row = widgets::hbox(12);
    let env_title = widgets::section(&ctx.tr("home.env_health"));
    ctx.bind_text(&env_title, "home.env_health");
    env_title.set_hexpand(true);
    env_title_row.append(&env_title);
    root.append(&env_title_row);

    let env_card = widgets::vbox(6);
    env_card.add_css_class("card");
    let env_inner = widgets::vbox(6);
    env_inner.set_margin_top(12);
    env_inner.set_margin_bottom(12);
    env_inner.set_margin_start(14);
    env_inner.set_margin_end(14);
    let env_summary = widgets::wrap("");
    let env_detail = widgets::dim("");
    let env_detail_wrap = widgets::wrap("");
    env_detail_wrap.add_css_class("error");
    env_detail_wrap.set_visible(false);
    let env_actions = widgets::hbox(8);
    env_actions.set_halign(gtk::Align::Start);
    let env_retry = gtk::Button::with_label(&ctx.t_or("common.recheck", "重新检测", "Re-check"));
    env_retry.add_css_class("flat");
    env_retry.set_visible(false);
    let view_all = gtk::Button::with_label(&ctx.t_or("home.view_all", "查看全部", "View all"));
    view_all.add_css_class("flat");
    env_actions.append(&env_retry);
    env_actions.append(&view_all);
    env_inner.append(&env_summary);
    env_inner.append(&env_detail);
    env_inner.append(&env_detail_wrap);
    env_inner.append(&env_actions);
    env_card.append(&env_inner);
    root.append(&env_card);

    {
        let ctx_btn = ctx.clone();
        env_retry.connect_clicked(move |_| reload_doctor(&ctx_btn));
    }
    {
        let ctx_btn = ctx.clone();
        view_all.connect_clicked(move |_| ctx_btn.navigate("toolbox"));
    }
    {
        let ctx_btn = ctx.clone();
        let gesture = gtk::GestureClick::new();
        gesture.connect_pressed(move |_, _, _, _| ctx_btn.navigate("toolbox"));
        env_card.add_controller(gesture);
    }
    {
        let summary = env_summary.clone();
        let detail = env_detail.clone();
        let error_detail = env_detail_wrap.clone();
        let retry = env_retry.clone();
        ctx.register(move |state| {
            retry.set_visible(false);
            error_detail.set_visible(false);
            detail.set_text("");
            if state.doctor_loading && state.doctor.is_none() {
                summary.set_text(&state.t_or(
                    "common.loading",
                    "正在检测环境…",
                    "Checking environment…",
                ));
                return;
            }
            if let Some(err) = &state.doctor_error {
                summary.set_text(&state.tr("home.env_error"));
                error_detail.set_text(&crate::ui::diagnostics::scrub_state(state, err));
                error_detail.set_visible(true);
                retry.set_visible(true);
                if state.doctor.is_none() {
                    return;
                }
            }
            let Some(report) = &state.doctor else {
                summary.set_text(&state.t_or(
                    "home.env_no_report",
                    "尚无体检结果，点击「重新检测」。",
                    "No report yet; press Re-check.",
                ));
                retry.set_visible(true);
                return;
            };
            let s = &report.summary;
            let counts = if state.lang() == "zh" {
                format!(
                    "探测 {}/{} 就绪，缺失 {} 项；就绪目标 {} 个",
                    s.found, s.probes, s.missing, s.targets_ready
                )
            } else {
                format!(
                    "{}/{} probes ready, {} missing; {} targets ready",
                    s.found, s.probes, s.missing, s.targets_ready
                )
            };
            summary.set_text(&counts);
            let missing = onboarding::missing_priority(&report.probes, onboarding::host_os());
            match missing.first() {
                Some(top) => {
                    let text = if state.lang() == "zh" {
                        format!("最需要处理：{top}（缺失）")
                    } else {
                        format!("Top missing item: {top}")
                    };
                    detail.set_text(&text);
                }
                None if !report.probes.is_empty() => {
                    detail.set_text(&state.t_or(
                        "home.env_all_ready",
                        "全部探测已就绪。",
                        "All probes are ready.",
                    ));
                }
                None => {}
            }
        });
    }

    // 最近构建
    let builds_title_row = widgets::hbox(12);
    let builds_title = widgets::section(&ctx.tr("home.recent_builds"));
    ctx.bind_text(&builds_title, "home.recent_builds");
    builds_title.set_hexpand(true);
    let history_btn =
        gtk::Button::with_label(&ctx.t_or("home.view_history", "查看历史", "View history"));
    history_btn.add_css_class("flat");
    builds_title_row.append(&builds_title);
    builds_title_row.append(&history_btn);
    root.append(&builds_title_row);
    {
        let ctx_btn = ctx.clone();
        history_btn.connect_clicked(move |_| ctx_btn.navigate("history"));
    }

    let builds_box = widgets::vbox(6);
    root.append(&builds_box);
    let builds_list = gtk::ListBox::new();
    builds_list.add_css_class("boxed-list");
    builds_list.set_selection_mode(gtk::SelectionMode::None);
    builds_list.set_visible(false);
    let build_ids: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    root.append(&builds_list);
    let workspace_note = widgets::dim("");
    workspace_note.set_visible(false);
    root.append(&workspace_note);
    {
        let ctx_btn = ctx.clone();
        let ids = build_ids.clone();
        builds_list.connect_row_activated(move |_, row| {
            let id = ids.borrow().get(row.index() as usize).cloned();
            if let Some(id) = id {
                ctx_btn.state.borrow_mut().history_focus = Some(id);
                ctx_btn.navigate("history");
            }
        });
    }
    {
        let box_ = builds_box.clone();
        let list = builds_list.clone();
        let ids = build_ids.clone();
        let ws_note = workspace_note.clone();
        ctx.register(move |state| {
            widgets::clear_box(&box_);
            widgets::clear_list(&list);
            ids.borrow_mut().clear();
            list.set_visible(false);
            ws_note.set_visible(false);
            let Some(project) = &state.project else {
                box_.append(&widgets::dim(&state.t_or(
                    "home.no_project_hint",
                    "打开工程后显示最近构建。",
                    "Open a project to see recent builds.",
                )));
                return;
            };
            let records = home::project_records(project);
            if records.is_empty() {
                box_.append(&widgets::dim(&state.t_or(
                    "home.no_builds",
                    "这个工程还没有构建记录。",
                    "No builds recorded for this project yet.",
                )));
                return;
            }
            if project.summary.is_workspace {
                ws_note.set_text(&state.t_or(
                    "home.workspace_aggregate",
                    "工作区：聚合所有成员的构建历史。",
                    "Workspace: aggregating build history from all members.",
                ));
                ws_note.set_visible(true);
            }
            let mut current_ids = Vec::new();
            for record in home::recent_builds(&records, 5) {
                list.append(&build_row(state, &record));
                current_ids.push(record.build_id.clone());
            }
            *ids.borrow_mut() = current_ids;
            list.set_visible(true);
        });
    }

    widgets::scrolled(&root, true).upcast()
}

fn build_row(state: &crate::ui::AppState, record: &history::HistoryRecord) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    let hbox = widgets::hbox(10);
    hbox.set_margin_top(8);
    hbox.set_margin_bottom(8);
    hbox.set_margin_start(12);
    hbox.set_margin_end(12);

    let dot = gtk::Label::new(Some(match record.status.as_str() {
        "success" => "●",
        "warning" => "●",
        "failed" => "●",
        _ => "○",
    }));
    dot.add_css_class(match record.status.as_str() {
        "success" => "success",
        "warning" => "warning",
        "failed" => "error",
        _ => "dim-label",
    });
    let target = widgets::title(&onboarding::target_label(&record.target));
    let status = widgets::dim(&status_text(state, &record.status));
    status.set_hexpand(true);
    status.set_xalign(0.0);
    let time = widgets::dim(&history::format_timestamp(record.ts));
    let duration = widgets::dim(&history::format_duration(record.duration_ms));
    hbox.append(&dot);
    hbox.append(&target);
    hbox.append(&status);
    hbox.append(&time);
    hbox.append(&duration);
    row.set_child(Some(&hbox));
    row
}
