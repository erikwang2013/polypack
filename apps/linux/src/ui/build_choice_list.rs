//! 构建页目标选择控件重建：推荐/更多分组、禁用原因、第三方标记与复选框。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::targets::{TargetChoice, UnavailableReason};
use crate::ui::AppState;
use crate::ui::widgets;

use super::build::BuildShared;
use super::build_choices::CheckItem;

fn host_display(token: &str) -> &str {
    match token {
        "win" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        "bsd" => "BSD",
        other => other,
    }
}

fn localize_pair(
    state: &AppState,
    pair: Option<(&'static str, &'static str)>,
    fallback: (&str, &str),
) -> String {
    match pair {
        Some((zh, _)) if state.lang() == "zh" => zh.to_string(),
        Some((_, en)) => en.to_string(),
        None if state.lang() == "zh" => fallback.0.to_string(),
        None => fallback.1.to_string(),
    }
}

fn reason_text(state: &AppState, reason: &UnavailableReason) -> String {
    let zh = state.lang() == "zh";
    match reason {
        UnavailableReason::Host(hosts) => {
            let names = hosts
                .iter()
                .map(|host| host_display(host))
                .collect::<Vec<_>>()
                .join(" / ");
            if zh {
                format!("需要 {names} 宿主")
            } else {
                format!("Needs {names} host")
            }
        }
        UnavailableReason::MissingProbes(missing) => {
            if zh {
                format!("缺少探测：{}", missing.join(", "))
            } else {
                format!("Missing probes: {}", missing.join(", "))
            }
        }
    }
}

impl BuildShared {
    pub(crate) fn set_empty_targets(&self, state: &AppState) {
        self.page.target_hint.set_text(&state.t_or(
            "build.no_project",
            "请先打开工程。",
            "Open a project first.",
        ));
        self.page.select_all_btn.set_visible(false);
        let has_state =
            !self.rendered_sig.borrow().is_empty() || !self.checkboxes.borrow().is_empty();
        if has_state {
            widgets::clear_box(&self.page.checks_box);
            self.checkboxes.borrow_mut().clear();
            self.selection.borrow_mut().clear();
            self.all_reachable.set(false);
            *self.rendered_sig.borrow_mut() = String::new();
            *self.rendered_project.borrow_mut() = String::new();
        }
    }

    pub(crate) fn rebuild_choice_widgets(&self, state: &AppState, choices: &[TargetChoice]) {
        widgets::clear_box(&self.page.checks_box);
        self.checkboxes.borrow_mut().clear();
        let recommended: Vec<&TargetChoice> = choices.iter().filter(|c| c.recommended).collect();
        let more: Vec<&TargetChoice> = choices.iter().filter(|c| !c.recommended).collect();
        if !recommended.is_empty() {
            self.page.checks_box.append(&widgets::section(&state.t_or(
                "build.recommended",
                "推荐（本机可直接构建）",
                "Recommended (buildable on this host)",
            )));
            for choice in recommended {
                self.append_choice(state, choice);
            }
        }
        if !more.is_empty() {
            self.page.checks_box.append(&widgets::section(&state.t_or(
                "build.more_targets",
                "更多目标",
                "More targets",
            )));
            for choice in more {
                self.append_choice(state, choice);
            }
        }
    }

    fn append_choice(&self, state: &AppState, choice: &TargetChoice) {
        let row = widgets::hbox(8);
        let text = widgets::vbox(2);
        text.set_hexpand(true);
        let check = gtk::CheckButton::with_label(&crate::onboarding::target_label(&choice.id));
        check.set_sensitive(choice.available);
        check.set_active(
            choice.available
                && self
                    .selection
                    .borrow()
                    .get(&choice.id)
                    .copied()
                    .unwrap_or(false),
        );
        let description = localize_pair(
            state,
            crate::onboarding::target_description(&choice.id),
            if choice.plugin {
                (
                    "第三方插件目标（由项目配置声明）",
                    "Third-party plugin target (declared in project config)",
                )
            } else {
                ("", "")
            },
        );
        let mut text_parts = vec![description];
        if !choice.format.is_empty() {
            text_parts.push(format!(
                "{}: {}",
                state.t_or("targets.format", "格式", "Format"),
                choice.format
            ));
        }
        if choice.plugin {
            text_parts.push(state.t_or("targets.plugin_badge", "第三方", "Third-party"));
        }
        let has_desc = text_parts.iter().any(|part| !part.trim().is_empty());
        if has_desc {
            text.append(&widgets::dim(&text_parts.join(" · ")));
        }
        if let Some(reason) = &choice.reason {
            let reason_label = widgets::wrap(&format!(
                "{}: {}",
                state.t_or("build.target_unreachable", "不可达", "Unavailable"),
                reason_text(state, reason)
            ));
            reason_label.add_css_class("warning");
            text.append(&reason_label);
        }
        let shared = self.clone();
        let id = choice.id.clone();
        check.connect_toggled(move |check| {
            if shared.suppress_checks.get() {
                return;
            }
            shared
                .selection
                .borrow_mut()
                .insert(id.clone(), check.is_active());
            if shared.all_reachable.get() {
                shared.all_reachable.set(false);
            }
            shared.update_command();
            shared.update_controls();
        });
        row.append(&check);
        row.append(&text);
        self.page.checks_box.append(&row);
        self.checkboxes.borrow_mut().push(CheckItem {
            id: choice.id.clone(),
            check,
        });
    }
}
