//! 设置页 · 外观与语言：主题、语言（跟随系统 / 中文 / English）、模式、默认 profile 与启动行为。

use std::cell::Cell;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::ui::{Ctx, widgets};

const LANG_MODES: [&str; 3] = ["system", "zh", "en"];

pub(super) fn add(ctx: &Ctx, page: &adw::PreferencesPage) {
    let group = adw::PreferencesGroup::new();
    ctx.bind_text_or(
        &group,
        "settings.group_appearance",
        "外观与语言",
        "Appearance & language",
    );
    page.add(&group);

    let language_row = adw::ComboRow::new();
    ctx.bind_text(&language_row, "settings.language");
    {
        let row = language_row.clone();
        ctx.bind_fn(move |state| {
            row.set_subtitle(&state.t_or(
                "settings.language_hint",
                "跟随系统读取 locale（LC_ALL / LC_MESSAGES / LANG）；切换后界面立即更新并保存。",
                "System follows locale (LC_ALL / LC_MESSAGES / LANG); changes apply and save immediately.",
            ));
        });
    }
    group.add(&language_row);

    let theme_row = adw::ComboRow::new();
    ctx.bind_text_or(&theme_row, "settings.theme", "主题", "Theme");
    group.add(&theme_row);

    let mode_row = adw::ComboRow::new();
    ctx.bind_text_or(&mode_row, "settings.mode", "模式", "Mode");
    {
        let row = mode_row.clone();
        ctx.bind_fn(move |state| {
            row.set_subtitle(&state.t_or(
                "settings.mode_hint",
                "构建页默认显示简单模式；高级模式可改 profile 与逐目标格式。",
                "The Build page defaults to simple mode; advanced mode exposes profile and per-target format overrides.",
            ));
        });
    }
    group.add(&mode_row);

    let profile_row = adw::ComboRow::new();
    ctx.bind_text_or(
        &profile_row,
        "settings.default_profile",
        "默认构建配置（profile）",
        "Default build profile",
    );
    {
        let row = profile_row.clone();
        ctx.bind_fn(move |state| {
            row.set_subtitle(&state.t_or(
                "settings.default_profile_hint",
                "local = 本机开发；ci = 发布 / 流水线构建。构建页高级模式默认使用此值，修改即保存。",
                "local = developer machine; ci = release / pipeline builds. Advanced build mode starts from this value and saves changes.",
            ));
        });
    }
    group.add(&profile_row);

    let startup_row = adw::ComboRow::new();
    ctx.bind_text(&startup_row, "settings.startup");
    {
        let row = startup_row.clone();
        ctx.bind_fn(move |state| {
            row.set_subtitle(&state.t_or(
                "settings.startup_hint",
                "「恢复上次项目」仅在已打开过工程且完成首次引导后生效；失败时停留首页。",
                "\"Restore last project\" only applies after onboarding and a previously opened project; on failure the Home page stays.",
            ));
        });
    }
    group.add(&startup_row);

    let suppress = Rc::new(Cell::new(false));
    {
        let ctx_row = ctx.clone();
        let suppress = suppress.clone();
        language_row.connect_selected_notify(move |row| {
            if suppress.get() {
                return;
            }
            let mode = LANG_MODES
                .get(row.selected() as usize)
                .copied()
                .unwrap_or("system");
            if ctx_row.state.borrow().settings.lang == mode {
                return;
            }
            ctx_row.update_settings_or_show(|settings| settings.lang = mode.to_string());
        });
    }
    {
        let ctx_row = ctx.clone();
        let suppress = suppress.clone();
        theme_row.connect_selected_notify(move |row| {
            if suppress.get() {
                return;
            }
            let theme = match row.selected() {
                1 => "light",
                2 => "dark",
                _ => "system",
            };
            if ctx_row.state.borrow().settings.theme == theme {
                return;
            }
            if ctx_row.update_settings_or_show(|settings| settings.theme = theme.to_string()) {
                widgets::apply_theme(theme);
            }
        });
    }
    {
        let ctx_row = ctx.clone();
        let suppress = suppress.clone();
        mode_row.connect_selected_notify(move |row| {
            if suppress.get() {
                return;
            }
            let mode = if row.selected() == 1 {
                "advanced"
            } else {
                "simple"
            };
            if ctx_row.state.borrow().settings.mode == mode {
                return;
            }
            ctx_row.update_settings_or_show(|settings| settings.mode = mode.to_string());
        });
    }
    {
        let ctx_row = ctx.clone();
        let suppress = suppress.clone();
        profile_row.connect_selected_notify(move |row| {
            if suppress.get() {
                return;
            }
            let profile = if row.selected() == 1 { "ci" } else { "local" };
            if ctx_row.state.borrow().settings.default_profile == profile {
                return;
            }
            ctx_row
                .update_settings_or_show(|settings| settings.default_profile = profile.to_string());
        });
    }
    {
        let ctx_row = ctx.clone();
        let suppress = suppress.clone();
        startup_row.connect_selected_notify(move |row| {
            if suppress.get() {
                return;
            }
            let startup = if row.selected() == 1 {
                "restore"
            } else {
                "home"
            };
            if ctx_row.state.borrow().settings.startup == startup {
                return;
            }
            ctx_row.update_settings_or_show(|settings| settings.startup = startup.to_string());
        });
    }

    ctx.register(move |state| {
        suppress.set(true);
        let lang_model = gtk::StringList::new(&[
            &state.t_or("settings.language_system", "跟随系统", "System"),
            "简体中文",
            "English",
        ]);
        language_row.set_model(Some(&lang_model));
        let lang_index = match state.settings.lang.as_str() {
            "zh" => 1,
            "en" => 2,
            _ => 0,
        };
        language_row.set_selected(lang_index);

        let theme_model = gtk::StringList::new(&[
            &state.tr("settings.appearance_system"),
            &state.t_or("settings.theme_light", "浅色", "Light"),
            &state.t_or("settings.theme_dark", "深色", "Dark"),
        ]);
        theme_row.set_model(Some(&theme_model));
        theme_row.set_selected(match state.settings.theme.as_str() {
            "light" => 1,
            "dark" => 2,
            _ => 0,
        });

        let mode_model = gtk::StringList::new(&[
            &state.t_or("settings.mode_simple", "简单", "Simple"),
            &state.t_or("settings.mode_advanced", "高级", "Advanced"),
        ]);
        mode_row.set_model(Some(&mode_model));
        mode_row.set_selected(if state.settings.mode == "advanced" {
            1
        } else {
            0
        });

        let profile_model = gtk::StringList::new(&[
            &state.t_or(
                "settings.profile_local",
                "local（本机开发）",
                "local (dev machine)",
            ),
            &state.t_or(
                "settings.profile_ci",
                "ci（发布 / CI）",
                "ci (release / CI)",
            ),
        ]);
        profile_row.set_model(Some(&profile_model));
        profile_row.set_selected(if state.settings.default_profile == "ci" {
            1
        } else {
            0
        });

        let startup_model = gtk::StringList::new(&[
            &state.t_or("settings.startup_home", "首页", "Home"),
            &state.t_or(
                "settings.startup_restore",
                "恢复上次项目",
                "Restore last project",
            ),
        ]);
        startup_row.set_model(Some(&startup_model));
        startup_row.set_selected(if state.settings.startup == "restore" {
            1
        } else {
            0
        });
        suppress.set(false);
    });
}
