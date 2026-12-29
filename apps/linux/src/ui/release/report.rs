//! 仓库发布运行结果渲染：预演/已发布/已跳过卡片与产物行。

use std::path::Path;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::publish::format_bytes;
use crate::release::{
    ReleaseArtifact, ReleaseKind, ReleaseReport, load_release_receipt, repo_kind_display,
};
use crate::ui::{Ctx, widgets};

use super::cards::{append_failure, append_warnings, btext, card_box, kv, path_row, wrap_word};

pub(super) fn render_run(
    ctx: &Ctx,
    box_: &gtk::Box,
    finished: &crate::release::ReleaseFinished,
    lang: &str,
) {
    if finished.cancelled {
        box_.append(&widgets::dim(&ctx.t_or(
            "release.cancelled",
            "已取消发布。",
            "Release cancelled.",
        )));
        return;
    }
    if finished.success {
        if finished.events.reports.is_empty() {
            box_.append(&widgets::dim(&ctx.t_or(
                "release.no_reports",
                "CLI 未返回发布结果事件。",
                "The CLI returned no release result events.",
            )));
        }
        for report in &finished.events.reports {
            append_report(ctx, box_, report, lang);
        }
        append_warnings(ctx, box_, &finished.warnings);
    } else {
        append_warnings(ctx, box_, &finished.warnings);
        if let Some(failure) = &finished.failure {
            append_failure(
                ctx,
                box_,
                failure,
                &finished.stderr,
                "仓库发布失败",
                "Repository release failed",
            );
        }
    }
}

fn kind_title(ctx: &Ctx, kind: ReleaseKind) -> String {
    match kind {
        ReleaseKind::DryRun => ctx.t_or(
            "release.dry_run_title",
            "预演结果（未写入仓库）",
            "Preview result (nothing written)",
        ),
        ReleaseKind::Published => ctx.t_or("release.published", "已发布", "Published"),
        ReleaseKind::Skipped => {
            ctx.t_or("release.skipped", "已跳过（未变更）", "Skipped (unchanged)")
        }
    }
}

fn append_report(ctx: &Ctx, box_: &gtk::Box, report: &ReleaseReport, lang: &str) {
    let card = card_box();
    card.append(&widgets::title(&kind_title(ctx, report.kind)));
    kv(
        &card,
        ctx,
        "release.target",
        "目标",
        "Target",
        &report.target,
    );
    kv(
        &card,
        ctx,
        "publish.version",
        "版本",
        "Version",
        &report.version,
    );
    kv(
        &card,
        ctx,
        "release.repo",
        "仓库",
        "Repository",
        &report.repo,
    );
    kv(
        &card,
        ctx,
        "release.repo_kind",
        "仓库格式",
        "Repo format",
        &repo_kind_display(&report.repo_kind),
    );
    kv(
        &card,
        ctx,
        "release.manifest_digest",
        "清单摘要",
        "Manifest digest",
        &report.manifest_digest,
    );
    match report.kind {
        ReleaseKind::DryRun => {
            kv(
                &card,
                ctx,
                "release.credential_given",
                "已提供凭据引用",
                "Credential reference given",
                &btext(ctx, report.credential_given),
            );
            kv(
                &card,
                ctx,
                "release.cache_hit",
                "缓存命中",
                "Cache hit",
                &btext(ctx, report.cache_hit),
            );
        }
        ReleaseKind::Published => {
            kv(
                &card,
                ctx,
                "release.runs",
                "累计发布次数",
                "Runs",
                &report.runs.to_string(),
            );
            kv(
                &card,
                ctx,
                "release.cache_hit",
                "缓存命中",
                "Cache hit",
                &btext(ctx, report.cache_hit),
            );
        }
        ReleaseKind::Skipped => {
            kv(
                &card,
                ctx,
                "release.runs",
                "累计发布次数",
                "Runs",
                &report.runs.to_string(),
            );
            kv(
                &card,
                ctx,
                "release.cache_hit",
                "缓存命中",
                "Cache hit",
                &btext(ctx, report.cache_hit),
            );
            kv(
                &card,
                ctx,
                "release.key_source",
                "判定来源",
                "Key source",
                &report.key_source,
            );
            kv(
                &card,
                ctx,
                "release.cache_key",
                "缓存键",
                "Cache key",
                &report.cache_key,
            );
            kv(
                &card,
                ctx,
                "release.reason",
                "原因",
                "Reason",
                &report.reason,
            );
        }
    }
    if !report.receipt.trim().is_empty() {
        path_row(
            ctx,
            &card,
            "release.receipt",
            "回执文件",
            "Receipt file",
            &report.receipt,
            lang,
        );
    }
    let mut artifacts: &[ReleaseArtifact] = &report.artifacts;
    let loaded;
    if artifacts.is_empty() && !report.receipt.trim().is_empty() {
        loaded = load_release_receipt(Path::new(report.receipt.trim()))
            .map(|receipt| receipt.artifacts)
            .unwrap_or_default();
        artifacts = &loaded;
    }
    if artifacts.is_empty() {
        if report.artifact_count > 0 {
            card.append(&widgets::dim(&format!(
                "{}: {}",
                ctx.t_or("release.artifacts", "产物", "Artifacts"),
                report.artifact_count
            )));
        }
    } else {
        card.append(&widgets::section(&format!(
            "{} ({})",
            ctx.t_or("release.artifacts", "产物", "Artifacts"),
            artifacts.len()
        )));
        for artifact in artifacts {
            append_artifact(ctx, &card, artifact);
        }
    }
    kv(&card, ctx, "release.note", "说明", "Note", &report.note);
    box_.append(&card);
}

fn append_artifact(ctx: &Ctx, card: &gtk::Box, artifact: &ReleaseArtifact) {
    let row = widgets::hbox(8);
    let info = widgets::vbox(2);
    info.set_hexpand(true);
    let name = wrap_word(&artifact.name);
    name.add_css_class("heading");
    info.append(&name);
    let meta = if artifact.digest.is_empty() {
        format_bytes(artifact.bytes)
    } else {
        format!("{} · {}", format_bytes(artifact.bytes), artifact.digest)
    };
    let meta_label = wrap_word(&meta);
    meta_label.add_css_class("dim-label");
    info.append(&meta_label);
    row.append(&info);
    if !artifact.digest.is_empty() {
        let copy_btn =
            gtk::Button::with_label(&ctx.t_or("release.copy_digest", "复制摘要", "Copy digest"));
        copy_btn.set_valign(gtk::Align::Center);
        let digest = artifact.digest.clone();
        let parent = ctx.window.clone();
        copy_btn.connect_clicked(move |_| {
            parent.clipboard().set_text(&digest);
        });
        row.append(&copy_btn);
    }
    card.append(&row);
}
