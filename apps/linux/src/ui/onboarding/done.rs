//! 引导 · 完成：展示产物目录与所选目标，可直接开始第一次构建或跳过。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::onboarding;
use crate::ui::widgets;

use super::{Flow, PendingBuild};

pub fn build(flow: &Flow) -> gtk::Widget {
    let ctx = flow.ctx.clone();
    let root = widgets::vbox(12);

    let title = widgets::heading(&ctx.t_or("onboarding.step_done", "④ 完成", "④ Done"));
    ctx.bind_text_or(&title, "onboarding.step_done", "④ 完成", "④ Done");
    root.append(&title);
    let hint = widgets::wrap(&ctx.t_or(
        "onboarding.done_hint",
        "一切就绪。构建完成后，安装包会输出到工程目录下的 .polypack/packages/。",
        "All set. Built packages go to .polypack/packages/ inside your project.",
    ));
    ctx.bind_text_or(
        &hint,
        "onboarding.done_hint",
        "一切就绪。构建完成后，安装包会输出到工程目录下的 .polypack/packages/。",
        "All set. Built packages go to .polypack/packages/ inside your project.",
    );
    root.append(&hint);

    let card = widgets::vbox(6);
    card.add_css_class("card");
    let inner = widgets::vbox(6);
    inner.set_margin_top(12);
    inner.set_margin_bottom(12);
    inner.set_margin_start(14);
    inner.set_margin_end(14);
    let artifacts_title = widgets::title(&ctx.t_or(
        "onboarding.artifacts_title",
        "产物位置",
        "Artifacts location",
    ));
    ctx.bind_text_or(
        &artifacts_title,
        "onboarding.artifacts_title",
        "产物位置",
        "Artifacts location",
    );
    let artifacts_rel = widgets::label(".polypack/packages/");
    artifacts_rel.add_css_class("monospace");
    let artifacts_abs = widgets::dim("");
    artifacts_abs.set_selectable(true);
    let targets_label = widgets::wrap("");
    inner.append(&artifacts_title);
    inner.append(&artifacts_rel);
    inner.append(&artifacts_abs);
    let targets_title = widgets::title(&ctx.t_or(
        "onboarding.selected_targets",
        "将构建的目标",
        "Selected targets",
    ));
    ctx.bind_text_or(
        &targets_title,
        "onboarding.selected_targets",
        "将构建的目标",
        "Selected targets",
    );
    inner.append(&targets_title);
    inner.append(&targets_label);
    card.append(&inner);
    root.append(&card);

    let footer = widgets::hbox(8);
    footer.set_halign(gtk::Align::End);
    let back_btn = gtk::Button::with_label(&ctx.t_or("common.back", "上一步", "Back"));
    ctx.bind_text_or(&back_btn, "common.back", "上一步", "Back");
    let skip_btn =
        gtk::Button::with_label(&ctx.t_or("onboarding.skip_build", "先不构建", "Not now"));
    ctx.bind_text_or(&skip_btn, "onboarding.skip_build", "先不构建", "Not now");
    skip_btn.add_css_class("flat");
    let start_btn = gtk::Button::with_label(&ctx.t_or(
        "onboarding.finish_build",
        "开始第一次构建",
        "Start first build",
    ));
    ctx.bind_text_or(
        &start_btn,
        "onboarding.finish_build",
        "开始第一次构建",
        "Start first build",
    );
    start_btn.add_css_class("suggested");
    {
        let flow = flow.clone();
        back_btn.connect_clicked(move |_| flow.go(2));
    }
    {
        let flow = flow.clone();
        skip_btn.connect_clicked(move |_| flow.skip());
    }
    {
        let flow = flow.clone();
        start_btn.connect_clicked(move |_| {
            let targets = flow.selected_targets.borrow().clone().unwrap_or_default();
            if targets.is_empty() {
                return;
            }
            flow.complete(
                Some(PendingBuild {
                    targets,
                    start: true,
                }),
                "build",
            );
        });
    }
    footer.append(&back_btn);
    footer.append(&skip_btn);
    footer.append(&start_btn);
    root.append(&footer);

    {
        let flow_r = flow.clone();
        let artifacts_abs = artifacts_abs.clone();
        let targets_label = targets_label.clone();
        let start_btn = start_btn.clone();
        ctx.register(move |state| {
            if !state.onboarding_active {
                return;
            }
            let root_dir = state
                .project
                .as_ref()
                .map(|project| project.root.clone())
                .unwrap_or_default();
            if root_dir.as_os_str().is_empty() {
                artifacts_abs.set_text(".polypack/packages/");
            } else {
                artifacts_abs.set_text(&onboarding::artifacts_dir(&root_dir).to_string_lossy());
            }
            let selected = flow_r.selected_targets.borrow().clone().unwrap_or_default();
            let text = if selected.is_empty() {
                state.t_or(
                    "onboarding.no_targets_selected",
                    "尚未选择目标，请返回上一步勾选。",
                    "No targets selected; go back and pick at least one.",
                )
            } else {
                selected
                    .iter()
                    .map(|id| onboarding::target_label(id))
                    .collect::<Vec<_>>()
                    .join(" · ")
            };
            targets_label.set_text(&text);
            start_btn.set_sensitive(!selected.is_empty());
        });
    }

    root.upcast()
}
