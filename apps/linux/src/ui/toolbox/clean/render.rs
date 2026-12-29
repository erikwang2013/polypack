//! 清理面板的渲染：存储总览与 dry-run / 清理结果。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::toolbox::clean::CleanReport;
use crate::ui::{Ctx, widgets};

use super::CleanState;

pub(super) fn render_overview(
    ctx: &Ctx,
    summary: &gtk::Label,
    box_: &gtk::Box,
    app: &crate::ui::AppState,
    state: &CleanState,
) {
    widgets::clear_box(box_);
    if app.project.is_none() {
        summary.set_text("");
        box_.append(&widgets::dim(&app.t_or(
            "toolbox.storage_no_project",
            "打开工程后统计 .polypack/ 存储占用。",
            "Open a project to measure .polypack/ storage.",
        )));
        return;
    }
    if state.overview_loading && state.overview.is_none() {
        summary.set_text("");
        box_.append(&widgets::dim(&app.t_or(
            "toolbox.storage_loading",
            "正在统计存储占用…",
            "Measuring storage…",
        )));
        return;
    }
    if let Some(err) = &state.overview_error {
        summary.set_text("");
        box_.append(&widgets::error_label(err));
        return;
    }
    let Some(overview) = &state.overview else {
        summary.set_text("");
        return;
    };
    summary.set_text(&if app.lang() == "zh" {
        format!(
            "合计 {}（{} 个文件）",
            widgets::format_bytes(overview.total_bytes),
            overview.total_files
        )
    } else {
        format!(
            "Total {} ({} files)",
            widgets::format_bytes(overview.total_bytes),
            overview.total_files
        )
    });
    let grid = gtk::Grid::new();
    grid.set_column_spacing(14);
    grid.set_row_spacing(6);
    grid.set_hexpand(true);
    let headers = [
        app.t_or("toolbox.kind", "类别", "Kind"),
        app.t_or("toolbox.files", "文件", "Files"),
        app.t_or("toolbox.size", "占用", "Size"),
        app.t_or("toolbox.storage_dir", "目录", "Directory"),
    ];
    for (column, text) in headers.iter().enumerate() {
        grid.attach(&widgets::section(text), column as i32, 0, 1, 1);
    }
    for (index, category) in overview.categories.iter().enumerate() {
        let row = index as i32 + 1;
        grid.attach(&plain(&kind_label(category.kind, app.lang())), 0, row, 1, 1);
        if category.exists {
            grid.attach(&plain(&category.files.to_string()), 1, row, 1, 1);
            grid.attach(&plain(&widgets::format_bytes(category.bytes)), 2, row, 1, 1);
            grid.attach(
                &plain(&format!(".polypack/{}", category.kind)),
                3,
                row,
                1,
                1,
            );
            let ctx_btn = ctx.clone();
            let path = category.path.clone();
            let open_btn = gtk::Button::with_label(&app.t_or("toolbox.open_dir", "打开", "Open"));
            open_btn.add_css_class("flat");
            open_btn.connect_clicked(move |_| widgets::open_directory(&ctx_btn, &path));
            grid.attach(&open_btn, 4, row, 1, 1);
        } else {
            grid.attach(&widgets::dim("—"), 1, row, 1, 1);
            grid.attach(&widgets::dim("—"), 2, row, 1, 1);
            grid.attach(
                &widgets::dim(&format!(".polypack/{}", category.kind)),
                3,
                row,
                1,
                1,
            );
            grid.attach(
                &widgets::dim(&app.t_or("toolbox.not_created", "未创建", "Not created")),
                4,
                row,
                1,
                1,
            );
        }
    }
    box_.append(&grid);
}

pub(super) fn render_report(
    ctx: &Ctx,
    box_: &gtk::Box,
    app: &crate::ui::AppState,
    report: &CleanReport,
) {
    let title = if report.dry_run {
        app.t_or(
            "toolbox.clean_dry_run_result",
            "预演列表（未写入磁盘）",
            "Dry-run list (nothing written)",
        )
    } else {
        app.t_or("toolbox.clean_done", "清理结果", "Cleanup result")
    };
    box_.append(&widgets::title(&title));
    let total_text = if app.lang() == "zh" {
        format!(
            "共 {} 项，{} {}；缓存 {}、产物快照 {}、打包产物 {}",
            report.entries,
            widgets::format_bytes(report.bytes),
            if report.dry_run {
                "可回收"
            } else {
                "已回收"
            },
            report.cache_entries,
            report.artifact_snapshots,
            report.package_dirs
        )
    } else {
        format!(
            "{} items, {} {}; cache {}, artifact snapshots {}, package dirs {}",
            report.entries,
            widgets::format_bytes(report.bytes),
            if report.dry_run {
                "reclaimable"
            } else {
                "reclaimed"
            },
            report.cache_entries,
            report.artifact_snapshots,
            report.package_dirs
        )
    };
    box_.append(&widgets::wrap(&total_text));
    if report.entries == 0 {
        box_.append(&widgets::dim(&app.t_or(
            "toolbox.clean_empty",
            "没有可清理的条目。",
            "Nothing to clean.",
        )));
    }
    if !report.kinds.is_empty() {
        let grid = gtk::Grid::new();
        grid.set_column_spacing(16);
        grid.set_row_spacing(6);
        grid.set_hexpand(true);
        let headers = [
            app.t_or("toolbox.kind", "类别", "Kind"),
            app.t_or("toolbox.items", "条目", "Entries"),
            app.t_or("toolbox.size", "占用", "Size"),
            app.t_or("toolbox.storage_dir", "位置", "Storage"),
        ];
        for (column, text) in headers.iter().enumerate() {
            grid.attach(&widgets::section(text), column as i32, 0, 1, 1);
        }
        for (index, kind) in report.kinds.iter().enumerate() {
            let row = index as i32 + 1;
            grid.attach(&plain(&kind_label(&kind.kind, app.lang())), 0, row, 1, 1);
            grid.attach(&plain(&kind.entries.to_string()), 1, row, 1, 1);
            grid.attach(&plain(&widgets::format_bytes(kind.bytes)), 2, row, 1, 1);
            let location = match kind.kind.as_str() {
                "cache" | "artifacts" | "packages" => format!(".polypack/{}", kind.kind),
                _ if kind.storage.is_empty() => "—".to_string(),
                _ => crate::applog::scrub_text(&kind.storage, None),
            };
            grid.attach(&plain(&location), 3, row, 1, 1);
        }
        box_.append(&grid);
    }
    box_.append(&widgets::dim(&app.t_or(
        "toolbox.clean_kinds_note",
        "CLI JSON 只按类别汇总（kinds[]），不提供逐项路径；条目数为该类别待清理 / 已清理数量。",
        "The CLI JSON only reports per-category totals (kinds[]) and no per-item paths; entry counts are the category's reclaimable/cleaned items.",
    )));
    let _ = ctx;
}

fn kind_label(kind: &str, lang: &str) -> String {
    let zh = lang == "zh";
    match kind {
        "cache" => if zh { "缓存" } else { "Cache" }.to_string(),
        "artifacts" => if zh { "构建产物" } else { "Artifacts" }.to_string(),
        "packages" => if zh { "打包产物" } else { "Packages" }.to_string(),
        "sbom" => "SBOM".to_string(),
        "publish" => if zh {
            "发布元数据"
        } else {
            "Publish metadata"
        }
        .to_string(),
        "repo" => if zh { "发布仓库" } else { "Release repo" }.to_string(),
        "plugin-index" => if zh { "插件索引" } else { "Plugin index" }.to_string(),
        other => other.to_string(),
    }
}

fn plain(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_selectable(true);
    label
}
