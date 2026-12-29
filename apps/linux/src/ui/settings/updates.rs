//! 设置页 · 通知与更新：通知开关、更新渠道、按安装形态的诚实升级指引与版本信息。

use std::cell::Cell;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::settings::{
    OTA_DISTINCTION_EN, OTA_DISTINCTION_ZH, RELEASES_URL, UpdateGuidance, update_guidance,
};
use crate::ui::toolbox::common;
use crate::ui::{Ctx, widgets};

pub(super) fn add(ctx: &Ctx, page: &adw::PreferencesPage) {
    let group = adw::PreferencesGroup::new();
    ctx.bind_text_or(
        &group,
        "settings.group_updates",
        "通知与更新",
        "Notifications & updates",
    );
    page.add(&group);

    let notifications_row = adw::SwitchRow::new();
    ctx.bind_text(&notifications_row, "settings.notifications");
    group.add(&notifications_row);

    let channel_row = adw::ComboRow::new();
    ctx.bind_text_or(
        &channel_row,
        "settings.update_channel",
        "更新渠道",
        "Update channel",
    );
    {
        let row = channel_row.clone();
        ctx.bind_fn(move |state| {
            row.set_subtitle(&state.t_or(
                "settings.update_channel_hint",
                "stable / beta 仅作为偏好保存；当前客户端不内置自动下载或自动更新器。",
                "stable / beta is stored as a preference only; this client has no built-in auto-downloader or auto-updater.",
            ));
        });
    }
    group.add(&channel_row);

    let check_title = widgets::section("");
    ctx.bind_text(&check_title, "settings.check_update");
    group.add(&check_title);

    let guidance_box = widgets::vbox(6);
    group.add(&guidance_box);

    let ota_note = widgets::dim("");
    ctx.bind_text_or(
        &ota_note,
        "settings.ota_note",
        OTA_DISTINCTION_ZH,
        OTA_DISTINCTION_EN,
    );
    group.add(&ota_note);

    let gui_row = adw::ActionRow::new();
    ctx.bind_text(&gui_row, "settings.gui_version");
    gui_row.set_subtitle(env!("CARGO_PKG_VERSION"));
    gui_row.set_subtitle_selectable(true);
    group.add(&gui_row);

    let cli_row = adw::ActionRow::new();
    ctx.bind_text(&cli_row, "settings.cli_version");
    cli_row.set_subtitle_selectable(true);
    group.add(&cli_row);

    let suppress = Rc::new(Cell::new(false));
    {
        let ctx_row = ctx.clone();
        let suppress = suppress.clone();
        notifications_row.connect_active_notify(move |row| {
            if suppress.get() {
                return;
            }
            let active = row.is_active();
            if ctx_row.state.borrow().settings.notifications == active {
                return;
            }
            ctx_row.update_settings_or_show(|settings| settings.notifications = active);
        });
    }
    {
        let ctx_row = ctx.clone();
        let suppress = suppress.clone();
        channel_row.connect_selected_notify(move |row| {
            if suppress.get() {
                return;
            }
            let channel = if row.selected() == 1 {
                "beta"
            } else {
                "stable"
            };
            if ctx_row.state.borrow().settings.update_channel == channel {
                return;
            }
            ctx_row
                .update_settings_or_show(|settings| settings.update_channel = channel.to_string());
        });
    }

    let ctx_box = ctx.clone();
    ctx.register(move |state| {
        suppress.set(true);
        notifications_row.set_active(state.settings.notifications);
        let channel_model = gtk::StringList::new(&[
            &state.t_or("settings.channel_stable", "稳定版（stable）", "Stable"),
            &state.t_or("settings.channel_beta", "测试版（beta）", "Beta"),
        ]);
        channel_row.set_model(Some(&channel_model));
        channel_row.set_selected(if state.settings.update_channel == "beta" {
            1
        } else {
            0
        });
        suppress.set(false);

        let cli_text = if let Some(version) = &state.cli_version {
            version.clone()
        } else if let Some(err) = &state.cli_version_error {
            err.clone()
        } else {
            state.t_or("common.loading", "正在读取…", "Loading…")
        };
        cli_row.set_subtitle(&cli_text);

        render_guidance(
            &ctx_box,
            &guidance_box,
            &update_guidance(appimage_env().as_deref()),
            state.lang(),
        );
    });
}

fn appimage_env() -> Option<String> {
    std::env::var("APPIMAGE").ok()
}

fn render_guidance(ctx: &Ctx, box_: &gtk::Box, guidance: &UpdateGuidance, lang: &str) {
    widgets::clear_box(box_);
    let zh = lang == "zh";
    let title = widgets::title(if zh {
        guidance.zh_title
    } else {
        guidance.en_title
    });
    box_.append(&title);
    box_.append(&widgets::dim(if zh {
        guidance.zh_detail
    } else {
        guidance.en_detail
    }));

    for command in guidance.commands {
        let line = widgets::hbox(8);
        let label = widgets::wrap(command);
        label.add_css_class("monospace");
        label.set_hexpand(true);
        line.append(&label);
        let copy = gtk::Button::with_label(&ctx.t_or("common.copy", "复制", "Copy"));
        let window = ctx.window.clone();
        let text = (*command).to_string();
        copy.connect_clicked(move |_| {
            window.clipboard().set_text(&text);
        });
        line.append(&copy);
        box_.append(&line);
    }

    let open_btn = gtk::Button::with_label(&ctx.t_or(
        "settings.open_releases",
        "打开发布页",
        "Open releases page",
    ));
    open_btn.set_halign(gtk::Align::Start);
    let ctx_btn = ctx.clone();
    open_btn.connect_clicked(move |_| common::open_uri(&ctx_btn, RELEASES_URL));
    box_.append(&open_btn);
}
