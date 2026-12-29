//! 部署结果卡片：缺配置/缺目录（带动作）、本地校验报告（dry-run 提示与逐步复制）、失败技术详情。

use std::path::Path;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::deploy::{DeployFailure, DeployReport};
use crate::ui::{diagnostics, widgets};

use super::{DeployShared, E_DEPLOY_0001, LocalError, OutputView};

fn card_box() -> gtk::Box {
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

fn kv(card: &gtk::Box, ctx: &crate::ui::Ctx, key: &str, zh: &str, en: &str, value: &str) {
    let value = value.trim();
    if value.is_empty() {
        return;
    }
    let label = ctx.t_or(key, zh, en);
    let value = diagnostics::scrub(ctx, value);
    card.append(&wrap_word(&format!("{label}: {value}")));
}

fn btext(ctx: &crate::ui::Ctx, value: bool) -> String {
    if value {
        ctx.t_or("common.yes", "是", "yes")
    } else {
        ctx.t_or("common.no", "否", "no")
    }
}

fn code_head(
    card: &gtk::Box,
    ctx: &crate::ui::Ctx,
    code: &str,
    fallback_zh: &str,
    fallback_en: &str,
) {
    let info = ctx.describe(code);
    let title = info
        .as_ref()
        .map(|info| info.title.clone())
        .unwrap_or_else(|| ctx.t_or("deploy.failed_title", fallback_zh, fallback_en));
    card.append(&widgets::title(&title));
    card.append(&widgets::wrap(&format!("{}: {code}", ctx.tr("error.code"))));
    if let Some(info) = &info {
        let action = widgets::action_text(ctx, &info.action);
        if !action.is_empty() && action != info.action {
            card.append(&widgets::wrap(&format!(
                "{}: {action}",
                ctx.t_or("error.suggested_action", "建议动作", "Suggested action")
            )));
        }
    }
}

fn append_local(ctx: &crate::ui::Ctx, box_: &gtk::Box, err: &LocalError, lang: &str) {
    let card = card_box();
    code_head(
        &card,
        ctx,
        err.code,
        "部署校验失败",
        "Deploy validation failed",
    );
    let (message, hint, _) = diagnostics::scrub_parts(ctx, err.message(lang), err.hint(lang), "");
    card.append(&widgets::error_label(&message));
    if let Some(hint) = hint
        && !hint.trim().is_empty()
    {
        card.append(&wrap_word(&format!("{}: {hint}", ctx.tr("error.hint"))));
    }
    box_.append(&card);
}

pub(crate) fn render(shared: &Rc<DeployShared>) {
    let ctx = &shared.ctx;
    let page = &shared.page;
    let running = shared.running.get();
    let output = shared.output.borrow();
    let status = if running {
        ctx.t_or("deploy.running", "正在运行…", "Running…")
    } else if let Some(view) = output.as_ref() {
        match view {
            OutputView::Run(finished) if finished.cancelled => ctx.tr("state.cancelled"),
            OutputView::Run(finished) if finished.success => ctx.tr("state.succeeded"),
            _ => ctx.tr("state.failed"),
        }
    } else {
        ctx.tr("state.idle")
    };
    page.status_label.set_text(&status);
    widgets::clear_box(&page.output_box);
    if running {
        page.output_box.append(&widgets::dim(&ctx.t_or(
            "deploy.running_note",
            "正在运行 polypack deploy line-liff（本地校验，不联网）…",
            "Running polypack deploy line-liff (local validation, no network)…",
        )));
        return;
    }
    let Some(view) = output.as_ref() else {
        return;
    };
    let lang = ctx.state.borrow().lang().to_string();
    match view {
        OutputView::Local(err) => append_local(ctx, &page.output_box, err, &lang),
        OutputView::MissingConfig(path) => append_missing_config(shared, path, &lang),
        OutputView::MissingDir(path) => append_missing_dir(shared, path, &lang),
        OutputView::Run(finished) => append_run(shared, finished, &lang),
    }
}

fn append_missing_config(shared: &Rc<DeployShared>, path: &Path, lang: &str) {
    let ctx = &shared.ctx;
    let card = card_box();
    code_head(
        &card,
        ctx,
        E_DEPLOY_0001,
        "缺少 LIFF 配置",
        "LIFF config missing",
    );
    let message = if lang == "en" {
        format!("Config file does not exist: {}", path.display())
    } else {
        format!("配置文件不存在：{}", path.display())
    };
    let message = diagnostics::scrub(ctx, &message);
    card.append(&widgets::error_label(&message));
    card.append(&wrap_word(&format!(
        "{}: {}",
        ctx.tr("error.hint"),
        ctx.t_or(
            "deploy.missing_config_hint",
            "先保存当前表单/模板写入配置文件，或选择已有 line-liff.toml。",
            "Save the current form/template to create the config file, or choose an existing line-liff.toml.",
        )
    )));
    let btn = gtk::Button::with_label(&ctx.t_or(
        "deploy.save_and_validate",
        "保存配置并校验",
        "Save config and validate",
    ));
    btn.set_halign(gtk::Align::Start);
    let shared_btn = shared.clone();
    btn.connect_clicked(move |_| {
        if super::save_config(&shared_btn) {
            super::run_clicked(&shared_btn);
        } else {
            shared_btn.ctx.refresh();
        }
    });
    card.append(&btn);
    shared.page.output_box.append(&card);
}

fn append_missing_dir(shared: &Rc<DeployShared>, path: &Path, lang: &str) {
    let card = card_box();
    let ctx = &shared.ctx;
    code_head(
        &card,
        ctx,
        E_DEPLOY_0001,
        "缺少静态目录",
        "Static directory missing",
    );
    let message = if lang == "en" {
        format!("Static directory does not exist: {}", path.display())
    } else {
        format!("静态目录不存在：{}", path.display())
    };
    let message = diagnostics::scrub(ctx, &message);
    card.append(&widgets::error_label(&message));
    card.append(&wrap_word(&format!(
        "{}: {}",
        ctx.tr("error.hint"),
        ctx.t_or(
            "deploy.missing_dir_hint",
            "先运行 polypack build --target web 生成构建产物，或选择已有目录。",
            "Run polypack build --target web first to produce build output, or choose an existing directory.",
        )
    )));
    let btn = gtk::Button::with_label(&ctx.tr("common.choose_folder"));
    btn.set_halign(gtk::Align::Start);
    let shared_btn = shared.clone();
    btn.connect_clicked(move |_| {
        super::choose_dir(&shared_btn, true);
    });
    card.append(&btn);
    shared.page.output_box.append(&card);
}

fn append_run(shared: &Rc<DeployShared>, finished: &crate::deploy::DeployFinished, lang: &str) {
    let ctx = &shared.ctx;
    if finished.cancelled {
        shared.page.output_box.append(&widgets::dim(&ctx.t_or(
            "deploy.cancelled",
            "已取消。",
            "Cancelled.",
        )));
        return;
    }
    if finished.success {
        if let Some(report) = &finished.events.report {
            append_report(shared, report, lang);
        } else {
            shared.page.output_box.append(&widgets::dim(&ctx.t_or(
                "deploy.no_report",
                "CLI 未返回 deploy_dry_run 事件。",
                "The CLI returned no deploy_dry_run event.",
            )));
        }
        append_warnings(shared, &finished.warnings);
    } else {
        append_warnings(shared, &finished.warnings);
        if let Some(failure) = &finished.failure {
            append_failure(shared, failure, &finished.stderr);
        }
    }
}

fn append_warnings(shared: &Rc<DeployShared>, warnings: &[String]) {
    if warnings.is_empty() {
        return;
    }
    let ctx = &shared.ctx;
    shared.page.output_box.append(&widgets::section(&ctx.t_or(
        "deploy.warnings",
        "部署告警",
        "Deploy warnings",
    )));
    for warning in warnings {
        let warning = diagnostics::scrub(ctx, warning);
        shared
            .page
            .output_box
            .append(&wrap_word(&format!("- {warning}")));
    }
}

fn append_report(shared: &Rc<DeployShared>, report: &DeployReport, lang: &str) {
    let ctx = &shared.ctx;
    let card = card_box();
    card.append(&widgets::title(&ctx.t_or(
        "deploy.passed_title",
        "本地校验通过（未联网、未上传）",
        "Local validation passed (no network, no upload)",
    )));
    let notice_text = if report.dry_run {
        format!(
            "{} {}",
            ctx.t_or(
                "deploy.dry_run_note",
                "仅本地校验，不联网、不上传。",
                "Local validation only; no network and no upload."
            ),
            ctx.t_or(
                "deploy.dry_run_detail",
                "不触网、不上传、不生成平台包；上传与发布请在 LINE Developers Console 人工完成。",
                "No network, no upload, no platform package; upload and publish manually in the LINE Developers Console."
            )
        )
    } else {
        ctx.t_or(
            "deploy.not_dry_run",
            "注意：事件报告 dry_run=false（本次可能联网或上传）。",
            "Warning: the event reports dry_run=false (this run may use network or upload).",
        )
    };
    let notice = wrap_word(&notice_text);
    notice.add_css_class("warning");
    card.append(&notice);

    kv(&card, ctx, "deploy.mode", "模式", "Mode", &report.mode);
    kv(
        &card,
        ctx,
        "deploy.config",
        "配置",
        "Config",
        &report.config,
    );
    kv(
        &card,
        ctx,
        "deploy.static_dir",
        "静态目录",
        "Static directory",
        &report.dir,
    );
    kv(
        &card,
        ctx,
        "deploy.liff_id",
        "LIFF ID",
        "LIFF ID",
        &report.liff_id,
    );
    kv(
        &card,
        ctx,
        "deploy.channel_id",
        "Channel ID",
        "Channel ID",
        &report.channel_id,
    );
    kv(
        &card,
        ctx,
        "deploy.endpoint",
        "Endpoint",
        "Endpoint",
        &report.endpoint,
    );
    kv(
        &card,
        ctx,
        "deploy.scopes",
        "Scopes",
        "Scopes",
        &report.scopes.join(", "),
    );
    kv(
        &card,
        ctx,
        "deploy.dry_run_flag",
        "dry_run",
        "dry_run",
        &btext(ctx, report.dry_run),
    );
    kv(
        &card,
        ctx,
        "deploy.network",
        "network",
        "network",
        &btext(ctx, report.network),
    );
    kv(
        &card,
        ctx,
        "deploy.target_spec",
        "target_spec",
        "target_spec",
        &btext(ctx, report.target_spec),
    );

    card.append(&widgets::section(&ctx.t_or(
        "deploy.steps",
        "Console 人工步骤",
        "Console manual steps",
    )));
    if report.steps.is_empty() {
        card.append(&widgets::dim(&ctx.t_or(
            "deploy.steps_empty",
            "事件未返回步骤。",
            "The event returned no steps.",
        )));
    }
    for (index, step) in report.steps.iter().enumerate() {
        let row = widgets::hbox(8);
        let text = diagnostics::scrub(ctx, step);
        let line = wrap_word(&format!("{}. {text}", index + 1));
        line.set_hexpand(true);
        row.append(&line);
        let copy_btn = gtk::Button::with_label(&ctx.t_or("deploy.copy_step", "复制", "Copy"));
        copy_btn.set_valign(gtk::Align::Center);
        let parent = ctx.window.clone();
        copy_btn.connect_clicked(move |_| {
            parent.clipboard().set_text(&text);
        });
        row.append(&copy_btn);
        card.append(&row);
    }
    let _ = lang;
    shared.page.output_box.append(&card);
}

fn append_failure(shared: &Rc<DeployShared>, failure: &DeployFailure, stderr: &str) {
    let ctx = &shared.ctx;
    let card = card_box();
    let info = failure.code.as_deref().and_then(|code| ctx.describe(code));
    let title = info
        .as_ref()
        .map(|info| info.title.clone())
        .unwrap_or_else(|| {
            ctx.t_or(
                "deploy.failed_title",
                "部署校验失败",
                "Deploy validation failed",
            )
        });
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
    let tail: String = {
        let count = scrubbed_stderr.chars().count();
        if count <= 4000 {
            scrubbed_stderr
        } else {
            scrubbed_stderr.chars().skip(count - 4000).collect()
        }
    };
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
    shared.page.output_box.append(&card);
}
