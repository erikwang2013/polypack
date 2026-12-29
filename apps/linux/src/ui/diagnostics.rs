//! 诊断卡片动作接线：错误码动作词表 → 页面导航 / 文档 URL / 剪贴板 / 重试。

use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::build_state::Failure;
use crate::ui::{AppState, Ctx, widgets};

/// 工程根：仅用于把工程内绝对路径转为相对路径；借用冲突时退化为全局脱敏。
pub(crate) fn project_root(ctx: &Ctx) -> Option<PathBuf> {
    ctx.state
        .try_borrow()
        .ok()
        .and_then(|state| state.project.as_ref().map(|project| project.root.clone()))
}

/// 统一技术文本脱敏（纯函数，根可为 None）：清洗机密值并把绝对宿主路径转为相对 / `~` / `<path>`。
pub(crate) fn scrub_root(root: Option<&Path>, text: &str) -> String {
    crate::applog::scrub_text(text, root)
}

/// 统一技术文本脱敏：以当前工程根为基准。
pub(crate) fn scrub(ctx: &Ctx, text: &str) -> String {
    let root = project_root(ctx);
    scrub_root(root.as_deref(), text)
}

/// 统一技术文本脱敏：以状态快照中的工程根为基准（渲染回调内使用）。
pub(crate) fn scrub_state(state: &AppState, text: &str) -> String {
    let root = state.project.as_ref().map(|project| project.root.as_path());
    scrub_root(root, text)
}

/// 失败卡片三要素（message / hint / stderr）统一脱敏，避免任何原始技术文本进入 UI / 剪贴板。
pub(crate) fn scrub_parts_root(
    root: Option<&Path>,
    message: &str,
    hint: Option<&str>,
    stderr: &str,
) -> (String, Option<String>, String) {
    (
        scrub_root(root, message),
        hint.map(|value| scrub_root(root, value)),
        scrub_root(root, stderr),
    )
}

pub(crate) fn scrub_parts(
    ctx: &Ctx,
    message: &str,
    hint: Option<&str>,
    stderr: &str,
) -> (String, Option<String>, String) {
    let root = project_root(ctx);
    scrub_parts_root(root.as_deref(), message, hint, stderr)
}

/// 仓库文档地址（错误码「查看文档」动作）。
pub(crate) const DOCS_URL: &str = "https://github.com/erikwang2013/polypack";

/// 动作 id → 当前语言按钮文案；未知动作返回 `None`。
pub(crate) fn action_label(ctx: &Ctx, action: &str) -> Option<String> {
    let text = match action {
        "retry" => ctx.t_or("error.retry", "重试", "Retry"),
        "open_env" | "open_toolbox" => {
            ctx.t_or("error.open_env", "打开环境检查", "Open environment")
        }
        "open_project_config" | "fix_project" => ctx.t_or(
            "error.open_project_config",
            "打开工程配置",
            "Open project config",
        ),
        "open_signing" => ctx.t_or("error.open_signing", "打开签名页", "Open signing"),
        "open_verify" => ctx.t_or("error.open_verify", "打开校验页", "Open verify"),
        "open_publish" => ctx.t_or("error.open_publish", "打开发布页", "Open publish"),
        "open_plugins" => ctx.t_or("error.open_plugins", "打开插件页", "Open plugins"),
        "open_targets" => ctx.t_or("error.open_targets", "查看目标", "View targets"),
        "open_logs" => ctx.t_or("error.open_logs", "打开构建历史", "Open build history"),
        "open_docs" => ctx.t_or("common.open_docs", "打开文档", "Open docs"),
        "copy_diagnostic" => ctx.t_or("error.copy_diagnostic", "复制诊断", "Copy diagnostics"),
        other => {
            let generic = widgets::action_text(ctx, other);
            if generic.is_empty() || generic == other {
                return None;
            }
            generic
        }
    };
    Some(text)
}

/// 按错误码动作 id 生成按钮并接到真实行为；`on_retry` 为 `None` 时省略重试按钮。
pub(crate) fn wire_action_button(
    ctx: &Ctx,
    row: &gtk::Box,
    action: &str,
    diagnostics: &Rc<String>,
    on_retry: Option<Rc<dyn Fn()>>,
) {
    if action == "retry" && on_retry.is_none() {
        return;
    }
    let Some(label) = action_label(ctx, action) else {
        return;
    };
    let button = gtk::Button::with_label(&label);
    let ctx_click = ctx.clone();
    let action_owned = action.to_string();
    let diagnostics = diagnostics.clone();
    button.connect_clicked(move |_| match action_owned.as_str() {
        "retry" => {
            if let Some(retry) = &on_retry {
                retry();
            }
        }
        "open_signing" => ctx_click.navigate("signing"),
        "open_verify" => ctx_click.navigate("verify"),
        "open_publish" => ctx_click.navigate("publish"),
        "open_plugins" => ctx_click.navigate("plugins"),
        "open_targets" => ctx_click.navigate("targets"),
        "open_env" | "open_toolbox" => ctx_click.navigate("toolbox"),
        "open_logs" => ctx_click.navigate("history"),
        "fix_project" => ctx_click.navigate("project"),
        "open_project_config" => {
            let config = ctx_click
                .state
                .borrow()
                .project
                .as_ref()
                .map(|project| project.config_path.clone());
            if let Some(path) = config {
                widgets::open_file(&ctx_click.window, &path);
            } else {
                ctx_click.navigate("project");
            }
        }
        "open_docs" => crate::ui::toolbox::common::open_uri(&ctx_click, DOCS_URL),
        "copy_diagnostic" => ctx_click.window.clipboard().set_text(&diagnostics),
        _ => {}
    });
    row.append(&button);
}

/// 纯函数：诊断/剪贴板文本行（本地化标题/错误码原样保留，其余技术字段统一脱敏）。
pub(crate) fn diagnostics_lines(
    root: Option<&Path>,
    error_label: &str,
    code_label: &str,
    title: &str,
    failure: &Failure,
    stderr: &str,
    logs: &[String],
) -> Vec<String> {
    let mut lines = vec!["PolyPack build diagnostics".to_string()];
    lines.push(format!("{error_label}: {}", scrub_root(root, title)));
    if let Some(code) = &failure.code {
        lines.push(format!("{code_label}: {code}"));
    }
    let (message, hint, stderr) = scrub_parts_root(
        root,
        failure.message.trim(),
        failure.hint.as_deref(),
        stderr.trim(),
    );
    if !message.trim().is_empty() {
        lines.push(format!("message: {}", message.trim()));
    }
    if let Some(hint) = hint
        && !hint.trim().is_empty()
    {
        lines.push(format!("hint: {}", hint.trim()));
    }
    if !stderr.trim().is_empty() {
        lines.push(format!("stderr:\n{}", stderr.trim()));
    }
    if !logs.is_empty() {
        let start = logs.len().saturating_sub(40);
        lines.push("log:".to_string());
        lines.extend(logs[start..].iter().map(|line| scrub_root(root, line)));
    }
    lines
}

/// 复制到剪贴板的诊断文本（本地化标题/错误码 + 已脱敏消息/提示/stderr/最近日志）。
pub(crate) fn failure_diagnostics_text(
    ctx: &Ctx,
    title: &str,
    failure: &Failure,
    stderr: &str,
    logs: &[String],
) -> String {
    let root = project_root(ctx);
    diagnostics_lines(
        root.as_deref(),
        &ctx.t_or("error.title", "错误", "Error"),
        &ctx.tr("error.code"),
        title,
        failure,
        stderr,
        logs,
    )
    .join("\n")
}

/// 构建失败诊断卡片：本地化标题 / 错误码 / 动作按钮 + 折叠技术详情。
pub(crate) fn append_failure_card(
    ctx: &Ctx,
    parent: &gtk::Box,
    failure: &Failure,
    stderr_tail: &str,
    logs: &[String],
    on_retry: Rc<dyn Fn()>,
) {
    let info = failure.code.as_deref().and_then(|code| ctx.describe(code));
    let title = info
        .as_ref()
        .map(|info| info.title.clone())
        .unwrap_or_else(|| ctx.t_or("error.generic", "构建失败", "Build failed"));
    let diagnostics = Rc::new(failure_diagnostics_text(
        ctx,
        &title,
        failure,
        stderr_tail,
        logs,
    ));
    let card = widgets::vbox(6);
    card.add_css_class("card");
    card.set_margin_top(4);
    card.set_margin_bottom(4);
    card.set_margin_start(4);
    card.set_margin_end(4);
    let inner = widgets::vbox(6);
    inner.set_margin_top(10);
    inner.set_margin_bottom(10);
    inner.set_margin_start(12);
    inner.set_margin_end(12);
    inner.append(&widgets::title(&title));
    if let Some(code) = &failure.code {
        let row = widgets::hbox(6);
        let label = widgets::wrap(&format!("{}: {code}", ctx.tr("error.code")));
        label.set_hexpand(true);
        row.append(&label);
        row.append(&crate::ui::toolbox::common::copy_button(
            ctx,
            code.clone(),
            "error.copy_code",
            "复制错误码",
            "Copy code",
        ));
        inner.append(&row);
    }
    if let Some(info) = &info
        && let Some(action) = action_label(ctx, &info.action)
    {
        inner.append(&widgets::wrap(&format!(
            "{}: {action}",
            ctx.t_or("error.suggested_action", "建议动作", "Suggested action")
        )));
    }
    let actions = widgets::hbox(8);
    if let Some(info) = &info {
        wire_action_button(ctx, &actions, &info.action, &diagnostics, Some(on_retry));
    }
    if info.as_ref().map(|info| info.action.as_str()) != Some("copy_diagnostic") {
        wire_action_button(ctx, &actions, "copy_diagnostic", &diagnostics, None);
    }
    if actions.first_child().is_some() {
        inner.append(&actions);
    }
    let (message, hint, stderr) =
        scrub_parts(ctx, &failure.message, failure.hint.as_deref(), stderr_tail);
    let has_raw = !message.is_empty()
        || hint.as_deref().is_some_and(|hint| !hint.is_empty())
        || !stderr.is_empty();
    if has_raw {
        let expander = gtk::Expander::new(Some(&ctx.tr("error.technical_details")));
        expander.set_expanded(false);
        let details = widgets::vbox(6);
        if !message.is_empty() {
            let raw = widgets::wrap(&message);
            raw.set_selectable(true);
            details.append(&raw);
        }
        if let Some(hint) = &hint
            && !hint.is_empty()
        {
            let raw = widgets::wrap(&format!("{}: {hint}", ctx.tr("error.hint")));
            raw.set_selectable(true);
            details.append(&raw);
        }
        if !stderr.is_empty() {
            let view = widgets::text_view(true);
            widgets::set_buffer_text(&view, &stderr);
            let scroller = widgets::scrolled_text(&view, 60);
            scroller.set_max_content_height(160);
            details.append(&scroller);
        }
        expander.set_child(Some(&details));
        inner.append(&expander);
    }
    card.append(&inner);
    parent.append(&card);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_and_card_fields_scrub_secrets_and_host_paths() {
        let failure = Failure {
            stage: String::new(),
            code: Some("E_BUILD_0001".to_string()),
            hint: Some(
                "retry with API_KEY=canary-secret-value-9f3a at /home/alice/work/app".to_string(),
            ),
            message: "token=canary-token-77 failed for /home/alice/private/path".to_string(),
        };
        let stderr =
            "Authorization: Bearer canary-bearer-42\ncredential file /home/alice/.config/x";
        let logs = vec![
            "line /home/alice/work/app/src/main.rs".to_string(),
            "POLYPACK_WECHAT_CRED=canary-wechat-secret".to_string(),
        ];
        let lines = diagnostics_lines(
            None,
            "Error",
            "code",
            "Build failed",
            &failure,
            stderr,
            &logs,
        );
        let joined = lines.join("\n");
        for canary in [
            "canary-secret-value-9f3a",
            "canary-token-77",
            "canary-bearer-42",
            "canary-wechat-secret",
            "/home/alice",
        ] {
            assert!(
                !joined.contains(canary),
                "诊断输出不得包含 {canary}: {joined}"
            );
        }
        assert!(joined.contains("Error: Build failed"));
        assert!(joined.contains("code: E_BUILD_0001"));

        let (message, hint, tail) =
            scrub_parts_root(None, &failure.message, failure.hint.as_deref(), stderr);
        let labels = format!("{message}\n{}\n{tail}", hint.unwrap_or_default());
        for canary in [
            "canary-secret-value-9f3a",
            "canary-token-77",
            "canary-bearer-42",
            "/home/alice",
        ] {
            assert!(
                !labels.contains(canary),
                "卡片文本不得包含 {canary}: {labels}"
            );
        }
    }
}
