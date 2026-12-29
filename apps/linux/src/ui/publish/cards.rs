//! 商店提审诊断卡片：凭据 / 本地校验 / 材料校验 / CLI 失败（含折叠技术详情）。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::publish::{CredentialError, MetadataCheckReport, PublishFailure};
use crate::ui::{diagnostics, widgets};

use super::{LocalError, Shared};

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

pub(crate) fn kv(
    shared: &Shared,
    card: &gtk::Box,
    key: &'static str,
    zh: &'static str,
    en: &'static str,
    value: &str,
) {
    let value = value.trim();
    if value.is_empty() {
        return;
    }
    let label = shared.ctx.t_or(key, zh, en);
    let value = diagnostics::scrub(&shared.ctx, value);
    card.append(&wrap_word(&format!("{label}: {value}")));
}

/// 提交状态 raw 值 → 当前语言标签。
pub(crate) fn state_text(lang: &str, raw: &str) -> String {
    let zh = lang == "zh";
    match raw {
        "uploaded" => {
            if zh {
                "已上传"
            } else {
                "Uploaded"
            }
        }
        "submitted" => {
            if zh {
                "已提交"
            } else {
                "Submitted"
            }
        }
        "in_review" => {
            if zh {
                "审核中"
            } else {
                "In review"
            }
        }
        "approved" => {
            if zh {
                "审核通过"
            } else {
                "Approved"
            }
        }
        "rejected" => {
            if zh {
                "已拒绝"
            } else {
                "Rejected"
            }
        }
        "withdrawn" => {
            if zh {
                "已撤回"
            } else {
                "Withdrawn"
            }
        }
        "delayed" => {
            if zh {
                "延迟"
            } else {
                "Delayed"
            }
        }
        "released" => {
            if zh {
                "已发布"
            } else {
                "Released"
            }
        }
        "unknown" => {
            if zh {
                "未知"
            } else {
                "Unknown"
            }
        }
        other => other,
    }
    .to_string()
}

pub(crate) fn resumed_text(lang: &str, raw: &str) -> String {
    if raw == "新执行" {
        if lang == "zh" {
            "新执行".to_string()
        } else {
            "New run".to_string()
        }
    } else if raw.is_empty() {
        String::new()
    } else {
        format!("{} ({raw})", state_text(lang, raw))
    }
}

pub(crate) fn state_display(lang: &str, raw: &str) -> String {
    let text = state_text(lang, raw);
    if !raw.is_empty() && text != raw {
        format!("{text} ({raw})")
    } else {
        text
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

fn signing_button(ctx: &crate::ui::Ctx) -> gtk::Button {
    let btn = gtk::Button::with_label(&ctx.tr("error.open_signing"));
    let ctx_nav = ctx.clone();
    btn.connect_clicked(move |_| ctx_nav.navigate("signing"));
    btn
}

pub(crate) fn append_credential_card(
    shared: &Shared,
    box_: &gtk::Box,
    err: &CredentialError,
    lang: &str,
) {
    let ctx = &shared.ctx;
    let card = card_box();
    let info = ctx.describe(err.code());
    let title = info
        .as_ref()
        .map(|info| info.title.clone())
        .unwrap_or_else(|| {
            ctx.t_or(
                "publish.credential_missing_title",
                "发布凭据缺失或无法解码",
                "Publish credential missing or undecodable",
            )
        });
    card.append(&widgets::title(&title));
    card.append(&widgets::wrap(&format!(
        "{}: {}",
        ctx.tr("error.code"),
        err.code()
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

pub(crate) fn append_local_error_card(
    shared: &Shared,
    box_: &gtk::Box,
    err: &LocalError,
    lang: &str,
) {
    let ctx = &shared.ctx;
    let card = card_box();
    let info = ctx.describe(err.code);
    let title = info
        .as_ref()
        .map(|info| info.title.clone())
        .unwrap_or_else(|| ctx.t_or("publish.failed_title", "提审失败", "Publish failed"));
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

pub(crate) fn append_check_card(shared: &Shared, box_: &gtk::Box, report: &MetadataCheckReport) {
    let ctx = &shared.ctx;
    let card = card_box();
    let title = if report.ok {
        ctx.t_or(
            "publish.metadata_check_ok",
            "材料校验通过",
            "Materials check passed",
        )
    } else {
        ctx.t_or(
            "publish.metadata_check_fail",
            "材料校验未通过",
            "Materials check failed",
        )
    };
    card.append(&widgets::title(&title));
    kv(
        shared,
        &card,
        "publish.platform",
        "平台",
        "Platform",
        &report.platform,
    );
    kv(
        shared,
        &card,
        "publish.channel",
        "渠道",
        "Channel",
        &report.channel,
    );
    kv(
        shared,
        &card,
        "publish.metadata_dir",
        "商店材料目录",
        "Store metadata directory",
        &report.metadata_dir,
    );
    kv(
        shared,
        &card,
        "publish.locales",
        "locale 文件",
        "Locale files",
        &report.locales.join(", "),
    );
    if report.violations.is_empty() {
        if report.ok {
            card.append(&widgets::dim(&ctx.t_or(
                "publish.metadata_check_clean",
                "没有违规项。",
                "No violations.",
            )));
        }
    } else {
        card.append(&wrap_word(&format!(
            "{}: {}",
            ctx.t_or("publish.violations", "违规项", "Violations"),
            report.violations.len()
        )));
        for violation in &report.violations {
            let line = format!(
                "[{}] {}: {} ({})",
                violation.locale,
                violation.field,
                diagnostics::scrub(ctx, &violation.message),
                violation.code
            );
            let label = wrap_word(&line);
            label.add_css_class("error");
            card.append(&label);
        }
    }
    if !report.note.trim().is_empty() {
        card.append(&wrap_word(&diagnostics::scrub(ctx, &report.note)));
    }
    box_.append(&card);
}

pub(crate) fn append_failure_card(
    shared: &Shared,
    box_: &gtk::Box,
    failure: &PublishFailure,
    stderr: &str,
) {
    let ctx = &shared.ctx;
    let card = card_box();
    let info = failure.code.as_deref().and_then(|code| ctx.describe(code));
    let title = info
        .as_ref()
        .map(|info| info.title.clone())
        .unwrap_or_else(|| ctx.t_or("publish.failed_title", "提审失败", "Publish failed"));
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
