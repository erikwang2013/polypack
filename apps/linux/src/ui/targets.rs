//! 目标浏览器页：目录 + 插件目标表格、筛选、搜索、详情与动作。

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::targets::{BrowserTarget, browser_targets, matches_filters, plugin_ids_from_config};
use crate::ui::{AppState, Ctx, reload_targets, widgets};

use super::targets_detail::render_detail;
use super::targets_filters::{FilterState, build as build_filters, sync_models};

fn cell(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_selectable(false);
    label
}

fn join_or_dash(items: &[String]) -> String {
    if items.is_empty() {
        "—".to_string()
    } else {
        items.join(", ")
    }
}

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let root = widgets::vbox(12);
    root.set_margin_top(24);
    root.set_margin_bottom(24);
    root.set_margin_start(24);
    root.set_margin_end(24);

    let title_row = widgets::hbox(12);
    let title = widgets::heading(&ctx.tr("targets.title"));
    ctx.bind_text(&title, "targets.title");
    title.set_hexpand(true);
    let refresh_btn = gtk::Button::with_label(&ctx.tr("common.refresh"));
    ctx.bind_text(&refresh_btn, "common.refresh");
    title_row.append(&title);
    title_row.append(&refresh_btn);
    root.append(&title_row);

    let filters: Rc<RefCell<FilterState>> = Rc::new(RefCell::new(FilterState::default()));
    let suppress = Rc::new(Cell::new(false));
    let (filter_widgets, filter_box) = build_filters(ctx, filters.clone(), suppress.clone());
    root.append(&filter_box);

    let summary_label = widgets::dim("");
    root.append(&summary_label);
    let error_label = widgets::error_label("");
    error_label.set_visible(false);
    root.append(&error_label);

    let grid = gtk::Grid::new();
    grid.set_column_spacing(16);
    grid.set_row_spacing(6);
    grid.set_hexpand(true);
    let table_scroll = gtk::ScrolledWindow::new();
    table_scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    table_scroll.set_child(Some(&grid));
    table_scroll.set_min_content_height(220);
    table_scroll.set_vexpand(true);
    table_scroll.add_css_class("card");
    root.append(&table_scroll);

    let detail_box = widgets::vbox(8);
    root.append(&detail_box);

    let selected: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

    {
        let ctx_btn = ctx.clone();
        let filters = filters.clone();
        refresh_btn.connect_clicked(move |_| {
            let (tier, headless) = filters.borrow().query_args();
            reload_targets(&ctx_btn, tier, headless);
        });
    }
    {
        let ctx_r = ctx.clone();
        let grid = grid.clone();
        let summary_label = summary_label.clone();
        let error_label = error_label.clone();
        let detail_box = detail_box.clone();
        let selected = selected.clone();
        let filters = filters.clone();
        let suppress = suppress.clone();
        let filter_widgets = filter_widgets.clone();
        ctx.register(move |state| {
            sync_models(&filter_widgets, state, &filters.borrow(), &suppress);

            match &state.targets_error {
                Some(err) => {
                    error_label.set_text(&crate::ui::diagnostics::scrub_state(state, err));
                    error_label.set_visible(true);
                }
                None => {
                    error_label.set_text("");
                    error_label.set_visible(false);
                }
            }

            let plugin_ids = state
                .project
                .as_ref()
                .map(|project| plugin_ids_from_config(&project.config_path))
                .unwrap_or_default();
            let all = browser_targets(
                state.targets_catalog.as_ref(),
                state.doctor.as_ref(),
                &plugin_ids,
            );
            let loading = state.targets_catalog.is_none() && all.is_empty();
            if loading {
                summary_label.set_text(&state.t_or(
                    "common.loading",
                    "正在读取目标列表…",
                    "Loading targets…",
                ));
            }
            let host_token = crate::onboarding::catalog_host_token(crate::onboarding::host_os());
            let active_filters = filters.borrow().to_target_filters();
            let filtered: Vec<&BrowserTarget> = all
                .iter()
                .filter(|item| {
                    matches_filters(
                        &item.target,
                        &active_filters,
                        &item.readiness,
                        item.plugin,
                        host_token,
                    )
                })
                .collect();
            if !loading {
                summary_label.set_text(&summary_text(state, filtered.len(), all.len()));
            }

            while let Some(child) = grid.first_child() {
                grid.remove(&child);
            }
            if all.is_empty() {
                let hint = state.t_or(
                    "targets.empty",
                    "没有目标可显示；请检查筛选或刷新。",
                    "No targets to show; adjust filters or refresh.",
                );
                detail_box.append(&widgets::wrap(&hint));
                return;
            }

            let headers = [
                state.t_or("targets.id", "目标", "Target"),
                state.t_or("targets.tier", "Tier", "Tier"),
                state.t_or("targets.format", "格式", "Format"),
                state.t_or("targets.builder", "打包器", "Builder"),
                state.tr("targets.host"),
                state.tr("targets.runtime"),
                state.tr("targets.bridge"),
                state.tr("targets.verify"),
                state.tr("targets.publish"),
                state.t_or("targets.experimental", "实验", "Experimental"),
                state.tr("targets.required_probes"),
            ];
            for (column, text) in headers.iter().enumerate() {
                grid.attach(&widgets::section(text), column as i32, 0, 1, 1);
            }
            let selected_id = selected.borrow().clone();
            for (row_index, item) in filtered.iter().enumerate() {
                let row = row_index as i32 + 1;
                let target = &item.target;
                let id_box = widgets::hbox(6);
                let id_btn = gtk::Button::with_label(&target.id);
                id_btn.add_css_class("flat");
                id_btn.set_halign(gtk::Align::Start);
                if selected_id.as_deref() == Some(target.id.as_str()) {
                    id_btn.add_css_class("accent");
                }
                {
                    let selected = selected.clone();
                    let ctx_btn = ctx_r.clone();
                    let id = target.id.clone();
                    id_btn.connect_clicked(move |_| {
                        *selected.borrow_mut() = Some(id.clone());
                        ctx_btn.refresh();
                    });
                }
                id_box.append(&id_btn);
                if item.plugin {
                    let badge = gtk::Label::new(Some(&state.t_or(
                        "targets.plugin_badge",
                        "第三方",
                        "Third-party",
                    )));
                    badge.add_css_class("warning");
                    id_box.append(&badge);
                }
                grid.attach(&id_box, 0, row, 1, 1);
                let tier_text = if target.tier == 0 {
                    "—".to_string()
                } else {
                    target.tier.to_string()
                };
                let experimental = if target.experimental {
                    state.t_or("state.experimental", "实验", "Experimental")
                } else {
                    "—".to_string()
                };
                let cells = [
                    tier_text,
                    if target.format.is_empty() {
                        "—".to_string()
                    } else {
                        target.format.clone()
                    },
                    target.builder.clone().unwrap_or_else(|| "—".to_string()),
                    join_or_dash(&target.hosts),
                    if target.runtime.is_empty() {
                        "—".to_string()
                    } else {
                        target.runtime.clone()
                    },
                    target.bridge.clone().unwrap_or_else(|| "—".to_string()),
                    join_or_dash(&target.verify),
                    join_or_dash(&target.publish),
                    experimental,
                    join_or_dash(&target.required_probes),
                ];
                for (offset, text) in cells.iter().enumerate() {
                    grid.attach(&cell(text), offset as i32 + 1, row, 1, 1);
                }
            }

            widgets::clear_box(&detail_box);
            let current = selected_id
                .as_deref()
                .and_then(|id| filtered.iter().find(|item| item.target.id == id));
            match current {
                Some(item) => render_detail(&detail_box, &ctx_r, state, item),
                None => detail_box.append(&widgets::dim(&state.t_or(
                    "targets.select_hint",
                    "点击目标查看详情。",
                    "Select a target to see details.",
                ))),
            }
        });
    }

    widgets::scrolled(&root, true).upcast()
}

fn summary_text(state: &AppState, shown: usize, loaded: usize) -> String {
    if state.lang() == "zh" {
        format!("显示 {shown} / 共 {loaded} 个目标")
    } else {
        format!("Showing {shown} of {loaded} targets")
    }
}
