//! 构建页高级模式：profile、逐目标格式覆盖（校验后原子保存）、预算/保留摘要与等效命令。

use std::path::{Path, PathBuf};

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::project::validate_config;
use crate::project_edit::{
    ProjectDoc, SaveIssue, ValidationReport, format_choices, save_validated,
};
use crate::targets::TargetInfo;
use crate::ui::{AppState, run_validation, spawn_job, widgets};

use super::build::BuildShared;

impl BuildShared {
    /// 同步 profile 下拉、格式覆盖行与预算/保留摘要。
    pub(crate) fn render_advanced(&self, state: &AppState) {
        let ctx = &self.ctx;
        // profile 下拉（默认值来自设置，可在高级模式修改并持久化）
        let profile_labels = ["local", "ci"];
        self.suppress_profile.set(true);
        self.page
            .profile_dd
            .set_model(Some(&gtk::StringList::new(&profile_labels)));
        let selected = if state.settings.default_profile == "ci" {
            1
        } else {
            0
        };
        self.profile.set(selected);
        self.page.profile_dd.set_selected(selected);
        self.suppress_profile.set(false);

        let Some(config_path) = self.format_config_path(state) else {
            widgets::clear_box(&self.page.format_box);
            self.page.format_box.append(&widgets::dim(&state.t_or(
                "build.format_workspace_hint",
                "工作区模式：选择具体成员后可覆盖目标格式。",
                "Workspace mode: select a member to override target formats.",
            )));
            self.page.config_summary.set_text(&state.t_or(
                "build.workspace_config_hint",
                "工作区模式：体积预算与保留策略来自各成员配置，可在项目页查看。",
                "Workspace mode: size budget and retention come from each member's config; see the Project page.",
            ));
            *self.formats_sig.borrow_mut() = String::new();
            return;
        };

        let doc = match ProjectDoc::load(&config_path) {
            Ok(doc) => doc,
            Err(err) => {
                widgets::clear_box(&self.page.format_box);
                self.page.format_box.append(&wrap_error(&state.t_or(
                    "build.config_unreadable",
                    &format!("无法读取配置：{err}"),
                    &format!("Cannot read config: {err}"),
                )));
                self.page.config_summary.set_text("—");
                *self.formats_sig.borrow_mut() = String::new();
                return;
            }
        };

        let declared = doc.declared_targets();
        let mut rows: Vec<FormatRow> = Vec::new();
        for id in &declared {
            let target = state
                .targets_catalog
                .as_ref()
                .and_then(|catalog| catalog.targets.iter().find(|target| target.id == *id));
            let current = doc.target_format(id);
            let choices = format_choices(target, current.as_deref());
            if choices.is_empty() {
                continue;
            }
            let default_format = target
                .map(|target| target.format.clone())
                .unwrap_or_else(|| choices[0].clone());
            let selected_format = current.clone().unwrap_or_else(|| default_format.clone());
            rows.push(FormatRow {
                id: id.clone(),
                target: target.cloned(),
                current,
                default_format,
                choices,
                selected_format,
            });
        }
        let mut sig = format!("{}|{}|{}", config_path.display(), state.lang(), rows.len());
        for row in &rows {
            sig.push_str(&format!(
                "|{}:{}:{}:{}",
                row.id,
                row.current.as_deref().unwrap_or(""),
                row.selected_format,
                row.choices.join(",")
            ));
        }
        if *self.formats_sig.borrow() != sig {
            widgets::clear_box(&self.page.format_box);
            if rows.is_empty() {
                self.page.format_box.append(&widgets::dim(&state.t_or(
                    "build.no_targets_for_format",
                    "当前没有可覆盖格式的目标。",
                    "No targets available for format overrides.",
                )));
            }
            for row in &rows {
                self.append_format_row(&config_path, state, row);
            }
            *self.formats_sig.borrow_mut() = sig;
        }

        // 预算与保留摘要（只读）
        let budget = match doc.budget_size() {
            Some(bytes) => format!("{} ({})", widgets::format_bytes(bytes), doc.budget_policy()),
            None => state.t_or("build.budget_unset", "未设置", "Not set"),
        };
        let retention = if state.lang() == "zh" {
            format!(
                "缓存 {} 天 / {} GiB / 产物保留 {} 次构建",
                doc.retention_cache_days(),
                doc.retention_cache_gib(),
                doc.retention_artifact_builds()
            )
        } else {
            format!(
                "Cache {} days / {} GiB / keep artifacts for {} builds",
                doc.retention_cache_days(),
                doc.retention_cache_gib(),
                doc.retention_artifact_builds()
            )
        };
        let summary = format!(
            "{}: {budget}\n{}: {retention}",
            ctx.t_or("build.budget", "体积预算", "Size budget"),
            state.t_or("build.retention", "保留策略", "Retention")
        );
        self.page.config_summary.set_text(&summary);
    }

    fn append_format_row(&self, config_path: &Path, state: &AppState, row: &FormatRow) {
        let line = widgets::hbox(8);
        let label = gtk::Label::new(Some(&crate::onboarding::target_label(&row.id)));
        label.set_xalign(0.0);
        label.set_size_request(110, -1);
        line.append(&label);
        let choice_refs: Vec<&str> = row.choices.iter().map(String::as_str).collect();
        let dd = gtk::DropDown::from_strings(&choice_refs);
        if let Some(index) = row
            .choices
            .iter()
            .position(|choice| choice == &row.selected_format)
        {
            dd.set_selected(index as u32);
        }
        let shared = self.clone();
        let config_path = config_path.to_path_buf();
        let target_id = row.id.clone();
        let choices = row.choices.clone();
        let current = row.current.clone();
        let default_format = row.default_format.clone();
        dd.connect_selected_notify(move |dd| {
            if shared.suppress_formats.get() || shared.format_saving.get() {
                return;
            }
            let Some(choice) = choices.get(dd.selected() as usize).cloned() else {
                return;
            };
            let effective = current.clone().unwrap_or_else(|| default_format.clone());
            if choice == effective {
                return;
            }
            shared.save_target_format(config_path.clone(), target_id.clone(), choice);
        });
        line.append(&dd);
        if row.target.is_none() {
            line.append(&widgets::dim(&state.t_or(
                "build.format_plugin_note",
                "插件目标格式来自配置",
                "Plugin target format comes from config",
            )));
        }
        self.page.format_box.append(&line);
    }

    fn save_target_format(&self, config_path: PathBuf, target_id: String, format: String) {
        if self.format_saving.get() {
            return;
        }
        let ctx = self.ctx.clone();
        let sidecar = match ctx.sidecar() {
            Ok(sidecar) => sidecar,
            Err(err) => {
                ctx.show_message(&ctx.tr("error.title"), &err);
                return;
            }
        };
        let (env, extra_path) = ctx.env_and_path();
        let is_workspace = ctx
            .state
            .borrow()
            .project
            .as_ref()
            .is_some_and(|project| project.summary.is_workspace);
        self.format_saving.set(true);
        self.page.format_status.remove_css_class("error");
        self.page.format_status.set_text(&ctx.t_or(
            "build.format_saving",
            "正在保存格式…",
            "Saving format…",
        ));
        let shared = self.clone();
        let work_path = config_path.clone();
        let work_id = target_id.clone();
        let work_format = format.clone();
        let format_done = format.clone();
        spawn_job(
            move || -> Result<(), String> {
                let mut doc = ProjectDoc::load(&work_path)?;
                doc.set_target_format(&work_id, &work_format)?;
                let candidate = doc.to_text();
                save_validated(&work_path, &candidate, |temp| {
                    let validation = validate_config(&sidecar, temp, &env, &extra_path)?;
                    if validation.valid {
                        Ok(ValidationReport::Valid)
                    } else if validation.errors.is_empty() {
                        Err("config validate 返回无效但未给出诊断".to_string())
                    } else {
                        Ok(ValidationReport::Invalid(
                            validation.errors.into_iter().map(SaveIssue::from).collect(),
                        ))
                    }
                })
                .map_err(|err| err.to_string())
            },
            move |result| {
                shared.format_saving.set(false);
                match result {
                    Ok(()) => {
                        shared.page.format_status.remove_css_class("error");
                        shared.page.format_status.set_text(&shared.ctx.t_or(
                            "build.format_saved",
                            &format!("已保存格式：{format_done}"),
                            &format!("Saved format: {format_done}"),
                        ));
                        if !is_workspace {
                            if let Ok(opened) = crate::project::open_config(&config_path) {
                                shared.ctx.state.borrow_mut().project = Some(opened);
                            }
                            run_validation(&shared.ctx);
                        }
                        shared.ctx.refresh();
                    }
                    Err(err) => {
                        shared.page.format_status.add_css_class("error");
                        shared.page.format_status.set_text(&shared.ctx.t_or(
                            "build.format_save_failed",
                            &format!("格式保存失败：{err}"),
                            &format!("Failed to save format: {err}"),
                        ));
                    }
                }
            },
            move || {},
        );
    }
}

struct FormatRow {
    id: String,
    target: Option<TargetInfo>,
    current: Option<String>,
    default_format: String,
    choices: Vec<String>,
    selected_format: String,
}

fn wrap_error(text: &str) -> gtk::Label {
    let label = widgets::wrap(text);
    label.add_css_class("error");
    label
}
