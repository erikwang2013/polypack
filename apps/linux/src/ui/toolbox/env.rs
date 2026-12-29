//! 工具箱 · 环境体检：复用 `doctor` 报告，展示完整探测矩阵与目标可达性。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::doctor::ProbeItem;
use crate::toolbox::{CliFailure, extract_url};
use crate::ui::{Ctx, reload_doctor, widgets};

use super::common;

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let root = widgets::vbox(12);
    root.set_margin_top(12);
    root.set_margin_bottom(12);
    root.set_margin_start(12);
    root.set_margin_end(12);
    root.set_hexpand(true);

    let header = widgets::hbox(12);
    let title = widgets::heading("");
    ctx.bind_text_or(&title, "toolbox.doctor", "环境体检", "Environment check");
    title.set_hexpand(true);
    let recheck_btn = gtk::Button::with_label("");
    ctx.bind_text(&recheck_btn, "common.recheck");
    {
        let ctx_btn = ctx.clone();
        recheck_btn.connect_clicked(move |_| reload_doctor(&ctx_btn));
    }
    header.append(&title);
    header.append(&recheck_btn);
    root.append(&header);

    let summary = widgets::wrap("");
    root.append(&summary);
    let status = widgets::dim("");
    root.append(&status);
    let body = widgets::vbox(10);
    root.append(&body);

    let ctx_render = ctx.clone();
    ctx.register(move |state| {
        widgets::clear_box(&body);
        summary.set_text("");
        if state.doctor_loading && state.doctor.is_none() {
            status.set_text(&state.t_or(
                "common.loading",
                "正在检测环境…",
                "Checking environment…",
            ));
            return;
        }
        if let Some(err) = &state.doctor_error {
            status.set_text("");
            common::append_failure(
                &ctx_render,
                &body,
                "环境体检失败",
                "Environment check failed",
                &CliFailure {
                    message: err.clone(),
                    ..Default::default()
                },
                None,
            );
            if state.doctor.is_none() {
                return;
            }
        }
        let Some(report) = &state.doctor else {
            status.set_text(&state.t_or(
                "toolbox.no_doctor",
                "尚无体检结果，点击「重新检测」。",
                "No report yet; press Re-check.",
            ));
            return;
        };
        status.set_text("");
        let s = &report.summary;
        let total_targets = report.targets.len();
        summary.set_text(&if state.lang() == "zh" {
            format!(
                "探测 {}/{} 就绪，缺失 {} 项；目标 {}/{} 就绪",
                s.found, s.probes, s.missing, s.targets_ready, total_targets
            )
        } else {
            format!(
                "{}/{} probes ready, {} missing; {}/{} targets ready",
                s.found, s.probes, s.missing, s.targets_ready, total_targets
            )
        });

        let project_root = state.project.as_ref().map(|project| project.root.clone());
        body.append(&widgets::title(&state.t_or(
            "toolbox.probe_matrix",
            "探测矩阵",
            "Probe matrix",
        )));
        append_probe_matrix(
            &ctx_render,
            &body,
            state,
            &report.probes,
            project_root.as_deref(),
        );

        body.append(&widgets::title(&state.t_or(
            "toolbox.target_reach",
            "目标可达性",
            "Target reachability",
        )));
        append_targets(&body, state, &report.targets);
    });

    root.upcast()
}

fn append_probe_matrix(
    ctx: &Ctx,
    body: &gtk::Box,
    state: &crate::ui::AppState,
    probes: &[ProbeItem],
    root: Option<&std::path::Path>,
) {
    if probes.is_empty() {
        body.append(&widgets::dim(&state.t_or(
            "toolbox.no_probes",
            "doctor 未返回探测项。",
            "Doctor returned no probes.",
        )));
        return;
    }
    let grid = gtk::Grid::new();
    grid.set_column_spacing(16);
    grid.set_row_spacing(8);
    grid.set_hexpand(true);
    let headers = [
        state.t_or("toolbox.probe", "探测器", "Probe"),
        state.t_or("toolbox.status", "状态", "Status"),
        state.t_or("toolbox.version", "版本", "Version"),
        state.t_or("toolbox.path", "路径", "Path"),
        state.t_or("toolbox.required_for", "适用目标", "Required for"),
        state.t_or("toolbox.note", "说明 / 操作", "Note / actions"),
    ];
    for (column, text) in headers.iter().enumerate() {
        grid.attach(&widgets::section(text), column as i32, 0, 1, 1);
    }
    for (index, probe) in probes.iter().enumerate() {
        let row = index as i32 + 1;
        let id = gtk::Label::new(Some(&probe.id));
        id.set_xalign(0.0);
        id.set_selectable(true);
        grid.attach(&id, 0, row, 1, 1);

        let found = probe.found.is_some();
        let status_text = if found {
            state.t_or("toolbox.found", "已找到", "Found")
        } else {
            state.t_or("toolbox.missing", "缺失", "Missing")
        };
        let status = gtk::Label::new(Some(&status_text));
        status.set_xalign(0.0);
        status.add_css_class(if found { "success" } else { "error" });
        grid.attach(&status, 1, row, 1, 1);

        let version = probe
            .found
            .as_ref()
            .map(|found| found.version.as_str())
            .unwrap_or("—");
        grid.attach(&cell(version, false), 2, row, 1, 1);

        let path = probe
            .found
            .as_ref()
            .map(|found| crate::applog::scrub_text(&found.path, root))
            .unwrap_or_else(|| "—".to_string());
        grid.attach(&cell(&path, true), 3, row, 1, 1);

        let required = if probe.required_for.is_empty() {
            "—".to_string()
        } else {
            probe.required_for.join(", ")
        };
        grid.attach(&cell(&required, true), 4, row, 1, 1);

        let note_box = widgets::vbox(4);
        if let Some(note) = probe.note.as_deref()
            && !note.trim().is_empty()
        {
            let label = common::wrap_word(note.trim());
            label.set_max_width_chars(46);
            label.set_selectable(true);
            note_box.append(&label);
            let actions = widgets::hbox(6);
            actions.append(&common::copy_button(
                ctx,
                note.trim().to_string(),
                "toolbox.copy_hint",
                "复制提示",
                "Copy hint",
            ));
            if let Some(url) = extract_url(note) {
                let open_btn = gtk::Button::with_label(&state.t_or(
                    "toolbox.open_link",
                    "打开官网",
                    "Open website",
                ));
                let ctx_open = ctx.clone();
                open_btn.connect_clicked(move |_| common::open_uri(&ctx_open, &url));
                actions.append(&open_btn);
            }
            note_box.append(&actions);
        } else {
            note_box.append(&cell("—", false));
        }
        grid.attach(&note_box, 5, row, 1, 1);
    }
    body.append(&grid);
}

fn append_targets(
    body: &gtk::Box,
    state: &crate::ui::AppState,
    targets: &[crate::doctor::TargetGap],
) {
    if targets.is_empty() {
        body.append(&widgets::dim(&state.t_or(
            "toolbox.no_targets",
            "doctor 未返回目标矩阵。",
            "Doctor returned no target matrix.",
        )));
        return;
    }
    let grid = gtk::Grid::new();
    grid.set_column_spacing(16);
    grid.set_row_spacing(6);
    grid.set_hexpand(true);
    let headers = [
        state.t_or("targets.id", "目标", "Target"),
        state.t_or("toolbox.status", "状态", "Status"),
        state.t_or("toolbox.missing_tools", "缺失工具", "Missing tools"),
    ];
    for (column, text) in headers.iter().enumerate() {
        grid.attach(&widgets::section(text), column as i32, 0, 1, 1);
    }
    for (index, target) in targets.iter().enumerate() {
        let row = index as i32 + 1;
        grid.attach(&cell(&target.id, true), 0, row, 1, 1);
        let status_text = if target.ready {
            state.t_or("targets.ready", "就绪", "Ready")
        } else {
            state.t_or("targets.not_ready", "未就绪", "Not ready")
        };
        let status = gtk::Label::new(Some(&status_text));
        status.set_xalign(0.0);
        status.add_css_class(if target.ready { "success" } else { "error" });
        grid.attach(&status, 1, row, 1, 1);
        let missing = if target.missing.is_empty() {
            "—".to_string()
        } else {
            target.missing.join(", ")
        };
        grid.attach(&cell(&missing, true), 2, row, 1, 1);
    }
    body.append(&grid);
}

fn cell(text: &str, selectable: bool) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_max_width_chars(36);
    label.set_selectable(selectable);
    label
}
