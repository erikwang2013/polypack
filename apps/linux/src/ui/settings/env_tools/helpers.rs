//! 环境覆盖行的共享小部件辅助：状态文本、输入绑定、路径选择与多行文本读取。

use std::cell::Cell;
use std::rc::Rc;

use adw::gio;
use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::settings::ValueKind;
use crate::ui::Ctx;

pub(super) fn row_status_text(zh: bool, value: &str) -> &'static str {
    if value.trim().is_empty() {
        if zh { "继承" } else { "Inherited" }
    } else if zh {
        "应用覆盖"
    } else {
        "Override"
    }
}

pub(super) fn wire_entry(
    entry: &gtk::Entry,
    row_status: &gtk::Label,
    ctx: &Ctx,
    dirty: &Rc<Cell<bool>>,
    error: &gtk::Label,
    status: &gtk::Label,
) {
    let ctx_ui = ctx.clone();
    let row_status = row_status.clone();
    let dirty = dirty.clone();
    let error = error.clone();
    let status = status.clone();
    entry.connect_changed(move |entry| {
        dirty.set(true);
        error.set_visible(false);
        status.set_text(&ctx_ui.t_or("settings.unsaved", "有未保存的更改", "Unsaved changes"));
        let zh = ctx_ui.state.borrow().lang() == "zh";
        row_status.set_text(row_status_text(zh, &entry.text()));
    });
}

pub(super) fn choose_path(ctx: &Ctx, entry: &gtk::Entry, kind: ValueKind) {
    let dialog = gtk::FileDialog::new();
    dialog.set_modal(true);
    let entry = entry.clone();
    if kind == ValueKind::Dir {
        dialog.set_title(&ctx.t_or("common.choose_folder", "选择目录…", "Choose folder…"));
        dialog.select_folder(
            Some(&ctx.window),
            None::<&gio::Cancellable>,
            move |result| {
                if let Ok(file) = result
                    && let Some(path) = file.path()
                {
                    entry.set_text(&path.to_string_lossy());
                }
            },
        );
    } else {
        dialog.set_title(&ctx.t_or("common.choose_file", "选择文件…", "Choose file…"));
        dialog.open(
            Some(&ctx.window),
            None::<&gio::Cancellable>,
            move |result| {
                if let Ok(file) = result
                    && let Some(path) = file.path()
                {
                    entry.set_text(&path.to_string_lossy());
                }
            },
        );
    }
}

pub(super) fn buffer_text(view: &gtk::TextView) -> String {
    let buffer = view.buffer();
    buffer
        .text(&buffer.start_iter(), &buffer.end_iter(), false)
        .to_string()
}
