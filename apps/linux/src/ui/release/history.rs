//! 发布回执历史：读取 `.polypack/release/<target>/*.json`，倒序列表、详情弹窗与打开回执文件。

use std::cell::RefCell;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::publish::format_bytes;
use crate::release::{
    ReleaseReceiptRecord, read_release_receipts, release_receipt_root, repo_kind_display,
};
use crate::ui::{Ctx, widgets};

pub(crate) fn build(ctx: &Ctx) -> gtk::Widget {
    let section_box = widgets::vbox(8);
    let header = widgets::hbox(8);
    let heading = widgets::heading("");
    ctx.bind_text_or(
        &heading,
        "release.receipt_history",
        "发布回执历史",
        "Release receipt history",
    );
    heading.set_hexpand(true);
    let refresh_btn = gtk::Button::with_label("");
    ctx.bind_text(&refresh_btn, "common.refresh");
    header.append(&heading);
    header.append(&refresh_btn);
    section_box.append(&header);

    let path_hint = widgets::dim("");
    section_box.append(&path_hint);
    {
        let ctx_hint = ctx.clone();
        let hint = path_hint.clone();
        ctx.register(move |state| {
            let text = match state.project.as_ref() {
                Some(project) => format!(
                    "{}: {}",
                    ctx_hint.t_or("release.receipt_dir", "回执目录", "Receipt directory"),
                    release_receipt_root(&project.root).display()
                ),
                None => String::new(),
            };
            hint.set_text(&text);
        });
    }
    let errors_label = widgets::error_label("");
    errors_label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    errors_label.set_visible(false);
    section_box.append(&errors_label);
    let empty_label = widgets::dim("");
    ctx.bind_text_or(
        &empty_label,
        "release.history_empty",
        "暂无发布回执。",
        "No release receipts yet.",
    );
    section_box.append(&empty_label);
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("boxed-list");
    section_box.append(&list);

    let records: Rc<RefCell<Vec<ReleaseReceiptRecord>>> = Rc::new(RefCell::new(Vec::new()));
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
    records: &Rc<RefCell<Vec<ReleaseReceiptRecord>>>,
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
    let history = read_release_receipts(&root);
    *records.borrow_mut() = history.records.clone();
    widgets::clear_list(list);
    errors.set_text(&crate::ui::diagnostics::scrub(
        ctx,
        &history.errors.join("\n"),
    ));
    errors.set_visible(!history.errors.is_empty());
    empty.set_visible(history.records.is_empty());
    let lang = ctx.state.borrow().lang().to_string();
    for record in &history.records {
        list.append(&row(&lang, record));
    }
}

fn row(lang: &str, record: &ReleaseReceiptRecord) -> gtk::ListBoxRow {
    let receipt = &record.receipt;
    let row = gtk::ListBoxRow::new();
    row.set_activatable(true);
    let inner = widgets::vbox(3);
    inner.set_margin_top(8);
    inner.set_margin_bottom(8);
    inner.set_margin_start(12);
    inner.set_margin_end(12);
    let kind = repo_kind_display(&receipt.repo_kind);
    let top = widgets::label(&format!(
        "{} · {} · {}",
        receipt.target, receipt.version, kind
    ));
    top.set_xalign(0.0);
    top.add_css_class("heading");
    let when = crate::history::format_timestamp(receipt.last_unix.saturating_mul(1000));
    let digest: String = receipt.manifest_digest.chars().take(12).collect();
    let runs = if lang == "en" { "runs" } else { "运行" };
    let sub = widgets::dim(&format!("{when} · {runs} {} · {digest}", receipt.runs));
    sub.set_xalign(0.0);
    inner.append(&top);
    inner.append(&sub);
    row.set_child(Some(&inner));
    row
}

fn detail_line(content: &gtk::Box, ctx: &Ctx, key: &str, zh: &str, en: &str, value: &str) {
    let text = value.trim();
    if text.is_empty() {
        return;
    }
    let row = widgets::hbox(8);
    let label = ctx.t_or(key, zh, en);
    let k = widgets::dim(&format!("{label}:"));
    k.set_valign(gtk::Align::Start);
    let v = super::cards::wrap_word(text);
    v.set_hexpand(true);
    row.append(&k);
    row.append(&v);
    content.append(&row);
}

fn open_detail(ctx: &Ctx, record: &ReleaseReceiptRecord) {
    let receipt = &record.receipt;
    let content = widgets::vbox(8);
    content.set_margin_top(18);
    content.set_margin_bottom(18);
    content.set_margin_start(18);
    content.set_margin_end(18);
    let heading = format!("{} {}", receipt.target, receipt.version);
    content.append(&widgets::title(&heading));
    content.append(&widgets::section(&ctx.t_or(
        "release.receipt_detail",
        "回执详情",
        "Receipt details",
    )));
    detail_line(
        &content,
        ctx,
        "release.target",
        "目标",
        "Target",
        &receipt.target,
    );
    detail_line(
        &content,
        ctx,
        "publish.version",
        "版本",
        "Version",
        &receipt.version,
    );
    detail_line(
        &content,
        ctx,
        "release.repo",
        "仓库",
        "Repository",
        &receipt.repo,
    );
    detail_line(
        &content,
        ctx,
        "release.repo_kind",
        "仓库格式",
        "Repo format",
        &repo_kind_display(&receipt.repo_kind),
    );
    detail_line(
        &content,
        ctx,
        "release.manifest_digest",
        "清单摘要",
        "Manifest digest",
        &receipt.manifest_digest,
    );
    if let Some(cache_key) = &receipt.cache_key {
        detail_line(
            &content,
            ctx,
            "release.cache_key",
            "缓存键",
            "Cache key",
            cache_key,
        );
    }
    if let Some(sbom) = &receipt.sbom_digest {
        detail_line(
            &content,
            ctx,
            "release.sbom_digest",
            "SBOM 摘要",
            "SBOM digest",
            sbom,
        );
    }
    let runs = receipt.runs.to_string();
    let first = crate::history::format_timestamp(receipt.first_unix.saturating_mul(1000));
    let last = crate::history::format_timestamp(receipt.last_unix.saturating_mul(1000));
    detail_line(&content, ctx, "release.runs", "累计发布次数", "Runs", &runs);
    detail_line(
        &content,
        ctx,
        "release.first_last",
        "首次 / 最近",
        "First / last",
        &format!("{first} · {last}"),
    );
    detail_line(
        &content,
        ctx,
        "release.receipt",
        "回执文件",
        "Receipt file",
        &record.path.display().to_string(),
    );
    let path = record.path.clone();
    let parent = ctx.window.clone();
    let open_btn = gtk::Button::with_label(&ctx.t_or(
        "release.open_receipt_file",
        "打开发布回执",
        "Open release receipt",
    ));
    open_btn.set_halign(gtk::Align::Start);
    open_btn.set_sensitive(path.is_file());
    open_btn.connect_clicked(move |_| widgets::open_file(&parent, &path));
    content.append(&open_btn);
    content.append(&widgets::section(&format!(
        "{} ({})",
        ctx.t_or("release.artifacts", "产物", "Artifacts"),
        receipt.artifacts.len()
    )));
    if receipt.artifacts.is_empty() {
        content.append(&widgets::dim(&ctx.t_or(
            "release.no_artifacts",
            "回执未记录产物。",
            "The receipt records no artifacts.",
        )));
    }
    for artifact in &receipt.artifacts {
        let digest = if artifact.digest.is_empty() {
            format_bytes(artifact.bytes)
        } else {
            format!("{} · {}", format_bytes(artifact.bytes), artifact.digest)
        };
        let line = format!("{} — {digest}", artifact.name);
        content.append(&wrap_selectable(&line));
    }
    content.append(&widgets::dim(&ctx.t_or(
        "release.receipt_no_secrets",
        "回执只记录非机密元数据，不包含任何凭据或密钥。",
        "Receipts contain non-secret metadata only and never include credentials or keys.",
    )));

    let close_row = widgets::hbox(8);
    close_row.set_halign(gtk::Align::End);
    let close_btn = gtk::Button::with_label("");
    ctx.bind_text(&close_btn, "common.close");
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

fn wrap_selectable(text: &str) -> gtk::Label {
    let label = widgets::wrap(text);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label
}
