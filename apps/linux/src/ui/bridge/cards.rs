//! 桥接页结果卡片：计划 / 产物清单 / AAR / OHOS / wasm 与失败诊断（技术详情折叠）。

use std::path::{Path, PathBuf};

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::bridge::{BridgeFailure, BridgeGenerated, BridgePlan};
use crate::ui::{Ctx, diagnostics, widgets};

pub(super) fn card_box() -> gtk::Box {
    let card = widgets::vbox(6);
    card.add_css_class("card");
    card.set_margin_top(4);
    card.set_margin_bottom(4);
    card.set_margin_start(4);
    card.set_margin_end(4);
    card
}

fn wrap_word(text: &str) -> gtk::Label {
    let label = widgets::wrap(text);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label
}

pub(super) fn kv(card: &gtk::Box, ctx: &Ctx, key: &str, zh: &str, en: &str, value: &str) {
    let value = value.trim();
    if value.is_empty() {
        return;
    }
    let value = diagnostics::scrub(ctx, value);
    card.append(&wrap_word(&format!("{}: {value}", ctx.t_or(key, zh, en))));
}

fn copy_button(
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

fn value_row(card: &gtk::Box, ctx: &Ctx, key: &str, zh: &str, en: &str, value: &str) {
    let value = value.trim();
    if value.is_empty() {
        return;
    }
    let row = widgets::hbox(6);
    let label = wrap_word(&format!("{}: {value}", ctx.t_or(key, zh, en)));
    label.set_hexpand(true);
    row.append(&label);
    row.append(&copy_button(
        ctx,
        value.to_string(),
        "bridge.copy",
        "复制",
        "Copy",
    ));
    card.append(&row);
}

pub(super) fn path_row(card: &gtk::Box, ctx: &Ctx, key: &str, path: &str, is_dir: bool) {
    let path = path.trim();
    if path.is_empty() {
        return;
    }
    let row = widgets::hbox(6);
    let label = wrap_word(path);
    label.set_hexpand(true);
    row.append(&label);
    row.append(&copy_button(
        ctx,
        path.to_string(),
        "bridge.copy_path",
        "复制路径",
        "Copy path",
    ));
    let dir = if is_dir {
        PathBuf::from(path)
    } else {
        Path::new(path)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    };
    let btn = gtk::Button::with_label(&ctx.t_or(key, "打开所在文件夹", "Open folder"));
    let ctx_open = ctx.clone();
    btn.connect_clicked(move |_| widgets::open_directory(&ctx_open, &dir));
    row.append(&btn);
    card.append(&row);
}

pub(super) fn join_path(dir: &str, file: &str) -> String {
    if file.starts_with('/') || dir.trim().is_empty() {
        file.to_string()
    } else {
        format!(
            "{}/{}",
            dir.trim_end_matches('/'),
            file.trim_start_matches('/')
        )
    }
}

pub(super) fn append_warnings(ctx: &Ctx, box_: &gtk::Box, warnings: &[String]) {
    if warnings.is_empty() {
        return;
    }
    box_.append(&widgets::section(&ctx.t_or(
        "bridge.warnings",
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

fn stderr_tail(stderr: &str, max_chars: usize) -> String {
    let count = stderr.chars().count();
    if count <= max_chars {
        stderr.to_string()
    } else {
        stderr.chars().skip(count - max_chars).collect()
    }
}

pub(super) fn append_failure(
    ctx: &Ctx,
    box_: &gtk::Box,
    failure: &BridgeFailure,
    stderr: &str,
    warnings: &[String],
) {
    let card = card_box();
    let info = failure.code.as_deref().and_then(|code| ctx.describe(code));
    let title = info
        .as_ref()
        .map(|info| info.title.clone())
        .unwrap_or_else(|| ctx.t_or("bridge.failed_title", "桥接失败", "Bridge failed"));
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

pub(super) fn missing_event(ctx: &Ctx, box_: &gtk::Box, event: &str) {
    box_.append(&widgets::dim(&ctx.t_or(
        "bridge.missing_event",
        &format!("命令成功结束但未返回 {event} 事件；请检查 CLI 版本。"),
        &format!("Command succeeded but returned no {event} event; check the CLI version."),
    )));
}

pub(super) fn plan_card(ctx: &Ctx, box_: &gtk::Box, plan: &BridgePlan) {
    let card = card_box();
    card.append(&widgets::title(&ctx.t_or(
        "bridge.plan_title",
        "桥接计划（dry-run）",
        "Bridge plan (dry-run)",
    )));
    kv(
        &card,
        ctx,
        "bridge.schema",
        "schema",
        "Schema",
        &plan.schema,
    );
    value_row(
        &card,
        ctx,
        "bridge.interface",
        "接口摘要（interface）",
        "Interface digest",
        &plan.interface,
    );
    kv(
        &card,
        ctx,
        "bridge.langs",
        "语言",
        "Languages",
        &plan.langs.join(", "),
    );
    if !plan.udl.is_empty() {
        card.append(&widgets::section("UDL"));
        for udl in &plan.udl {
            path_row(&card, ctx, "bridge.open_folder", udl, false);
        }
    }
    card.append(&widgets::dim(&ctx.t_or(
        "bridge.plan_note",
        "--dry-run 只打印计划，不写任何文件。",
        "--dry-run prints the plan only and writes no files.",
    )));
    box_.append(&card);
}

pub(super) fn generated_card(ctx: &Ctx, box_: &gtk::Box, generated: &BridgeGenerated) {
    let card = card_box();
    card.append(&widgets::title(&ctx.t_or(
        "bridge.generated_title",
        "绑定生成结果",
        "Generated bindings",
    )));
    kv(
        &card,
        ctx,
        "bridge.schema",
        "schema",
        "Schema",
        &generated.schema,
    );
    if generated.outputs.is_empty() {
        card.append(&widgets::dim(&ctx.t_or(
            "bridge.no_outputs",
            "outputs 为空。",
            "outputs is empty.",
        )));
    }
    for output in &generated.outputs {
        let header = if output.dir.trim().is_empty() {
            output.lang.clone()
        } else {
            format!("{} · {}", output.lang, output.dir)
        };
        card.append(&widgets::section(&header));
        if output.dir.trim().is_empty() && output.files.is_empty() {
            continue;
        }
        if !output.files.is_empty() {
            path_row(&card, ctx, "bridge.open_folder", &output.dir, true);
            for file in &output.files {
                path_row(
                    &card,
                    ctx,
                    "bridge.open_folder",
                    &join_path(&output.dir, file),
                    false,
                );
            }
        } else {
            path_row(&card, ctx, "bridge.open_folder", &output.dir, true);
        }
    }
    box_.append(&card);
}
