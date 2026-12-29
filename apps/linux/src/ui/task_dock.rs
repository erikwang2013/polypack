//! 全局任务坞：主内容区底部显示活动任务与最近 sidecar 日志，支持逐个停止与停止全部。

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::applog;
use crate::sidecar::CancelHandle;
use crate::ui::{Ctx, widgets};

const POLL_MS: u64 = 500;
const RECENT_LOG_LINES: usize = 20;

#[derive(Clone)]
struct DockWidgets {
    root: gtk::Box,
    panel: gtk::Box,
    bar: gtk::Box,
    summary: gtk::Label,
    toggle: gtk::Button,
    stop_all: gtk::Button,
    active_heading: gtk::Label,
    tasks_box: gtk::Box,
    logs_heading: gtk::Label,
    logs_view: gtk::TextView,
    open_logs: gtk::Button,
    copy_logs: gtk::Button,
    notice_bar: gtk::Box,
    notice_label: gtk::Label,
    notice_history: gtk::Button,
    notice_dismiss: gtk::Button,
    expanded: Rc<Cell<bool>>,
}

#[derive(Clone)]
struct DockRow {
    label: String,
    handle: Option<CancelHandle>,
    pid: Option<libc::pid_t>,
}

#[derive(Default)]
struct DockCache {
    fingerprint: Vec<(String, Option<libc::pid_t>)>,
    stop_label: String,
    notice_key: String,
    logs: String,
    rendered_logs: String,
}

/// 折叠条文案：空列表返回 empty，否则替换模板里的 {count} 与 {labels}。
pub(crate) fn summary_text(empty: &str, template: &str, labels: &[String]) -> String {
    if labels.is_empty() {
        return empty.to_string();
    }
    template
        .replace("{count}", &labels.len().to_string())
        .replace("{labels}", &labels.join(", "))
}

/// 合并闸门活动标签与已登记的取消句柄标签（按标签去重、保持顺序）。
fn dock_labels(gate: Option<&str>, handles: &[(String, CancelHandle)]) -> Vec<String> {
    let mut labels: Vec<String> = Vec::new();
    if let Some(label) = gate.map(str::trim).filter(|label| !label.is_empty()) {
        labels.push(label.to_string());
    }
    for (label, _) in handles {
        if !labels.contains(label) {
            labels.push(label.clone());
        }
    }
    labels
}

/// 组装任务行：闸门活动任务优先；若已有同标签句柄则把停止按钮挂到该行，避免重复。
fn dock_rows(gate: Option<&str>, handles: Vec<(String, CancelHandle)>) -> Vec<DockRow> {
    let mut remaining = handles;
    let mut rows = Vec::new();
    if let Some(label) = gate.map(str::trim).filter(|label| !label.is_empty()) {
        let index = remaining.iter().position(|(item, _)| item == label);
        let handle = index.map(|position| remaining.remove(position).1);
        rows.push(DockRow {
            label: label.to_string(),
            pid: handle.as_ref().map(|handle| handle.pid),
            handle,
        });
    }
    for (label, handle) in remaining {
        let pid = Some(handle.pid);
        rows.push(DockRow {
            label,
            handle: Some(handle),
            pid,
        });
    }
    rows
}

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let root = widgets::vbox(0);

    let notice_bar = widgets::hbox(8);
    notice_bar.set_margin_start(12);
    notice_bar.set_margin_end(12);
    notice_bar.set_margin_top(6);
    notice_bar.set_margin_bottom(6);
    let notice_label = widgets::wrap("");
    notice_label.set_hexpand(true);
    notice_label.set_xalign(0.0);
    let notice_history = gtk::Button::with_label("");
    notice_history.add_css_class("flat");
    let notice_dismiss = gtk::Button::with_label("");
    notice_dismiss.add_css_class("flat");
    notice_bar.append(&notice_label);
    notice_bar.append(&notice_history);
    notice_bar.append(&notice_dismiss);
    notice_bar.set_visible(false);

    let panel = widgets::vbox(6);
    panel.set_margin_top(8);
    panel.set_margin_bottom(8);
    panel.set_margin_start(12);
    panel.set_margin_end(12);
    let active_heading = widgets::section("");
    let tasks_box = widgets::vbox(4);
    let logs_heading = widgets::dim("");
    let logs_view = widgets::text_view(true);
    let logs_scroll = widgets::scrolled_text(&logs_view, 120);
    let log_actions = widgets::hbox(8);
    let open_logs = gtk::Button::with_label("");
    let copy_logs = gtk::Button::with_label("");
    open_logs.add_css_class("flat");
    copy_logs.add_css_class("flat");
    log_actions.append(&open_logs);
    log_actions.append(&copy_logs);
    panel.append(&active_heading);
    panel.append(&tasks_box);
    panel.append(&logs_heading);
    panel.append(&logs_scroll);
    panel.append(&log_actions);
    panel.set_visible(false);

    let bar = widgets::hbox(8);
    bar.set_margin_start(12);
    bar.set_margin_end(12);
    bar.set_margin_top(6);
    bar.set_margin_bottom(6);
    bar.set_size_request(-1, 48);
    let summary = widgets::label("");
    summary.set_hexpand(true);
    summary.set_xalign(0.0);
    summary.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let toggle = gtk::Button::with_label("");
    toggle.add_css_class("flat");
    let stop_all = gtk::Button::with_label("");
    stop_all.add_css_class("destructive-action");
    bar.append(&summary);
    bar.append(&toggle);
    bar.append(&stop_all);
    bar.set_visible(false);

    root.append(&notice_bar);
    root.append(&panel);
    root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    root.append(&bar);

    let ui = DockWidgets {
        root: root.clone(),
        panel,
        bar,
        summary,
        toggle,
        stop_all,
        active_heading,
        tasks_box,
        logs_heading,
        logs_view,
        open_logs,
        copy_logs,
        notice_bar,
        notice_label,
        notice_history,
        notice_dismiss,
        expanded: Rc::new(Cell::new(false)),
    };
    let cache = Rc::new(RefCell::new(DockCache::default()));
    let update: Rc<dyn Fn()> = {
        let ctx = ctx.clone();
        let ui = ui.clone();
        let cache = cache.clone();
        Rc::new(move || update_dock(&ctx, &ui, &cache))
    };

    {
        let expanded = ui.expanded.clone();
        let update_toggle = update.clone();
        ui.toggle.connect_clicked(move |_| {
            expanded.set(!expanded.get());
            update_toggle();
        });
    }
    {
        let ctx_click = ctx.clone();
        ui.stop_all.connect_clicked(move |_| {
            let heading = ctx_click.t_or(
                "task_dock.stop_all_title",
                "停止全部任务？",
                "Stop all tasks?",
            );
            let body = ctx_click.t_or(
                "task_dock.stop_all_body",
                "将取消所有正在运行的任务。",
                "All running tasks will be cancelled.",
            );
            let confirm = ctx_click.t_or("task_dock.stop_all", "停止全部", "Stop all");
            let cancel = ctx_click.tr("common.cancel");
            let ctx_confirm = ctx_click.clone();
            widgets::confirm(
                &ctx_click.window,
                &heading,
                &body,
                &confirm,
                &cancel,
                true,
                move || {
                    ctx_confirm.cancels.cancel_all();
                    crate::cancel::cancel_all_oneshots();
                },
            );
        });
    }
    {
        let ctx_click = ctx.clone();
        ui.open_logs.connect_clicked(move |_| {
            *ctx_click.toolbox_panel.borrow_mut() = Some("logs");
            ctx_click.navigate("toolbox");
        });
    }
    {
        let ctx_click = ctx.clone();
        let cache_copy = cache.clone();
        ui.copy_logs.connect_clicked(move |_| {
            let logs = cache_copy.borrow().logs.clone();
            ctx_click.window.clipboard().set_text(&logs);
        });
    }

    {
        let ctx_click = ctx.clone();
        ui.notice_history.connect_clicked(move |_| {
            ctx_click.navigate("history");
        });
    }
    {
        let ctx_click = ctx.clone();
        ui.notice_dismiss.connect_clicked(move |_| {
            if ctx_click.update_settings_or_show(|settings| settings.last_task = None) {
                let mut state = ctx_click.state.borrow_mut();
                state.last_task_notice = None;
                drop(state);
                ctx_click.refresh();
            }
        });
    }

    update();
    let update_poll = update.clone();
    let timer: Rc<RefCell<Option<adw::glib::SourceId>>> = Rc::new(RefCell::new(None));
    let source = adw::glib::timeout_add_local(Duration::from_millis(POLL_MS), move || {
        update_poll();
        adw::glib::ControlFlow::Continue
    });
    *timer.borrow_mut() = Some(source);
    let timer_destroy = timer.clone();
    root.connect_destroy(move |_| {
        if let Some(id) = timer_destroy.borrow_mut().take() {
            id.remove();
        }
    });
    root.upcast()
}

fn rebuild_tasks(container: &gtk::Box, rows: &[DockRow], stop_label: &str) {
    widgets::clear_box(container);
    for item in rows {
        let row = widgets::hbox(8);
        let text = widgets::label(&item.label);
        text.set_hexpand(true);
        text.set_xalign(0.0);
        text.set_ellipsize(gtk::pango::EllipsizeMode::End);
        row.append(&text);
        if let Some(handle) = &item.handle {
            let stop = gtk::Button::with_label(stop_label);
            stop.add_css_class("flat");
            stop.add_css_class("destructive-action");
            let handle = handle.clone();
            stop.connect_clicked(move |_| handle.cancel());
            row.append(&stop);
        }
        container.append(&row);
    }
}

fn recent_sidecar_logs(root: Option<&std::path::Path>) -> Vec<String> {
    let entries = applog::entries();
    let sidecar: Vec<_> = entries
        .iter()
        .filter(|entry| entry.source == "sidecar")
        .collect();
    let start = sidecar.len().saturating_sub(RECENT_LOG_LINES);
    sidecar[start..]
        .iter()
        .map(|entry| applog::format_entry_line(&applog::sanitize_entry((*entry).clone(), root)))
        .collect()
}

fn update_dock(ctx: &Ctx, ui: &DockWidgets, cache: &Rc<RefCell<DockCache>>) {
    let (gate_label, notice) = {
        let state = ctx.state.borrow();
        (
            state.task_gate.active_label().map(str::to_string),
            state.last_task_notice.clone(),
        )
    };
    let mut handles = ctx.cancels.snapshot();
    handles.extend(crate::cancel::oneshot_snapshot());
    let labels = dock_labels(gate_label.as_deref(), &handles);
    let rows = dock_rows(gate_label.as_deref(), handles);
    let mut expanded = ui.expanded.get();
    if expanded && rows.is_empty() {
        // 所有任务结束后自动收起，避免任务坞残留空白面板。
        ui.expanded.set(false);
        expanded = false;
    }
    let has_notice = notice.is_some();
    let visible = expanded || !rows.is_empty() || has_notice;
    ui.root.set_visible(visible);
    ui.panel.set_visible(expanded);
    ui.bar.set_visible(expanded || !rows.is_empty());
    ui.notice_bar.set_visible(has_notice);
    if let Some(task) = &notice {
        let message = ctx
            .t_or(
                "task_dock.last_task",
                "上次任务未完成：{label}",
                "Unfinished task from last session: {label}",
            )
            .replace("{label}", &task.label);
        ui.notice_label.set_text(&message);
        ui.notice_history
            .set_label(&ctx.t_or("task_dock.history", "查看历史", "View history"));
        ui.notice_dismiss
            .set_label(&ctx.t_or("task_dock.dismiss", "知道了", "Dismiss"));
    }

    let empty = ctx.t_or("task_dock.empty", "暂无活动任务", "No active tasks");
    let template = ctx.t_or(
        "task_dock.summary",
        "任务 ({count})：{labels}",
        "Tasks ({count}): {labels}",
    );
    ui.summary
        .set_text(&summary_text(&empty, &template, &labels));
    ui.toggle.set_label(&if expanded {
        ctx.t_or("task_dock.collapse", "收起", "Collapse")
    } else {
        ctx.t_or("task_dock.expand", "展开", "Expand")
    });
    ui.stop_all.set_visible(!rows.is_empty());
    let stop_label = ctx.t_or("task_dock.stop", "停止", "Stop");
    ui.stop_all
        .set_label(&ctx.t_or("task_dock.stop_all", "停止全部", "Stop all"));
    ui.active_heading
        .set_text(&ctx.t_or("task_dock.active", "活动任务", "Active tasks"));
    ui.logs_heading.set_text(&ctx.t_or(
        "task_dock.logs",
        "最近日志（最近 20 条）",
        "Recent logs (last 20)",
    ));
    ui.open_logs
        .set_label(&ctx.t_or("task_dock.open_logs", "打开工具箱日志", "Open toolbox logs"));
    ui.copy_logs
        .set_label(&ctx.t_or("task_dock.copy_logs", "复制日志", "Copy logs"));

    let fingerprint: Vec<(String, Option<libc::pid_t>)> = rows
        .iter()
        .map(|row| (row.label.clone(), row.pid))
        .collect();
    let notice_key = notice.map(|task| task.label).unwrap_or_default();
    let mut slot = cache.borrow_mut();
    if slot.fingerprint != fingerprint
        || slot.stop_label != stop_label
        || slot.notice_key != notice_key
    {
        rebuild_tasks(&ui.tasks_box, &rows, &stop_label);
        slot.fingerprint = fingerprint;
        slot.stop_label = stop_label;
        slot.notice_key = notice_key;
    }
    if expanded {
        let root = crate::ui::diagnostics::project_root(ctx);
        let logs = recent_sidecar_logs(root.as_deref());
        let text = if logs.is_empty() {
            ctx.t_or(
                "task_dock.no_logs",
                "暂无 sidecar 日志。",
                "No sidecar logs yet.",
            )
        } else {
            crate::ui::diagnostics::scrub(ctx, &logs.join("\n"))
        };
        if slot.rendered_logs != text {
            widgets::set_buffer_text(&ui.logs_view, &text);
            slot.rendered_logs = text.clone();
        }
        slot.logs = text;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_text_formats_count_and_labels_or_empty_text() {
        assert_eq!(
            summary_text("暂无", "任务 ({count})：{labels}", &[]),
            "暂无"
        );
        let labels = vec!["构建".to_string(), "校验".to_string()];
        assert_eq!(
            summary_text("暂无", "任务 ({count})：{labels}", &labels),
            "任务 (2)：构建, 校验"
        );
        assert_eq!(
            summary_text("Empty", "Tasks ({count}): {labels}", &labels[..1]),
            "Tasks (1): 构建"
        );
    }
}
