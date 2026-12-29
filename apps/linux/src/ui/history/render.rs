//! 历史页渲染：目标行与详情（包含成员标签、产物「显示文件」/「复制路径」）。

use std::path::Path;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::history::{self, TargetGroup};
use crate::ui::{AppState, Ctx, status_text, widgets};

pub(super) fn target_row(
    state: &AppState,
    item: &TargetGroup,
    show_member: bool,
) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    let content = widgets::vbox(2);
    content.set_margin_top(8);
    content.set_margin_bottom(8);
    content.set_margin_start(12);
    content.set_margin_end(12);

    let tag = if show_member {
        item.latest_member
            .as_ref()
            .map(|member| format!("[{member}] "))
            .unwrap_or_default()
    } else {
        String::new()
    };
    let title = widgets::wrap(&format!(
        "{tag}{} · {} · {} · {}",
        item.target,
        status_text(state, &item.latest_status),
        history::format_timestamp_local_utc(item.latest_ts),
        history::format_duration(item.latest_duration_ms)
    ));
    content.append(&title);

    let mut bits = Vec::new();
    if let Some(artifact) = &item.artifact {
        bits.push(artifact.clone());
    }
    if let Some(code) = &item.error_code {
        bits.push(code.clone());
    }
    bits.push(format!(
        "{} {} · {} {} · {} {}",
        state.tr("history.status_success"),
        item.success_count,
        state.tr("history.status_warning"),
        item.warning_count,
        state.tr("history.status_failed"),
        item.failure_count
    ));
    content.append(&widgets::dim(&bits.join(" · ")));
    row.set_child(Some(&content));
    row
}

pub(super) fn render_detail(
    ctx: &Ctx,
    container: &gtk::Box,
    state: &AppState,
    item: &TargetGroup,
    focus: Option<&str>,
    show_member: bool,
) {
    widgets::clear_box(container);
    container.append(&widgets::wrap(&format!(
        "{}: {}",
        state.t_or("history.target", "目标", "Target"),
        item.target
    )));
    for entry in &item.recent {
        container.append(&record_view(ctx, state, entry, focus, show_member));
    }
}

fn record_view(
    ctx: &Ctx,
    state: &AppState,
    entry: &history::MemberRecord,
    focus: Option<&str>,
    show_member: bool,
) -> gtk::Widget {
    let record = &entry.record;
    let box_ = widgets::vbox(4);
    box_.set_margin_top(6);

    let marker = if focus == Some(record.build_id.as_str()) {
        "▶ "
    } else {
        ""
    };
    let tag = if show_member {
        entry
            .member
            .as_ref()
            .map(|member| format!("[{member}] "))
            .unwrap_or_default()
    } else {
        String::new()
    };
    let mut header = format!(
        "{marker}{tag}{} · {} · {}",
        history::format_timestamp_local_utc(record.ts),
        status_text(state, &record.status),
        history::format_duration(record.duration_ms)
    );
    if let Some(digest) = &record.artifact_digest {
        header.push_str(&format!(
            " · {}: {digest}",
            state.tr("build.artifact_digest")
        ));
    }
    if let Some(code) = &record.error_code {
        let info = state.describe(code);
        match info {
            Some(info) => header.push_str(&format!(
                " · {} ({code}): {}",
                state.tr("error.code"),
                info.title
            )),
            None => header.push_str(&format!(" · {}: {code}", state.tr("error.code"))),
        }
    }
    box_.append(&widgets::wrap(&header));

    if let Some(artifact) = &record.artifact {
        let row = widgets::hbox(8);
        let label = widgets::dim(artifact);
        label.set_hexpand(true);
        row.append(&label);
        if let Some(path) = history::resolve_artifact(&entry.root, artifact) {
            let show_btn =
                gtk::Button::with_label(&state.t_or("history.show_file", "显示文件", "Show file"));
            let ctx_show = ctx.clone();
            let path_show = path.clone();
            show_btn.connect_clicked(move |_| show_artifact(&ctx_show, &path_show));
            row.append(&show_btn);

            let copy_btn =
                gtk::Button::with_label(&state.t_or("history.copy_path", "复制路径", "Copy path"));
            let window = ctx.window.clone();
            let text = path.display().to_string();
            copy_btn.connect_clicked(move |_| {
                window.clipboard().set_text(&text);
            });
            row.append(&copy_btn);
        }
        box_.append(&row);
    }
    box_.upcast()
}

fn show_artifact(ctx: &Ctx, path: &Path) {
    if path.is_dir() {
        widgets::open_directory(ctx, path);
    } else if path.is_file() {
        widgets::open_file(&ctx.window, path);
    } else if let Some(parent) = path.parent().filter(|parent| parent.is_dir()) {
        widgets::open_directory(ctx, parent);
    }
}
