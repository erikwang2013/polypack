//! 构建结果：每目标卡片（状态 / 产物 / 摘要 / 耗时 / 缓存 / 动作）与警告汇总。

use std::path::Path;
use std::rc::Rc;

use adw::gio;
use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::build_state::{ArtifactItem, BuildUiState, TargetPhase, TargetState, TaskStatus};
use crate::digest::{artifact_digest, format_duration_ms, resolve_artifact_path};
use crate::ui::{spawn_job, widgets};

use super::build::BuildShared;
use super::diagnostics;

#[derive(Clone, Copy, PartialEq, Eq)]
enum CardStatus {
    Done,
    Warning,
    Failed,
    Skipped,
    Cancelled,
}

impl CardStatus {
    fn key(self) -> &'static str {
        match self {
            CardStatus::Done => "state.succeeded",
            CardStatus::Warning => "state.warning",
            CardStatus::Failed => "state.failed",
            CardStatus::Skipped => "state.skipped",
            CardStatus::Cancelled => "state.cancelled",
        }
    }

    fn css(self) -> &'static str {
        match self {
            CardStatus::Done => "success",
            CardStatus::Warning => "warning",
            CardStatus::Failed => "error",
            _ => "dim-label",
        }
    }
}

enum DigestState {
    Loading,
    Missing,
    Value(String),
}

fn signing_warning(ui: &BuildUiState) -> bool {
    ui.warnings.iter().any(|warning| {
        let lower = warning.message.to_lowercase();
        warning.message.contains("签名") || lower.contains("sign")
    })
}

fn card_status(
    id: &str,
    target: Option<&TargetState>,
    ui: &BuildUiState,
    outcome_status: TaskStatus,
) -> CardStatus {
    if let Some(target) = target {
        match target.phase {
            TargetPhase::Failed => return CardStatus::Failed,
            TargetPhase::Skipped => return CardStatus::Skipped,
            TargetPhase::Cancelled => return CardStatus::Cancelled,
            _ => {}
        }
        let budget_exceeded = target.budget.as_ref().is_some_and(|b| b.exceeded());
        let verify_failed = target.verify_results.iter().any(|result| !result.ok);
        let unsigned_android =
            id == "android" && target.signed_profile.is_none() && signing_warning(ui);
        if budget_exceeded || verify_failed || unsigned_android {
            return CardStatus::Warning;
        }
        if matches!(target.phase, TargetPhase::Done | TargetPhase::Verified)
            || outcome_status != TaskStatus::Cancelled
        {
            return CardStatus::Done;
        }
        return CardStatus::Cancelled;
    }
    match outcome_status {
        TaskStatus::Done => CardStatus::Done,
        TaskStatus::Warning => CardStatus::Warning,
        TaskStatus::Failed => CardStatus::Failed,
        TaskStatus::Cancelled => CardStatus::Cancelled,
    }
}

impl BuildShared {
    pub(crate) fn rebuild_result_box(&self, ui: &BuildUiState) {
        widgets::clear_box(&self.page.result_box);
        let Some(outcome) = &ui.outcome else {
            return;
        };
        let root = self
            .ctx
            .state
            .borrow()
            .project
            .as_ref()
            .map(|project| project.root.clone());

        let mut cards: Vec<(String, Option<&TargetState>, Option<&ArtifactItem>)> = Vec::new();
        for target in &ui.targets {
            let artifact = ui.artifacts.iter().find(|a| a.target == target.id);
            cards.push((target.id.clone(), Some(target), artifact));
        }
        for artifact in &ui.artifacts {
            if !cards.iter().any(|(id, _, _)| id == &artifact.target) {
                let target = ui.targets.iter().find(|t| t.id == artifact.target);
                cards.push((artifact.target.clone(), target, Some(artifact)));
            }
        }
        for (id, target, artifact) in &cards {
            let status = card_status(id, *target, ui, outcome.status);
            self.append_target_card(id, *target, *artifact, status, ui, root.as_deref());
        }

        if let Some(failure) = &outcome.error {
            let shared_retry = self.clone();
            let on_retry: Rc<dyn Fn()> = Rc::new(move || shared_retry.start_build());
            diagnostics::append_failure_card(
                &self.ctx,
                &self.page.result_box,
                failure,
                &outcome.stderr_tail,
                &ui.logs,
                on_retry,
            );
        } else if outcome.status == TaskStatus::Cancelled {
            self.page.result_box.append(&widgets::dim(&self.ctx.t_or(
                "build.cancelled_hint",
                "已取消构建。",
                "Build cancelled.",
            )));
        }

        if outcome.status == TaskStatus::Warning && outcome.error.is_none() {
            if !ui.warnings.is_empty() {
                self.page
                    .result_box
                    .append(&widgets::section(&self.ctx.tr("state.warning")));
                for warning in &ui.warnings {
                    self.page.result_box.append(&widgets::wrap(&format!(
                        "- [{}] {}",
                        self.ctx
                            .tr(crate::build_state::stage_label_key(&warning.stage)),
                        diagnostics::scrub(&self.ctx, &warning.message)
                    )));
                }
            }
            for budget in &ui.budgets {
                if budget.exceeded() {
                    self.page.result_box.append(&widgets::wrap(&format!(
                        "{}: {} {} {} > {} ({})",
                        self.ctx.tr("build.budget"),
                        budget.target,
                        budget.format,
                        budget.bytes,
                        budget.limit,
                        budget.policy
                    )));
                }
            }
            for result in &ui.verified {
                if !result.ok {
                    self.page.result_box.append(&widgets::wrap(&format!(
                        "{}: {} — {}",
                        self.ctx.tr("nav.verify"),
                        result.checker,
                        self.ctx.tr("state.failed")
                    )));
                }
            }
        }

        if !ui.verified.is_empty()
            && matches!(outcome.status, TaskStatus::Done | TaskStatus::Warning)
        {
            let ok = ui.verified.iter().filter(|result| result.ok).count();
            self.page.result_box.append(&widgets::wrap(&format!(
                "{}: {}/{}",
                self.ctx.tr("nav.verify"),
                ok,
                ui.verified.len()
            )));
        }
    }

    fn digest_state(&self, full: &Path) -> DigestState {
        let key = full.to_string_lossy().to_string();
        if let Some(cached) = self.digests.borrow().get(&key).cloned() {
            return match cached {
                Some(value) => DigestState::Value(value),
                None => DigestState::Missing,
            };
        }
        if !full.exists() {
            self.digests.borrow_mut().insert(key, None);
            return DigestState::Missing;
        }
        if self.digest_inflight.borrow().contains(&key) {
            return DigestState::Loading;
        }
        self.digest_inflight.borrow_mut().insert(key.clone());
        let ctx = self.ctx.clone();
        let digests = self.digests.clone();
        let inflight = self.digest_inflight.clone();
        let path = full.to_path_buf();
        spawn_job(
            move || artifact_digest(&path),
            move |result| {
                inflight.borrow_mut().remove(&key);
                digests.borrow_mut().insert(key, result);
                ctx.refresh();
            },
            move || {},
        );
        DigestState::Loading
    }

    #[allow(clippy::too_many_arguments)]
    fn append_target_card(
        &self,
        id: &str,
        target: Option<&TargetState>,
        artifact: Option<&ArtifactItem>,
        status: CardStatus,
        ui: &BuildUiState,
        root: Option<&Path>,
    ) {
        let ctx = &self.ctx;
        let card = widgets::vbox(4);
        card.add_css_class("card");
        let inner = widgets::vbox(6);
        inner.set_margin_top(10);
        inner.set_margin_bottom(10);
        inner.set_margin_start(12);
        inner.set_margin_end(12);

        let format = artifact
            .map(|item| item.format.clone())
            .or_else(|| target.and_then(|t| t.format.clone()))
            .unwrap_or_default();
        let bytes = artifact
            .map(|item| item.bytes)
            .or_else(|| target.and_then(|t| t.bytes));
        let mut heading = if id.is_empty() {
            ctx.t_or("build.artifact", "产物", "Artifact")
        } else {
            crate::onboarding::target_label(id)
        };
        if !format.is_empty() {
            heading.push_str(&format!(" · {format}"));
        }
        if let Some(bytes) = bytes {
            heading.push_str(&format!(" · {}", widgets::format_bytes(bytes)));
        }
        let header = widgets::hbox(8);
        let title = widgets::title(&heading);
        title.set_hexpand(true);
        header.append(&title);
        let badge = gtk::Label::new(Some(&ctx.tr(status.key())));
        badge.add_css_class(status.css());
        badge.add_css_class("heading");
        header.append(&badge);
        inner.append(&header);

        let raw_path = artifact.and_then(|item| item.path.clone());
        let full = raw_path.as_ref().map(|path| match root {
            Some(root) => resolve_artifact_path(root, path),
            None => Path::new(path).to_path_buf(),
        });
        if let Some(full) = &full {
            let path_label = widgets::dim(&full.display().to_string());
            path_label.set_selectable(true);
            inner.append(&path_label);
        }

        let digest = full.as_ref().map(|full| self.digest_state(full));
        if let Some(digest) = &digest {
            let row = widgets::hbox(6);
            let text = match digest {
                DigestState::Loading => ctx.t_or("build.computing", "计算中…", "Computing…"),
                DigestState::Missing => "—".to_string(),
                DigestState::Value(value) => value.clone(),
            };
            let label = widgets::wrap(&format!(
                "{}: {text}",
                ctx.t_or("build.artifact_digest", "摘要", "Digest")
            ));
            label.set_hexpand(true);
            label.set_selectable(true);
            row.append(&label);
            if let DigestState::Value(value) = digest {
                row.append(&crate::ui::toolbox::common::copy_button(
                    ctx,
                    value.clone(),
                    "common.copy_digest",
                    "复制摘要",
                    "Copy digest",
                ));
            }
            inner.append(&row);
        }

        let mut meta: Vec<String> = Vec::new();
        if let Some(ms) = self.durations.borrow().get(id).copied() {
            meta.push(format!(
                "{}: {}",
                ctx.t_or("build.duration", "耗时", "Duration"),
                format_duration_ms(ms)
            ));
        }
        if let Some(target) = target {
            if target.compile_cached == Some(true) || target.bundle_cached == Some(true) {
                meta.push(ctx.t_or("build.cache_hit", "缓存命中", "Cache hit"));
            } else if target.compile_cached == Some(false) || target.bundle_cached == Some(false) {
                meta.push(ctx.t_or("build.cache_miss", "缓存未命中", "Cache miss"));
            }
            if let Some(reason) = &target.skipped_reason {
                meta.push(format!(
                    "{}: {}",
                    ctx.t_or("build.skipped_reason", "跳过原因", "Skipped"),
                    diagnostics::scrub(ctx, reason)
                ));
            }
            if let Some(failure) = &target.failure
                && let Some(code) = &failure.code
            {
                meta.push(format!("{}: {code}", ctx.tr("error.code")));
            }
        }
        if !meta.is_empty() {
            inner.append(&widgets::dim(&meta.join(" · ")));
        }

        let actions = widgets::hbox(8);
        if let Some(full) = &full {
            let dir = full
                .parent()
                .map(Path::to_path_buf)
                .or_else(|| root.map(Path::to_path_buf));
            if let Some(dir) = dir {
                let reveal = gtk::Button::with_label(&ctx.t_or(
                    "build.open_folder",
                    "在文件夹中显示",
                    "Show in folder",
                ));
                let ctx_open = ctx.clone();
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
        }
        let view_log = gtk::Button::with_label(&ctx.t_or("build.view_log", "查看日志", "View log"));
        let expander = self.page.log_expander.clone();
        let log_view = self.page.log_view.clone();
        view_log.connect_clicked(move |_| {
            expander.set_expanded(true);
            log_view.grab_focus();
        });
        actions.append(&view_log);
        actions.append(&self.save_log_button(id, ui));
        let verify_failed = target.is_some_and(|t| t.verify_results.iter().any(|r| !r.ok));
        if verify_failed {
            let retry_verify = gtk::Button::with_label(&ctx.t_or(
                "build.retry_verify",
                "重试校验",
                "Retry verify",
            ));
            let ctx_nav = ctx.clone();
            retry_verify.connect_clicked(move |_| ctx_nav.navigate("verify"));
            actions.append(&retry_verify);
        }
        let sign_retry = id == "android"
            && status != CardStatus::Done
            && target.is_some_and(|t| t.signed_profile.is_none())
            && signing_warning(ui);
        if sign_retry {
            let button =
                gtk::Button::with_label(&ctx.t_or("build.retry_sign", "重试签名", "Retry signing"));
            let ctx_nav = ctx.clone();
            button.connect_clicked(move |_| ctx_nav.navigate("signing"));
            actions.append(&button);
        }
        inner.append(&actions);
        card.append(&inner);
        self.page.result_box.append(&card);
    }

    fn save_log_button(&self, id: &str, ui: &BuildUiState) -> gtk::Button {
        let ctx = &self.ctx;
        let button = gtk::Button::with_label(&ctx.t_or(
            "build.save_log",
            "保存日志到文件",
            "Save log to file",
        ));
        let mut text = ui.logs.join("\n");
        if let Some(outcome) = &ui.outcome
            && !outcome.stderr_tail.is_empty()
        {
            text.push_str("\n\nstderr:\n");
            text.push_str(&outcome.stderr_tail);
        }
        let text = diagnostics::scrub(ctx, &text);
        let ctx_click = ctx.clone();
        let name = if id.is_empty() {
            "polypack-build.log".to_string()
        } else {
            format!("polypack-build-{id}.log")
        };
        button.connect_clicked(move |_| {
            let dialog = gtk::FileDialog::new();
            dialog.set_title(&ctx_click.t_or(
                "build.save_log",
                "保存日志到文件",
                "Save log to file",
            ));
            dialog.set_initial_name(Some(&name));
            dialog.set_modal(true);
            let ctx_result = ctx_click.clone();
            let text_result = text.clone();
            dialog.save(
                Some(&ctx_click.window),
                None::<&gio::Cancellable>,
                move |result| {
                    let Ok(file) = result else {
                        return;
                    };
                    let Some(path) = file.path() else {
                        return;
                    };
                    if let Err(err) = crate::applog::write_export(&path, &text_result) {
                        let heading = ctx_result.t_or(
                            "build.save_log_failed",
                            "保存日志失败",
                            "Failed to save log",
                        );
                        ctx_result.show_message(&heading, &err);
                    }
                },
            );
        });
        button
    }
}
