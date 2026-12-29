//! OTA 结果卡片：清单生成、清单校验（如实验签徽标）、版本行与回滚结果。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::publish::format_bytes;
use crate::release::{OtaVersion, UpdateCheckReport, UpdateManifestReport};
use crate::ui::{Ctx, widgets};

use super::cards::{
    append_failure, append_local_card, append_vault_card, append_warnings, card_box, kv, path_row,
    render_status_text, wrap_word,
};
use super::{OtaOp, OtaShared, UpdateOp, UpdateOutput, VersionOutput};

const E_UPDATE_0002: &str = "polypack::E_UPDATE_0002";

pub(crate) fn render_manifest(shared: &OtaShared) {
    let ctx = &shared.ctx;
    let page = &shared.page;
    let active =
        shared.running.borrow().active && shared.running.borrow().op == Some(OtaOp::Manifest);
    let output = shared.manifest_output.borrow();
    let status = render_status_text(ctx, active, UpdateOp::Manifest, output.as_ref());
    page.manifest_status.set_text(&status);
    widgets::clear_box(&page.manifest_output);
    if active {
        page.manifest_output.append(&widgets::dim(&ctx.t_or(
            "release.ota_running_manifest",
            "正在运行 update manifest…",
            "Running update manifest…",
        )));
        return;
    }
    let Some(view) = output.as_ref() else {
        return;
    };
    let lang = ctx.state.borrow().lang().to_string();
    render_view(ctx, &page.manifest_output, view, &lang);
}

pub(crate) fn render_check(shared: &OtaShared) {
    let ctx = &shared.ctx;
    let page = &shared.page;
    let active = shared.running.borrow().active && shared.running.borrow().op == Some(OtaOp::Check);
    let output = shared.check_output.borrow();
    let status = render_status_text(ctx, active, UpdateOp::Check, output.as_ref());
    page.check_status.set_text(&status);
    widgets::clear_box(&page.check_output);
    if active {
        page.check_output.append(&widgets::dim(&ctx.t_or(
            "release.ota_running_check",
            "正在运行 update check…",
            "Running update check…",
        )));
        return;
    }
    let Some(view) = output.as_ref() else {
        return;
    };
    let lang = ctx.state.borrow().lang().to_string();
    render_view(ctx, &page.check_output, view, &lang);
}

fn render_view(ctx: &Ctx, box_: &gtk::Box, view: &UpdateOutput, lang: &str) {
    match view {
        UpdateOutput::Vault(err) => append_vault_card(ctx, box_, err, E_UPDATE_0002, lang),
        UpdateOutput::Local(err) => append_local_card(ctx, box_, err, lang),
        UpdateOutput::Run {
            op: run_op,
            finished,
        } => {
            if finished.cancelled {
                box_.append(&widgets::dim(&ctx.t_or(
                    "release.cancelled",
                    "已取消。",
                    "Cancelled.",
                )));
                return;
            }
            if finished.success {
                match run_op {
                    UpdateOp::Manifest => {
                        if let Some(report) = &finished.events.manifest {
                            append_manifest_card(ctx, box_, report, lang);
                        } else {
                            box_.append(&widgets::dim(&ctx.t_or(
                                "release.no_manifest_event",
                                "CLI 未返回 update_manifest 事件。",
                                "The CLI returned no update_manifest event.",
                            )));
                        }
                    }
                    UpdateOp::Check => {
                        if let Some(report) = &finished.events.check {
                            append_check_card(ctx, box_, report, lang);
                        } else {
                            box_.append(&widgets::dim(&ctx.t_or(
                                "release.no_check_event",
                                "CLI 未返回 update_check 事件。",
                                "The CLI returned no update_check event.",
                            )));
                        }
                    }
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
                        "更新清单操作失败",
                        "Update manifest operation failed",
                    );
                }
            }
        }
    }
}

fn append_manifest_card(ctx: &Ctx, box_: &gtk::Box, report: &UpdateManifestReport, lang: &str) {
    let card = card_box();
    card.append(&widgets::title(&ctx.t_or(
        "release.ota_manifest_done",
        "OTA 清单已生成",
        "OTA manifest generated",
    )));
    kv(
        &card,
        ctx,
        "publish.channel",
        "渠道",
        "Channel",
        &report.channel,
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
        "release.ota_platform",
        "平台",
        "Platform",
        &report.platform,
    );
    path_row(
        ctx,
        &card,
        "release.ota_latest_manifest",
        "latest.json",
        "latest.json",
        &report.manifest,
        lang,
    );
    path_row(
        ctx,
        &card,
        "release.ota_latest_signature",
        "latest.json.sig",
        "latest.json.sig",
        &report.signature,
        lang,
    );
    path_row(
        ctx,
        &card,
        "release.ota_versioned_manifest",
        "版本清单",
        "Versioned manifest",
        &report.versioned,
        lang,
    );
    path_row(
        ctx,
        &card,
        "release.ota_versioned_signature",
        "版本签名",
        "Versioned signature",
        &report.versioned_signature,
        lang,
    );
    card.append(&widgets::dim(&ctx.t_or(
        "release.ota_upload_note",
        "生成的是 OTA 更新清单，不会上传到任何服务器；请按你的分发方式托管 latest.json 与对应 .sig。",
        "This generates OTA update manifests only and uploads nothing; host latest.json and its .sig with your own distribution.",
    )));
    box_.append(&card);
}

fn append_check_card(ctx: &Ctx, box_: &gtk::Box, report: &UpdateCheckReport, _lang: &str) {
    let card = card_box();
    card.append(&widgets::title(&ctx.t_or(
        "release.ota_check_done",
        "OTA 清单校验结果",
        "OTA manifest check result",
    )));
    kv(
        &card,
        ctx,
        "release.ota_manifest_path",
        "清单",
        "Manifest",
        &report.manifest,
    );
    kv(
        &card,
        ctx,
        "publish.version",
        "版本",
        "Version",
        &report.version,
    );
    let badge = if report.signature_verified {
        ctx.t_or(
            "release.signature_verified",
            "签名已验证（signature_verified=true）",
            "Signature verified (signature_verified=true)",
        )
    } else {
        ctx.t_or(
            "release.signature_not_verified",
            "未验证签名（signature_verified=false）：未提供有效签名/信任根，或仅读取了清单；退出码 0 不代表已验签。",
            "Signature not verified (signature_verified=false): no valid signature/trust root was checked, or the manifest was only read; exit code 0 does not mean verified.",
        )
    };
    let badge_label = wrap_word(&badge);
    if report.signature_verified {
        badge_label.add_css_class("success");
    } else {
        badge_label.add_css_class("warning");
    }
    card.append(&badge_label);
    box_.append(&card);
}

pub(crate) fn render_versions_output(shared: &OtaShared) {
    let ctx = &shared.ctx;
    let page = &shared.page;
    let running = shared.running.borrow();
    let rolling_back = running.active && running.op == Some(OtaOp::Rollback);
    drop(running);
    let output = shared.versions_output.borrow();
    widgets::clear_box(&page.versions_output);
    if rolling_back {
        page.versions_output.append(&widgets::dim(&ctx.t_or(
            "release.rolling_back",
            "正在复制版本清单与签名到 latest.json…",
            "Copying version manifest and signature to latest.json…",
        )));
        return;
    }
    let Some(view) = output.as_ref() else {
        return;
    };
    let lang = ctx.state.borrow().lang().to_string();
    match view {
        VersionOutput::Local(err) => append_local_card(ctx, &page.versions_output, err, &lang),
        VersionOutput::RollbackFailed(err) => {
            let card = card_box();
            card.append(&widgets::title(&ctx.t_or(
                "release.rollback_failed_title",
                "回滚失败",
                "Rollback failed",
            )));
            let message = crate::ui::diagnostics::scrub(ctx, &err.message(&lang));
            card.append(&widgets::error_label(&message));
            card.append(&widgets::dim(&ctx.t_or(
                "release.rollback_failed_note",
                "latest.json 未被修改（仅在清单与 .sig 均可读时原子替换）。",
                "latest.json was left untouched (replaced atomically only when both manifest and .sig are readable).",
            )));
            page.versions_output.append(&card);
        }
        VersionOutput::RolledBack(result) => {
            let card = card_box();
            card.append(&widgets::title(&ctx.t_or(
                "release.rollback_done",
                "已回滚为 latest.json",
                "Rolled back to latest.json",
            )));
            kv(
                &card,
                ctx,
                "release.rollback_bytes",
                "复制清单字节",
                "Manifest bytes copied",
                &format_bytes(result.bytes),
            );
            path_row(
                ctx,
                &card,
                "release.rollback_source",
                "来源清单",
                "Source manifest",
                &result.source_manifest.display().to_string(),
                &lang,
            );
            path_row(
                ctx,
                &card,
                "release.rollback_source_sig",
                "来源签名",
                "Source signature",
                &result.source_signature.display().to_string(),
                &lang,
            );
            path_row(
                ctx,
                &card,
                "release.rollback_latest",
                "latest.json",
                "latest.json",
                &result.latest_manifest.display().to_string(),
                &lang,
            );
            path_row(
                ctx,
                &card,
                "release.rollback_latest_sig",
                "latest.json.sig",
                "latest.json.sig",
                &result.latest_signature.display().to_string(),
                &lang,
            );
            card.append(&wrap_word(&ctx.t_or(
                "release.rollback_note",
                "签名随清单字节复用（未重新签名）。客户端需允许降级或改用回滚渠道；请手动上传 latest.json 与 latest.json.sig；下次发布请提升 patch 版本。",
                "The signature bytes are reused as-is (nothing is re-signed). Clients must allow downgrades or switch channels; upload latest.json and latest.json.sig manually; bump the patch version on the next release.",
            )));
            page.versions_output.append(&card);
        }
    }
}

pub(crate) fn version_row(ctx: &Ctx, version: &OtaVersion, _lang: &str) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    let inner = widgets::vbox(3);
    inner.set_margin_top(8);
    inner.set_margin_bottom(8);
    inner.set_margin_start(12);
    inner.set_margin_end(12);
    let suffix = if version.is_latest {
        ctx.t_or(
            "release.current_latest",
            " · 当前 latest",
            " · current latest",
        )
    } else {
        String::new()
    };
    let top = widgets::label(&format!("{}{suffix}", version.version));
    top.set_xalign(0.0);
    top.add_css_class("heading");
    let when = crate::history::format_timestamp(version.modified_unix.saturating_mul(1000));
    let sig = if version.has_signature {
        ctx.t_or("release.sig_present", ".sig 存在", ".sig present")
    } else {
        ctx.t_or("release.sig_missing", ".sig 缺失", ".sig missing")
    };
    let sub = widgets::dim(&format!("{} · {when} · {sig}", format_bytes(version.bytes)));
    sub.set_xalign(0.0);
    inner.append(&top);
    inner.append(&sub);
    row.set_child(Some(&inner));
    row
}
