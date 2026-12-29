//! 工具箱页：环境体检、密钥扫描、开发预览、设备预览（仅计划）、清理与存储总览、应用日志。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::ui::{Ctx, widgets};

pub mod clean;
pub mod common;
pub mod dev;
pub mod env;
pub mod logs;
pub mod preview;
pub mod scan;

const PANELS: [(&str, &str, &str, &str); 6] = [
    ("env", "toolbox.doctor", "环境体检", "Environment check"),
    ("scan", "toolbox.scan", "密钥扫描", "Secret scan"),
    ("dev", "toolbox.dev_preview", "开发预览", "Dev preview"),
    (
        "preview",
        "toolbox.device_preview",
        "设备预览（仅计划）",
        "Device preview (plan only)",
    ),
    ("clean", "toolbox.clean", "清理", "Clean"),
    ("logs", "toolbox.logs", "应用日志", "Application logs"),
];

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let root = widgets::vbox(10);
    root.set_margin_top(18);
    root.set_margin_bottom(24);
    root.set_margin_start(24);
    root.set_margin_end(24);
    root.set_hexpand(true);
    root.set_vexpand(true);

    let heading = widgets::heading("");
    ctx.bind_text_or(&heading, "toolbox.title", "工具箱", "Toolbox");
    root.append(&heading);

    let stack = gtk::Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    let switcher = gtk::StackSwitcher::new();
    switcher.set_stack(Some(&stack));
    switcher.set_halign(gtk::Align::Start);
    root.append(&switcher);

    let mut pages: Vec<(
        gtk::ScrolledWindow,
        &'static str,
        &'static str,
        &'static str,
    )> = Vec::new();
    let builders: [fn(&Ctx) -> gtk::Widget; 6] = [
        env::build,
        scan::build,
        dev::build,
        preview::build,
        clean::build,
        logs::build,
    ];
    for ((name, key, zh, en), builder) in PANELS.into_iter().zip(builders) {
        let panel = builder(ctx);
        let scroller = widgets::scrolled(&panel, true);
        stack.add_titled(&scroller, Some(name), &ctx.t_or(key, zh, en));
        pages.push((scroller, key, zh, en));
    }
    root.append(&stack);

    let stack_retranslate = stack.clone();
    ctx.register(move |state| {
        for (scroller, key, zh, en) in &pages {
            stack_retranslate
                .page(scroller)
                .set_title(&state.t_or(key, zh, en));
        }
    });
    {
        let stack_panel = stack.clone();
        let panel_slot = ctx.toolbox_panel.clone();
        ctx.register(move |_| {
            if let Some(name) = panel_slot.borrow_mut().take() {
                stack_panel.set_visible_child_name(name);
            }
        });
    }

    root.upcast()
}
