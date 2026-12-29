//! 项目页只读概览行：未打开工程提示或已打开工程摘要。

use std::cell::RefCell;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::ui::AppState;

pub(crate) fn render_info(
    state: &AppState,
    group: &adw::PreferencesGroup,
    rows: &Rc<RefCell<Vec<gtk::Widget>>>,
) {
    for row in rows.borrow_mut().drain(..) {
        group.remove(&row);
    }
    let mut new_rows = Vec::new();
    match &state.project {
        None => {
            let row = adw::ActionRow::new();
            row.set_title(&state.t_or("project.no_project", "尚未打开工程", "No project open"));
            row.set_subtitle(&state.t_or(
                "project.no_project_hint",
                "用右上角「打开项目」选择文件夹或 polypack.toml。",
                "Use Open project in the header to pick a folder or polypack.toml.",
            ));
            group.add(&row);
            new_rows.push(row.upcast::<gtk::Widget>());
        }
        Some(project) => {
            let summary = &project.summary;
            let mut push_info = |title: String, value: &str| {
                push_kv(group, &mut new_rows, &title, value);
            };
            push_info(
                state.t_or("project.config_path", "配置路径", "Config path"),
                &project.config_path.display().to_string(),
            );
            push_info(
                state.t_or("project.root", "工程根", "Project root"),
                &project.root.display().to_string(),
            );
            if summary.is_workspace {
                push_info(
                    state.t_or("project.kind", "类型", "Kind"),
                    &state.t_or("project.workspace", "工作区", "Workspace"),
                );
                push_info(
                    state.t_or(
                        "project.workspace_members",
                        "工作区成员",
                        "Workspace members",
                    ),
                    &summary.workspace_members.join(", "),
                );
            } else {
                push_info(
                    state.t_or("project.package_name", "包名", "Package name"),
                    &summary.package_name,
                );
                push_info(
                    state.t_or("project.package_version", "版本", "Version"),
                    &summary.package_version,
                );
                push_info(
                    state.t_or("project.ui_framework", "UI 框架", "UI framework"),
                    &summary.ui_framework,
                );
                push_info(
                    state.t_or("project.ui_entry", "UI 入口", "UI entry"),
                    &summary.ui_entry,
                );
                push_info(
                    state.t_or("project.core_crate", "核心 crate", "Core crate"),
                    &summary.core_crate,
                );
                push_info(
                    state.t_or("project.declared_targets", "声明目标", "Declared targets"),
                    &summary.declared_targets.join(", "),
                );
            }
        }
    }
    *rows.borrow_mut() = new_rows;
}

fn push_kv(group: &adw::PreferencesGroup, rows: &mut Vec<gtk::Widget>, title: &str, value: &str) {
    let row = adw::ActionRow::new();
    row.set_title(title);
    row.set_subtitle(if value.is_empty() { "—" } else { value });
    row.set_subtitle_selectable(true);
    group.add(&row);
    rows.push(row.upcast::<gtk::Widget>());
}
