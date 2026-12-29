//! 设置页 · 诊断与数据：导出脱敏诊断包、打开日志 / 配置目录、重置引导与关于信息。

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::applog;
use crate::settings::DOCS_LINKS;
use crate::ui::toolbox::{common, logs};
use crate::ui::{Ctx, widgets};

#[derive(Default)]
struct DiagState {
    notice: Option<String>,
    error: Option<String>,
}

pub(super) fn add(ctx: &Ctx, page: &adw::PreferencesPage) {
    let group = adw::PreferencesGroup::new();
    ctx.bind_text_or(
        &group,
        "settings.group_data",
        "诊断与数据",
        "Diagnostics & data",
    );
    page.add(&group);

    let note = widgets::dim("");
    ctx.bind_text_or(
        &note,
        "settings.diagnostics_note",
        "导出脱敏诊断包包含当前非机密设置快照、GUI / CLI 版本、体检摘要与近期已脱敏日志；不含密钥、环境变量值、凭据或钥匙串数据。",
        "The redacted diagnostics bundle contains a non-secret settings snapshot, GUI/CLI versions, environment-check summary and recent redacted log lines; it never includes secrets, env values, credentials or keyring data.",
    );
    group.add(&note);

    let diag = Rc::new(RefCell::new(DiagState::default()));
    let notice_label = widgets::dim("");
    notice_label.set_visible(false);
    let error_label = widgets::error_label("");
    error_label.set_visible(false);

    let buttons = widgets::vbox(6);
    let row1 = widgets::hbox(8);
    let export_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &export_btn,
        "settings.export_diagnostics",
        "导出脱敏诊断包",
        "Export redacted diagnostics",
    );
    export_btn.add_css_class("suggested");
    let logs_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &logs_btn,
        "settings.open_log_dir",
        "打开日志目录",
        "Open log folder",
    );
    row1.append(&export_btn);
    row1.append(&logs_btn);
    buttons.append(&row1);

    let row2 = widgets::hbox(8);
    let config_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &config_btn,
        "settings.open_config_dir",
        "打开配置目录",
        "Open config folder",
    );
    let reset_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &reset_btn,
        "settings.reset_onboarding",
        "重置引导",
        "Reset onboarding",
    );
    reset_btn.add_css_class("destructive");
    row2.append(&config_btn);
    row2.append(&reset_btn);
    buttons.append(&row2);
    group.add(&buttons);
    group.add(&notice_label);
    group.add(&error_label);

    let paths_label = widgets::dim("");
    group.add(&paths_label);

    {
        let ctx_btn = ctx.clone();
        let diag = diag.clone();
        export_btn.connect_clicked(move |_| {
            let ctx_done = ctx_btn.clone();
            let diag_done = diag.clone();
            logs::export_dialog(&ctx_btn, move |result| {
                {
                    let mut slot = diag_done.borrow_mut();
                    match result {
                        Ok(path) => {
                            let name = path
                                .file_name()
                                .map(|name| name.to_string_lossy().to_string())
                                .unwrap_or_else(|| path.to_string_lossy().to_string());
                            slot.notice = Some(if ctx_done.state.borrow().lang() == "zh" {
                                format!("已导出脱敏诊断包：{name}")
                            } else {
                                format!("Redacted diagnostics exported: {name}")
                            });
                            slot.error = None;
                        }
                        Err(err) => {
                            slot.notice = None;
                            slot.error = Some(err);
                        }
                    }
                }
                ctx_done.refresh();
            });
        });
    }
    {
        let ctx_btn = ctx.clone();
        let diag = diag.clone();
        logs_btn.connect_clicked(move |_| {
            let dir = log_dir();
            if dir.is_dir() {
                widgets::open_directory(&ctx_btn, &dir);
                return;
            }
            {
                let mut slot = diag.borrow_mut();
                slot.notice = Some(ctx_btn.t_or(
                    "settings.logs_dir_missing",
                    "日志目录尚未创建（产生日志后自动生成）。",
                    "The log folder does not exist yet (it is created once logs are written).",
                ));
                slot.error = None;
            }
            ctx_btn.refresh();
        });
    }
    {
        let ctx_btn = ctx.clone();
        let diag = diag.clone();
        config_btn.connect_clicked(move |_| {
            let dir = config_dir(&ctx_btn);
            if dir.is_dir() {
                widgets::open_directory(&ctx_btn, &dir);
                return;
            }
            {
                let mut slot = diag.borrow_mut();
                slot.notice = Some(ctx_btn.t_or(
                    "settings.config_dir_missing",
                    "配置目录尚未创建（保存设置后自动生成）。",
                    "The config folder does not exist yet (it is created once settings are saved).",
                ));
                slot.error = None;
            }
            ctx_btn.refresh();
        });
    }
    {
        let ctx_btn = ctx.clone();
        let diag = diag.clone();
        reset_btn.connect_clicked(move |_| {
            let heading = ctx_btn.t_or("settings.reset_onboarding_title", "重置首次引导？", "Reset onboarding?");
            let body = ctx_btn.t_or(
                "settings.reset_onboarding_body",
                "重置后首次引导不会立即弹出，将在下次启动应用时生效；其他设置与最近项目保持不变。",
                "The onboarding wizard will not open immediately; it takes effect on next launch. Other settings and recent projects stay intact.",
            );
            let confirm_label = ctx_btn.t_or("settings.reset_onboarding_confirm", "重置", "Reset");
            let cancel_label = ctx_btn.tr("common.cancel");
            let ctx_confirm = ctx_btn.clone();
            let diag_confirm = diag.clone();
            widgets::confirm(
                &ctx_btn.window,
                &heading,
                &body,
                &confirm_label,
                &cancel_label,
                true,
                move || {
                    let result = ctx_confirm.update_settings(|settings| {
                        settings.onboarding_done = false;
                    });
                    {
                        let mut slot = diag_confirm.borrow_mut();
                        match result {
                            Ok(()) => {
                                slot.notice = Some(ctx_confirm.t_or(
                                    "settings.reset_onboarding_done",
                                    "已重置首次引导，下次启动应用时生效。",
                                    "Onboarding reset; it takes effect on next launch.",
                                ));
                                slot.error = None;
                            }
                            Err(err) => {
                                slot.notice = None;
                                slot.error = Some(err);
                            }
                        }
                    }
                    ctx_confirm.refresh();
                },
            );
        });
    }

    // 关于（折叠在诊断与数据组内）
    let about_exp = gtk::Expander::new(None);
    {
        let exp = about_exp.clone();
        ctx.bind_fn(move |state| {
            exp.set_label(Some(&state.t_or("settings.about", "关于", "About")))
        });
    }
    let about_box = widgets::vbox(8);
    let gui_row = adw::ActionRow::new();
    ctx.bind_text(&gui_row, "settings.gui_version");
    gui_row.set_subtitle(env!("CARGO_PKG_VERSION"));
    gui_row.set_subtitle_selectable(true);
    about_box.append(&gui_row);
    let cli_row = adw::ActionRow::new();
    ctx.bind_text(&cli_row, "settings.cli_version");
    cli_row.set_subtitle_selectable(true);
    about_box.append(&cli_row);
    let cli_path_row = adw::ActionRow::new();
    ctx.bind_text_or(&cli_path_row, "settings.cli_path", "CLI 路径", "CLI path");
    cli_path_row.set_subtitle_selectable(true);
    about_box.append(&cli_path_row);

    let links_box = widgets::vbox(4);
    for link in DOCS_LINKS {
        let btn = gtk::Button::with_label("");
        ctx.bind_text_or(&btn, link.key, link.zh, link.en);
        btn.set_halign(gtk::Align::Start);
        let ctx_btn = ctx.clone();
        btn.connect_clicked(move |_| common::open_uri(&ctx_btn, link.url));
        links_box.append(&btn);
    }
    about_box.append(&links_box);
    about_exp.set_child(Some(&about_box));
    about_exp.set_expanded(false);
    group.add(&about_exp);

    ctx.register(move |state| {
        let snapshot = diag.borrow();
        let notice = snapshot.notice.clone().unwrap_or_default();
        notice_label.set_text(&notice);
        notice_label.set_visible(!notice.is_empty());
        let error = snapshot.error.clone().unwrap_or_default();
        error_label.set_text(&crate::ui::diagnostics::scrub_state(state, &error));
        error_label.set_visible(!error.is_empty());
        drop(snapshot);

        let log_path = applog::scrub_text(&applog::default_log_path().to_string_lossy(), None);
        let config_path = applog::scrub_text(
            &state.settings_path.to_string_lossy(),
            state.project.as_ref().map(|project| project.root.as_path()),
        );
        paths_label.set_text(&format!(
            "{}: {log_path}\n{}: {config_path}",
            state.t_or("settings.log_file", "日志文件", "Log file"),
            state.t_or("settings.config_file", "设置文件", "Settings file"),
        ));

        let cli_text = if let Some(version) = &state.cli_version {
            version.clone()
        } else if let Some(err) = &state.cli_version_error {
            err.clone()
        } else {
            state.t_or("common.loading", "正在读取…", "Loading…")
        };
        cli_row.set_subtitle(&crate::ui::diagnostics::scrub_state(state, &cli_text));
        let path_text = match &state.sidecar {
            Ok(sidecar) => sidecar.path().display().to_string(),
            Err(err) => err.clone(),
        };
        cli_path_row.set_subtitle(&crate::ui::diagnostics::scrub_state(state, &path_text));
    });
}

pub(crate) fn log_dir() -> PathBuf {
    applog::default_log_path()
        .parent()
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn config_dir(ctx: &Ctx) -> PathBuf {
    ctx.state
        .borrow()
        .settings_path
        .parent()
        .map(PathBuf::from)
        .unwrap_or_default()
}
