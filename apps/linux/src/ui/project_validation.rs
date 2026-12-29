//! 项目页校验结果区：sidecar `config validate` 结果 + 保存前校验失败诊断 + 顶部横幅。

use std::cell::RefCell;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::ui::project_state::Editor;
use crate::ui::{AppState, Ctx, diagnostics, run_validation, widgets};

#[derive(Clone)]
pub struct ValidationView {
    pub group: adw::PreferencesGroup,
    pub validate_btn: gtk::Button,
    pub banner: adw::Banner,
    header_row: adw::ActionRow,
    rows: Rc<RefCell<Vec<(adw::PreferencesGroup, gtk::Widget)>>>,
    ctx: Ctx,
}

impl ValidationView {
    pub fn build(ctx: &Ctx, page: &adw::PreferencesPage, banner: adw::Banner) -> Self {
        let group = adw::PreferencesGroup::new();
        ctx.bind_text_or(
            &group,
            "project.validation_title",
            "配置校验",
            "Config validation",
        );
        page.add(&group);

        let validate_btn = gtk::Button::with_label(&ctx.tr("deploy.validate"));
        ctx.bind_text(&validate_btn, "deploy.validate");
        validate_btn.add_css_class("suggested");
        validate_btn.set_valign(gtk::Align::Center);
        validate_btn.set_sensitive(false);
        {
            let ctx_btn = ctx.clone();
            validate_btn.connect_clicked(move |_| run_validation(&ctx_btn));
        }

        let header = adw::ActionRow::new();
        ctx.bind_text_or(
            &header,
            "project.validate_row",
            "运行 `polypack config validate`",
            "Run `polypack config validate`",
        );
        header.set_subtitle_lines(0);
        header.add_suffix(&validate_btn);
        group.add(&header);

        Self {
            group,
            validate_btn,
            banner,
            header_row: header,
            rows: Rc::new(RefCell::new(Vec::new())),
            ctx: ctx.clone(),
        }
    }

    fn clear_rows(&self) {
        for (group, widget) in self.rows.borrow_mut().drain(..) {
            group.remove(&widget);
        }
    }

    fn push_row(
        &self,
        rows: &mut Vec<(adw::PreferencesGroup, gtk::Widget)>,
        row: &impl IsA<gtk::Widget>,
    ) {
        self.group.add(row);
        rows.push((self.group.clone(), row.clone().upcast::<gtk::Widget>()));
    }

    pub fn render(&self, editor: &Editor, state: &AppState) {
        let save_issues = editor.state.borrow().save_issues.clone();
        let save_failure = editor.state.borrow().save_failure.clone();

        self.validate_btn
            .set_sensitive(state.project.is_some() && !state.validation_loading);

        let subtitle = if state.validation_loading {
            state.t_or("common.loading", "正在校验…", "Validating…")
        } else if state.project.is_none() {
            state.t_or(
                "project.no_project_hint",
                "请先打开工程。",
                "Open a project first.",
            )
        } else {
            state.t_or(
                "project.validate_hint",
                "检查 polypack.toml 与目标可达性。",
                "Check polypack.toml and target reachability.",
            )
        };
        self.header_row.set_subtitle(&subtitle);

        self.clear_rows();
        let mut new_rows = Vec::new();

        if let Some(err) = &state.validation_error {
            let row = adw::ActionRow::new();
            row.set_title(&state.t_or(
                "project.validation_error",
                "校验请求失败",
                "Validation request failed",
            ));
            row.set_subtitle(&state.t_or(
                "error.generic",
                "请展开技术详情查看原始信息。",
                "Expand technical details for the raw message.",
            ));
            row.set_subtitle_selectable(true);
            self.push_row(&mut new_rows, &row);
            let details = adw::ExpanderRow::new();
            details.set_title(&state.tr("error.technical_details"));
            details.set_expanded(false);
            let raw = adw::ActionRow::new();
            raw.set_title(&diagnostics::scrub_state(state, err));
            raw.set_title_lines(0);
            details.add_row(&raw);
            self.push_row(&mut new_rows, &details);
        }

        if let Some(validation) = &state.validation {
            let status_row = adw::ActionRow::new();
            if validation.valid {
                status_row.set_title(&state.t_or("project.valid", "配置有效", "Config is valid"));
                let mut parts = Vec::new();
                let package = format!("{} {}", validation.package_name, validation.package_version);
                if !package.trim().is_empty() {
                    parts.push(package.trim().to_string());
                }
                if !validation.workspace_members.is_empty() {
                    parts.push(format!(
                        "{}: {}",
                        state.t_or(
                            "project.workspace_members",
                            "工作区成员",
                            "Workspace members"
                        ),
                        validation.workspace_members.join(", ")
                    ));
                }
                parts.push(diagnostics::scrub_state(state, &validation.config));
                status_row.set_subtitle(&parts.join(" · "));
            } else {
                status_row.set_title(&state.t_or(
                    "project.invalid",
                    "配置无效",
                    "Config is invalid",
                ));
                status_row.set_subtitle(&diagnostics::scrub_state(state, &validation.config));
            }
            status_row.set_subtitle_selectable(true);
            self.push_row(&mut new_rows, &status_row);

            for target in &validation.targets {
                let row = adw::ActionRow::new();
                row.set_title(&format!("{} · {}", target.id, state.tr("nav.targets")));
                let text = if target.reachable {
                    state.tr("targets.ready")
                } else {
                    match &target.reason {
                        Some(reason) if !reason.is_empty() => {
                            format!(
                                "{}：{}",
                                state.tr("build.target_unreachable"),
                                diagnostics::scrub_state(state, reason)
                            )
                        }
                        _ => state.tr("build.target_unreachable"),
                    }
                };
                row.set_subtitle(&text);
                row.set_subtitle_selectable(true);
                self.push_row(&mut new_rows, &row);
            }

            for error in &validation.errors {
                self.push_issue(
                    state,
                    &mut new_rows,
                    &error.code,
                    &error.message,
                    error.hint.as_deref(),
                );
            }
        }

        if !save_issues.is_empty() {
            let row = adw::ActionRow::new();
            let zh = format!("保存被阻止：{} 项校验错误", save_issues.len());
            let en = format!("Save blocked: {} validation error(s)", save_issues.len());
            row.set_title(&state.t_or("project.save_blocked", &zh, &en));
            row.set_subtitle(&state.t_or(
                "project.save_blocked_hint",
                "原配置文件未被修改；修正标记的字段后重新保存。",
                "The original config file was not modified; fix the flagged fields and save again.",
            ));
            row.set_subtitle_lines(0);
            self.push_row(&mut new_rows, &row);
            for issue in &save_issues {
                self.push_issue(
                    state,
                    &mut new_rows,
                    &issue.code,
                    &issue.message,
                    issue.hint.as_deref(),
                );
            }
        }

        if let Some(message) = &save_failure {
            let row = adw::ActionRow::new();
            row.set_title(&state.t_or("project.save_failed", "保存失败", "Save failed"));
            row.set_subtitle(&diagnostics::scrub_state(state, message));
            row.set_subtitle_lines(0);
            row.set_subtitle_selectable(true);
            self.push_row(&mut new_rows, &row);
        }

        *self.rows.borrow_mut() = new_rows;
        self.render_banner(state, &save_issues, save_failure.as_deref());
    }

    fn render_banner(
        &self,
        state: &AppState,
        save_issues: &[crate::project_edit::SaveIssue],
        save_failure: Option<&str>,
    ) {
        let validation = state.validation.as_ref();
        let revealed = state.project.is_some()
            && (validation.is_some()
                || !save_issues.is_empty()
                || save_failure.is_some()
                || state.validation_error.is_some());
        if revealed {
            let title = if !save_issues.is_empty() {
                let n = save_issues.len();
                let zh = format!("配置无效：保存前校验发现 {n} 项错误");
                let en = format!("Invalid config: {n} validation error(s) before save");
                state.t_or("project.banner_save_invalid", &zh, &en)
            } else if save_failure.is_some() || state.validation_error.is_some() {
                state.t_or(
                    "project.banner_check_failed",
                    "校验未完成：请查看下方详情",
                    "Validation did not complete: see details below",
                )
            } else if let Some(validation) = validation {
                if validation.valid {
                    state.t_or("project.banner_valid", "配置有效", "Config is valid")
                } else {
                    let n = validation.errors.len().max(1);
                    let zh = format!("配置无效：{n} 项错误");
                    let en = format!("Invalid config: {n} error(s)");
                    state.t_or("project.banner_invalid", &zh, &en)
                }
            } else {
                String::new()
            };
            self.banner.set_title(&title);
        }
        self.banner.set_revealed(revealed);
    }

    fn push_issue(
        &self,
        state: &AppState,
        rows: &mut Vec<(adw::PreferencesGroup, gtk::Widget)>,
        code: &str,
        message: &str,
        hint: Option<&str>,
    ) {
        let info = state.describe(code);
        let title = info
            .as_ref()
            .map(|info| info.title.clone())
            .unwrap_or_else(|| state.t_or("error.generic", "配置错误", "Configuration error"));
        let row = adw::ActionRow::new();
        row.set_title(&title);
        let mut lines = vec![format!("{}: {}", state.tr("error.code"), code)];
        if let Some(info) = &info {
            let action = widgets::action_text(&self.ctx, &info.action);
            if !action.is_empty() && action != info.action {
                lines.push(format!(
                    "{}: {action}",
                    state.t_or("error.suggested_action", "建议动作", "Suggested action")
                ));
            }
        }
        row.set_subtitle(&lines.join("\n"));
        row.set_subtitle_selectable(true);
        self.push_row(rows, &row);

        let message = diagnostics::scrub_state(state, message);
        let hint = hint.map(|value| diagnostics::scrub_state(state, value));
        let has_raw = !message.is_empty() || hint.as_deref().is_some_and(|value| !value.is_empty());
        if has_raw {
            let details = adw::ExpanderRow::new();
            details.set_title(&state.tr("error.technical_details"));
            details.set_expanded(false);
            if !message.is_empty() {
                let raw = adw::ActionRow::new();
                raw.set_title(&message);
                raw.set_title_lines(0);
                raw.set_subtitle_selectable(true);
                details.add_row(&raw);
            }
            if let Some(hint) = &hint
                && !hint.is_empty()
            {
                let raw = adw::ActionRow::new();
                raw.set_title(&format!("{}: {hint}", state.tr("error.hint")));
                raw.set_title_lines(0);
                raw.set_subtitle_selectable(true);
                details.add_row(&raw);
            }
            self.push_row(rows, &details);
        }
    }
}
