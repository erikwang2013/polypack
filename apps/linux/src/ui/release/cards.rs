//! 仓库发布结果卡片：预演/已发布/已跳过、产物表、告警、本地化失败（技术详情折叠）。

use std::path::Path;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::release::{CommandFailure, E_PLAN_0002, VaultEnvError};
use crate::ui::{Ctx, diagnostics, widgets};

use super::{LocalError, ReleaseOutput, ReleaseShared, UpdateOp, UpdateOutput};

pub(crate) fn card_box() -> gtk::Box {
    let card = widgets::vbox(6);
    card.add_css_class("card");
    card.set_margin_top(4);
    card.set_margin_bottom(4);
    card.set_margin_start(4);
    card.set_margin_end(4);
    card
}

pub(crate) fn render_status_text(
    ctx: &Ctx,
    active: bool,
    _op: UpdateOp,
    output: Option<&UpdateOutput>,
) -> String {
    if active {
        return ctx.t_or("release.running", "正在运行…", "Running…");
    }
    match output {
        Some(UpdateOutput::Run { finished, .. }) if finished.cancelled => ctx.tr("state.cancelled"),
        Some(UpdateOutput::Run { finished, .. }) if finished.success => ctx.tr("state.succeeded"),
        Some(_) => ctx.tr("state.failed"),
        None => ctx.tr("state.idle"),
    }
}

pub(crate) fn wrap_word(text: &str) -> gtk::Label {
    let label = widgets::wrap(text);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label
}

pub(crate) fn kv(card: &gtk::Box, ctx: &Ctx, key: &str, zh: &str, en: &str, value: &str) {
    let value = value.trim();
    if value.is_empty() {
        return;
    }
    let label = ctx.t_or(key, zh, en);
    let value = diagnostics::scrub(ctx, value);
    card.append(&wrap_word(&format!("{label}: {value}")));
}

pub(crate) fn btext(ctx: &Ctx, value: bool) -> String {
    if value {
        ctx.t_or("common.yes", "是", "yes")
    } else {
        ctx.t_or("common.no", "否", "no")
    }
}

pub(crate) fn stderr_tail(stderr: &str, max_chars: usize) -> String {
    let count = stderr.chars().count();
    if count <= max_chars {
        stderr.to_string()
    } else {
        stderr.chars().skip(count - max_chars).collect()
    }
}

pub(crate) fn append_warnings(ctx: &Ctx, box_: &gtk::Box, warnings: &[String]) {
    if warnings.is_empty() {
        return;
    }
    box_.append(&widgets::section(&ctx.t_or(
        "release.warnings",
        "发布告警",
        "Release warnings",
    )));
    for warning in warnings {
        box_.append(&wrap_word(&format!(
            "- {}",
            diagnostics::scrub(ctx, warning)
        )));
    }
}

fn signing_button(ctx: &Ctx) -> gtk::Button {
    let btn = gtk::Button::with_label(&ctx.tr("error.open_signing"));
    btn.set_halign(gtk::Align::Start);
    let ctx_nav = ctx.clone();
    btn.connect_clicked(move |_| ctx_nav.navigate("signing"));
    btn
}

pub(crate) fn append_vault_card(
    ctx: &Ctx,
    box_: &gtk::Box,
    err: &VaultEnvError,
    code: &str,
    lang: &str,
) {
    let card = card_box();
    let info = ctx.describe(code);
    let title = info
        .as_ref()
        .map(|info| info.title.clone())
        .unwrap_or_else(|| {
            ctx.t_or(
                "release.vault_unavailable",
                "无法读取 Vault token",
                "Cannot read Vault token",
            )
        });
    card.append(&widgets::title(&title));
    card.append(&widgets::wrap(&format!("{}: {code}", ctx.tr("error.code"))));
    if let Some(info) = &info {
        let action = widgets::action_text(ctx, &info.action);
        if !action.is_empty() && action != info.action {
            card.append(&widgets::wrap(&format!(
                "{}: {action}",
                ctx.t_or("error.suggested_action", "建议动作", "Suggested action")
            )));
        }
    }
    card.append(&wrap_word(&err.guidance(lang)));
    card.append(&signing_button(ctx));
    let expander = gtk::Expander::new(Some(&ctx.tr("error.technical_details")));
    expander.set_expanded(false);
    let details = widgets::vbox(6);
    details.append(&wrap_word(&diagnostics::scrub(ctx, &err.raw())));
    expander.set_child(Some(&details));
    card.append(&expander);
    box_.append(&card);
}

pub(crate) fn append_local_card(ctx: &Ctx, box_: &gtk::Box, err: &LocalError, lang: &str) {
    let card = card_box();
    let info = ctx.describe(err.code);
    let title = info
        .as_ref()
        .map(|info| info.title.clone())
        .unwrap_or_else(|| {
            ctx.t_or(
                "release.failed_title",
                "仓库发布失败",
                "Repository release failed",
            )
        });
    card.append(&widgets::title(&title));
    card.append(&widgets::wrap(&format!(
        "{}: {}",
        ctx.tr("error.code"),
        err.code
    )));
    if let Some(info) = &info {
        let action = widgets::action_text(ctx, &info.action);
        if !action.is_empty() && action != info.action {
            card.append(&widgets::wrap(&format!(
                "{}: {action}",
                ctx.t_or("error.suggested_action", "建议动作", "Suggested action")
            )));
        }
    }
    let (message, hint, _) = diagnostics::scrub_parts(ctx, err.message(lang), err.hint(lang), "");
    card.append(&widgets::error_label(&message));
    if let Some(hint) = hint
        && !hint.trim().is_empty()
    {
        card.append(&wrap_word(&format!("{}: {hint}", ctx.tr("error.hint"))));
    }
    box_.append(&card);
}

pub(crate) fn append_failure(
    ctx: &Ctx,
    box_: &gtk::Box,
    failure: &CommandFailure,
    stderr: &str,
    fallback_zh: &str,
    fallback_en: &str,
) {
    let card = card_box();
    let info = failure.code.as_deref().and_then(|code| ctx.describe(code));
    let title = info
        .as_ref()
        .map(|info| info.title.clone())
        .unwrap_or_else(|| ctx.t_or("release.failed_title", fallback_zh, fallback_en));
    card.append(&widgets::title(&title));
    if let Some(code) = &failure.code {
        card.append(&widgets::wrap(&format!("{}: {code}", ctx.tr("error.code"))));
    }
    if let Some(info) = &info {
        let action = widgets::action_text(ctx, &info.action);
        if !action.is_empty() && action != info.action {
            card.append(&widgets::wrap(&format!(
                "{}: {action}",
                ctx.t_or("error.suggested_action", "建议动作", "Suggested action")
            )));
        }
    }
    if let Some(stage) = &failure.stage
        && !stage.trim().is_empty()
    {
        card.append(&wrap_word(&format!(
            "{}: {stage}",
            ctx.t_or("release.stage", "阶段", "Stage")
        )));
    }
    let scrubbed_stderr = diagnostics::scrub(ctx, stderr);
    let tail = stderr_tail(&scrubbed_stderr, 4000);
    let (message, hint, tail) =
        diagnostics::scrub_parts(ctx, &failure.message, failure.hint.as_deref(), &tail);
    let has_raw = !message.trim().is_empty()
        || hint.as_deref().is_some_and(|hint| !hint.trim().is_empty())
        || !tail.trim().is_empty();
    if has_raw {
        let expander = gtk::Expander::new(Some(&ctx.tr("error.technical_details")));
        expander.set_expanded(false);
        let details = widgets::vbox(6);
        if !message.trim().is_empty() {
            details.append(&wrap_word(&message));
        }
        if let Some(hint) = &hint
            && !hint.trim().is_empty()
        {
            details.append(&wrap_word(&format!("{}: {hint}", ctx.tr("error.hint"))));
        }
        if !tail.trim().is_empty() {
            let view = widgets::text_view(true);
            widgets::set_buffer_text(&view, tail.trim());
            let scroller = widgets::scrolled_text(&view, 60);
            scroller.set_max_content_height(160);
            details.append(&scroller);
        }
        expander.set_child(Some(&details));
        card.append(&expander);
    }
    box_.append(&card);
}

pub(crate) fn path_row(
    ctx: &Ctx,
    card: &gtk::Box,
    key: &str,
    zh: &str,
    en: &str,
    value: &str,
    lang: &str,
) {
    let value = value.trim();
    if value.is_empty() {
        return;
    }
    let row = widgets::hbox(8);
    let label = wrap_word(&format!("{}: {value}", ctx.t_or(key, zh, en)));
    label.set_hexpand(true);
    row.append(&label);
    let path = Path::new(value);
    if path.is_file() {
        let open_btn = gtk::Button::with_label(if lang == "en" { "Open" } else { "打开" });
        let path_open = path.to_path_buf();
        let parent = ctx.window.clone();
        open_btn.connect_clicked(move |_| widgets::open_file(&parent, &path_open));
        row.append(&open_btn);
    }
    card.append(&row);
}

pub(crate) fn render(shared: &ReleaseShared) {
    let ctx = &shared.ctx;
    let page = &shared.page;
    let running = shared.running.borrow().active;
    let cancelling = shared.running.borrow().cancelling;
    let output = shared.output.borrow();
    let status = if running {
        if cancelling {
            ctx.t_or("release.cancelling", "正在取消…", "Cancelling…")
        } else {
            ctx.t_or("release.running", "正在运行…", "Running…")
        }
    } else if let Some(view) = output.as_ref() {
        match view {
            ReleaseOutput::Run(finished) if finished.cancelled => ctx.tr("state.cancelled"),
            ReleaseOutput::Run(finished) if finished.success => ctx.tr("state.succeeded"),
            _ => ctx.tr("state.failed"),
        }
    } else {
        ctx.tr("state.idle")
    };
    page.status_label.set_text(&status);
    widgets::clear_box(&page.output_box);
    if running {
        page.output_box.append(&widgets::dim(&ctx.t_or(
            "release.running_note",
            "正在运行发布 sidecar（可取消）…",
            "Release sidecar running (cancellable)…",
        )));
        return;
    }
    let Some(view) = output.as_ref() else {
        return;
    };
    let lang = ctx.state.borrow().lang().to_string();
    match view {
        ReleaseOutput::Vault(err) => {
            append_vault_card(ctx, &page.output_box, err, E_PLAN_0002, &lang)
        }
        ReleaseOutput::Local(err) => append_local_card(ctx, &page.output_box, err, &lang),
        ReleaseOutput::Run(finished) => {
            super::report::render_run(ctx, &page.output_box, finished, &lang)
        }
    }
}
