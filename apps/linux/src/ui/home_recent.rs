//! 首页 · 最近项目行：名称 / 路径 / 最近构建 / 缺失路径重新定位与移除。

use std::path::PathBuf;

use adw::gio::prelude::FileExt;
use adw::prelude::*;
use adw::{gio, gtk};
use libadwaita as adw;

use crate::home::{self, RecentInfo};
use crate::settings as app_settings;
use crate::ui::{AppState, Ctx, status_text, widgets};

/// 最近的构建摘要行：`状态 · 目标 · 时间`。
fn latest_text(state: &AppState, info: &RecentInfo) -> String {
    match &info.latest {
        Some(record) => format!(
            "{} · {} · {}",
            status_text(state, &record.status),
            crate::onboarding::target_label(&record.target),
            crate::history::format_timestamp(record.ts)
        ),
        None => state.t_or("home.no_build_yet", "尚无构建记录", "No builds yet"),
    }
}

pub fn build_row(ctx: &Ctx, state: &AppState, info: &RecentInfo) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    let outer = widgets::hbox(8);
    outer.set_margin_top(8);
    outer.set_margin_bottom(8);
    outer.set_margin_start(12);
    outer.set_margin_end(8);

    let text_box = widgets::vbox(2);
    text_box.set_hexpand(true);
    let top = widgets::hbox(8);
    let name = widgets::title(&info.name);
    name.set_ellipsize(gtk::pango::EllipsizeMode::End);
    top.append(&name);
    if !info.exists {
        let missing = gtk::Label::new(Some(&state.tr("home.path_missing")));
        missing.add_css_class("caption");
        missing.add_css_class("error");
        top.append(&missing);
    }
    text_box.append(&top);

    let path_text = if info.entry.config {
        format!(
            "{} · {}",
            info.entry.path,
            state.t_or("project.config_path", "配置路径", "Config path")
        )
    } else {
        info.entry.path.clone()
    };
    let path_label = widgets::dim(&path_text);
    path_label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    path_label.set_tooltip_text(Some(&info.entry.path));
    text_box.append(&path_label);
    text_box.append(&widgets::dim(&latest_text(state, info)));
    outer.append(&text_box);

    if !info.exists {
        let relocate_btn = gtk::Button::with_label(&state.tr("home.relocate"));
        relocate_btn.add_css_class("flat");
        let ctx_btn = ctx.clone();
        let entry = info.entry.clone();
        relocate_btn.connect_clicked(move |_| pick_relocate(&ctx_btn, &entry));
        outer.append(&relocate_btn);
    }

    let remove_btn = gtk::Button::with_label(&state.t_or("common.remove", "移除", "Remove"));
    remove_btn.add_css_class("flat");
    {
        let ctx_btn = ctx.clone();
        let path = info.entry.path.clone();
        let config = info.entry.config;
        remove_btn.connect_clicked(move |_| {
            ctx_btn.update_settings_or_show(|settings| {
                app_settings::remove_recent(settings, &path, config);
            });
        });
    }
    outer.append(&remove_btn);

    row.set_child(Some(&outer));
    row
}

fn pick_relocate(ctx: &Ctx, entry: &app_settings::RecentProject) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title(&ctx.tr("home.relocate"));
    dialog.set_modal(true);
    let ctx_done = ctx.clone();
    let entry_owned = entry.clone();
    let on_result = move |result: Result<gio::File, adw::glib::Error>| {
        if let Ok(file) = result
            && let Some(path) = file.path()
        {
            relocate_to(&ctx_done, &entry_owned, path);
        }
    };
    if entry.config {
        dialog.open(Some(&ctx.window), None::<&gio::Cancellable>, on_result);
    } else {
        dialog.select_folder(Some(&ctx.window), None::<&gio::Cancellable>, on_result);
    }
}

fn relocate_to(ctx: &Ctx, entry: &app_settings::RecentProject, path: PathBuf) {
    let new_path = path.to_string_lossy().to_string();
    let check = {
        let state = ctx.state.borrow();
        let lang = state.lang().to_string();
        let mut candidate = state.settings.clone();
        home::relocate_recent(&mut candidate, entry, &new_path).map_err(|err| err.message(&lang))
    };
    match check {
        Ok(()) => {
            ctx.update_settings_or_show(|settings| {
                let _ = home::relocate_recent(settings, entry, &new_path);
            });
        }
        Err(message) => {
            let heading = ctx.t_or("home.relocate_failed", "重新定位失败", "Relocate failed");
            ctx.show_message(&heading, &message);
        }
    }
}
