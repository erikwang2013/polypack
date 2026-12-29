//! 仓库发布页刷新：目标勾选列表重建、按钮灵敏度、`--since` 禁用说明与输出重绘。

use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::release::{DEFAULT_REPO_DIR, E_PLAN_0002, credential_ref_hint, repo_target_choices};
use crate::ui::AppState;
use crate::ui::widgets;

use super::{ReleaseShared, cards};

pub(crate) fn refresh(shared: &Rc<ReleaseShared>, state: &AppState) {
    let project = state.project.as_ref();
    let root = project.map(|project| project.root.clone());
    if *shared.rendered_project.borrow() != root {
        *shared.rendered_project.borrow_mut() = root.clone();
        let declared = project
            .map(|project| project.summary.declared_targets.clone())
            .unwrap_or_default();
        let choices = repo_target_choices(state.targets_catalog.as_ref(), &declared);
        let defaults: Vec<String> = choices
            .iter()
            .filter(|choice| choice.declared)
            .map(|choice| choice.id.clone())
            .collect();
        *shared.selected.borrow_mut() = defaults;
        if root.is_some() {
            shared.suppress.set(true);
            shared.page.repo_entry.set_text(DEFAULT_REPO_DIR);
            shared.suppress.set(false);
        }
        for row in shared.overrides.borrow_mut().drain(..) {
            shared.page.overrides_box.remove(&row.row);
        }
        *shared.output.borrow_mut() = None;
    }

    let declared = project
        .map(|project| project.summary.declared_targets.clone())
        .unwrap_or_default();
    let choices = repo_target_choices(state.targets_catalog.as_ref(), &declared);
    let key = format!(
        "{:?}|{}|{}",
        root,
        state.targets_generation,
        state
            .targets_catalog
            .as_ref()
            .map(|catalog| catalog.targets.len())
            .unwrap_or(0)
    );
    let changed = *shared.rendered_key.borrow() != key || *shared.rendered.borrow() != choices;
    if changed {
        *shared.rendered_key.borrow_mut() = key;
        *shared.rendered.borrow_mut() = choices.clone();
        rebuild_checkboxes(shared, &choices);
    }

    let lang = state.lang().to_string();
    shared.page.cred_hint.set_text(&credential_ref_hint(&lang));
    let since_text = if lang == "zh" {
        format!(
            "不可用（{E_PLAN_0002}）：发布不构建，回执没有按目标的源码/包路径映射。请改用 --changed（按回执 manifest_digest / cache_key 判定），或手动勾选 --target。"
        )
    } else {
        format!(
            "Unavailable ({E_PLAN_0002}): publishing does not build and receipts have no per-target source/package path mapping. Use --changed (receipt manifest_digest / cache_key) or select --target manually."
        )
    };
    shared.page.since_hint.set_text(&since_text);
    shared.page.since_entry.set_tooltip_text(Some(&since_text));

    let has_project = root.is_some();
    let empty_text = if !has_project {
        shared.ctx.t_or(
            "release.open_project_first",
            "请先打开工程。",
            "Open a project first.",
        )
    } else if choices.is_empty() {
        shared.ctx.t_or(
            "release.no_targets",
            "没有可发布到仓库的目标（需为 deb / rpm / pkg / pkgsrc）。",
            "No repository-capable targets (deb / rpm / pkg / pkgsrc).",
        )
    } else {
        String::new()
    };
    shared.page.targets_empty.set_text(&empty_text);
    shared
        .page
        .targets_empty
        .set_visible(!empty_text.is_empty());

    update_controls(shared);
    cards::render(shared);
}

fn rebuild_checkboxes(shared: &Rc<ReleaseShared>, choices: &[crate::release::RepoTargetChoice]) {
    let ids: Vec<String> = choices.iter().map(|choice| choice.id.clone()).collect();
    shared
        .selected
        .borrow_mut()
        .retain(|id| ids.iter().any(|item| item == id));
    widgets::clear_box(&shared.page.targets_box);
    shared.checkboxes.borrow_mut().clear();
    let selected = shared.selected.borrow().clone();
    for choice in choices {
        let hint = choice.hint();
        let label = if hint.is_empty() {
            choice.id.clone()
        } else {
            format!("{} ({hint})", choice.id)
        };
        let cb = gtk::CheckButton::with_label(&label);
        cb.set_active(selected.contains(&choice.id));
        if choice.declared {
            cb.set_tooltip_text(Some(&shared.ctx.t_or(
                "release.declared_target_tip",
                "工程声明的发布目标",
                "Target declared by the project",
            )));
        }
        {
            let shared_cb = shared.clone();
            let id = choice.id.clone();
            cb.connect_toggled(move |cb| {
                if shared_cb.suppress.get() {
                    return;
                }
                {
                    let mut selected = shared_cb.selected.borrow_mut();
                    if cb.is_active() {
                        if !selected.contains(&id) {
                            selected.push(id.clone());
                        }
                    } else {
                        selected.retain(|item| item != &id);
                    }
                }
                update_controls(&shared_cb);
            });
        }
        shared.page.targets_box.append(&cb);
        shared.checkboxes.borrow_mut().push((choice.id.clone(), cb));
    }
}

pub(crate) fn update_controls(shared: &Rc<ReleaseShared>) {
    let page = &shared.page;
    let has_project = shared.ctx.state.borrow().project.is_some();
    let active = shared.running.borrow().active;
    let cancelling = shared.running.borrow().cancelling;
    let has_cancel = shared.running.borrow().cancel.is_some();
    let editable = has_project && !active;
    page.repo_entry.set_sensitive(editable);
    page.repo_btn.set_sensitive(editable);
    page.cred_entry.set_sensitive(editable);
    page.add_override_btn.set_sensitive(editable);
    for (_, cb) in shared.checkboxes.borrow().iter() {
        cb.set_sensitive(editable);
    }
    for row in shared.overrides.borrow().iter() {
        row.target.set_sensitive(editable);
        row.reference.set_sensitive(editable);
    }
    page.changed_check.set_sensitive(editable);
    page.since_entry.set_sensitive(false);
    page.dry_run_btn.set_sensitive(editable);
    page.release_btn.set_sensitive(editable);
    page.cancel_btn
        .set_sensitive(active && !cancelling && has_cancel);
}
