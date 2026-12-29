//! 「新建 / 检查 / 摘要」工具页：脚手架生成、工程检查与 wasm blake3 摘要（本地异步）。

use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::ui::{Ctx, widgets};

use super::tools_cards::{
    append_check_report, append_digest_report, append_new_report, fallback_title,
};
use super::tools_run::{check_clicked, digest_clicked, new_clicked};
use super::{PluginsShared, RunKind, ToolKind, ToolOutput, cards, pick_file, pick_folder, run};

pub(crate) struct ToolsPage {
    pub(crate) new_id: gtk::Entry,
    pub(crate) new_dir: gtk::Entry,
    pub(crate) new_force: gtk::CheckButton,
    pub(crate) new_btn: gtk::Button,
    pub(crate) check_dir: gtk::Entry,
    pub(crate) check_btn: gtk::Button,
    pub(crate) digest_path: gtk::Entry,
    pub(crate) digest_btn: gtk::Button,
    pub(crate) cancel_btn: gtk::Button,
    pub(crate) error_label: gtk::Label,
    pub(crate) status_label: gtk::Label,
    pub(crate) output_box: gtk::Box,
}

fn picker_row(
    ctx: &Ctx,
    parent: &gtk::Box,
    label_key: &'static str,
    zh: &'static str,
    en: &'static str,
    placeholder: &str,
    is_file: bool,
) -> gtk::Entry {
    let title = ctx.t_or(label_key, zh, en);
    parent.append(&widgets::section(&title));
    let row = widgets::hbox(6);
    let entry = gtk::Entry::new();
    entry.set_hexpand(true);
    entry.set_placeholder_text(Some(placeholder));
    let chooser_label = if is_file {
        ctx.t_or("plugins.choose_file", "选择文件…", "Choose file…")
    } else {
        ctx.tr("common.choose_folder")
    };
    let btn = gtk::Button::with_label(&chooser_label);
    row.append(&entry);
    row.append(&btn);
    let ctx_pick = ctx.clone();
    let entry_pick = entry.clone();
    btn.connect_clicked(move |_| {
        if is_file {
            pick_file(&ctx_pick, &title, &entry_pick);
        } else {
            pick_folder(&ctx_pick, &title, &entry_pick);
        }
    });
    parent.append(&row);
    entry
}

pub(crate) fn build(ctx: &Ctx) -> (gtk::Widget, ToolsPage) {
    let root = widgets::vbox(8);
    root.set_margin_top(12);
    root.set_margin_bottom(12);
    root.set_margin_start(4);
    root.set_margin_end(4);

    root.append(&widgets::section(&ctx.t_or(
        "plugins.new",
        "新建插件",
        "New plugin",
    )));
    root.append(&widgets::section(&ctx.t_or(
        "plugins.new_id",
        "插件 id（kebab-case，≤64）",
        "Plugin id (kebab-case, <=64)",
    )));
    let new_id = gtk::Entry::new();
    new_id.set_placeholder_text(Some("my-plugin"));
    root.append(&new_id);
    let new_dir = picker_row(
        ctx,
        &root,
        "plugins.new_dir",
        "目标目录（可选，缺省为当前基准目录下的 <id>）",
        "Target dir (optional, default <id> under the current base dir)",
        "留空使用 <id>",
        false,
    );
    let new_force = gtk::CheckButton::with_label(&ctx.t_or(
        "plugins.new_force",
        "强制覆盖（--force；目标目录非空时会覆盖现有文件）",
        "Force (--force; overwrites existing files when the target dir is non-empty)",
    ));
    root.append(&new_force);
    root.append(&widgets::dim(&ctx.t_or(
        "plugins.new_warning",
        "目标目录非空且未勾选强制时会报 E_INIT_0001，不会写入任何文件。",
        "A non-empty target dir without Force fails with E_INIT_0001 and writes nothing.",
    )));
    let new_btn =
        gtk::Button::with_label(&ctx.t_or("plugins.new_action", "新建插件", "Create plugin"));
    new_btn.add_css_class("suggested-action");
    new_btn.set_halign(gtk::Align::Start);
    root.append(&new_btn);

    root.append(&widgets::section(&ctx.t_or(
        "plugins.check",
        "检查插件工程",
        "Check plugin project",
    )));
    let check_dir = picker_row(
        ctx,
        &root,
        "plugins.check_dir",
        "插件工程目录（含脚手架文件与 wit）",
        "Plugin project dir (scaffold files and wit)",
        "插件工程目录",
        false,
    );
    let check_btn = gtk::Button::with_label(&ctx.t_or(
        "plugins.check_action",
        "检查插件工程",
        "Check plugin project",
    ));
    check_btn.set_halign(gtk::Align::Start);
    root.append(&check_btn);

    root.append(&widgets::section(&ctx.t_or(
        "plugins.digest",
        "计算摘要",
        "Digest",
    )));
    let digest_path = picker_row(
        ctx,
        &root,
        "plugins.digest_path",
        "wasm 文件（dist/plugin.wasm）",
        "wasm file (dist/plugin.wasm)",
        "/path/to/plugin.wasm",
        true,
    );
    let digest_btn =
        gtk::Button::with_label(&ctx.t_or("plugins.digest_action", "计算摘要", "Compute digest"));
    digest_btn.set_halign(gtk::Align::Start);
    root.append(&digest_btn);

    let actions = widgets::hbox(8);
    let cancel_btn = gtk::Button::with_label(&ctx.tr("common.cancel"));
    cancel_btn.set_sensitive(false);
    actions.append(&cancel_btn);
    root.append(&actions);
    let status_label = widgets::dim("");
    root.append(&status_label);
    let error_label = widgets::error_label("");
    error_label.set_visible(false);
    root.append(&error_label);
    let output_box = widgets::vbox(8);
    root.append(&output_box);

    let scrolled = widgets::scrolled(&root, true);
    let page = ToolsPage {
        new_id,
        new_dir,
        new_force,
        new_btn,
        check_dir,
        check_btn,
        digest_path,
        digest_btn,
        cancel_btn,
        error_label,
        status_label,
        output_box,
    };
    (scrolled.upcast(), page)
}

pub(crate) fn wire(shared: &Rc<PluginsShared>) {
    let page = &shared.page.tools;
    {
        let shared = shared.clone();
        let btn = page.new_btn.clone();
        btn.connect_clicked(move |_| new_clicked(&shared));
    }
    {
        let shared = shared.clone();
        let btn = page.check_btn.clone();
        btn.connect_clicked(move |_| check_clicked(&shared));
    }
    {
        let shared = shared.clone();
        let btn = page.digest_btn.clone();
        btn.connect_clicked(move |_| digest_clicked(&shared));
    }
    {
        let shared = shared.clone();
        let btn = page.cancel_btn.clone();
        btn.connect_clicked(move |_| run::cancel(&shared, RunKind::Tools));
    }
}

pub(crate) fn render(shared: &Rc<PluginsShared>, state: &crate::ui::AppState) {
    let ctx = &shared.ctx;
    let page = &shared.page.tools;
    let running = shared.tools_running.borrow().active;
    let cancelling = shared.tools_running.borrow().cancelling;
    let (op, error, output) = {
        let st = shared.tools_state.borrow();
        (st.op, st.error.clone(), st.output.clone())
    };
    page.new_btn.set_sensitive(!running);
    page.check_btn.set_sensitive(!running);
    page.digest_btn.set_sensitive(!running);
    page.cancel_btn.set_sensitive(running && !cancelling);
    let status = if running {
        let busy = match op {
            Some(ToolKind::New) => state.t_or(
                "plugins.running_new",
                "正在新建插件脚手架…",
                "Creating plugin scaffold…",
            ),
            Some(ToolKind::Check) => state.t_or(
                "plugins.running_check",
                "正在检查插件工程…",
                "Checking plugin project…",
            ),
            Some(ToolKind::Digest) => state.t_or(
                "plugins.running_digest",
                "正在计算 blake3 摘要…",
                "Computing blake3 digest…",
            ),
            None => state.t_or("plugins.running", "正在运行…", "Running…"),
        };
        if cancelling {
            format!(
                "{busy} {}",
                state.t_or("plugins.cancelling", "正在取消…", "Cancelling…")
            )
        } else {
            busy
        }
    } else {
        state.t_or(
            "plugins.tools_idle",
            "就绪：工具只读写本地文件；检查不会构建，摘要不会执行 wasm。",
            "Ready: tools use local files only; check does not build and digest does not execute wasm.",
        )
    };
    page.status_label.set_text(&status);
    match &error {
        Some(err) => {
            page.error_label
                .set_text(&crate::ui::diagnostics::scrub_state(state, err));
            page.error_label.set_visible(true);
        }
        None => {
            page.error_label.set_visible(false);
            page.error_label.set_text("");
        }
    }
    widgets::clear_box(&page.output_box);
    match &output {
        Some(ToolOutput::New(report)) => append_new_report(ctx, &page.output_box, report),
        Some(ToolOutput::Check(report, failure)) => {
            append_check_report(ctx, &page.output_box, report);
            if let Some(finished) = failure {
                cards::append_finished(
                    ctx,
                    &page.output_box,
                    finished,
                    "插件工程检查失败",
                    "Plugin project check failed",
                );
            }
        }
        Some(ToolOutput::Digest(report)) => append_digest_report(ctx, &page.output_box, report),
        Some(ToolOutput::Failed { kind, finished }) => {
            let (zh, en) = fallback_title(*kind);
            cards::append_finished(ctx, &page.output_box, finished, zh, en);
        }
        None => {}
    }
}
