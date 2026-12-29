//! 顶栏：工程标题、打开项目 / 配置文件按钮与帮助菜单。

use adw::gio::prelude::FileExt;
use adw::prelude::*;
use adw::{gio, gtk};
use libadwaita as adw;

use crate::ui::{Ctx, help, open_project_path, widgets};

pub fn build(ctx: &Ctx) -> adw::HeaderBar {
    let header = adw::HeaderBar::new();
    let project_title = gtk::Label::new(Some("PolyPack"));
    project_title.add_css_class("title");
    project_title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    project_title.set_max_width_chars(40);
    header.set_title_widget(Some(&project_title));

    let open_folder_btn =
        gtk::Button::with_label(&ctx.t_or("header.open_project", "打开项目", "Open project"));
    let open_config_btn = gtk::Button::with_label(&ctx.t_or(
        "header.open_config_file",
        "打开配置文件…",
        "Open config file…",
    ));
    {
        let ctx_btn = ctx.clone();
        open_folder_btn.connect_clicked(move |_| open_project_dialog(&ctx_btn));
    }
    {
        let ctx_btn = ctx.clone();
        open_config_btn.connect_clicked(move |_| open_config_dialog(&ctx_btn));
    }
    let menu_btn = help::menu_button(ctx);
    header.pack_start(&open_folder_btn);
    let right = widgets::hbox(6);
    right.append(&open_config_btn);
    right.append(&menu_btn);
    header.pack_end(&right);

    {
        let title_widget = project_title.clone();
        let window_title = ctx.window.clone();
        let folder_btn = open_folder_btn.clone();
        let config_btn = open_config_btn.clone();
        ctx.register(move |state| {
            let title = match &state.project {
                None => "PolyPack".to_string(),
                Some(project) => {
                    let summary = &project.summary;
                    if summary.is_workspace {
                        let name = project
                            .root
                            .file_name()
                            .map(|name| name.to_string_lossy().to_string())
                            .unwrap_or_else(|| "…".to_string());
                        state.t_or(
                            "header.workspace",
                            &format!("工作区：{name}"),
                            &format!("Workspace: {name}"),
                        )
                    } else if summary.package_name.is_empty() {
                        project
                            .root
                            .file_name()
                            .map(|name| name.to_string_lossy().to_string())
                            .unwrap_or_else(|| "PolyPack".to_string())
                    } else if summary.package_version.is_empty() {
                        summary.package_name.clone()
                    } else {
                        format!("{} {}", summary.package_name, summary.package_version)
                    }
                }
            };
            title_widget.set_text(&title);
            window_title.set_title(Some(&title));
            folder_btn.set_label(&state.t_or("header.open_project", "打开项目", "Open project"));
            config_btn.set_label(&state.t_or(
                "header.open_config_file",
                "打开配置文件…",
                "Open config file…",
            ));
        });
    }
    header
}

/// 选择工程文件夹并打开（对应 `<目录>/polypack.toml`）。
pub fn open_project_dialog(ctx: &Ctx) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title(&ctx.t_or("header.open_project", "打开项目", "Open project"));
    dialog.set_modal(true);
    let ctx_result = ctx.clone();
    dialog.select_folder(
        Some(&ctx.window),
        None::<&gio::Cancellable>,
        move |result| {
            if let Ok(file) = result
                && let Some(path) = file.path()
            {
                open_project_path(&ctx_result, &path, true);
            }
        },
    );
}

/// 选择任意配置文件并打开（对应 `--config`）。
pub fn open_config_dialog(ctx: &Ctx) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title(&ctx.t_or(
        "header.open_config_file",
        "打开配置文件…",
        "Open config file…",
    ));
    dialog.set_modal(true);
    let ctx_result = ctx.clone();
    dialog.open(
        Some(&ctx.window),
        None::<&gio::Cancellable>,
        move |result| {
            if let Ok(file) = result
                && let Some(path) = file.path()
            {
                open_project_path(&ctx_result, &path, false);
            }
        },
    );
}
