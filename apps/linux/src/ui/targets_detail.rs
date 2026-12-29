//! 目标详情：全字段、探测/安装状态、诊断复制、打开环境体检与用此目标构建。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::doctor::DoctorReport;
use crate::onboarding::{
    extract_install_command, probe_description, target_description, target_label,
};
use crate::targets::{BrowserTarget, TargetReadiness, copied_target_json};
use crate::ui::onboarding::PendingBuild;
use crate::ui::{AppState, Ctx, reload_doctor, widgets};

fn localize(state: &AppState, pair: Option<(&'static str, &'static str)>) -> Option<String> {
    let (zh, en) = pair?;
    Some(if state.lang() == "zh" { zh } else { en }.to_string())
}

fn readiness_text(state: &AppState, readiness: &TargetReadiness) -> String {
    match readiness {
        TargetReadiness::Ready => state.t_or("targets.ready", "就绪", "Ready"),
        TargetReadiness::NotReady(missing) => {
            let base = state.t_or("targets.not_ready", "未就绪", "Not ready");
            if missing.is_empty() {
                base
            } else {
                format!("{base} ({})", missing.join(", "))
            }
        }
        TargetReadiness::Unknown => state.t_or("targets.unknown_status", "未知", "Unknown"),
    }
}

fn doctor_json(doctor: &DoctorReport) -> String {
    let probes: Vec<serde_json::Value> = doctor
        .probes
        .iter()
        .filter_map(|probe| serde_json::to_value(probe).ok())
        .collect();
    let targets: Vec<serde_json::Value> = doctor
        .targets
        .iter()
        .filter_map(|target| serde_json::to_value(target).ok())
        .collect();
    let payload = serde_json::json!({
        "summary": {
            "found": doctor.summary.found,
            "missing": doctor.summary.missing,
            "probes": doctor.summary.probes,
            "targets_ready": doctor.summary.targets_ready,
        },
        "probes": probes,
        "targets": targets,
    });
    serde_json::to_string_pretty(&payload).unwrap_or_default()
}

fn append_probe_status(parent: &gtk::Box, ctx: &Ctx, state: &AppState, item: &BrowserTarget) {
    let target = &item.target;
    parent.append(&widgets::section(&state.t_or(
        "targets.probes_status",
        "探测与安装状态",
        "Probe & install status",
    )));
    let Some(doctor) = state.doctor.as_ref() else {
        let text = if state.doctor_loading {
            state.t_or("targets.checking", "正在检测环境…", "Checking environment…")
        } else {
            state.t_or(
                "targets.not_checked_long",
                "未检测：运行环境体检后显示必需探测的找到/缺失状态。",
                "Not checked: run an environment check to see which required probes are found or missing.",
            )
        };
        parent.append(&widgets::wrap(&text));
        if let Some(err) = &state.doctor_error {
            parent.append(&widgets::error_label(err));
        }
        let recheck =
            gtk::Button::with_label(&state.t_or("common.recheck", "重新检测", "Re-check"));
        let ctx_click = ctx.clone();
        recheck.connect_clicked(move |_| reload_doctor(&ctx_click));
        parent.append(&recheck);
        return;
    };

    let mut shown = false;
    let gap = doctor.targets.iter().find(|gap| gap.id == target.id);
    for probe_id in &target.required_probes {
        shown = true;
        if let Some(probe) = doctor.probes.iter().find(|probe| &probe.id == probe_id) {
            if let Some(found) = &probe.found {
                let details = [found.path.as_str(), found.version.as_str()]
                    .into_iter()
                    .filter(|part| !part.trim().is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
                let line = if details.is_empty() {
                    format!(
                        "{}: {probe_id}",
                        state.t_or("targets.probe_found", "已找到", "Found")
                    )
                } else {
                    format!(
                        "{}: {probe_id} — {details}",
                        state.t_or("targets.probe_found", "已找到", "Found")
                    )
                };
                parent.append(&widgets::wrap(&line));
            } else {
                parent.append(&widgets::error_label(&format!(
                    "{}: {probe_id}",
                    state.t_or("targets.probe_missing", "缺失", "Missing")
                )));
                if let Some(note) = &probe.note {
                    parent.append(&widgets::wrap(note));
                    if let Some(command) = extract_install_command(note) {
                        let cmd = widgets::wrap(&format!(
                            "{}: {command}",
                            state.t_or("targets.install_command", "安装命令", "Install command")
                        ));
                        cmd.add_css_class("monospace");
                        cmd.set_selectable(true);
                        parent.append(&cmd);
                    }
                }
            }
            if let Some(description) = localize(state, probe_description(probe_id)) {
                parent.append(&widgets::dim(&description));
            }
        } else {
            parent.append(&widgets::dim(&format!(
                "{}: {probe_id} ({})",
                state.t_or("targets.probe_unknown", "未检测", "Unknown"),
                state.t_or(
                    "targets.not_in_doctor",
                    "doctor 未包含此探测",
                    "not in doctor report"
                )
            )));
        }
    }
    if let Some(gap) = gap {
        for missing in &gap.missing {
            if !target.required_probes.contains(missing) {
                shown = true;
                parent.append(&widgets::error_label(&format!(
                    "{}: {missing}",
                    state.t_or("targets.probe_missing", "缺失", "Missing")
                )));
            }
        }
    }
    if !shown {
        parent.append(&widgets::wrap(&readiness_text(state, &item.readiness)));
    } else {
        parent.append(&widgets::wrap(&format!(
            "{}: {}",
            state.t_or("targets.readiness", "就绪度", "Readiness"),
            readiness_text(state, &item.readiness)
        )));
    }

    let guidance = widgets::hbox(8);
    let copy_doctor = gtk::Button::with_label(&state.t_or(
        "targets.copy_doctor",
        "复制 doctor 结果",
        "Copy doctor report",
    ));
    let payload = crate::ui::diagnostics::scrub(ctx, &doctor_json(doctor));
    let ctx_copy = ctx.clone();
    copy_doctor.connect_clicked(move |_| ctx_copy.window.clipboard().set_text(&payload));
    guidance.append(&copy_doctor);
    let env_btn = gtk::Button::with_label(&state.t_or(
        "targets.open_env",
        "打开环境体检",
        "Open environment check",
    ));
    let ctx_env = ctx.clone();
    env_btn.connect_clicked(move |_| ctx_env.navigate("toolbox"));
    guidance.append(&env_btn);
    let recheck = gtk::Button::with_label(&state.t_or("common.recheck", "重新检测", "Re-check"));
    let ctx_recheck = ctx.clone();
    recheck.connect_clicked(move |_| reload_doctor(&ctx_recheck));
    guidance.append(&recheck);
    parent.append(&guidance);
}

pub(crate) fn render_detail(parent: &gtk::Box, ctx: &Ctx, state: &AppState, item: &BrowserTarget) {
    let target = &item.target;
    let header = widgets::hbox(8);
    let title = widgets::title(&format!("{} ({})", target_label(&target.id), target.id));
    title.set_hexpand(true);
    header.append(&title);
    if item.plugin {
        let badge = gtk::Label::new(Some(&state.t_or(
            "targets.plugin_badge",
            "第三方",
            "Third-party",
        )));
        badge.add_css_class("warning");
        badge.add_css_class("heading");
        header.append(&badge);
    }
    let status = gtk::Label::new(Some(&readiness_text(state, &item.readiness)));
    status.add_css_class("heading");
    status.add_css_class(match item.readiness {
        TargetReadiness::Ready => "success",
        TargetReadiness::NotReady(_) => "error",
        TargetReadiness::Unknown => "dim-label",
    });
    header.append(&status);
    parent.append(&header);

    if let Some(description) = localize(state, target_description(&target.id)) {
        parent.append(&widgets::wrap(&description));
    }
    if item.plugin {
        parent.append(&widgets::wrap(&state.t_or(
            "targets.plugin_note",
            "第三方插件目标：仅配置声明的 id 可用，未提供的元数据不标示。",
            "Third-party plugin target: only the configured id is available; missing metadata is not invented.",
        )));
    }
    if target.experimental {
        parent.append(&widgets::wrap(&state.t_or(
            "targets.experimental_hint",
            "实验性目标：接口与产物可能变化。",
            "Experimental target: interfaces and artifacts may change.",
        )));
    }

    let supported = crate::project_edit::supported_formats(target);
    let formats_text = if supported.is_empty() {
        if target.format.is_empty() {
            "—".to_string()
        } else {
            target.format.clone()
        }
    } else {
        supported.join(", ")
    };
    let dash = |value: &str| {
        if value.trim().is_empty() {
            "—".to_string()
        } else {
            value.to_string()
        }
    };
    let fields: Vec<(String, String)> = vec![
        (
            state.t_or("targets.id", "目标", "Target"),
            target.id.clone(),
        ),
        (
            state.t_or("targets.tier", "Tier", "Tier"),
            if target.tier == 0 {
                "—".to_string()
            } else {
                target.tier.to_string()
            },
        ),
        (state.t_or("targets.format", "格式", "Format"), formats_text),
        (
            state.t_or("targets.builder", "打包器", "Builder"),
            target
                .builder
                .as_deref()
                .map(dash)
                .unwrap_or_else(|| "—".into()),
        ),
        (state.tr("targets.host"), join_dash(&target.hosts)),
        (state.tr("targets.runtime"), dash(&target.runtime)),
        (
            state.tr("targets.bridge"),
            target
                .bridge
                .as_deref()
                .map(dash)
                .unwrap_or_else(|| "—".into()),
        ),
        (state.tr("targets.verify"), join_dash(&target.verify)),
        (state.tr("targets.publish"), join_dash(&target.publish)),
        (
            state.t_or("targets.experimental", "实验", "Experimental"),
            if target.experimental {
                state.t_or("state.experimental", "实验", "Experimental")
            } else {
                "—".to_string()
            },
        ),
        (
            state.tr("targets.required_probes"),
            join_dash(&target.required_probes),
        ),
        (
            state.t_or("targets.ui", "UI 适配器", "UI adapters"),
            join_dash(&target.ui),
        ),
        (
            state.t_or("targets.plugin_source", "来源", "Source"),
            if item.plugin {
                state.t_or("targets.plugin_badge", "第三方", "Third-party")
            } else {
                state.t_or("targets.builtin", "内置", "Built-in")
            },
        ),
    ];
    for (label, value) in fields {
        parent.append(&widgets::wrap(&format!("{label}: {value}")));
    }

    append_probe_status(parent, ctx, state, item);

    let actions = widgets::hbox(8);
    let build_btn = gtk::Button::with_label(&state.t_or(
        "targets.build_this",
        "用此目标构建",
        "Build this target",
    ));
    build_btn.add_css_class("suggested");
    if state.project.is_none() {
        build_btn.set_sensitive(false);
        build_btn.set_tooltip_text(Some(&state.t_or(
            "build.no_project",
            "请先打开工程。",
            "Open a project first.",
        )));
    }
    let ctx_build = ctx.clone();
    let target_id = target.id.clone();
    build_btn.connect_clicked(move |_| {
        ctx_build.state.borrow_mut().pending_build = Some(PendingBuild {
            targets: vec![target_id.clone()],
            start: false,
        });
        ctx_build.navigate("build");
    });
    actions.append(&build_btn);
    actions.append(&crate::ui::toolbox::common::copy_button(
        ctx,
        copied_target_json(target, item.plugin),
        "targets.copy_json",
        "复制 JSON",
        "Copy JSON",
    ));
    parent.append(&actions);
}

fn join_dash(items: &[String]) -> String {
    if items.is_empty() {
        "—".to_string()
    } else {
        items.join(", ")
    }
}
