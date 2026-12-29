//! 引导 · 选目标：按宿主推荐并允许勾选工程声明 / 本机可达目标。

use std::cell::RefCell;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::onboarding;
use crate::ui::widgets;

use super::Flow;

pub fn build(flow: &Flow) -> gtk::Widget {
    let ctx = flow.ctx.clone();
    let root = widgets::vbox(12);

    let title = widgets::heading(&ctx.t_or("onboarding.step_targets", "③ 选目标", "③ Targets"));
    ctx.bind_text_or(&title, "onboarding.step_targets", "③ 选目标", "③ Targets");
    root.append(&title);
    let hint = widgets::dim(&ctx.t_or(
        "onboarding.targets_hint",
        "已按本机环境预选推荐目标，你可以随时调整；选择会带入构建页。",
        "Recommended targets are pre-selected for this machine; adjust freely — the choice carries into Build.",
    ));
    ctx.bind_text_or(
        &hint,
        "onboarding.targets_hint",
        "已按本机环境预选推荐目标，你可以随时调整；选择会带入构建页。",
        "Recommended targets are pre-selected for this machine; adjust freely — the choice carries into Build.",
    );
    root.append(&hint);

    let status = widgets::dim("");
    root.append(&status);
    let body = widgets::vbox(8);
    root.append(&body);

    let footer = widgets::hbox(8);
    footer.set_halign(gtk::Align::End);
    let back_btn = gtk::Button::with_label(&ctx.t_or("common.back", "上一步", "Back"));
    ctx.bind_text_or(&back_btn, "common.back", "上一步", "Back");
    let next_btn = gtk::Button::with_label(&ctx.t_or("common.next", "继续", "Continue"));
    ctx.bind_text_or(&next_btn, "common.next", "继续", "Continue");
    next_btn.add_css_class("suggested");
    {
        let flow = flow.clone();
        back_btn.connect_clicked(move |_| flow.go(1));
    }
    {
        let flow = flow.clone();
        next_btn.connect_clicked(move |_| {
            flow.ctx.refresh();
            flow.go(3);
        });
    }
    footer.append(&back_btn);
    footer.append(&next_btn);
    root.append(&footer);

    let rendered: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    {
        let ctx_r = ctx.clone();
        let flow_r = flow.clone();
        let status = status.clone();
        let rendered = rendered.clone();
        let next_btn = next_btn.clone();
        ctx.register(move |state| {
            if !state.onboarding_active {
                return;
            }
            let host = onboarding::host_os();
            let declared: Vec<String> = state
                .project
                .as_ref()
                .map(|project| project.summary.declared_targets.clone())
                .unwrap_or_default();
            let ready_targets: Vec<String> = state
                .doctor
                .as_ref()
                .map(|report| {
                    report
                        .targets
                        .iter()
                        .filter(|gap| gap.ready)
                        .map(|gap| gap.id.clone())
                        .collect()
                })
                .unwrap_or_default();
            let recommended = onboarding::recommended_targets(host, &ready_targets);
            let selectable =
                onboarding::selectable_targets(&declared, state.targets_catalog.as_ref(), host);
            let changed = *rendered.borrow() != selectable;
            let selection = {
                let mut current = flow_r.selected_targets.borrow_mut();
                let next = match current.clone() {
                    None => onboarding::default_checked(&selectable, &recommended),
                    Some(_) if changed => onboarding::default_checked(&selectable, &recommended),
                    Some(prev) => {
                        let was_empty = prev.is_empty();
                        let filtered: Vec<String> = prev
                            .into_iter()
                            .filter(|id| selectable.contains(id))
                            .collect();
                        if filtered.is_empty() && !was_empty && !selectable.is_empty() {
                            onboarding::default_checked(&selectable, &recommended)
                        } else {
                            filtered
                        }
                    }
                };
                *current = Some(next.clone());
                *rendered.borrow_mut() = selectable.clone();
                next
            };

            widgets::clear_box(&body);
            if selectable.is_empty() {
                status.set_text(&state.t_or(
                    "onboarding.targets_none",
                    "未找到本机可用目标，请先在项目页选择工程。",
                    "No targets available on this machine; open a project first.",
                ));
                next_btn.set_sensitive(false);
                return;
            }
            status.set_text("");
            next_btn.set_sensitive(!selection.is_empty());
            for id in &selectable {
                body.append(&target_row(
                    &ctx_r,
                    &flow_r,
                    state,
                    id,
                    recommended.contains(id),
                    selection.contains(id),
                    &next_btn,
                ));
            }
        });
    }

    root.upcast()
}

fn target_row(
    ctx: &crate::ui::Ctx,
    flow: &Flow,
    state: &crate::ui::AppState,
    id: &str,
    recommended: bool,
    checked: bool,
    next_btn: &gtk::Button,
) -> gtk::Widget {
    let card = widgets::vbox(0);
    card.add_css_class("card");
    let inner = widgets::hbox(10);
    inner.set_margin_top(10);
    inner.set_margin_bottom(10);
    inner.set_margin_start(12);
    inner.set_margin_end(12);

    let check = gtk::CheckButton::new();
    check.set_active(checked);
    check.set_valign(gtk::Align::Start);
    {
        let selected = flow.selected_targets.clone();
        let id_owned = id.to_string();
        let next_btn = next_btn.clone();
        check.connect_toggled(move |button| {
            let mut guard = selected.borrow_mut();
            let list = guard.get_or_insert_with(Vec::new);
            if button.is_active() {
                if !list.iter().any(|item| item == &id_owned) {
                    list.push(id_owned.clone());
                }
            } else {
                list.retain(|item| item != &id_owned);
            }
            next_btn.set_sensitive(!list.is_empty());
        });
    }

    let texts = widgets::vbox(3);
    texts.set_hexpand(true);
    let top = widgets::hbox(8);
    top.append(&widgets::title(&onboarding::target_label(id)));
    if recommended {
        let badge = gtk::Label::new(Some(&state.t_or(
            "onboarding.recommended",
            "推荐",
            "Recommended",
        )));
        badge.add_css_class("caption");
        badge.add_css_class("accent");
        top.append(&badge);
    }
    texts.append(&top);

    if let Some(gap) = state
        .doctor
        .as_ref()
        .and_then(|report| report.targets.iter().find(|gap| gap.id == id))
        && !gap.ready
        && !gap.missing.is_empty()
    {
        let missing = if state.lang() == "zh" {
            format!("缺少：{}", gap.missing.join("、"))
        } else {
            format!("Missing: {}", gap.missing.join(", "))
        };
        texts.append(&widgets::error_label(&missing));
    }
    if let Some((zh, en)) = onboarding::target_description(id) {
        texts.append(&widgets::wrap(if state.lang() == "zh" { zh } else { en }));
    }

    inner.append(&check);
    inner.append(&texts);
    card.append(&inner);
    let _ = ctx;
    card.upcast()
}
