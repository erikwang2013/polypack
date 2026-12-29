//! 帮助菜单：文档与反馈链接、快捷键速查、日志目录、脱敏诊断导出与关于对话框。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::settings::REPO_URL;
use crate::ui::settings::diagnostics::log_dir;
use crate::ui::toolbox::{common, logs};
use crate::ui::{Ctx, shortcuts, widgets};

/// 帮助菜单里的文档项：仓库内真实存在的相对路径（测试校验文件存在）。
pub struct HelpDoc {
    pub key: &'static str,
    pub zh: &'static str,
    pub en: &'static str,
    pub path: &'static str,
}

/// 帮助文档入口（README / 安装 / 客户端 / OTA / 插件作者指南见 GA 文档）。
pub const HELP_DOCS: &[HelpDoc] = &[
    HelpDoc {
        key: "about.docs_readme",
        zh: "README",
        en: "README",
        path: "README.md",
    },
    HelpDoc {
        key: "about.docs_install",
        zh: "安装指南",
        en: "Install guide",
        path: "docs/INSTALL.md",
    },
    HelpDoc {
        key: "about.docs_gui",
        zh: "桌面客户端文档",
        en: "Desktop app guide",
        path: "docs/GUI.md",
    },
    HelpDoc {
        key: "about.docs_ota",
        zh: "OTA 更新清单文档",
        en: "OTA manifest docs",
        path: "docs/OTA.md",
    },
    HelpDoc {
        key: "about.docs_plugins",
        zh: "插件开发指南",
        en: "Plugin author guide",
        path: "docs/GA.md",
    },
];

pub fn doc_url(path: &str) -> String {
    format!("{REPO_URL}/blob/main/{path}")
}

pub fn issues_url() -> String {
    format!("{REPO_URL}/issues")
}

pub fn license_url() -> String {
    format!("{REPO_URL}/blob/main/LICENSE")
}

/// 顶栏右侧的帮助菜单按钮（Popover 内按钮随语言切换重译）。
pub fn menu_button(ctx: &Ctx) -> gtk::MenuButton {
    let popover = gtk::Popover::new();
    let menu = widgets::vbox(2);
    menu.set_margin_top(6);
    menu.set_margin_bottom(6);
    menu.set_margin_start(6);
    menu.set_margin_end(6);
    let item = |key: &'static str, zh: &'static str, en: &'static str| {
        let btn = gtk::Button::with_label("");
        btn.add_css_class("flat");
        ctx.bind_text_or(&btn, key, zh, en);
        btn
    };
    let click = |btn: &gtk::Button, pop: &gtk::Popover, run: Box<dyn Fn(&Ctx)>| {
        let ctx_click = ctx.clone();
        let pop = pop.clone();
        btn.connect_clicked(move |_| {
            pop.popdown();
            run(&ctx_click);
        });
    };
    let sep = || {
        let separator = gtk::Separator::new(gtk::Orientation::Horizontal);
        separator.set_margin_top(4);
        separator.set_margin_bottom(4);
        separator
    };

    let shortcuts_btn = item("shortcuts.title", "快捷键速查", "Keyboard shortcuts");
    click(
        &shortcuts_btn,
        &popover,
        Box::new(shortcuts::show_cheatsheet),
    );
    menu.append(&shortcuts_btn);
    menu.append(&sep());
    for doc in HELP_DOCS {
        let btn = item(doc.key, doc.zh, doc.en);
        let url = doc_url(doc.path);
        click(
            &btn,
            &popover,
            Box::new(move |ctx| common::open_uri(ctx, &url)),
        );
        menu.append(&btn);
    }
    let feedback_btn = item("about.issues", "问题反馈", "Report an issue");
    let feedback_url = issues_url();
    click(
        &feedback_btn,
        &popover,
        Box::new(move |ctx| common::open_uri(ctx, &feedback_url)),
    );
    menu.append(&feedback_btn);
    menu.append(&sep());
    let logs_btn = item("settings.open_log_dir", "打开日志目录", "Open log folder");
    click(&logs_btn, &popover, Box::new(open_log_dir));
    menu.append(&logs_btn);
    let export_btn = item(
        "settings.export_diagnostics",
        "导出脱敏诊断包",
        "Export redacted diagnostics",
    );
    click(&export_btn, &popover, Box::new(export_diagnostics));
    menu.append(&export_btn);
    menu.append(&sep());
    let about_btn = item("help.about_title", "关于 PolyPack", "About PolyPack");
    click(&about_btn, &popover, Box::new(show_about));
    menu.append(&about_btn);
    popover.set_child(Some(&menu));

    let button = gtk::MenuButton::new();
    button.set_icon_name("open-menu-symbolic");
    button.set_popover(Some(&popover));
    button.add_css_class("flat");
    {
        let button = button.clone();
        ctx.bind_fn(move |state| {
            button.set_tooltip_text(Some(&state.t_or("help.menu", "帮助", "Help")));
        });
    }
    button
}

/// 打开日志目录；尚未生成日志时提示。
pub(crate) fn open_log_dir(ctx: &Ctx) {
    let dir = log_dir();
    if dir.is_dir() {
        widgets::open_directory(ctx, &dir);
        return;
    }
    let heading = ctx.t_or("settings.open_log_dir", "打开日志目录", "Open log folder");
    let body = ctx.t_or(
        "settings.logs_dir_missing",
        "日志目录尚未创建（产生日志后自动生成）。",
        "The log folder does not exist yet (it is created once logs are written).",
    );
    let close = ctx.tr("common.close");
    widgets::message(&ctx.window, &heading, &body, &close);
}

/// 导出脱敏诊断包并提示结果（复用设置页的导出实现）。
pub(crate) fn export_diagnostics(ctx: &Ctx) {
    let ctx_done = ctx.clone();
    logs::export_dialog(ctx, move |result| {
        let heading = ctx_done.t_or(
            "settings.export_diagnostics",
            "导出脱敏诊断包",
            "Export redacted diagnostics",
        );
        let body = match result {
            Ok(path) => {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.to_string_lossy().to_string());
                if ctx_done.state.borrow().lang() == "zh" {
                    format!("已导出脱敏诊断包：{name}")
                } else {
                    format!("Redacted diagnostics exported: {name}")
                }
            }
            Err(err) => err,
        };
        let close = ctx_done.tr("common.close");
        widgets::message(&ctx_done.window, &heading, &body, &close);
    });
}

/// 关于对话框：GUI / 内置 CLI 版本、许可协议与仓库链接。
pub(crate) fn show_about(ctx: &Ctx) {
    let heading = ctx.t_or("help.about_title", "关于 PolyPack", "About PolyPack");
    let body = {
        let state = ctx.state.borrow();
        let cli = match (&state.cli_version, &state.cli_version_error) {
            (Some(version), _) => version.clone(),
            (None, Some(err)) => err.clone(),
            (None, None) => state.t_or("common.loading", "正在读取…", "Loading…"),
        };
        let gui = env!("CARGO_PKG_VERSION");
        if state.lang() == "zh" {
            format!(
                "PolyPack 桌面客户端\nGUI 版本：{gui}\n内置 CLI / 引擎版本：{cli}\n许可协议：项目授权条款（LICENSE）\n仓库：{REPO_URL}"
            )
        } else {
            format!(
                "PolyPack desktop app\nGUI version: {gui}\nEmbedded CLI / engine version: {cli}\nLicense: Project License (LICENSE)\nRepository: {REPO_URL}"
            )
        }
    };
    let content = widgets::vbox(10);
    content.append(&widgets::wrap(&body));
    let links = widgets::vbox(4);
    let link = |key: &'static str, zh: &'static str, en: &'static str| {
        let btn = gtk::Button::with_label("");
        btn.add_css_class("flat");
        btn.set_halign(gtk::Align::Start);
        ctx.bind_text_or(&btn, key, zh, en);
        btn
    };
    let repo_btn = link("help.link_repo", "仓库主页", "Repository");
    {
        let ctx_btn = ctx.clone();
        repo_btn.connect_clicked(move |_| common::open_uri(&ctx_btn, REPO_URL));
    }
    let license_btn = link("about.license", "许可协议", "License");
    {
        let ctx_btn = ctx.clone();
        license_btn.connect_clicked(move |_| common::open_uri(&ctx_btn, &license_url()));
    }
    let issues_btn = link("about.issues", "问题反馈", "Report an issue");
    {
        let ctx_btn = ctx.clone();
        issues_btn.connect_clicked(move |_| common::open_uri(&ctx_btn, &issues_url()));
    }
    links.append(&repo_btn);
    links.append(&license_btn);
    links.append(&issues_btn);
    content.append(&links);

    let dialog = adw::AlertDialog::new(Some(&heading), None);
    dialog.set_extra_child(Some(&content));
    let close = ctx.tr("common.close");
    dialog.add_response("close", &close);
    dialog.set_default_response(Some("close"));
    dialog.set_close_response("close");
    dialog.present(Some(&ctx.window));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn help_docs_exist_in_repo_and_urls_are_repo_based() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for doc in HELP_DOCS {
            assert!(
                root.join(doc.path).is_file(),
                "帮助文档路径不存在：{}",
                doc.path
            );
            let url = doc_url(doc.path);
            assert!(url.starts_with(REPO_URL), "链接应基于仓库地址：{url}");
            assert!(url.contains("/blob/main/"));
        }
        assert_eq!(issues_url(), format!("{REPO_URL}/issues"));
        assert_eq!(license_url(), format!("{REPO_URL}/blob/main/LICENSE"));
        assert!(root.join("LICENSE").is_file());
    }
}
