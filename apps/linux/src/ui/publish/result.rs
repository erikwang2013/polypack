//! 商店提审成功结果卡片：预演、提交汇总、published 兜底与告警列表。

use std::path::PathBuf;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::ui::{diagnostics, widgets};

use super::cards::{card_box, kv, resumed_text, state_display, wrap_word};
use super::{RunKind, Shared};

pub(crate) fn append_warnings(shared: &Shared, box_: &gtk::Box, warnings: &[String]) {
    if warnings.is_empty() {
        return;
    }
    box_.append(&widgets::section(&shared.ctx.t_or(
        "publish.metadata_warnings",
        "材料告警",
        "Material warnings",
    )));
    for warning in warnings {
        box_.append(&wrap_word(&format!(
            "- {}",
            diagnostics::scrub(&shared.ctx, warning)
        )));
    }
}

pub(crate) fn append_dry_run_card(
    shared: &Shared,
    box_: &gtk::Box,
    report: &crate::publish::DryRunReport,
) {
    let ctx = &shared.ctx;
    let card = card_box();
    card.append(&widgets::title(&ctx.t_or(
        "publish.dry_run_done",
        "预演完成（未提交）",
        "Dry-run complete (nothing submitted)",
    )));
    kv(
        shared,
        &card,
        "publish.state",
        "状态",
        "State",
        &ctx.tr("state.dry_run"),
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
        "publish.target",
        "目标",
        "Target",
        &report.target,
    );
    kv(
        shared,
        &card,
        "publish.appid",
        "应用 ID",
        "App ID",
        &report.appid,
    );
    kv(
        shared,
        &card,
        "publish.version",
        "版本",
        "Version",
        &report.version,
    );
    let bytes = report
        .package_bytes
        .map(crate::publish::format_bytes)
        .unwrap_or_default();
    let package = if bytes.is_empty() {
        format!("{} ({})", report.package, report.package_carrier)
    } else {
        format!("{} ({}, {bytes})", report.package, report.package_carrier)
    };
    kv(
        shared,
        &card,
        "publish.package",
        "代码包",
        "Package",
        &package,
    );
    kv(
        shared,
        &card,
        "publish.package_digest",
        "代码包摘要",
        "Package digest",
        &report.package_digest,
    );
    kv(
        shared,
        &card,
        "publish.receipt_key",
        "回执键",
        "Receipt key",
        &report.receipt_key,
    );
    let credential = format!(
        "{} ({})",
        report.credential_reference, report.credential_provider
    );
    kv(
        shared,
        &card,
        "publish.credential_ref",
        "凭据引用",
        "Credential reference",
        &credential,
    );
    kv(
        shared,
        &card,
        "publish.credential_fields",
        "凭据字段（仅字段名）",
        "Credential fields (names only)",
        &report.credential_fields.join(", "),
    );
    kv(
        shared,
        &card,
        "publish.api_base",
        "API 端点",
        "API endpoint",
        &report.api_base.clone().unwrap_or_default(),
    );
    let materials = if report.materials {
        match &report.materials_locale {
            Some(locale) => format!(
                "{} ({locale})",
                ctx.t_or("publish.use_materials", "已启用", "Enabled")
            ),
            None => ctx.t_or("publish.use_materials", "已启用", "Enabled"),
        }
    } else {
        ctx.t_or("publish.no_materials", "未使用", "None")
    };
    kv(
        shared,
        &card,
        "publish.materials",
        "提审材料",
        "Submission materials",
        &materials,
    );
    kv(
        shared,
        &card,
        "publish.materials_digest",
        "材料摘要",
        "Materials digest",
        &report.materials_digest.clone().unwrap_or_default(),
    );
    let note = if report.note.trim().is_empty() {
        ctx.tr("publish.dry_run_note")
    } else {
        diagnostics::scrub(ctx, &report.note)
    };
    card.append(&wrap_word(&note));
    box_.append(&card);
}

pub(crate) fn append_summary_card(
    shared: &Shared,
    box_: &gtk::Box,
    summary: &crate::publish::PublishSummary,
    published_submission: &str,
    lang: &str,
) {
    let ctx = &shared.ctx;
    let card = card_box();
    card.append(&widgets::title(&ctx.t_or(
        "publish.submit_done",
        "提审完成",
        "Submission complete",
    )));
    kv(
        shared,
        &card,
        "publish.state",
        "状态",
        "State",
        &state_display(lang, &summary.state),
    );
    let submission = if summary.submission.trim().is_empty() {
        published_submission
    } else {
        summary.submission.as_str()
    };
    kv(
        shared,
        &card,
        "publish.submission",
        "提交号",
        "Submission",
        submission,
    );
    kv(
        shared,
        &card,
        "publish.channel",
        "渠道",
        "Channel",
        &summary.channel,
    );
    kv(
        shared,
        &card,
        "publish.appid",
        "应用 ID",
        "App ID",
        &summary.appid,
    );
    kv(
        shared,
        &card,
        "publish.version",
        "版本",
        "Version",
        &summary.version,
    );
    kv(
        shared,
        &card,
        "publish.package_digest",
        "代码包摘要",
        "Package digest",
        &summary.digest,
    );
    kv(
        shared,
        &card,
        "publish.materials_digest",
        "材料摘要",
        "Materials digest",
        &summary.materials_digest.clone().unwrap_or_default(),
    );
    let resumed = resumed_text(lang, &summary.resumed_from);
    let run_info = if resumed.is_empty() {
        format!("runs {}", summary.runs)
    } else {
        format!("{resumed} · runs {}", summary.runs)
    };
    kv(
        shared,
        &card,
        "publish.resumed_from",
        "续跑起点",
        "Resumed from",
        &run_info,
    );
    kv(
        shared,
        &card,
        "publish.receipt",
        "回执路径",
        "Receipt path",
        &summary.receipt,
    );
    if !summary.receipt.trim().is_empty() {
        let path = PathBuf::from(summary.receipt.trim());
        let exists = path.is_file();
        let label = if exists {
            ctx.t_or("publish.open_receipt", "打开回执", "Open receipt")
        } else {
            ctx.t_or(
                "publish.receipt_missing",
                "回执文件尚未写入",
                "Receipt file not written",
            )
        };
        let btn = gtk::Button::with_label(&label);
        btn.set_sensitive(exists);
        btn.set_halign(gtk::Align::Start);
        let parent = ctx.window.clone();
        btn.connect_clicked(move |_| widgets::open_file(&parent, &path));
        card.append(&btn);
    }
    if !summary.note.trim().is_empty() {
        card.append(&wrap_word(&diagnostics::scrub(ctx, &summary.note)));
    }
    box_.append(&card);
}

pub(crate) fn append_published_card(
    shared: &Shared,
    box_: &gtk::Box,
    channel: &str,
    submission: &str,
) {
    let ctx = &shared.ctx;
    let card = card_box();
    card.append(&widgets::title(&ctx.t_or(
        "publish.submit_done",
        "提审完成",
        "Submission complete",
    )));
    kv(shared, &card, "publish.channel", "渠道", "Channel", channel);
    kv(
        shared,
        &card,
        "publish.submission",
        "提交号",
        "Submission",
        submission,
    );
    box_.append(&card);
}

pub(crate) fn append_success_fallback(shared: &Shared, box_: &gtk::Box, kind: RunKind) {
    let ctx = &shared.ctx;
    let card = card_box();
    let text = match kind {
        RunKind::DryRun => ctx.tr("state.dry_run"),
        RunKind::Submit => ctx.t_or("publish.submit_done", "提审完成", "Submission complete"),
        RunKind::CheckMetadata => ctx.t_or(
            "publish.metadata_check_ok",
            "材料校验通过",
            "Materials check passed",
        ),
    };
    card.append(&widgets::title(&text));
    box_.append(&card);
}
