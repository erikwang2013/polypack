//! 引导 · 环境检查：复用 doctor 报告，缺失项给出安装命令 / 官网 / 重新检测。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::doctor::ProbeItem;
use crate::onboarding::{self, ProbeStatus};
use crate::toolbox::CliFailure;
use crate::ui::toolbox::common;
use crate::ui::{Ctx, reload_doctor, widgets};

use super::Flow;

pub fn build(flow: &Flow) -> gtk::Widget {
    let ctx = flow.ctx.clone();
    let root = widgets::vbox(12);

    let header = widgets::hbox(12);
    let title = widgets::heading(&ctx.t_or("onboarding.step_env", "① 环境检查", "① Environment"));
    ctx.bind_text_or(&title, "onboarding.step_env", "① 环境检查", "① Environment");
    title.set_hexpand(true);
    let recheck_btn = gtk::Button::with_label(&ctx.t_or("common.recheck", "重新检测", "Re-check"));
    ctx.bind_text_or(&recheck_btn, "common.recheck", "重新检测", "Re-check");
    {
        let ctx_btn = ctx.clone();
        recheck_btn.connect_clicked(move |_| reload_doctor(&ctx_btn));
    }
    header.append(&title);
    header.append(&recheck_btn);
    root.append(&header);

    let hint = widgets::dim(&ctx.t_or(
        "onboarding.env_continue_hint",
        "环境不完整也可以继续，目标可达性会按就绪状态判断。",
        "You can continue with an incomplete environment; target reachability follows readiness.",
    ));
    ctx.bind_text_or(
        &hint,
        "onboarding.env_continue_hint",
        "环境不完整也可以继续，目标可达性会按就绪状态判断。",
        "You can continue with an incomplete environment; target reachability follows readiness.",
    );
    root.append(&hint);

    let status = widgets::dim("");
    root.append(&status);
    let body = widgets::vbox(8);
    root.append(&body);

    let footer = widgets::hbox(8);
    footer.set_halign(gtk::Align::End);
    let continue_btn = gtk::Button::with_label(&ctx.t_or("common.next", "继续", "Continue"));
    ctx.bind_text_or(&continue_btn, "common.next", "继续", "Continue");
    continue_btn.add_css_class("suggested");
    {
        let flow = flow.clone();
        continue_btn.connect_clicked(move |_| flow.go(1));
    }
    footer.append(&continue_btn);
    root.append(&footer);

    {
        let ctx_r = ctx.clone();
        ctx.register(move |state| {
            if !state.onboarding_active {
                return;
            }
            widgets::clear_box(&body);
            if state.doctor_loading && state.doctor.is_none() {
                status.set_text(&state.t_or(
                    "common.loading",
                    "正在检测环境…",
                    "Checking environment…",
                ));
                return;
            }
            status.set_text("");
            if let Some(err) = &state.doctor_error {
                common::append_failure(
                    &ctx_r,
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
                    "onboarding.env_no_report",
                    "尚无体检结果，点击「重新检测」。",
                    "No report yet; press Re-check.",
                ));
                return;
            };
            let host = onboarding::host_os();
            for probe in &report.probes {
                body.append(&probe_row(&ctx_r, state, probe, host));
            }
        });
    }

    root.upcast()
}

fn probe_row(ctx: &Ctx, state: &crate::ui::AppState, probe: &ProbeItem, host: &str) -> gtk::Widget {
    let status = onboarding::probe_status(probe, host);
    let card = widgets::vbox(6);
    card.add_css_class("card");
    let inner = widgets::vbox(6);
    inner.set_margin_top(10);
    inner.set_margin_bottom(10);
    inner.set_margin_start(12);
    inner.set_margin_end(12);

    let top = widgets::hbox(8);
    let icon = gtk::Label::new(Some(match status {
        ProbeStatus::Found => "✓",
        ProbeStatus::Missing => "✕",
        ProbeStatus::Optional => "○",
    }));
    icon.add_css_class(match status {
        ProbeStatus::Found => "success",
        ProbeStatus::Missing => "error",
        ProbeStatus::Optional => "dim-label",
    });
    let name = widgets::title(&probe.id);
    let detail_text = match (&probe.found, status) {
        (Some(found), _) if !found.version.is_empty() => {
            format!("{} · {}", found.version, found.path)
        }
        (Some(found), _) => found.path.clone(),
        (None, ProbeStatus::Optional) => {
            state.t_or("onboarding.probe_optional", "可选", "Optional")
        }
        (None, _) => state.t_or("onboarding.probe_missing", "未找到", "Not found"),
    };
    let detail = widgets::dim(&detail_text);
    detail.set_hexpand(true);
    detail.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    top.append(&icon);
    top.append(&name);
    top.append(&detail);
    inner.append(&top);

    let zh = state.lang() == "zh";
    if let Some((zh_text, en_text)) = onboarding::probe_description(&probe.id) {
        let expander = gtk::Expander::new(Some(&state.t_or(
            "onboarding.probe_what",
            "这是什么？",
            "What is this?",
        )));
        let description = widgets::wrap(if zh { zh_text } else { en_text });
        expander.set_child(Some(&description));
        inner.append(&expander);
    }

    if status != ProbeStatus::Found {
        let hint_text = match status {
            ProbeStatus::Optional => state.t_or(
                "onboarding.optional_hint",
                "不影响 Web 目标，可以继续。",
                "Does not affect Web targets; you can continue.",
            ),
            _ => state.t_or(
                "onboarding.missing_hint",
                "可以稍后安装，不影响继续。",
                "You can install it later; setup can continue.",
            ),
        };
        inner.append(&widgets::dim(&hint_text));
        let actions = widgets::hbox(8);
        if let Some(note) = probe.note.as_deref().filter(|note| !note.trim().is_empty()) {
            inner.append(&common::wrap_word(note.trim()));
            if let Some(command) = onboarding::extract_install_command(note) {
                actions.append(&common::copy_button(
                    ctx,
                    command,
                    "onboarding.copy_command",
                    "复制安装命令",
                    "Copy install command",
                ));
            }
            if let Some(url) = crate::toolbox::extract_url(note) {
                let open_btn = gtk::Button::with_label(&state.t_or(
                    "onboarding.open_website",
                    "打开官网",
                    "Open website",
                ));
                let ctx_open = ctx.clone();
                open_btn.connect_clicked(move |_| common::open_uri(&ctx_open, &url));
                actions.append(&open_btn);
            }
        }
        let recheck =
            gtk::Button::with_label(&state.t_or("common.recheck", "重新检测", "Re-check"));
        let ctx_recheck = ctx.clone();
        recheck.connect_clicked(move |_| reload_doctor(&ctx_recheck));
        actions.append(&recheck);
        inner.append(&actions);
    }

    card.append(&inner);
    card.upcast()
}
