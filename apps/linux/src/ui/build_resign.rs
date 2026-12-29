//! 高级模式「独立重签」面板：调用 `polypack retry --from sign`，解析 retry-plan / retry-signed / failed。

use adw::gio;
use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::retry::{
    RetryFailure, RetryOutcome, RetrySignRequest, RetrySignState, RetryStatus, retry_sign_args,
};
use crate::sidecar::CancelHandle;
use crate::ui::stream::{self, StreamSpec};
use crate::ui::{Ctx, widgets};

use super::build::BuildShared;

#[derive(Clone)]
pub(crate) struct ResignWidgets {
    pub target: gtk::Entry,
    pub input: gtk::Entry,
    pub input_browse: gtk::Button,
    pub output: gtk::Entry,
    pub output_browse: gtk::Button,
    pub credential: gtk::Entry,
    pub run_btn: gtk::Button,
    pub cancel_btn: gtk::Button,
    pub status: gtk::Label,
    pub result_box: gtk::Box,
}

#[derive(Clone, Default)]
pub(crate) struct ResignUi {
    pub active: bool,
    pub cancelling: bool,
    pub cancel: Option<CancelHandle>,
    pub state: RetrySignState,
    pub outcome: Option<RetryOutcome>,
}

/// 构建「独立重签」面板控件（信号在 [`wire_resign`] 中接线）。
pub(crate) fn build_panel(ctx: &Ctx) -> (ResignWidgets, gtk::Widget) {
    let panel = widgets::vbox(8);
    let title = widgets::section(&ctx.t_or("build.resign", "独立重签", "Re-sign standalone"));
    ctx.bind_text_or(&title, "build.resign", "独立重签", "Re-sign standalone");
    panel.append(&title);
    let hint = widgets::dim(&ctx.t_or(
        "build.resign_hint",
        "仅 Android 支持 --from sign；凭据覆盖支持 env:VAR / keyring[:条目] / vault[:条目]，留空沿用签名档案。",
        "Only Android supports --from sign; credential override accepts env:VAR / keyring[:entry] / vault[:entry]; leave empty to use the signing profile.",
    ));
    hint.set_wrap(true);
    ctx.bind_text_or(
        &hint,
        "build.resign_hint",
        "仅 Android 支持 --from sign；凭据覆盖支持 env:VAR / keyring[:条目] / vault[:条目]，留空沿用签名档案。",
        "Only Android supports --from sign; credential override accepts env:VAR / keyring[:entry] / vault[:entry]; leave empty to use the signing profile.",
    );
    panel.append(&hint);

    let grid = gtk::Grid::new();
    grid.set_column_spacing(8);
    grid.set_row_spacing(6);
    grid.set_hexpand(true);

    let target = gtk::Entry::new();
    target.set_text("android");
    target.set_hexpand(true);
    let target_label = gtk::Label::new(Some(&ctx.t_or("targets.id", "目标", "Target")));
    target_label.set_xalign(0.0);
    grid.attach(&target_label, 0, 0, 1, 1);
    grid.attach(&target, 1, 0, 1, 1);

    let input = gtk::Entry::new();
    input.set_hexpand(true);
    let input_label = gtk::Label::new(Some(&ctx.t_or(
        "build.resign_input",
        "未签名 APK",
        "Unsigned APK",
    )));
    input_label.set_xalign(0.0);
    let input_browse = gtk::Button::with_label(&ctx.t_or("build.choose", "选择…", "Choose…"));
    let input_row = widgets::hbox(6);
    input_row.append(&input);
    input_row.append(&input_browse);
    grid.attach(&input_label, 0, 1, 1, 1);
    grid.attach(&input_row, 1, 1, 1, 1);

    let output = gtk::Entry::new();
    output.set_hexpand(true);
    let output_label = gtk::Label::new(Some(&ctx.t_or(
        "build.resign_output",
        "签名后输出",
        "Signed output",
    )));
    output_label.set_xalign(0.0);
    let output_browse = gtk::Button::with_label(&ctx.t_or("build.choose", "选择…", "Choose…"));
    let output_row = widgets::hbox(6);
    output_row.append(&output);
    output_row.append(&output_browse);
    grid.attach(&output_label, 0, 2, 1, 1);
    grid.attach(&output_row, 1, 2, 1, 1);

    let credential = gtk::Entry::new();
    credential.set_hexpand(true);
    credential.set_placeholder_text(Some(&ctx.t_or(
        "build.resign_credential_placeholder",
        "env:VAR | keyring[:条目] | vault[:条目]",
        "env:VAR | keyring[:entry] | vault[:entry]",
    )));
    let credential_label = gtk::Label::new(Some(&ctx.t_or(
        "build.resign_credential",
        "凭据覆盖（可选）",
        "Credential override (optional)",
    )));
    credential_label.set_xalign(0.0);
    grid.attach(&credential_label, 0, 3, 1, 1);
    grid.attach(&credential, 1, 3, 1, 1);
    panel.append(&grid);

    let actions = widgets::hbox(8);
    let run_btn = gtk::Button::with_label(&ctx.t_or("build.resign_run", "重签 APK", "Re-sign APK"));
    run_btn.add_css_class("suggested");
    let cancel_btn = gtk::Button::with_label(&ctx.tr("common.cancel"));
    ctx.bind_text(&cancel_btn, "common.cancel");
    cancel_btn.set_sensitive(false);
    actions.append(&run_btn);
    actions.append(&cancel_btn);
    panel.append(&actions);

    let status = widgets::dim("");
    panel.append(&status);
    let result_box = widgets::vbox(6);
    panel.append(&result_box);

    (
        ResignWidgets {
            target,
            input,
            input_browse,
            output,
            output_browse,
            credential,
            run_btn,
            cancel_btn,
            status,
            result_box,
        },
        panel.upcast(),
    )
}

/// 接线文件选择、运行与取消按钮。
pub(crate) fn wire_resign(shared: &BuildShared) {
    let ctx = &shared.ctx;
    {
        let ctx = ctx.clone();
        let input = shared.resign.input.clone();
        shared.resign.input_browse.connect_clicked(move |_| {
            let dialog = gtk::FileDialog::new();
            dialog.set_title(&ctx.t_or("build.resign_input", "未签名 APK", "Unsigned APK"));
            dialog.set_modal(true);
            let input = input.clone();
            dialog.open(
                Some(&ctx.window),
                None::<&gio::Cancellable>,
                move |result| {
                    if let Ok(file) = result
                        && let Some(path) = file.path()
                    {
                        input.set_text(&path.display().to_string());
                    }
                },
            );
        });
    }
    {
        let ctx = ctx.clone();
        let output = shared.resign.output.clone();
        shared.resign.output_browse.connect_clicked(move |_| {
            let dialog = gtk::FileDialog::new();
            dialog.set_title(&ctx.t_or("build.resign_output", "签名后输出", "Signed output"));
            dialog.set_initial_name(Some("signed.apk"));
            dialog.set_modal(true);
            let output = output.clone();
            dialog.save(
                Some(&ctx.window),
                None::<&gio::Cancellable>,
                move |result| {
                    if let Ok(file) = result
                        && let Some(path) = file.path()
                    {
                        output.set_text(&path.display().to_string());
                    }
                },
            );
        });
    }
    {
        let shared_run = shared.clone();
        shared
            .resign
            .run_btn
            .connect_clicked(move |_| shared_run.run_resign());
    }
    {
        let shared_cancel = shared.clone();
        shared.resign.cancel_btn.connect_clicked(move |_| {
            let handle = shared_cancel.resign_ui.borrow().cancel.clone();
            if let Some(handle) = handle {
                handle.cancel();
            }
            shared_cancel.resign_ui.borrow_mut().cancelling = true;
            shared_cancel.resign.cancel_btn.set_sensitive(false);
            shared_cancel
                .resign
                .status
                .set_text(&shared_cancel.ctx.tr("state.cancelled"));
        });
    }
}

fn entry_text(entry: &gtk::Entry) -> Option<String> {
    let text = entry.text().trim().to_string();
    (!text.is_empty()).then_some(text)
}

impl BuildShared {
    pub(crate) fn run_resign(&self) {
        if self.resign_ui.borrow().active {
            return;
        }
        let Some(project) = self.ctx.state.borrow().project.clone() else {
            let heading = self.ctx.tr("error.title");
            self.ctx.show_message(
                &heading,
                &self.ctx.t_or(
                    "build.no_project",
                    "请先打开工程。",
                    "Open a project first.",
                ),
            );
            return;
        };
        if !self.ctx.require_saved_project() {
            return;
        }
        let sidecar = match self.ctx.sidecar() {
            Ok(sidecar) => sidecar,
            Err(err) => {
                self.ctx.show_message(&self.ctx.tr("error.title"), &err);
                return;
            }
        };
        let Some(token) = self.ctx.begin_task("polypack retry --from sign") else {
            return;
        };
        let generation = self.ctx.project_generation();
        let selected_member = self.selected_member.borrow().clone();
        let request = RetrySignRequest {
            config: project.config_path.display().to_string(),
            target: self.resign.target.text().trim().to_string(),
            input: entry_text(&self.resign.input),
            out: entry_text(&self.resign.output),
            credential: entry_text(&self.resign.credential),
            workspace: project.summary.is_workspace && selected_member.is_none(),
            app: if project.summary.is_workspace {
                selected_member
            } else {
                None
            },
        };
        let args = retry_sign_args(&request);
        {
            let mut ui = self.resign_ui.borrow_mut();
            ui.active = true;
            ui.cancelling = false;
            ui.cancel = None;
            ui.state = RetrySignState::default();
            ui.outcome = None;
        }
        self.render_resign_result();
        let (env, extra_path) = self.ctx.env_and_path();
        let resign_ui = self.resign_ui.clone();
        let resign_ui_events = self.resign_ui.clone();
        let shared = self.clone();
        let ctx_event = self.ctx.clone();
        let ctx_done = self.ctx.clone();
        let token_done = token.clone();
        let result = stream::start_stream(
            &self.ctx.cancels,
            &sidecar,
            StreamSpec {
                args: &args,
                cwd: Some(&project.root),
                env: &env,
                extra_path: &extra_path,
            },
            move |event| {
                if ctx_event.project_is_current(generation) {
                    resign_ui_events.borrow_mut().state.apply(&event);
                }
            },
            move |outcome| {
                let current = ctx_done.project_is_current(generation);
                let mut ui = resign_ui.borrow_mut();
                let cancelled = outcome.cancelled
                    || ui
                        .cancel
                        .as_ref()
                        .is_some_and(crate::sidecar::CancelHandle::is_cancelled);
                ui.active = false;
                ui.cancelling = false;
                ui.cancel = None;
                if current {
                    let finished = ui.state.finish(
                        outcome.success && !cancelled,
                        outcome.code,
                        &outcome.stderr,
                        cancelled,
                    );
                    ui.outcome = Some(finished);
                } else {
                    ui.state = RetrySignState::default();
                    ui.outcome = None;
                }
                drop(ui);
                ctx_done.end_task(&token_done);
                shared.render_resign_result();
            },
        );
        match result {
            Ok(handle) => {
                self.resign_ui.borrow_mut().cancel = Some(handle);
            }
            Err(err) => {
                {
                    let mut ui = self.resign_ui.borrow_mut();
                    ui.active = false;
                    if self.ctx.project_is_current(generation) {
                        ui.outcome = Some(RetryOutcome {
                            status: RetryStatus::Failed,
                            failure: Some(RetryFailure {
                                code: None,
                                message: err,
                                hint: None,
                            }),
                            stderr_tail: String::new(),
                        });
                    }
                }
                self.ctx.end_task(&token);
                self.render_resign_result();
            }
        }
    }
}
