//! 独立重签结果渲染：retry-plan 摘要、签名产物卡片（路径/大小/摘要/证据）与失败诊断。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::digest::resolve_artifact_path;
use crate::retry::RetryStatus;
use crate::toolbox::CliFailure;
use crate::ui::widgets;

use super::build::BuildShared;

impl BuildShared {
    pub(crate) fn render_resign_result(&self) {
        let ctx = &self.ctx;
        let ui = self.resign_ui.borrow().clone();
        widgets::clear_box(&self.resign.result_box);
        self.resign.run_btn.set_sensitive(!ui.active);
        self.resign
            .cancel_btn
            .set_sensitive(ui.active && !ui.cancelling);
        let status_text = if ui.active {
            if ui.cancelling {
                ctx.tr("state.cancelled")
            } else {
                ctx.t_or("build.resign_running", "正在重签…", "Re-signing…")
            }
        } else {
            String::new()
        };
        self.resign.status.set_text(&status_text);
        let Some(outcome) = &ui.outcome else {
            return;
        };
        if let Some(plan) = &ui.state.plan {
            let mut parts: Vec<String> = Vec::new();
            if let Some(tool) = &plan.tool {
                parts.push(format!(
                    "{}: {tool}",
                    ctx.t_or("build.resign_tool", "工具", "Tool")
                ));
            }
            if let Some(input) = &plan.input {
                parts.push(format!(
                    "{}: {input}",
                    ctx.t_or("build.resign_input", "未签名 APK", "Unsigned APK")
                ));
            }
            if let Some(output) = &plan.output {
                parts.push(format!(
                    "{}: {output}",
                    ctx.t_or("build.resign_output", "签名后输出", "Signed output")
                ));
            }
            if let Some(key_alias) = &plan.key_alias {
                parts.push(format!(
                    "{}: {key_alias}",
                    ctx.t_or("build.resign_key", "密钥别名", "Key alias")
                ));
            }
            if let Some(credential) = &plan.credential {
                parts.push(format!(
                    "{}: {credential}",
                    ctx.t_or("build.resign_credential", "凭据", "Credential")
                ));
            }
            if !parts.is_empty() {
                self.resign
                    .result_box
                    .append(&widgets::dim(&parts.join(" · ")));
            }
        }
        match &outcome.status {
            RetryStatus::Done => {
                if let Some(signed) = &ui.state.signed {
                    self.append_resign_signed(signed);
                }
            }
            RetryStatus::Failed => {
                let failure = outcome.failure.clone().unwrap_or_default();
                let cli = CliFailure {
                    code: failure.code.clone(),
                    message: failure.message.clone(),
                    hint: failure.hint.clone(),
                    stderr: outcome.stderr_tail.clone(),
                    exit_code: None,
                };
                let title_override = if failure.code.is_some() {
                    None
                } else {
                    Some(ctx.t_or("build.resign_failed", "重签失败", "Re-sign failed"))
                };
                crate::ui::toolbox::common::append_failure(
                    ctx,
                    &self.resign.result_box,
                    "重签失败",
                    "Re-sign failed",
                    &cli,
                    title_override,
                );
            }
            RetryStatus::Cancelled => {
                self.resign.result_box.append(&widgets::dim(&ctx.t_or(
                    "build.cancelled_hint",
                    "已取消构建。",
                    "Build cancelled.",
                )));
            }
        }
        for warning in &ui.state.warnings {
            let warning = crate::ui::diagnostics::scrub(ctx, warning);
            self.resign.result_box.append(&widgets::wrap(&format!(
                "{}: {warning}",
                ctx.tr("state.warning")
            )));
        }
    }

    fn append_resign_signed(&self, signed: &crate::retry::RetrySigned) {
        let ctx = &self.ctx;
        let root = self
            .ctx
            .state
            .borrow()
            .project
            .as_ref()
            .map(|project| project.root.clone());
        let card = widgets::vbox(4);
        card.add_css_class("card");
        let inner = widgets::vbox(6);
        inner.set_margin_top(10);
        inner.set_margin_bottom(10);
        inner.set_margin_start(12);
        inner.set_margin_end(12);
        let ok = ctx.t_or("build.resign_done", "重签完成", "Re-sign complete");
        inner.append(&widgets::title(&format!(
            "{} · {} · {}",
            ok,
            signed.target,
            widgets::format_bytes(signed.bytes)
        )));
        let full = root
            .as_deref()
            .map(|root| resolve_artifact_path(root, &signed.artifact))
            .unwrap_or_else(|| std::path::PathBuf::from(&signed.artifact));
        let path_label = widgets::dim(&full.display().to_string());
        path_label.set_selectable(true);
        inner.append(&path_label);
        let digest_row = widgets::hbox(6);
        let digest_label = widgets::wrap(&format!(
            "{}: {}",
            ctx.t_or("build.artifact_digest", "摘要", "Digest"),
            signed.digest
        ));
        digest_label.set_hexpand(true);
        digest_label.set_selectable(true);
        digest_row.append(&digest_label);
        if !signed.digest.is_empty() {
            digest_row.append(&crate::ui::toolbox::common::copy_button(
                ctx,
                signed.digest.clone(),
                "common.copy_digest",
                "复制摘要",
                "Copy digest",
            ));
        }
        inner.append(&digest_row);
        if !signed.evidence.trim().is_empty() {
            let evidence = widgets::wrap(&format!(
                "{}: {}",
                ctx.t_or("build.resign_evidence", "证据", "Evidence"),
                signed.evidence
            ));
            evidence.set_selectable(true);
            inner.append(&evidence);
        }
        let actions = widgets::hbox(8);
        if let Some(dir) = full.parent() {
            let reveal = gtk::Button::with_label(&ctx.t_or(
                "build.open_folder",
                "在文件夹中显示",
                "Show in folder",
            ));
            let ctx_open = ctx.clone();
            let dir = dir.to_path_buf();
            reveal.connect_clicked(move |_| widgets::open_directory(&ctx_open, &dir));
            actions.append(&reveal);
        }
        actions.append(&crate::ui::toolbox::common::copy_button(
            ctx,
            full.display().to_string(),
            "common.copy_path",
            "复制路径",
            "Copy path",
        ));
        inner.append(&actions);
        card.append(&inner);
        self.resign.result_box.append(&card);
    }
}
