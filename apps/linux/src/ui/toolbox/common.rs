//! 工具箱面板共用小控件：卡片、键值行、复制、链接与失败详情。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::toolbox::CliFailure;
use crate::ui::{Ctx, diagnostics, widgets};

pub fn card_box() -> gtk::Box {
    let card = widgets::vbox(6);
    card.add_css_class("card");
    card.set_margin_top(4);
    card.set_margin_bottom(4);
    card.set_margin_start(4);
    card.set_margin_end(4);
    card
}

pub fn wrap_word(text: &str) -> gtk::Label {
    let label = widgets::wrap(text);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label
}

pub fn copy_button(
    ctx: &Ctx,
    text: String,
    key: &'static str,
    zh: &'static str,
    en: &'static str,
) -> gtk::Button {
    let btn = gtk::Button::with_label(&ctx.t_or(key, zh, en));
    let parent = ctx.window.clone();
    btn.connect_clicked(move |_| parent.clipboard().set_text(&text));
    btn
}

pub fn value_row(card: &gtk::Box, ctx: &Ctx, key: &str, zh: &str, en: &str, value: &str) {
    let value = value.trim();
    if value.is_empty() {
        return;
    }
    let value = diagnostics::scrub(ctx, value);
    let row = widgets::hbox(6);
    let label = wrap_word(&format!("{}: {value}", ctx.t_or(key, zh, en)));
    label.set_hexpand(true);
    row.append(&label);
    row.append(&copy_button(
        ctx,
        value.to_string(),
        "common.copy",
        "复制",
        "Copy",
    ));
    card.append(&row);
}

pub fn open_uri(ctx: &Ctx, url: &str) {
    let launcher = gtk::UriLauncher::new(url);
    launcher.launch(
        Some(&ctx.window),
        None::<&adw::gio::Cancellable>,
        |result| {
            let _ = result;
        },
    );
}

/// 后台任务异常中断的失败信息。
pub fn job_failed(ctx: &Ctx) -> CliFailure {
    CliFailure {
        message: ctx.t_or(
            "job.failed",
            "后台任务异常中断",
            "Background task failed unexpectedly",
        ),
        ..Default::default()
    }
}

/// 本地校验 / 启动失败。
pub fn local_failure(message: String) -> CliFailure {
    CliFailure {
        message,
        ..Default::default()
    }
}

fn stderr_tail(stderr: &str, max_chars: usize) -> String {
    let count = stderr.chars().count();
    if count <= max_chars {
        stderr.to_string()
    } else {
        stderr.chars().skip(count - max_chars).collect()
    }
}

/// 渲染失败卡片：本地化标题 / 错误码 / 建议动作 + 折叠技术详情（消息、提示、stderr）。
/// 传入 `title_override` 时优先使用该标题并省略通用建议动作（用于复用码的上下文本地化）。
pub fn append_failure(
    ctx: &Ctx,
    box_: &gtk::Box,
    zh_title: &str,
    en_title: &str,
    failure: &CliFailure,
    title_override: Option<String>,
) {
    let card = card_box();
    let info = failure.code.as_deref().and_then(|code| ctx.describe(code));
    let has_override = title_override.is_some();
    let title = title_override
        .or_else(|| info.as_ref().map(|info| info.title.clone()))
        .unwrap_or_else(|| ctx.t_or("toolbox.failed", zh_title, en_title));
    card.append(&widgets::title(&title));
    if let Some(code) = &failure.code {
        let row = widgets::hbox(6);
        let label = widgets::wrap(&format!("{}: {code}", ctx.tr("error.code")));
        label.set_hexpand(true);
        row.append(&label);
        row.append(&copy_button(
            ctx,
            code.clone(),
            "error.copy_code",
            "复制错误码",
            "Copy code",
        ));
        card.append(&row);
    }
    if !has_override && let Some(info) = &info {
        let action = widgets::action_text(ctx, &info.action);
        if !action.is_empty() && action != info.action {
            card.append(&widgets::wrap(&format!(
                "{}: {action}",
                ctx.t_or("error.suggested_action", "建议动作", "Suggested action")
            )));
        }
    }
    let scrubbed_stderr = diagnostics::scrub(ctx, &failure.stderr);
    let tail = stderr_tail(&scrubbed_stderr, 4000);
    let (message, hint, tail) =
        diagnostics::scrub_parts(ctx, &failure.message, failure.hint.as_deref(), &tail);
    let has_details = !message.trim().is_empty()
        || hint.as_deref().is_some_and(|hint| !hint.trim().is_empty())
        || !tail.trim().is_empty();
    if has_details {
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

/// 不可恢复错误的简单卡片（无错误码 / stderr）。
pub fn append_notice(ctx: &Ctx, box_: &gtk::Box, title: &str, body: &str) {
    let card = card_box();
    if !title.trim().is_empty() {
        card.append(&widgets::title(&diagnostics::scrub(ctx, title)));
    }
    if !body.trim().is_empty() {
        card.append(&wrap_word(&diagnostics::scrub(ctx, body)));
    }
    box_.append(&card);
}
