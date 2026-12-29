//! 构建页输出渲染：阶段状态、阶段/探测/缓存元信息与事件日志。

use adw::gtk;
use libadwaita as adw;

use crate::build_state::{BuildUiState, STAGE_ORDER, StageStatus, TaskStatus, stage_label_key};
use crate::ui::{AppState, diagnostics, widgets};

use super::build::BuildShared;

#[derive(Clone)]
pub(crate) struct PageWidgets {
    pub(crate) start_btn: gtk::Button,
    pub(crate) cancel_btn: gtk::Button,
    pub(crate) status_label: gtk::Label,
    pub(crate) meta_label: gtk::Label,
    pub(crate) result_box: gtk::Box,
    pub(crate) target_hint: gtk::Label,
    pub(crate) checks_box: gtk::Box,
    pub(crate) excluded_label: gtk::Label,
    pub(crate) log_view: gtk::TextView,
    pub(crate) log_expander: gtk::Expander,
    // 头部模式切换
    pub(crate) simple_btn: gtk::ToggleButton,
    pub(crate) advanced_btn: gtk::ToggleButton,
    pub(crate) profile_label: gtk::Label,
    // 工作区成员选择
    pub(crate) member_box: gtk::Box,
    pub(crate) member_dd: gtk::DropDown,
    pub(crate) select_all_btn: gtk::Button,
    // 高级模式
    pub(crate) advanced_box: gtk::Box,
    pub(crate) profile_dd: gtk::DropDown,
    pub(crate) format_box: gtk::Box,
    pub(crate) format_status: gtk::Label,
    pub(crate) config_summary: gtk::Label,
    pub(crate) config_btn: gtk::Button,
    pub(crate) cmd_label: gtk::Label,
    pub(crate) copy_cmd_btn: gtk::Button,
}

/// 校验页等复用：工程声明目标（未声明时取本机可构建的 tier 1 目录项）与提示。
pub(crate) fn desired_targets(state: &AppState) -> (Vec<String>, bool, String) {
    let Some(project) = &state.project else {
        return (
            Vec::new(),
            false,
            state.t_or(
                "build.no_project",
                "请先打开工程。",
                "Open a project first.",
            ),
        );
    };
    if project.summary.is_workspace {
        return (
            Vec::new(),
            false,
            state.t_or(
                "build.workspace_hint",
                "工作区模式：按声明顺序构建全部成员应用。",
                "Workspace mode: builds all member apps in declared order.",
            ),
        );
    }
    if !project.summary.declared_targets.is_empty() {
        return (
            project.summary.declared_targets.clone(),
            false,
            state.t_or(
                "build.declared_hint",
                "目标来自 polypack.toml 的声明。",
                "Targets declared in polypack.toml.",
            ),
        );
    }
    let ids = crate::onboarding::selectable_targets(
        &[],
        state.targets_catalog.as_ref(),
        crate::onboarding::host_os(),
    );
    if ids.is_empty() {
        let hint = if state.targets_catalog.is_none() {
            state.t_or("common.loading", "正在读取目标列表…", "Loading targets…")
        } else {
            state.t_or(
                "build.no_targets_available",
                "没有可在本机构建的 tier 1 目标。",
                "No tier 1 targets buildable on this host.",
            )
        };
        return (Vec::new(), true, hint);
    }
    let hint = state.t_or(
        "build.catalog_hint",
        "未声明目标，使用 polypack targets（tier 1，支持本机宿主），默认只选中第一个。",
        "No declared targets; using polypack targets (tier 1, this host), only the first is preselected.",
    );
    (ids, true, hint)
}

pub(crate) fn stage_status_key(status: StageStatus) -> &'static str {
    match status {
        StageStatus::Pending => "state.idle",
        StageStatus::Running => "state.running",
        StageStatus::Done => "state.succeeded",
        StageStatus::Warning => "state.warning",
        StageStatus::Failed => "state.failed",
        StageStatus::Skipped => "state.skipped",
        StageStatus::Cancelled => "state.cancelled",
    }
}

/// 刷新日志、状态与元信息；`rebuild_result` 为真时重绘结果卡片。
pub(crate) fn refresh_output(
    shared: &BuildShared,
    ui: &BuildUiState,
    running: bool,
    cancelling: bool,
    rebuild_result: bool,
) {
    let ctx = &shared.ctx;
    let page = &shared.page;
    let joined = diagnostics::scrub(ctx, &ui.logs.join("\n"));
    if *shared.last_log.borrow() != joined {
        widgets::set_buffer_text(&page.log_view, &joined);
        *shared.last_log.borrow_mut() = joined;
    }

    let status = if let Some(outcome) = &ui.outcome {
        match outcome.status {
            TaskStatus::Done => ctx.tr("state.succeeded"),
            TaskStatus::Warning => ctx.tr("state.warning"),
            TaskStatus::Failed => ctx.tr("state.failed"),
            TaskStatus::Cancelled => ctx.tr("state.cancelled"),
        }
    } else if running {
        if cancelling {
            ctx.tr("state.cancelled")
        } else {
            let current = STAGE_ORDER
                .iter()
                .find(|stage| ui.stages.get(**stage) == Some(&StageStatus::Running))
                .copied()
                .or_else(|| {
                    STAGE_ORDER
                        .iter()
                        .rev()
                        .find(|stage| {
                            ui.stages
                                .get(**stage)
                                .is_some_and(|status| *status != StageStatus::Pending)
                        })
                        .copied()
                })
                .unwrap_or("plan");
            format!(
                "{} · {}",
                ctx.tr("state.running"),
                ctx.tr(stage_label_key(current))
            )
        }
    } else {
        ctx.tr("state.idle")
    };
    page.status_label.set_text(&status);

    let mut parts: Vec<String> = Vec::new();
    if !ui.targets_planned.is_empty() {
        parts.push(format!(
            "{}: {}",
            ctx.t_or("build.targets_planned", "计划目标", "Planned"),
            ui.targets_planned.join(", ")
        ));
    }
    if !ui.targets_excluded.is_empty() {
        parts.push(format!(
            "{}: {}",
            ctx.tr("build.excluded_targets"),
            ui.targets_excluded.join(", ")
        ));
    }
    let stage_text: Vec<String> = STAGE_ORDER
        .iter()
        .map(|stage| {
            let status = ui
                .stages
                .get(*stage)
                .copied()
                .unwrap_or(StageStatus::Pending);
            format!(
                "{} {}",
                ctx.tr(stage_label_key(stage)),
                ctx.tr(stage_status_key(status))
            )
        })
        .collect();
    parts.push(stage_text.join(" · "));
    if !ui.probes_found.is_empty() || !ui.probes_missing.is_empty() {
        parts.push(format!(
            "{}: +{} / -{}",
            ctx.tr("build.stage_probe"),
            ui.probes_found.len(),
            ui.probes_missing.len()
        ));
    }
    if ui.cached_hits + ui.cached_misses > 0 {
        parts.push(format!(
            "{} {} · {} {}",
            ctx.tr("build.cache_hit"),
            ui.cached_hits,
            ctx.tr("build.cache_miss"),
            ui.cached_misses
        ));
    }
    if !ui.warnings.is_empty() {
        parts.push(format!("{} {}", ctx.tr("state.warning"), ui.warnings.len()));
    }
    if !ui.artifacts.is_empty() {
        parts.push(format!(
            "{} {}",
            ctx.t_or("build.artifacts", "产物", "Artifacts"),
            ui.artifacts.len()
        ));
    }
    if ui.verify_failures > 0 {
        parts.push(format!(
            "{} {}",
            ctx.tr("build.stage_verify"),
            ctx.tr("state.failed")
        ));
    }
    page.meta_label.set_text(&parts.join("\n"));

    if rebuild_result {
        shared.rebuild_result_box(ui);
    }
}
