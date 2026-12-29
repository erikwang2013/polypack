//! 插件编辑对话框：授权清单、安全字段（signature / trust_root）与移除确认。

use std::cell::RefCell;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::plugins::{
    Grants, PluginConfigEntry, explain_grants, grant_confirmation, missing_grant_dirs,
    remove_plugin, update_grants, validate_grants,
};
use crate::ui::{Ctx, widgets};

mod security;
pub(crate) use security::open_security;

use super::config_save::request_edit;
use super::{PluginsShared, base_dir};

pub(super) fn lang_of(ctx: &Ctx) -> String {
    ctx.state.borrow().lang().to_string()
}

pub(super) fn present_dialog(ctx: &Ctx, heading: &str, content: &gtk::Box) -> adw::Dialog {
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_min_content_height(280);
    scroll.set_max_content_height(560);
    scroll.set_propagate_natural_height(true);
    scroll.set_child(Some(content));
    let dialog = adw::Dialog::builder()
        .title(heading)
        .content_width(620)
        .child(&scroll)
        .build();
    dialog.present(Some(&ctx.window));
    dialog
}

pub(super) fn dialog_content() -> gtk::Box {
    let content = widgets::vbox(10);
    content.set_margin_top(16);
    content.set_margin_bottom(16);
    content.set_margin_start(16);
    content.set_margin_end(16);
    content
}

fn add_row(
    rows_box: &gtk::Box,
    rows: &Rc<RefCell<Vec<gtk::Entry>>>,
    placeholder: &str,
    remove_label: &str,
    value: &str,
) {
    let row = widgets::hbox(6);
    let entry = gtk::Entry::new();
    entry.set_hexpand(true);
    entry.set_placeholder_text(Some(placeholder));
    entry.set_text(value);
    let remove = gtk::Button::with_label(remove_label);
    row.append(&entry);
    row.append(&remove);
    {
        let rows = rows.clone();
        let rows_box = rows_box.clone();
        let row = row.clone();
        let entry = entry.clone();
        remove.connect_clicked(move |_| {
            rows.borrow_mut().retain(|item| item != &entry);
            rows_box.remove(&row);
        });
    }
    rows.borrow_mut().push(entry);
    rows_box.append(&row);
}

fn list_editor(
    ctx: &Ctx,
    title_key: &'static str,
    zh: &'static str,
    en: &'static str,
    initial: &[String],
    placeholder: &str,
) -> (gtk::Box, Rc<RefCell<Vec<gtk::Entry>>>) {
    let root = widgets::vbox(4);
    root.append(&widgets::section(&ctx.t_or(title_key, zh, en)));
    let rows_box = widgets::vbox(4);
    root.append(&rows_box);
    let rows: Rc<RefCell<Vec<gtk::Entry>>> = Rc::new(RefCell::new(Vec::new()));
    let remove_label = ctx.tr("common.remove");
    let add = gtk::Button::with_label(&ctx.t_or("plugins.add_row", "添加", "Add"));
    add.set_halign(gtk::Align::Start);
    {
        let rows_box = rows_box.clone();
        let rows = rows.clone();
        let placeholder = placeholder.to_string();
        let remove_label = remove_label.clone();
        add.connect_clicked(move |_| {
            add_row(&rows_box, &rows, &placeholder, &remove_label, "");
        });
    }
    for value in initial {
        add_row(&rows_box, &rows, placeholder, &remove_label, value);
    }
    root.append(&add);
    (root, rows)
}

fn collect_rows(rows: &Rc<RefCell<Vec<gtk::Entry>>>) -> Vec<String> {
    rows.borrow()
        .iter()
        .map(|entry| entry.text().to_string())
        .filter(|value| !value.trim().is_empty())
        .collect()
}

pub(crate) fn open_grants(shared: &Rc<PluginsShared>, entry: &PluginConfigEntry) {
    let ctx = shared.ctx.clone();
    let lang = lang_of(&ctx);
    let id = entry.id.clone();
    let before = validate_grants(&entry.grants).unwrap_or_else(|_| entry.grants.clone());
    let heading = format!(
        "{}: {id}",
        ctx.t_or("plugins.edit_grants", "编辑授权", "Edit grants")
    );
    let content = dialog_content();
    content.append(&widgets::dim(&ctx.t_or(
        "plugins.grant_note",
        "默认无文件、无网络，只有下面列出的才允许。",
        "No files or network by default; only the grants below are allowed.",
    )));
    content.append(&widgets::dim(&explain_grants(&before, &lang)));
    let (read_box, read_rows) = list_editor(
        &ctx,
        "plugins.grant_read",
        "只读目录",
        "Read-only directories",
        &before.fs_read,
        "plugins/config",
    );
    content.append(&read_box);
    content.append(&widgets::dim(&ctx.t_or(
        "plugins.dir_hint",
        "目录相对工程根，必须存在且不能越界（`..` / 符号链接）。",
        "Directories are relative to the project root, must exist, and cannot escape via `..` or symlinks.",
    )));
    let (write_box, write_rows) = list_editor(
        &ctx,
        "plugins.grant_write",
        "可写目录",
        "Writable directories",
        &before.fs_write,
        "data",
    );
    content.append(&write_box);
    let (net_box, net_rows) = list_editor(
        &ctx,
        "plugins.grant_net",
        "允许域名",
        "Allowed domains",
        &before.net,
        "api.example.com 或 api.example.com:8443",
    );
    content.append(&net_box);
    content.append(&widgets::dim(&ctx.t_or(
        "plugins.net_hint",
        "只写主机名仅匹配 http 80 / https 443；需其他端口请写 主机:端口；仅允许 http/https。",
        "A bare host matches default ports http 80 / https 443 only; use host:port for others; http/https only.",
    )));
    let error = widgets::error_label("");
    error.set_visible(false);
    content.append(&error);

    let buttons = widgets::hbox(8);
    buttons.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label(&ctx.tr("common.cancel"));
    let save = gtk::Button::with_label(&ctx.tr("common.save"));
    save.add_css_class("suggested-action");
    buttons.append(&cancel);
    buttons.append(&save);
    content.append(&buttons);

    let dialog = present_dialog(&ctx, &heading, &content);
    {
        let weak = dialog.downgrade();
        cancel.connect_clicked(move |_| {
            if let Some(dialog) = weak.upgrade() {
                dialog.close();
            }
        });
    }
    {
        let weak = dialog.downgrade();
        let shared = shared.clone();
        save.connect_clicked(move |_| {
            let grants = Grants {
                fs_read: collect_rows(&read_rows),
                fs_write: collect_rows(&write_rows),
                net: collect_rows(&net_rows),
            };
            let grants = match validate_grants(&grants) {
                Ok(grants) => grants,
                Err(err) => {
                    error.set_text(&crate::ui::diagnostics::scrub(&shared.ctx, &err));
                    error.set_visible(true);
                    return;
                }
            };
            if grants == before {
                error.set_text(&shared.ctx.t_or(
                    "plugins.grants_no_change",
                    "授权没有变化。",
                    "No grant changes.",
                ));
                error.set_visible(true);
                return;
            }
            let lang = lang_of(&shared.ctx);
            let root = base_dir(&shared);
            let mut summary = grant_confirmation(&lang, &before, &grants);
            let missing = missing_grant_dirs(&root, &grants);
            if !missing.is_empty() {
                summary.push_str(&format!(
                    "\n\n{}: {}",
                    shared.ctx.t_or(
                        "plugins.missing_dirs",
                        "注意：工程根下尚不存在的目录",
                        "Note: directories missing under the project root",
                    ),
                    missing.join(", ")
                ));
            }
            if let Some(dialog) = weak.upgrade() {
                dialog.close();
            }
            let heading = shared.ctx.t_or(
                "plugins.confirm_grants",
                "确认保存授权变更？",
                "Save grant changes?",
            );
            let id = id.clone();
            let grants_move = grants.clone();
            request_edit(
                &shared,
                &heading,
                summary,
                false,
                move |doc| update_grants(doc, &id, &grants_move),
                None,
            );
        });
    }
}

pub(crate) fn confirm_remove(shared: &Rc<PluginsShared>, entry: &PluginConfigEntry) {
    let ctx = shared.ctx.clone();
    let lang = lang_of(&ctx);
    let id = entry.id.clone();
    let summary = if lang == "en" {
        format!(
            "Remove [[plugins]] entry \"{id}\" (path: {}) from polypack.toml.\nInstalled files on disk (plugin.wasm / entry.json) are NOT deleted; only the project config entry is removed, and it can be re-enabled later.",
            entry.path
        )
    } else {
        format!(
            "将从 polypack.toml 移除 [[plugins]] 条目 {id}（path: {}）。\n只删除项目配置条目，不会删除已安装目录、plugin.wasm 或 entry.json，之后可重新启用。",
            entry.path
        )
    };
    let heading = ctx.t_or("plugins.confirm_remove", "确认移除插件？", "Remove plugin?");
    let shared = shared.clone();
    let id_move = id.clone();
    request_edit(
        &shared,
        &heading,
        summary,
        true,
        move |doc| remove_plugin(doc, &id_move),
        None,
    );
}
