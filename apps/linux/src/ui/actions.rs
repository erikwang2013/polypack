//! 窗口级动作与加速键：按 [`crate::ui::shortcuts::SHORTCUTS`] 绑定实际处理函数。

use adw::gio;
use adw::prelude::*;
use libadwaita as adw;

use crate::new_project::Template;
use crate::ui::new_project_wizard::{self, WizardOptions};
use crate::ui::shortcuts::SHORTCUTS;
use crate::ui::{Ctx, NAV_ITEMS, header, open_project_path, palette};

const PAGE_ACTIONS: [&str; 9] = [
    "page-1", "page-2", "page-3", "page-4", "page-5", "page-6", "page-7", "page-8", "page-9",
];

fn main_ready(ctx: &Ctx) -> bool {
    !ctx.state.borrow().onboarding_active
}

fn navigate_main(ctx: &Ctx, page: &'static str) {
    if main_ready(ctx) {
        ctx.navigate(page);
    }
}

/// 新建项目向导（与首页主按钮一致，完成后打开新工程）。
pub(crate) fn new_project_dialog(ctx: &Ctx) {
    if !main_ready(ctx) {
        return;
    }
    new_project_wizard::present(
        ctx,
        WizardOptions::new(Template::App, None),
        |ctx, root_dir| {
            open_project_path(ctx, root_dir, true);
        },
    );
}

fn add(ctx: &Ctx, name: &'static str, run: impl Fn(&Ctx) + 'static) {
    let action = gio::SimpleAction::new(name, None);
    let ctx_action = ctx.clone();
    action.connect_activate(move |_, _| run(&ctx_action));
    ctx.window.add_action(&action);
}

pub fn wire_actions(app: &adw::Application, ctx: &Ctx) {
    debug_assert!(
        SHORTCUTS
            .iter()
            .all(|item| crate::ui::shortcuts::WINDOW_ACTIONS.contains(&item.action)),
        "快捷键表引用了未注册的窗口动作"
    );
    add(ctx, "palette", palette::open);
    add(ctx, "settings", |ctx| navigate_main(ctx, "settings"));
    add(ctx, "open-project", |ctx| {
        if main_ready(ctx) {
            header::open_project_dialog(ctx);
        }
    });
    add(ctx, "open-config", |ctx| {
        if main_ready(ctx) {
            header::open_config_dialog(ctx);
        }
    });
    add(ctx, "new-project", new_project_dialog);
    add(ctx, "build", |ctx| navigate_main(ctx, "build"));
    add(ctx, "quit", |ctx| ctx.window.close());
    for (index, action_name) in PAGE_ACTIONS.iter().enumerate() {
        let page = match NAV_ITEMS.get(index) {
            Some((id, _)) => *id,
            None => continue,
        };
        add(ctx, action_name, move |ctx| navigate_main(ctx, page));
    }
    for shortcut in SHORTCUTS {
        let action = format!("win.{}", shortcut.action);
        app.set_accels_for_action(&action, &[shortcut.accel]);
    }
}
