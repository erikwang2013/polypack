//! 发布回执历史：跨运行倒序列表、回执详情与脱敏原始响应时间线、打开回执文件。

use std::cell::RefCell;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;
use serde_json::Value;

use crate::publish::{ReceiptRecord, read_receipts};
use crate::ui::{Ctx, widgets};

pub(crate) fn build(ctx: &Ctx) -> gtk::Widget {
    let section_box = widgets::vbox(8);
    let header = widgets::hbox(8);
    let heading =
        widgets::heading(&ctx.t_or("publish.receipt_history", "回执历史", "Receipt history"));
    heading.set_hexpand(true);
    let refresh_btn = gtk::Button::with_label(&ctx.tr("common.refresh"));
    header.append(&heading);
    header.append(&refresh_btn);
    section_box.append(&header);

    let errors_label = widgets::error_label("");
    errors_label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    errors_label.set_visible(false);
    section_box.append(&errors_label);
    let empty_label = widgets::dim(&ctx.t_or(
        "publish.history_empty",
        "暂无发布回执。",
        "No publish receipts yet.",
    ));
    section_box.append(&empty_label);
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("boxed-list");
    section_box.append(&list);

    let records: Rc<RefCell<Vec<ReceiptRecord>>> = Rc::new(RefCell::new(Vec::new()));
    {
        let ctx_refresh = ctx.clone();
        let list_refresh = list.clone();
        let errors_refresh = errors_label.clone();
        let empty_refresh = empty_label.clone();
        let records_refresh = records.clone();
        refresh_btn.connect_clicked(move |_| {
            populate(
                &ctx_refresh,
                &list_refresh,
                &errors_refresh,
                &empty_refresh,
                &records_refresh,
            );
        });
    }
    {
        let ctx_open = ctx.clone();
        let records_open = records.clone();
        list.connect_row_activated(move |_, row| {
            let record = records_open.borrow().get(row.index() as usize).cloned();
            if let Some(record) = record {
                open_detail(&ctx_open, &record);
            }
        });
    }
    {
        let ctx_refresh = ctx.clone();
        let list_refresh = list.clone();
        let errors_refresh = errors_label.clone();
        let empty_refresh = empty_label.clone();
        let records_refresh = records.clone();
        ctx.register(move |_| {
            populate(
                &ctx_refresh,
                &list_refresh,
                &errors_refresh,
                &empty_refresh,
                &records_refresh,
            );
        });
    }
    section_box.upcast()
}

fn populate(
    ctx: &Ctx,
    list: &gtk::ListBox,
    errors: &gtk::Label,
    empty: &gtk::Label,
    records: &Rc<RefCell<Vec<ReceiptRecord>>>,
) {
    let root = ctx
        .state
        .borrow()
        .project
        .as_ref()
        .map(|project| project.root.clone());
    let Some(root) = root else {
        widgets::clear_list(list);
        records.borrow_mut().clear();
        errors.set_visible(false);
        empty.set_visible(true);
        return;
    };
    let history = read_receipts(&root);
    *records.borrow_mut() = history.records.clone();
    widgets::clear_list(list);
    let mut err_text = String::new();
    for err in &history.errors {
        if !err_text.is_empty() {
            err_text.push('\n');
        }
        err_text.push_str(err);
    }
    errors.set_text(&crate::ui::diagnostics::scrub(ctx, &err_text));
    errors.set_visible(!err_text.is_empty());
    empty.set_visible(history.records.is_empty());
    let lang = ctx.state.borrow().lang().to_string();
    for record in &history.records {
        list.append(&row(&lang, record));
    }
}

fn row(lang: &str, record: &ReceiptRecord) -> gtk::ListBoxRow {
    let receipt = &record.receipt;
    let state = super::output::state_text(lang, &receipt.state);
    let row = gtk::ListBoxRow::new();
    row.set_activatable(true);
    let inner = widgets::vbox(3);
    inner.set_margin_top(8);
    inner.set_margin_bottom(8);
    inner.set_margin_start(12);
    inner.set_margin_end(12);
    let top = widgets::label(&format!(
        "{} · {} {} · {}",
        receipt.channel, receipt.appid, receipt.version, state
    ));
    top.set_xalign(0.0);
    top.add_css_class("heading");
    let when = crate::history::format_timestamp(receipt.last_unix.saturating_mul(1000));
    let digest: String = receipt.digest.chars().take(12).collect();
    let sub = widgets::dim(&format!("{when} · runs {} · {digest}", receipt.runs));
    sub.set_xalign(0.0);
    inner.append(&top);
    inner.append(&sub);
    row.set_child(Some(&inner));
    row
}

fn detail_line(content: &gtk::Box, ctx: &Ctx, key: &str, zh: &str, en: &str, value: &str) {
    let row = widgets::hbox(8);
    let k = widgets::dim(&ctx.t_or(key, zh, en));
    k.set_valign(gtk::Align::Start);
    let text = if value.trim().is_empty() {
        "—"
    } else {
        value
    };
    let v = widgets::wrap(text);
    v.set_hexpand(true);
    v.set_selectable(true);
    row.append(&k);
    row.append(&v);
    content.append(&row);
}

fn raw_view(text: &str) -> gtk::ScrolledWindow {
    let view = widgets::text_view(true);
    widgets::set_buffer_text(&view, text);
    widgets::scrolled_text(&view, 120)
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

fn open_detail(ctx: &Ctx, record: &ReceiptRecord) {
    let receipt = &record.receipt;
    let lang = ctx.state.borrow().lang().to_string();
    let content = widgets::vbox(8);
    content.set_margin_top(18);
    content.set_margin_bottom(18);
    content.set_margin_start(18);
    content.set_margin_end(18);
    let heading = format!("{} {} {}", receipt.channel, receipt.appid, receipt.version);
    content.append(&widgets::title(&heading));
    let state = format!(
        "{} (raw={})",
        super::output::state_text(&lang, &receipt.state),
        receipt.state
    );
    content.append(&widgets::section(&ctx.t_or(
        "publish.receipt_detail",
        "回执详情",
        "Receipt details",
    )));
    detail_line(&content, ctx, "", "状态", "State", &state);
    detail_line(
        &content,
        ctx,
        "publish.submission",
        "提交号",
        "Submission",
        receipt.submission_id.as_deref().unwrap_or(""),
    );
    detail_line(
        &content,
        ctx,
        "",
        "回执文件",
        "Receipt file",
        &record.path.display().to_string(),
    );
    let path = record.path.clone();
    let parent = ctx.window.clone();
    let open_btn = gtk::Button::with_label(&ctx.t_or(
        "publish.open_receipt_file",
        "打开回执文件",
        "Open receipt file",
    ));
    open_btn.set_halign(gtk::Align::Start);
    open_btn.set_sensitive(path.is_file());
    open_btn.connect_clicked(move |_| widgets::open_file(&parent, &path));
    content.append(&open_btn);
    detail_line(&content, ctx, "", "runs", "runs", &receipt.runs.to_string());
    detail_line(
        &content,
        ctx,
        "publish.package_digest",
        "代码包摘要",
        "Package digest",
        &receipt.digest,
    );
    detail_line(
        &content,
        ctx,
        "publish.materials_digest",
        "材料摘要",
        "Materials digest",
        receipt.materials_digest.as_deref().unwrap_or(""),
    );
    let ts = |value: Option<u64>| {
        value
            .map(|seconds| crate::history::format_timestamp(seconds.saturating_mul(1000)))
            .unwrap_or_default()
    };
    detail_line(
        &content,
        ctx,
        "",
        "首次 / 最近",
        "First / last",
        &format!(
            "{} · {}",
            crate::history::format_timestamp(receipt.first_unix.saturating_mul(1000)),
            crate::history::format_timestamp(receipt.last_unix.saturating_mul(1000))
        ),
    );
    if receipt.submitted_unix.is_some() || receipt.decided_unix.is_some() {
        detail_line(
            &content,
            ctx,
            "",
            "提交 / 决定",
            "Submitted / decided",
            &format!(
                "{} · {}",
                ts(receipt.submitted_unix),
                ts(receipt.decided_unix)
            ),
        );
    }
    if let Some(upload) = &receipt.upload {
        content.append(&widgets::section(&ctx.t_or(
            "publish.raw_responses",
            "脱敏原始响应",
            "Redacted raw responses",
        )));
        content.append(&widgets::dim("upload"));
        content.append(&raw_view(&pretty(upload)));
    }
    if let Some(submit) = &receipt.submit {
        content.append(&widgets::dim("submit"));
        content.append(&raw_view(&pretty(submit)));
    }
    content.append(&widgets::section(&ctx.t_or(
        "publish.receipt_timeline",
        "轮询时间线",
        "Poll timeline",
    )));
    if receipt.polls.is_empty() {
        content.append(&widgets::dim(&ctx.t_or(
            "publish.timeline_empty",
            "暂无轮询记录。",
            "No poll entries.",
        )));
    }
    for poll in &receipt.polls {
        let when = crate::history::format_timestamp(poll.at_unix.saturating_mul(1000));
        let reason = poll.reason.as_deref().unwrap_or("");
        let line = if reason.is_empty() {
            format!("{when} · {}", poll.state)
        } else {
            format!("{when} · {} · {reason}", poll.state)
        };
        content.append(&widgets::label(&line));
        if !poll.raw.is_null() {
            content.append(&raw_view(&pretty(&poll.raw)));
        }
    }
    content.append(&widgets::dim(&ctx.t_or(
        "publish.raw_redacted_note",
        "原始响应中的敏感键已在 CLI 与界面侧双重脱敏，仅展示占位符。",
        "Sensitive keys in raw responses are redacted by both the CLI and the GUI; only placeholders are shown.",
    )));

    let close_row = widgets::hbox(8);
    close_row.set_halign(gtk::Align::End);
    let close_btn = gtk::Button::with_label(&ctx.tr("common.close"));
    close_row.append(&close_btn);
    content.append(&close_row);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_min_content_height(360);
    scroll.set_max_content_height(560);
    scroll.set_propagate_natural_height(true);
    scroll.set_child(Some(&content));
    let dialog = adw::Dialog::builder()
        .title(&heading)
        .content_width(640)
        .child(&scroll)
        .build();
    let weak = dialog.downgrade();
    close_btn.connect_clicked(move |_| {
        if let Some(dialog) = weak.upgrade() {
            dialog.close();
        }
    });
    dialog.present(Some(&ctx.window));
}
