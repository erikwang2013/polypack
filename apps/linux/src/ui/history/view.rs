//! 历史页刷新：读取作用域、更新筛选/列表/详情与错误提示，保持首页焦点定位。

use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::history;
use crate::ui::{Ctx, widgets};

use super::{LIMIT_VALUES, Source, State, Ui, render, source_choices};

fn set_dropdown(dd: &gtk::DropDown, labels: &[String], selected: u32) {
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    dd.set_model(Some(&gtk::StringList::new(&refs)));
    dd.set_selected(selected);
}

fn show_empty(list: &gtk::ListBox, text: &str) {
    widgets::clear_list(list);
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);
    row.set_child(Some(&widgets::dim(text)));
    list.append(&row);
}

pub(super) fn register(ctx: &Ctx, ui: &Ui, state: &Rc<State>) {
    let ctx_reg = ctx.clone();
    let ui = ui.clone();
    let state = state.clone();
    ctx.register(move |app| {
        state.suppress.set(true);
        let focus_req = if app.project.is_some() {
            ctx_reg.state.borrow_mut().history_focus.take()
        } else {
            None
        };
        let mut source_now = state.source.borrow().clone();
        let focus_root_mismatch = focus_req.is_some()
            && app.project.as_ref().is_some_and(|project| {
                source_now.root(app).as_deref() != Some(project.root.as_path())
            });
        if focus_root_mismatch {
            source_now = Source::Project;
            *state.source.borrow_mut() = Source::Project;
            *state.member.borrow_mut() = None;
            *state.target.borrow_mut() = None;
            *state.selected.borrow_mut() = None;
        }
        let mut choices = source_choices(app, &source_now);
        let mut source_index = choices.iter().position(|(_, item)| *item == source_now);
        if source_index.is_none() {
            source_now = Source::Project;
            *state.source.borrow_mut() = Source::Project;
            choices = source_choices(app, &Source::Project);
            source_index = Some(0);
        }
        let labels: Vec<String> = choices.iter().map(|(label, _)| label.clone()).collect();
        set_dropdown(&ui.source_dd, &labels, source_index.unwrap_or(0) as u32);
        *state.source_list.borrow_mut() = choices.into_iter().map(|(_, item)| item).collect();

        let resolved = source_now.root(app);
        *state.current_root.borrow_mut() = resolved.clone();
        if let Some(root) = resolved {
            let scoped = history::load_history_scoped(&root);
            *state.last_sig.borrow_mut() = history::history_signature(&root);
            let show_members = scoped.workspace && !scoped.members.is_empty();
            ui.source_label.set_text(&format!(
                "{}: {}",
                app.t_or("history.source_path", "路径", "Path"),
                root.display()
            ));

            if let Some(build_id) = focus_req.as_deref()
                && let Some(hit) = scoped
                    .records
                    .iter()
                    .find(|entry| entry.record.build_id == build_id)
            {
                let mismatch = {
                    let member = state.member.borrow();
                    member
                        .as_deref()
                        .is_some_and(|current| Some(current) != hit.member.as_deref())
                };
                if mismatch {
                    *state.member.borrow_mut() = None;
                }
                *state.target.borrow_mut() = None;
            }

            if show_members {
                let ids: Vec<String> = scoped
                    .members
                    .iter()
                    .map(|member| member.id.clone())
                    .collect();
                {
                    let mut selected = state.member.borrow_mut();
                    if let Some(id) = selected.as_ref()
                        && !ids.contains(id)
                    {
                        *selected = None;
                    }
                }
                let mut labels = vec![app.t_or("history.member_all", "全部成员", "All members")];
                labels.extend(ids.iter().cloned());
                let idx = {
                    let selected = state.member.borrow();
                    selected
                        .as_ref()
                        .and_then(|id| ids.iter().position(|item| item == id))
                        .map(|index| index as u32 + 1)
                        .unwrap_or(0)
                };
                set_dropdown(&ui.member_dd, &labels, idx);
                *state.member_list.borrow_mut() = ids;
                ui.member_row.set_visible(true);
            } else {
                ui.member_row.set_visible(false);
                *state.member.borrow_mut() = None;
                *state.member_list.borrow_mut() = Vec::new();
            }
            let member_filter = state.member.borrow().clone();

            let targets = history::available_targets(&scoped.records, member_filter.as_deref());
            {
                let mut selected = state.target.borrow_mut();
                if let Some(target) = selected.as_ref()
                    && !targets.contains(target)
                {
                    *selected = None;
                }
            }
            let mut labels = vec![app.t_or("history.all_targets", "全部目标", "All targets")];
            labels.extend(targets.iter().cloned());
            let idx = {
                let selected = state.target.borrow();
                selected
                    .as_ref()
                    .and_then(|target| targets.iter().position(|item| item == target))
                    .map(|index| index as u32 + 1)
                    .unwrap_or(0)
            };
            set_dropdown(&ui.target_dd, &labels, idx);
            *state.target_list.borrow_mut() = targets;
            ui.filter_row.set_visible(true);
            let limit_all = app.t_or("history.limit_all", "全部", "All");
            let limit_labels: Vec<String> = ["5", "10", "20", "50"]
                .into_iter()
                .map(str::to_string)
                .chain(std::iter::once(limit_all))
                .collect();
            let limit_idx = LIMIT_VALUES
                .iter()
                .position(|value| *value == state.limit.get())
                .unwrap_or(1) as u32;
            set_dropdown(&ui.limit_dd, &limit_labels, limit_idx);

            let active_root = member_filter
                .as_deref()
                .and_then(|id| {
                    scoped
                        .members
                        .iter()
                        .find(|member| member.id == id)
                        .map(|member| member.root.clone())
                })
                .unwrap_or_else(|| root.clone());
            let active_file = history::history_path(&active_root);
            ui.open_file_btn.set_visible(active_file.is_file());
            ui.open_dir_btn
                .set_visible(active_file.parent().is_some_and(|dir| dir.is_dir()));
            *state.active_file.borrow_mut() = Some(active_file);

            let zh = app.lang() == "zh";
            match &scoped.error {
                Some(err) => {
                    let message = if zh {
                        format!("读取历史失败：{err}")
                    } else {
                        format!("Failed to read history: {err}")
                    };
                    ui.error_label
                        .set_text(&crate::ui::diagnostics::scrub_state(app, &message));
                    ui.error_label.set_visible(true);
                }
                None => ui.error_label.set_visible(false),
            }
            if scoped.skipped > 0 {
                ui.note_label.set_text(&if zh {
                    format!("已跳过 {} 行无法解析的历史记录。", scoped.skipped)
                } else {
                    format!("Skipped {} malformed history lines.", scoped.skipped)
                });
            } else {
                ui.note_label.set_text("");
            }

            let target_filter = state.target.borrow().clone();
            let groups = history::aggregate_scoped(
                &scoped.records,
                state.limit.get(),
                target_filter.as_deref(),
                member_filter.as_deref(),
            );
            if let Some(build_id) = focus_req.as_deref() {
                let matched = groups
                    .iter()
                    .find(|item| {
                        item.recent
                            .iter()
                            .any(|entry| entry.record.build_id == build_id)
                    })
                    .map(|item| item.target.clone());
                if let Some(target) = matched {
                    *state.selected.borrow_mut() = Some(target);
                }
                *state.focus_build.borrow_mut() = Some(build_id.to_string());
            }
            let selected_missing = {
                let selected = state.selected.borrow();
                selected
                    .as_deref()
                    .is_some_and(|id| !groups.iter().any(|item| item.target == id))
            };
            if selected_missing {
                *state.selected.borrow_mut() = None;
            }
            *state.shown.borrow_mut() = groups.iter().map(|item| item.target.clone()).collect();
            if groups.is_empty() {
                let text = if scoped.records.is_empty() {
                    format!(
                        "{}{}",
                        app.tr("history.empty"),
                        app.t_or(
                            "history.empty_hint",
                            "（该来源暂无 .polypack/history/events.jsonl）",
                            " (no .polypack/history/events.jsonl for this source)",
                        )
                    )
                } else {
                    app.t_or(
                        "history.filter_empty",
                        "当前筛选条件下没有记录。",
                        "No records match the current filter.",
                    )
                };
                show_empty(&ui.list, &text);
            } else {
                widgets::clear_list(&ui.list);
                for item in &groups {
                    ui.list.append(&render::target_row(app, item, show_members));
                }
            }

            let selected_id = state.selected.borrow().clone();
            let current = selected_id
                .as_deref()
                .and_then(|id| groups.iter().find(|item| item.target == id));
            let focus_id = state.focus_build.borrow().clone();
            match current {
                Some(item) => render::render_detail(
                    &ctx_reg,
                    &ui.detail_box,
                    app,
                    item,
                    focus_id.as_deref(),
                    show_members,
                ),
                None => {
                    widgets::clear_box(&ui.detail_box);
                    ui.detail_box.append(&widgets::dim(&app.t_or(
                        "history.select_target",
                        "点击目标查看记录。",
                        "Select a target to see its records.",
                    )));
                }
            }
        } else {
            let empty = app.t_or(
                "history.no_project",
                "请先打开工程。",
                "Open a project first.",
            );
            ui.source_label.set_text(&empty);
            ui.note_label.set_text("");
            ui.error_label.set_visible(false);
            ui.member_row.set_visible(false);
            ui.filter_row.set_visible(false);
            ui.open_file_btn.set_visible(false);
            ui.open_dir_btn.set_visible(false);
            *state.active_file.borrow_mut() = None;
            *state.shown.borrow_mut() = Vec::new();
            *state.target_list.borrow_mut() = Vec::new();
            *state.member_list.borrow_mut() = Vec::new();
            *state.last_sig.borrow_mut() = String::new();
            show_empty(&ui.list, &empty);
            widgets::clear_box(&ui.detail_box);
        }
        state.suppress.set(false);
    });
}
