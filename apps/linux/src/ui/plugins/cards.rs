//! 插件页共用卡片：失败诊断（本地化标题 + 技术详情折叠）、告警与复制按钮。

use std::path::Path;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::plugins::{InstalledPlugin, PluginFailure, PluginFinished};
use crate::ui::{Ctx, diagnostics, widgets};

use super::PluginsShared;
use super::install_run::open_enable;
use super::project::{publisher_text, show_dir};

pub(crate) fn card_box() -> gtk::Box {
    let card = widgets::vbox(6);
    card.add_css_class("card");
    card.set_margin_top(4);
    card.set_margin_bottom(4);
    card.set_margin_start(4);
    card.set_margin_end(4);
    card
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
    let value = diagnostics::scrub(ctx, value);
    card.append(&wrap_word(&format!("{}: {value}", ctx.t_or(key, zh, en))));
}

pub(crate) fn stderr_tail(stderr: &str, max_chars: usize) -> String {
    let count = stderr.chars().count();
    if count <= max_chars {
        stderr.to_string()
    } else {
        stderr.chars().skip(count - max_chars).collect()
    }
}

pub(crate) fn copy_button(
    ctx: &Ctx,
    text: String,
    key: &'static str,
    zh: &'static str,
    en: &'static str,
) -> gtk::Button {
    let btn = gtk::Button::with_label(&ctx.t_or(key, zh, en));
    let parent = ctx.window.clone();
    btn.connect_clicked(move |_| {
        parent.clipboard().set_text(&text);
    });
    btn
}

pub(crate) fn append_warnings(ctx: &Ctx, box_: &gtk::Box, warnings: &[String]) {
    if warnings.is_empty() {
        return;
    }
    box_.append(&widgets::section(&ctx.t_or(
        "plugins.warnings",
        "告警",
        "Warnings",
    )));
    for warning in warnings {
        box_.append(&wrap_word(&format!(
            "- {}",
            diagnostics::scrub(ctx, warning)
        )));
    }
}

pub(crate) fn append_failure_card(
    ctx: &Ctx,
    box_: &gtk::Box,
    failure: &PluginFailure,
    stderr: &str,
    warnings: &[String],
    fallback_zh: &str,
    fallback_en: &str,
) {
    let card = card_box();
    let info = failure.code.as_deref().and_then(|code| ctx.describe(code));
    let title = info
        .as_ref()
        .map(|info| info.title.clone())
        .unwrap_or_else(|| ctx.t_or("plugins.failed_title", fallback_zh, fallback_en));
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
    if let Some(info) = &info {
        let action = widgets::action_text(ctx, &info.action);
        if !action.is_empty() && action != info.action {
            card.append(&widgets::wrap(&format!(
                "{}: {action}",
                ctx.t_or("error.suggested_action", "建议动作", "Suggested action")
            )));
        }
    }
    let scrubbed_stderr = diagnostics::scrub(ctx, stderr);
    let tail = stderr_tail(&scrubbed_stderr, 4000);
    let (message, hint, tail) =
        diagnostics::scrub_parts(ctx, &failure.message, failure.hint.as_deref(), &tail);
    let has_details = !message.trim().is_empty()
        || hint.as_deref().is_some_and(|hint| !hint.trim().is_empty())
        || !warnings.is_empty()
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
        append_warnings(ctx, &details, warnings);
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

/// 渲染一次运行的终态：取消 → 灰字；失败 → 诊断卡；成功带告警 → 告警列表。
pub(crate) fn append_finished(
    ctx: &Ctx,
    box_: &gtk::Box,
    finished: &PluginFinished,
    fallback_zh: &str,
    fallback_en: &str,
) {
    if finished.cancelled {
        box_.append(&widgets::dim(&ctx.t_or(
            "plugins.cancelled",
            "已取消。",
            "Cancelled.",
        )));
        return;
    }
    match &finished.failure {
        Some(failure) => append_failure_card(
            ctx,
            box_,
            failure,
            &finished.stderr,
            &finished.events.warnings,
            fallback_zh,
            fallback_en,
        ),
        None => append_warnings(ctx, box_, &finished.events.warnings),
    }
}

pub(crate) fn installed_card(
    shared: &Rc<PluginsShared>,
    lang: &str,
    plugin: &InstalledPlugin,
    root: Option<&Path>,
    busy: bool,
) -> gtk::Box {
    let ctx = &shared.ctx;
    let zh = lang != "en";
    let card = card_box();
    let mut title = format!("{} {}", plugin.id, plugin.version);
    if !plugin.name.is_empty() {
        title.push_str(&format!(" · {}", plugin.name));
    }
    card.append(&widgets::title(&title));
    if !plugin.summary.is_empty() {
        card.append(&widgets::dim(&plugin.summary));
    }
    if let Some(text) = publisher_text(plugin) {
        kv(
            &card,
            ctx,
            "plugins.field_publisher",
            "发布者",
            "Publisher",
            &text,
        );
    }
    kv(
        &card,
        ctx,
        "plugins.field_sri",
        "摘要",
        "Digest",
        &plugin.sri,
    );
    if !plugin.status.is_empty() {
        kv(
            &card,
            ctx,
            "plugins.field_status",
            "状态",
            "Status",
            &plugin.status,
        );
    }
    let dir = show_dir(root, plugin.install_dir());
    kv(
        &card,
        ctx,
        "plugins.field_install_dir",
        "安装目录",
        "Install dir",
        &dir,
    );
    if !plugin.artifact_present {
        card.append(&widgets::error_label(if zh {
            "安装目录缺少 plugin.wasm，无法启用到项目。"
        } else {
            "plugin.wasm is missing from the install dir; cannot enable in project."
        }));
    }
    let buttons = widgets::hbox(8);
    let enable =
        gtk::Button::with_label(&ctx.t_or("plugins.enable", "启用到项目", "Enable in project"));
    enable.add_css_class("suggested-action");
    enable.set_sensitive(plugin.artifact_present && !busy);
    let open =
        gtk::Button::with_label(&ctx.t_or("plugins.open_dir", "打开安装目录", "Open install dir"));
    buttons.append(&enable);
    buttons.append(&open);
    {
        let shared = shared.clone();
        let plugin = plugin.clone();
        enable.connect_clicked(move |_| open_enable(&shared, &plugin));
    }
    {
        let ctx = ctx.clone();
        let dir = plugin.install_dir().to_path_buf();
        open.connect_clicked(move |_| widgets::open_directory(&ctx, &dir));
    }
    card.append(&buttons);
    card
}
