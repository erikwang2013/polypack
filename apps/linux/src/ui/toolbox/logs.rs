//! 工具箱 · 应用日志：最近日志滚动视图、复制、打开日志目录与导出脱敏诊断包。

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::gio;
use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::applog::{
    self, DiagnosticsInput, DiagnosticsSettings, build_diagnostics, read_disk_tail,
};
use crate::settings::format_path_sources;
use crate::toolbox::CliFailure;
use crate::ui::{Ctx, spawn_job, widgets};

use super::common;

#[derive(Default)]
struct LogsState {
    lines: Vec<String>,
    notice: Option<String>,
    failure: Option<CliFailure>,
}

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let root = widgets::vbox(12);
    root.set_margin_top(12);
    root.set_margin_bottom(12);
    root.set_margin_start(12);
    root.set_margin_end(12);
    root.set_hexpand(true);

    let title = widgets::heading("");
    ctx.bind_text_or(&title, "toolbox.logs", "应用日志", "Application logs");
    root.append(&title);
    let note = widgets::dim("");
    ctx.bind_text_or(
        &note,
        "toolbox.logs_note",
        "日志在写入前已脱敏：剥离工程 / 家目录绝对路径并清洗疑似机密值；仅记录 GUI 动作与 sidecar argv（不含环境变量值），不包含密钥链数据。",
        "Log lines are redacted before storage: project/home absolute paths are stripped and secret-looking values scrubbed; only GUI actions and sidecar argv are recorded (no env values, no keyring data).",
    );
    root.append(&note);

    let path_line = format!(
        "{}: {}",
        ctx.t_or("toolbox.logs_path", "日志文件", "Log file"),
        applog::scrub_text(&applog::default_log_path().to_string_lossy(), None)
    );
    root.append(&widgets::dim(&path_line));

    let buttons = widgets::hbox(8);
    let refresh_btn = gtk::Button::with_label("");
    ctx.bind_text(&refresh_btn, "common.refresh");
    let copy_btn = gtk::Button::with_label("");
    ctx.bind_text_or(&copy_btn, "toolbox.logs_copy", "复制日志", "Copy logs");
    let export_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &export_btn,
        "settings.export_diagnostics",
        "导出脱敏诊断包",
        "Export redacted diagnostics",
    );
    let open_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &open_btn,
        "help.open_logs",
        "打开日志目录",
        "Open log folder",
    );
    buttons.append(&refresh_btn);
    buttons.append(&copy_btn);
    buttons.append(&export_btn);
    buttons.append(&open_btn);
    root.append(&buttons);

    let results = widgets::vbox(8);
    root.append(&results);

    let view = widgets::text_view(true);
    let scroller = widgets::scrolled_text(&view, 240);
    scroller.set_max_content_height(380);
    root.append(&scroller);

    let initial: Vec<String> = applog::recent_lines(applog::DISK_TAIL_LINES)
        .iter()
        .map(|line| applog::scrub_text(line, None))
        .collect();
    let state = Rc::new(RefCell::new(LogsState {
        lines: initial,
        notice: None,
        failure: None,
    }));

    {
        let ctx_btn = ctx.clone();
        let state = state.clone();
        refresh_btn.connect_clicked(move |_| {
            let lines: Vec<String> = applog::recent_lines(applog::DISK_TAIL_LINES)
                .iter()
                .map(|line| applog::scrub_text(line, None))
                .collect();
            {
                let mut slot = state.borrow_mut();
                slot.lines = lines;
                slot.notice = None;
                slot.failure = None;
            }
            ctx_btn.refresh();
        });
    }
    {
        let ctx_btn = ctx.clone();
        let state = state.clone();
        copy_btn.connect_clicked(move |_| {
            let lines = state.borrow().lines.join("\n");
            ctx_btn.window.clipboard().set_text(&lines);
            {
                let mut slot = state.borrow_mut();
                slot.notice =
                    Some(ctx_btn.t_or("toolbox.logs_copied", "已复制日志。", "Logs copied."));
                slot.failure = None;
            }
            ctx_btn.refresh();
        });
    }
    {
        let ctx_btn = ctx.clone();
        let state = state.clone();
        open_btn.connect_clicked(move |_| {
            let dir = applog::default_log_path()
                .parent()
                .map(PathBuf::from)
                .unwrap_or_default();
            if dir.is_dir() {
                widgets::open_directory(&ctx_btn, &dir);
                return;
            }
            {
                let mut slot = state.borrow_mut();
                slot.notice = Some(ctx_btn.t_or(
                    "toolbox.logs_no_dir",
                    "日志目录尚未创建（产生日志后自动生成）。",
                    "The log folder does not exist yet (it is created once logs are written).",
                ));
                slot.failure = None;
            }
            ctx_btn.refresh();
        });
    }
    {
        let ctx_btn = ctx.clone();
        let state = state.clone();
        export_btn.connect_clicked(move |_| {
            let ctx_done = ctx_btn.clone();
            let state_done = state.clone();
            export_dialog(&ctx_btn, move |result| {
                {
                    let mut slot = state_done.borrow_mut();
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
                            slot.failure = None;
                        }
                        Err(err) => {
                            slot.notice = None;
                            slot.failure = Some(common::local_failure(err));
                        }
                    }
                }
                ctx_done.refresh();
            });
        });
    }

    let ctx_render = ctx.clone();
    let state_render = state.clone();
    let copy_render = copy_btn.clone();
    let open_render = open_btn.clone();
    ctx.register(move |app| {
        let lines = state_render.borrow().lines.clone();
        let text = if lines.is_empty() {
            app.t_or("toolbox.logs_empty", "暂无日志。", "No log lines yet.")
        } else {
            lines.join("\n")
        };
        widgets::set_buffer_text(&view, &text);
        let buffer = view.buffer();
        let mut iter = buffer.end_iter();
        view.scroll_to_iter(&mut iter, 0.0, true, 0.0, 1.0);
        copy_render.set_sensitive(!lines.is_empty());
        let log_dir = applog::default_log_path()
            .parent()
            .map(PathBuf::from)
            .unwrap_or_default();
        open_render.set_sensitive(log_dir.is_dir());
        widgets::clear_box(&results);
        let snapshot = state_render.borrow();
        if let Some(notice) = &snapshot.notice {
            common::append_notice(&ctx_render, &results, "", notice);
        }
        if let Some(failure) = &snapshot.failure {
            common::append_failure(
                &ctx_render,
                &results,
                "日志操作失败",
                "Log action failed",
                failure,
                None,
            );
        }
        drop(snapshot);
    });

    root.upcast()
}

type DoneCallback = Box<dyn FnOnce(Result<PathBuf, String>)>;

/// 保存对话框 + 后台写入脱敏诊断包；完成后在完成 / 异常回调中给出路径或错误。
pub(crate) fn export_dialog(ctx: &Ctx, on_done: impl FnOnce(Result<PathBuf, String>) + 'static) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title(&ctx.t_or(
        "settings.export_diagnostics",
        "导出脱敏诊断包",
        "Export redacted diagnostics",
    ));
    dialog.set_initial_name(Some("polypack-diagnostics.json"));
    dialog.set_modal(true);
    let ctx_save = ctx.clone();
    let callback: Rc<RefCell<Option<DoneCallback>>> =
        Rc::new(RefCell::new(Some(Box::new(on_done))));
    dialog.save(
        Some(&ctx.window),
        None::<&gio::Cancellable>,
        move |result| {
            let Ok(file) = result else {
                return;
            };
            let Some(path) = file.path() else {
                return;
            };
            let text = build_bundle(&ctx_save);
            let path_job = path.clone();
            let done_cb = callback.clone();
            let fail_cb = callback.clone();
            let ctx_fail = ctx_save.clone();
            spawn_job(
                move || {
                    applog::write_export(&path_job, &text)?;
                    Ok(path_job)
                },
                move |result| {
                    if let Some(done) = done_cb.borrow_mut().take() {
                        done(result);
                    }
                },
                move || {
                    if let Some(done) = fail_cb.borrow_mut().take() {
                        done(Err(common::job_failed(&ctx_fail).message));
                    }
                },
            );
        },
    );
}

pub(crate) fn build_bundle(ctx: &Ctx) -> String {
    let state = ctx.state.borrow();
    let cli_version = state.cli_version.clone();
    let doctor = state.doctor.clone();
    let lang = state.settings.lang.clone();
    let effective_lang = state.settings.effective_lang().to_string();
    let theme = state.settings.theme.clone();
    let mode = state.settings.mode.clone();
    let notifications = state.settings.notifications;
    let default_profile = state.settings.default_profile.clone();
    let startup = state.settings.startup.clone();
    let update_channel = state.settings.update_channel.clone();
    let extra_path = state.settings.extra_path.clone();
    let env_keys: Vec<String> = state.settings.env_overrides.keys().cloned().collect();
    let root = state.project.as_ref().map(|project| project.root.clone());
    drop(state);
    let baseline_path = std::env::var("PATH").unwrap_or_default();
    let path_sources = format_path_sources(&baseline_path, &extra_path, &effective_lang);
    let entries = applog::entries();
    let disk_lines = read_disk_tail(&applog::default_log_path(), applog::DISK_TAIL_LINES);
    let input = DiagnosticsInput {
        app_version: env!("CARGO_PKG_VERSION"),
        cli_version: cli_version.as_deref(),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        settings: DiagnosticsSettings {
            lang: &lang,
            effective_lang: &effective_lang,
            theme: &theme,
            mode: &mode,
            notifications,
            default_profile: &default_profile,
            startup: &startup,
            update_channel: &update_channel,
            extra_path: &extra_path,
            env_override_keys: &env_keys,
            path_sources: &path_sources,
        },
        doctor: doctor.as_ref(),
        entries: &entries,
        disk_lines: &disk_lines,
        root: root.as_deref(),
    };
    build_diagnostics(&input)
}
