//! 工作区根表单：成员列表增删、路径校验与成员配置打开。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::project_edit::{FieldId, ProjectDoc, member_status};
use crate::ui::project_form::FormView;
use crate::ui::{open_project_path, widgets};

pub(crate) fn populate_workspace(form: &FormView, doc: &ProjectDoc) {
    let ctx = &form.editor.ctx;
    let group = &form.workspace_group;
    let root = doc.root();
    for (index, member) in doc.workspace_members().into_iter().enumerate() {
        let status = member_status(&root, &member);
        let row = adw::ActionRow::new();
        let id = std::path::Path::new(&member)
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| member.clone());
        row.set_title(&format!("{member} · id: {id}"));
        let status_text = match status {
            crate::project_edit::MemberStatus::Ready => ctx.t_or(
                "project.member_ready",
                "就绪（polypack.toml 存在）",
                "Ready (polypack.toml found)",
            ),
            crate::project_edit::MemberStatus::MissingConfig => ctx.t_or(
                "project.member_missing_config",
                "缺少 polypack.toml",
                "Missing polypack.toml",
            ),
            crate::project_edit::MemberStatus::MissingDir => ctx.t_or(
                "project.member_missing_dir",
                "成员目录不存在",
                "Member directory is missing",
            ),
            crate::project_edit::MemberStatus::InvalidPath => ctx.t_or(
                "project.member_invalid_path",
                "成员路径无效",
                "Invalid member path",
            ),
        };
        row.set_subtitle(&status_text);
        let open_btn = gtk::Button::with_label(&ctx.t_or(
            "project.open_member_config",
            "打开配置",
            "Open config",
        ));
        open_btn.add_css_class("flat");
        open_btn.set_sensitive(status == crate::project_edit::MemberStatus::Ready);
        let remove_btn = gtk::Button::with_label(&ctx.tr("common.remove"));
        remove_btn.add_css_class("flat");
        let suffix = widgets::hbox(6);
        suffix.set_valign(gtk::Align::Center);
        suffix.append(&open_btn);
        suffix.append(&remove_btn);
        row.add_suffix(&suffix);
        form.add_row(group, &row);

        let ctx_open = ctx.clone();
        let member_path = root.join(&member).join(crate::project::CONFIG_FILE);
        open_btn.connect_clicked(move |_| {
            if member_path.is_file() {
                open_project_path(&ctx_open, &member_path, false);
            } else {
                let heading = ctx_open.tr("error.title");
                let zh = format!("成员配置不存在：{}", member_path.display());
                let en = format!("Member config not found: {}", member_path.display());
                ctx_open.show_message(
                    &heading,
                    &ctx_open.t_or("project.member_missing_config", &zh, &en),
                );
            }
        });
        let form_remove = form.clone();
        remove_btn.connect_clicked(move |_| {
            let result = form_remove
                .editor
                .edit(|doc| doc.remove_workspace_member(index));
            match result {
                Ok(()) => {
                    form_remove.editor.set_form_error("");
                    form_remove.reload();
                }
                Err(err) => form_remove.editor.set_form_error(&err),
            }
        });
    }

    // 添加成员
    let row = adw::ActionRow::new();
    row.set_title(&ctx.t_or("project.form.add_member", "添加成员", "Add member"));
    row.set_subtitle(&ctx.t_or(
        "project.form.add_member_desc",
        "输入相对工作区根的成员目录（如 apps/notes）；拒绝绝对路径、越界 ..、重复路径或重复 id。",
        "Enter a member directory relative to the workspace root (e.g. apps/notes); absolute paths, escaping .., duplicates and duplicate ids are rejected.",
    ));
    row.set_subtitle_lines(0);
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("apps/notes"));
    entry.set_width_chars(22);
    let add_btn = gtk::Button::with_label(&ctx.t_or("project.form.add", "添加", "Add"));
    add_btn.add_css_class("flat");
    let suffix = widgets::hbox(6);
    suffix.set_valign(gtk::Align::Center);
    suffix.append(&entry);
    suffix.append(&add_btn);
    row.add_suffix(&suffix);
    form.add_row(group, &row);
    form.register_focus(FieldId::WorkspaceMembers, &entry);

    let form_add = form.clone();
    add_btn.connect_clicked(move |_| {
        let text = entry.text().to_string();
        let result = form_add
            .editor
            .edit(|doc| doc.add_workspace_member(&text).map(|_| ()));
        match result {
            Ok(()) => {
                entry.remove_css_class("error");
                form_add.editor.set_form_error("");
                entry.set_text("");
                form_add.reload();
            }
            Err(err) => {
                entry.add_css_class("error");
                form_add.editor.set_form_error(&err);
            }
        }
    });
}
