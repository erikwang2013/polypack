//! 引导 · 项目：新建示例 / 打开已有工程 / watchOS 实验模板；无配置文件夹给空状态。

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::gio::prelude::FileExt;
use adw::glib::prelude::*;
use adw::prelude::*;
use adw::{gio, gtk};
use libadwaita as adw;

use crate::new_project::Template;
use crate::project::{open_config, open_folder};
use crate::ui::new_project_wizard::{self, WizardOptions};
use crate::ui::{Ctx, adopt_project, widgets};

use super::Flow;

pub fn build(flow: &Flow) -> gtk::Widget {
    let ctx = flow.ctx.clone();
    let root = widgets::vbox(12);

    let title = widgets::heading(&ctx.t_or("onboarding.step_project", "② 项目", "② Project"));
    ctx.bind_text_or(&title, "onboarding.step_project", "② 项目", "② Project");
    root.append(&title);
    let hint = widgets::dim(&ctx.t_or(
        "onboarding.project_hint",
        "选择如何开始：新建示例应用、打开已有工程，或试试 watchOS 伴生模板。",
        "Pick how to start: create a sample app, open an existing project, or try the watchOS companion template.",
    ));
    ctx.bind_text_or(
        &hint,
        "onboarding.project_hint",
        "选择如何开始：新建示例应用、打开已有工程，或试试 watchOS 伴生模板。",
        "Pick how to start: create a sample app, open an existing project, or try the watchOS companion template.",
    );
    root.append(&hint);

    let cards = widgets::vbox(10);
    root.append(&cards);

    // 空状态：所选文件夹缺少 polypack.toml
    let empty_box = widgets::vbox(0);
    empty_box.add_css_class("card");
    empty_box.set_visible(false);
    let empty_inner = widgets::vbox(8);
    empty_inner.set_margin_top(14);
    empty_inner.set_margin_bottom(14);
    empty_inner.set_margin_start(14);
    empty_inner.set_margin_end(14);
    let empty_title = widgets::title(&ctx.t_or(
        "onboarding.empty_title",
        "这个文件夹里还没有 polypack.toml",
        "No polypack.toml in this folder",
    ));
    ctx.bind_text_or(
        &empty_title,
        "onboarding.empty_title",
        "这个文件夹里还没有 polypack.toml",
        "No polypack.toml in this folder",
    );
    let empty_path = widgets::dim("");
    empty_inner.append(&empty_title);
    empty_inner.append(&empty_path);
    let empty_actions = widgets::hbox(8);
    let create_here_btn = gtk::Button::with_label(&ctx.t_or(
        "onboarding.empty_create",
        "在此新建项目",
        "Create project here",
    ));
    ctx.bind_text_or(
        &create_here_btn,
        "onboarding.empty_create",
        "在此新建项目",
        "Create project here",
    );
    create_here_btn.add_css_class("suggested");
    let choose_other_btn = gtk::Button::with_label(&ctx.t_or(
        "onboarding.choose_other",
        "选择其他文件夹",
        "Choose another folder",
    ));
    ctx.bind_text_or(
        &choose_other_btn,
        "onboarding.choose_other",
        "选择其他文件夹",
        "Choose another folder",
    );
    let open_cfg_btn = gtk::Button::with_label(&ctx.t_or(
        "onboarding.open_config",
        "打开配置文件…",
        "Open config file…",
    ));
    ctx.bind_text_or(
        &open_cfg_btn,
        "onboarding.open_config",
        "打开配置文件…",
        "Open config file…",
    );
    empty_actions.append(&create_here_btn);
    empty_actions.append(&choose_other_btn);
    empty_actions.append(&open_cfg_btn);
    empty_inner.append(&empty_actions);
    empty_box.append(&empty_inner);
    root.append(&empty_box);
    let empty_dir: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));

    // 三张卡片
    let new_card = card_button(
        &ctx,
        "onboarding.project_new",
        "新建示例应用",
        "New sample app",
        "onboarding.project_new_desc",
        "创建一个带 React UI 与 Rust 核心的全栈示例工程。",
        "Create a full-stack sample with a React UI and Rust core.",
    );
    let open_card = card_button(
        &ctx,
        "onboarding.project_open",
        "打开已有工程",
        "Open existing project",
        "onboarding.project_open_desc",
        "选择包含 polypack.toml 的工程文件夹。",
        "Choose a project folder containing polypack.toml.",
    );
    let watch_card = card_button(
        &ctx,
        "onboarding.project_watchos",
        "watchOS 伴生模板",
        "watchOS companion template",
        "onboarding.project_watchos_desc",
        "SwiftUI 伴生应用模板（实验，需要 Xcode）。",
        "SwiftUI companion app template (experimental; requires Xcode).",
    );
    let badge = gtk::Label::new(Some(&ctx.t_or(
        "onboarding.experimental",
        "实验",
        "Experimental",
    )));
    ctx.bind_text_or(&badge, "onboarding.experimental", "实验", "Experimental");
    badge.add_css_class("caption");
    badge.add_css_class("warning");
    watch_card.title_row.append(&badge);
    cards.append(&new_card.button);
    cards.append(&open_card.button);
    cards.append(&watch_card.button);

    // 新建示例应用（默认）
    {
        let ctx = ctx.clone();
        let flow = flow.clone();
        let empty_box = empty_box.clone();
        new_card.button.connect_clicked(move |_| {
            let flow = flow.clone();
            let empty_box = empty_box.clone();
            new_project_wizard::present(
                &ctx,
                WizardOptions::new(Template::App, None),
                move |ctx, root| open_created(&flow, ctx, root, &empty_box),
            );
        });
    }
    // 打开已有工程
    {
        let ctx = ctx.clone();
        let flow = flow.clone();
        let empty_box = empty_box.clone();
        let empty_path = empty_path.clone();
        let empty_dir = empty_dir.clone();
        open_card.button.connect_clicked(move |_| {
            let flow = flow.clone();
            let empty_box = empty_box.clone();
            let empty_path = empty_path.clone();
            let empty_dir = empty_dir.clone();
            pick_folder(
                &ctx,
                Rc::new(move |path| {
                    handle_folder(&flow, &path, &empty_box, &empty_path, &empty_dir);
                }),
            );
        });
    }
    // watchOS 实验模板
    {
        let ctx = ctx.clone();
        let flow = flow.clone();
        let empty_box = empty_box.clone();
        watch_card.button.connect_clicked(move |_| {
            let flow = flow.clone();
            let empty_box = empty_box.clone();
            new_project_wizard::present(
                &ctx,
                WizardOptions::new(Template::Watchos, None),
                move |ctx, root| open_created(&flow, ctx, root, &empty_box),
            );
        });
    }
    // 空状态动作
    {
        let ctx = ctx.clone();
        let flow = flow.clone();
        let empty_box = empty_box.clone();
        let empty_dir = empty_dir.clone();
        create_here_btn.connect_clicked(move |_| {
            let Some(dir) = empty_dir.borrow().clone() else {
                return;
            };
            let flow = flow.clone();
            let empty_box = empty_box.clone();
            new_project_wizard::present(
                &ctx,
                WizardOptions::new(Template::App, Some(dir)),
                move |ctx, root| open_created(&flow, ctx, root, &empty_box),
            );
        });
    }
    {
        let ctx = ctx.clone();
        let flow = flow.clone();
        let empty_box = empty_box.clone();
        let empty_path = empty_path.clone();
        let empty_dir = empty_dir.clone();
        choose_other_btn.connect_clicked(move |_| {
            let flow = flow.clone();
            let empty_box = empty_box.clone();
            let empty_path = empty_path.clone();
            let empty_dir = empty_dir.clone();
            pick_folder(
                &ctx,
                Rc::new(move |path| {
                    handle_folder(&flow, &path, &empty_box, &empty_path, &empty_dir);
                }),
            );
        });
    }
    {
        let ctx = ctx.clone();
        let flow = flow.clone();
        let empty_box = empty_box.clone();
        open_cfg_btn.connect_clicked(move |_| {
            let flow = flow.clone();
            let empty_box = empty_box.clone();
            pick_config(
                &ctx,
                Rc::new(move |path| match open_config(&path) {
                    Ok(project) => after_open(&flow, &project, false, &empty_box),
                    Err(err) => {
                        let heading = flow.ctx.tr("error.title");
                        flow.ctx.show_message(&heading, &err);
                    }
                }),
            );
        });
    }

    // 拖放文件夹 / 配置文件（可选快捷方式）
    let drop = gtk::DropTarget::new(gio::File::static_type(), gtk::gdk::DragAction::COPY);
    {
        let flow = flow.clone();
        let empty_box = empty_box.clone();
        let empty_path = empty_path.clone();
        let empty_dir = empty_dir.clone();
        drop.connect_drop(move |_, value, _, _| {
            let Ok(file) = value.get::<gio::File>() else {
                return false;
            };
            let Some(path) = file.path() else {
                return false;
            };
            handle_folder(&flow, &path, &empty_box, &empty_path, &empty_dir);
            true
        });
    }
    root.add_controller(drop);

    root.upcast()
}

struct Card {
    button: gtk::Button,
    title_row: gtk::Box,
}

#[allow(clippy::too_many_arguments)]
fn card_button(
    ctx: &Ctx,
    key: &'static str,
    zh: &'static str,
    en: &'static str,
    desc_key: &'static str,
    desc_zh: &'static str,
    desc_en: &'static str,
) -> Card {
    let button = gtk::Button::new();
    button.add_css_class("card");
    button.set_halign(gtk::Align::Fill);
    let inner = widgets::vbox(4);
    inner.set_margin_top(14);
    inner.set_margin_bottom(14);
    inner.set_margin_start(14);
    inner.set_margin_end(14);
    let title_row = widgets::hbox(8);
    let title = widgets::title(&ctx.t_or(key, zh, en));
    ctx.bind_text_or(&title, key, zh, en);
    title_row.append(&title);
    inner.append(&title_row);
    let desc = widgets::dim(&ctx.t_or(desc_key, desc_zh, desc_en));
    ctx.bind_text_or(&desc, desc_key, desc_zh, desc_en);
    inner.append(&desc);
    button.set_child(Some(&inner));
    Card { button, title_row }
}

fn after_open(
    flow: &Flow,
    project: &crate::project::OpenedProject,
    from_folder: bool,
    empty_box: &gtk::Box,
) {
    adopt_project(&flow.ctx, project.clone(), from_folder);
    *flow.selected_targets.borrow_mut() = None;
    empty_box.set_visible(false);
    flow.go(2);
}

fn open_created(flow: &Flow, ctx: &Ctx, root: &Path, empty_box: &gtk::Box) {
    match open_folder(root) {
        Ok(project) => after_open(flow, &project, true, empty_box),
        Err(err) => {
            let heading = ctx.tr("error.title");
            ctx.show_message(&heading, &err);
        }
    }
}

fn handle_folder(
    flow: &Flow,
    path: &Path,
    empty_box: &gtk::Box,
    empty_path: &gtk::Label,
    empty_dir: &Rc<RefCell<Option<PathBuf>>>,
) {
    if path.is_file() {
        match open_config(path) {
            Ok(project) => after_open(flow, &project, false, empty_box),
            Err(err) => {
                let heading = flow.ctx.tr("error.title");
                flow.ctx.show_message(&heading, &err);
            }
        }
        return;
    }
    match open_folder(path) {
        Ok(project) => after_open(flow, &project, true, empty_box),
        Err(_) => {
            *empty_dir.borrow_mut() = Some(path.to_path_buf());
            empty_path.set_text(&path.to_string_lossy());
            empty_box.set_visible(true);
        }
    }
}

fn pick_folder(ctx: &Ctx, on_pick: Rc<dyn Fn(PathBuf)>) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title(&ctx.t_or("common.choose_folder", "选择文件夹", "Choose folder"));
    dialog.set_modal(true);
    dialog.select_folder(
        Some(&ctx.window),
        None::<&gio::Cancellable>,
        move |result| {
            if let Ok(file) = result
                && let Some(path) = file.path()
            {
                on_pick(path);
            }
        },
    );
}

fn pick_config(ctx: &Ctx, on_pick: Rc<dyn Fn(PathBuf)>) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title(&ctx.t_or(
        "header.open_config_file",
        "打开配置文件…",
        "Open config file…",
    ));
    dialog.set_modal(true);
    dialog.open(
        Some(&ctx.window),
        None::<&gio::Cancellable>,
        move |result| {
            if let Ok(file) = result
                && let Some(path) = file.path()
            {
                on_pick(path);
            }
        },
    );
}
