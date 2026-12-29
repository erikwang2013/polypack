//! 构建页目标选择状态：推荐/更多目标、选择全部可达目标、工作区计划与等效命令/按钮状态。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::build_plan::{BuildPlan, equivalent_command, member_config_path};
use crate::targets::{
    TargetChoice, apply_pending_selection, default_selected, plugin_ids_from_config, target_choices,
};
use crate::ui::AppState;

use super::build::BuildShared;

#[derive(Clone)]
pub(crate) struct CheckItem {
    pub id: String,
    pub check: gtk::CheckButton,
}

impl BuildShared {
    pub(crate) fn render_choices(&self, state: &AppState) -> bool {
        let Some(project) = &state.project else {
            self.set_empty_targets(state);
            return false;
        };
        let is_workspace = project.summary.is_workspace;
        let selected_member = self.selected_member.borrow().clone();
        let mut declared: Vec<String> = Vec::new();
        let mut plugin_ids: Vec<String> = Vec::new();
        let project_key;
        let mut hint = String::new();
        let mut blocked = false;

        if is_workspace && selected_member.is_none() {
            project_key = format!("ws-all:{}", project.config_path.display());
            hint = state.t_or(
                "build.workspace_hint",
                "工作区模式：按声明顺序构建全部成员应用。",
                "Workspace mode: builds all member apps in declared order.",
            );
            blocked = true;
        } else if let Some(member_id) = selected_member {
            let raw = self
                .members
                .borrow()
                .iter()
                .find(|item| item.id == member_id)
                .map(|item| item.raw.clone())
                .unwrap_or_else(|| member_id.clone());
            let config_path = member_config_path(&project.root, &raw);
            project_key = format!("member:{}:{}", project.config_path.display(), member_id);
            match config_path.filter(|path| path.is_file()) {
                Some(config_path) => {
                    declared = crate::build_plan::member_declared_targets(&project.root, &raw);
                    plugin_ids = plugin_ids_from_config(&config_path);
                }
                None => {
                    hint = state.t_or(
                        "build.member_config_missing",
                        "无法读取成员配置 polypack.toml。",
                        "Cannot read the member's polypack.toml.",
                    );
                    blocked = true;
                }
            }
        } else {
            declared = project.summary.declared_targets.clone();
            plugin_ids = plugin_ids_from_config(&project.config_path);
            project_key = format!("app:{}", project.config_path.display());
        }

        let choices: Vec<TargetChoice> = if blocked {
            Vec::new()
        } else {
            target_choices(
                &declared,
                state.targets_catalog.as_ref(),
                state.doctor.as_ref(),
                &plugin_ids,
                crate::onboarding::host_os(),
            )
        };
        if !blocked {
            if !declared.is_empty() {
                hint = state.t_or(
                    "build.declared_hint",
                    "目标来自 polypack.toml 的声明。",
                    "Targets declared in polypack.toml.",
                );
            } else if state.targets_catalog.is_none() && plugin_ids.is_empty() {
                hint = state.t_or("common.loading", "正在读取目标列表…", "Loading targets…");
            } else if choices.is_empty() {
                hint = state.t_or(
                    "build.no_targets_available",
                    "没有可在本机构建的 tier 1 目标。",
                    "No tier 1 targets buildable on this host.",
                );
            } else {
                hint = state.t_or(
                    "build.catalog_hint",
                    "未声明目标，使用 polypack targets（tier 1，支持本机宿主），默认只选中第一个。",
                    "No declared targets; using polypack targets (tier 1, this host), only the first is preselected.",
                );
            }
        }
        self.page.target_hint.set_text(&hint);
        self.page.select_all_btn.set_visible(!choices.is_empty());

        let sig = {
            let mut sig = format!("{project_key}|{}|{}", state.lang(), choices.len());
            for choice in &choices {
                sig.push_str(&format!(
                    "|{}:{}:{}:{}:{}:{:?}",
                    choice.id,
                    choice.format,
                    choice.supported_formats.join(","),
                    choice.available,
                    choice.recommended,
                    choice.reason
                ));
            }
            sig
        };
        let from_declared = !declared.is_empty();
        if *self.rendered_sig.borrow() != sig {
            let same_project = *self.rendered_project.borrow() == project_key;
            if !same_project {
                self.all_reachable.set(false);
                let defaults = default_selected(&choices, from_declared);
                let mut selection = self.selection.borrow_mut();
                selection.clear();
                for choice in &choices {
                    selection.insert(
                        choice.id.clone(),
                        choice.available && defaults.contains(&choice.id),
                    );
                }
            } else {
                let defaults = default_selected(&choices, from_declared);
                let mut selection = self.selection.borrow_mut();
                selection.retain(|id, _| choices.iter().any(|choice| &choice.id == id));
                for choice in &choices {
                    selection
                        .entry(choice.id.clone())
                        .or_insert(choice.available && defaults.contains(&choice.id));
                }
            }
            self.rebuild_choice_widgets(state, &choices);
            *self.rendered_sig.borrow_mut() = sig;
            *self.rendered_project.borrow_mut() = project_key;
        }
        self.sync_checks_to_selection();
        self.update_command();
        self.update_controls();
        !choices.is_empty() || is_workspace
    }

    pub(crate) fn sync_checks_to_selection(&self) {
        self.suppress_checks.set(true);
        let all = self.all_reachable.get();
        let selection = self.selection.borrow();
        for item in self.checkboxes.borrow().iter() {
            let active = if all {
                item.check.is_sensitive()
            } else {
                item.check.is_sensitive() && selection.get(&item.id).copied().unwrap_or(false)
            };
            if item.check.is_active() != active {
                item.check.set_active(active);
            }
        }
        self.suppress_checks.set(false);
    }

    pub(crate) fn selected_ids(&self) -> Vec<String> {
        self.checkboxes
            .borrow()
            .iter()
            .filter(|item| item.check.is_active() && item.check.is_sensitive())
            .map(|item| item.id.clone())
            .collect()
    }

    pub(crate) fn activate_all_reachable(&self) {
        self.all_reachable.set(true);
        {
            let mut selection = self.selection.borrow_mut();
            for item in self.checkboxes.borrow().iter() {
                selection.insert(item.id.clone(), item.check.is_sensitive());
            }
        }
        self.sync_checks_to_selection();
        self.update_command();
        self.update_controls();
    }

    pub(crate) fn apply_pending(&self, pending_targets: &[String]) {
        let ids: Vec<String> = self
            .checkboxes
            .borrow()
            .iter()
            .map(|item| item.id.clone())
            .collect();
        let matched = apply_pending_selection(&ids, pending_targets);
        if matched.is_empty() {
            return;
        }
        self.all_reachable.set(false);
        {
            let mut selection = self.selection.borrow_mut();
            for id in ids {
                let on = matched.contains(&id);
                selection.insert(id, on);
            }
        }
        self.sync_checks_to_selection();
        self.update_command();
    }

    pub(crate) fn update_excluded_label(&self, excluded: &[String]) {
        let text = if !excluded.is_empty() {
            format!(
                "{}: {}",
                self.ctx.tr("build.excluded_targets"),
                excluded.join(", ")
            )
        } else if self.all_reachable.get() {
            self.ctx.t_or(
                "build.all_reachable_hint",
                "已选择全部可达目标（--target all），排除项将在构建后列出。",
                "All reachable targets selected (--target all); excluded targets are listed after the build.",
            )
        } else {
            String::new()
        };
        self.page.excluded_label.set_text(&text);
        self.page.excluded_label.set_visible(!text.is_empty());
    }

    /// 当前 UI 状态对应的构建计划（简单模式强制 local）。
    pub(crate) fn current_plan(&self) -> Option<BuildPlan> {
        let state = self.ctx.state.borrow();
        let project = state.project.as_ref()?;
        let advanced = state.settings.mode == "advanced";
        let profile = if advanced && self.profile.get() == 1 {
            "ci"
        } else {
            "local"
        }
        .to_string();
        let config = project.config_path.display().to_string();
        if project.summary.is_workspace {
            if let Some(member) = self.selected_member.borrow().clone() {
                let all = self.all_reachable.get();
                Some(BuildPlan {
                    config,
                    profile,
                    targets: if all { Vec::new() } else { self.selected_ids() },
                    all_reachable: all,
                    workspace: false,
                    app: Some(member),
                })
            } else {
                Some(BuildPlan {
                    config,
                    profile,
                    targets: Vec::new(),
                    all_reachable: true,
                    workspace: true,
                    app: None,
                })
            }
        } else {
            let all = self.all_reachable.get();
            Some(BuildPlan {
                config,
                profile,
                targets: if all { Vec::new() } else { self.selected_ids() },
                all_reachable: all,
                workspace: false,
                app: None,
            })
        }
    }

    pub(crate) fn update_command(&self) {
        match self.current_plan() {
            Some(plan) => {
                self.page.cmd_label.set_text(&equivalent_command(&plan));
                self.page.copy_cmd_btn.set_sensitive(true);
            }
            None => {
                self.page.cmd_label.set_text("—");
                self.page.copy_cmd_btn.set_sensitive(false);
            }
        }
    }

    /// 更新开始/取消按钮、头部模式/配置标签、高级面板可见性与排除提示。
    pub(crate) fn update_controls(&self) {
        let ctx = &self.ctx;
        let state = ctx.state.borrow();
        let active = self.running.borrow().active;
        let project = state.project.as_ref();
        let is_workspace = project.is_some_and(|project| project.summary.is_workspace);
        let workspace_all = is_workspace && self.selected_member.borrow().is_none();
        let count = if workspace_all {
            project
                .map(|project| project.summary.workspace_members.len().max(1))
                .unwrap_or(0)
        } else {
            self.checkboxes
                .borrow()
                .iter()
                .filter(|item| item.check.is_active())
                .count()
        };
        self.page
            .start_btn
            .set_label(&state.trf("build.start_button", &[("count", &count.to_string())]));
        self.page
            .start_btn
            .set_sensitive(!active && project.is_some() && (workspace_all || count > 0));
        self.page.cancel_btn.set_sensitive(active);

        let advanced = state.settings.mode == "advanced";
        let profile = if advanced && self.profile.get() == 1 {
            "ci"
        } else {
            "local"
        };
        self.page.profile_label.set_text(&format!(
            "{}: {profile}",
            ctx.t_or("build.profile", "构建配置", "Profile")
        ));
        self.suppress_mode.set(true);
        if self.page.simple_btn.is_active() == advanced {
            self.page.simple_btn.set_active(!advanced);
        }
        if self.page.advanced_btn.is_active() != advanced {
            self.page.advanced_btn.set_active(advanced);
        }
        self.suppress_mode.set(false);
        self.page.advanced_box.set_visible(advanced);
        self.page.select_all_btn.set_sensitive(
            !active
                && self
                    .checkboxes
                    .borrow()
                    .iter()
                    .any(|item| item.check.is_sensitive()),
        );
        let excluded = self
            .ui_state
            .try_borrow()
            .map(|ui| ui.targets_excluded.clone())
            .unwrap_or_default();
        self.update_excluded_label(&excluded);
    }
}
