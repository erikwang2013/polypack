//! 目标列表表单：逐目标格式下拉、支持格式说明、添加 / 移除目标段。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::project_edit::{
    FieldId, ProjectDoc, add_target_options, format_choices, supported_formats,
};
use crate::ui::project_form::{FormView, build_dropdown, reset_button};
use crate::ui::widgets;

impl FormView {
    pub(crate) fn target_rows(&self, doc: &ProjectDoc, _root: &std::path::Path) {
        let ctx = &self.editor.ctx;
        let group = &self.app_groups[3];
        let catalog = ctx.state.borrow().targets_catalog.clone();
        let declared = doc.declared_targets();
        for id in &declared {
            let current = doc.target_format(id);
            let target = catalog
                .as_ref()
                .and_then(|catalog| catalog.targets.iter().find(|t| &t.id == id))
                .cloned();
            let supported = target.as_ref().map(supported_formats).unwrap_or_default();
            let mut choices = format_choices(target.as_ref(), current.as_deref());
            if choices.is_empty() {
                choices.push("—".to_string());
            }
            let selected = current
                .as_ref()
                .and_then(|cur| choices.iter().position(|c| c == cur))
                .unwrap_or(0);
            let desc = if !supported.is_empty() {
                ctx.t_or(
                    "project.form.target_formats",
                    &format!("支持格式：{}；默认使用目标缺省格式。", supported.join("、")),
                    &format!(
                        "Supported formats: {}; defaults to the target default.",
                        supported.join(", ")
                    ),
                )
            } else if target.is_some() {
                ctx.t_or(
                    "project.form.target_no_extra",
                    "目标目录未列出其他格式；未设置时使用缺省格式。",
                    "No alternate formats listed; uses the default when unset.",
                )
            } else {
                ctx.t_or(
                    "project.form.target_unknown",
                    "目标目录中未找到该目标，可在「目标」页刷新目录。",
                    "Target not found in catalog; refresh it on the Targets page.",
                )
            };
            let row = adw::ActionRow::new();
            row.set_title(&format!(
                "{} · {id}",
                ctx.t_or("project.form.target_label", "目标", "Target")
            ));
            row.set_subtitle(&desc);
            row.set_subtitle_lines(0);
            let drop = build_dropdown(&choices, selected);
            let reset_btn = reset_button(ctx);
            let remove_btn = gtk::Button::with_label(&ctx.tr("common.remove"));
            remove_btn.add_css_class("flat");
            let suffix = widgets::hbox(6);
            suffix.set_valign(gtk::Align::Center);
            suffix.append(&drop);
            suffix.append(&reset_btn);
            suffix.append(&remove_btn);
            row.add_suffix(&suffix);
            self.add_row(group, &row);
            self.register_focus(FieldId::TargetFormat(id.clone()), &drop);

            let form = self.clone();
            let id_cb = id.clone();
            let current_cb = current.clone();
            let choices_cb = choices.clone();
            drop.connect_selected_notify(move |drop| {
                if form.suppress.get() {
                    return;
                }
                let index = drop.selected() as usize;
                let Some(choice) = choices_cb.get(index) else {
                    return;
                };
                if choice == "—" || current_cb.as_deref() == Some(choice.as_str()) {
                    return;
                }
                let value = choice.clone();
                let id_cb = id_cb.clone();
                form.apply_selection(|doc| doc.set_target_format(&id_cb, &value));
            });

            let form = self.clone();
            let id_cb = id.clone();
            let default_fmt = target
                .as_ref()
                .map(|t| t.format.clone())
                .filter(|fmt| !fmt.is_empty());
            let reset_choices = choices.clone();
            reset_btn.connect_clicked(move |_| {
                if form.suppress.get() {
                    return;
                }
                form.suppress.set(true);
                if let Some(fmt) = &default_fmt {
                    if let Some(index) = reset_choices.iter().position(|c| c == fmt) {
                        drop.set_selected(index as u32);
                    }
                } else if !reset_choices.is_empty() {
                    drop.set_selected(0);
                }
                form.suppress.set(false);
                let id_cb = id_cb.clone();
                let default_fmt = default_fmt.clone();
                form.apply_selection(|doc| match &default_fmt {
                    Some(fmt) => doc.set_target_format(&id_cb, fmt),
                    None => doc.remove_target_format(&id_cb),
                });
                if default_fmt.is_none() {
                    form.reload();
                }
            });

            let form = self.clone();
            let id_cb = id.clone();
            let extra = doc.target_extra_keys(id);
            remove_btn.connect_clicked(move |_| {
                if form.suppress.get() {
                    return;
                }
                if extra.is_empty() {
                    form.remove_target_now(&id_cb);
                    return;
                }
                let zh = format!(
                    "目标 {id_cb} 段内还有其他键（{}），移除整段会一并删除。确定移除？",
                    extra.join("、")
                );
                let en = format!(
                    "Target {id_cb} contains other keys ({}); removing the section deletes them too. Remove anyway?",
                    extra.join(", ")
                );
                let body = form.editor.ctx.t_or("project.form.remove_target_confirm", &zh, &en);
                let heading = form.editor.ctx.t_or(
                    "project.form.remove_target_title",
                    "移除目标段？",
                    "Remove target section?",
                );
                let confirm_label = form.editor.ctx.tr("common.remove");
                let cancel_label = form.editor.ctx.tr("common.cancel");
                let form_confirm = form.clone();
                let id_confirm = id_cb.clone();
                widgets::confirm(
                    &form.editor.ctx.window,
                    &heading,
                    &body,
                    &confirm_label,
                    &cancel_label,
                    true,
                    move || form_confirm.remove_target_now(&id_confirm),
                );
            });
        }

        // 添加目标行
        let options = catalog
            .as_ref()
            .map(|catalog| add_target_options(catalog, &declared))
            .unwrap_or_default();
        let ids: Vec<String> = if options.is_empty() {
            vec!["—".to_string()]
        } else {
            options.iter().map(|(id, _)| id.clone()).collect()
        };
        let row = adw::ActionRow::new();
        row.set_title(&ctx.t_or("project.form.add_target", "添加目标", "Add target"));
        row.set_subtitle(&ctx.t_or(
            "project.form.add_target_desc",
            "从目标目录选择一个未声明的目标加入 [targets]。",
            "Pick an undeclared target from the catalog to add under [targets].",
        ));
        row.set_subtitle_lines(0);
        let drop = build_dropdown(&ids, 0);
        let add_btn = gtk::Button::with_label(&ctx.t_or("project.form.add", "添加", "Add"));
        add_btn.add_css_class("flat");
        add_btn.set_sensitive(!options.is_empty());
        drop.set_sensitive(!options.is_empty());
        let suffix = widgets::hbox(6);
        suffix.set_valign(gtk::Align::Center);
        suffix.append(&drop);
        suffix.append(&add_btn);
        row.add_suffix(&suffix);
        self.add_row(group, &row);

        let form = self.clone();
        add_btn.connect_clicked(move |_| {
            let index = drop.selected() as usize;
            let Some((id, default_format)) = options.get(index).cloned() else {
                return;
            };
            match form.editor.edit(|doc| doc.add_target(&id, &default_format)) {
                Ok(()) => {
                    form.editor.set_form_error("");
                    form.reload();
                }
                Err(err) => form.editor.set_form_error(&err),
            }
        });
    }

    pub(crate) fn remove_target_now(&self, id: &str) {
        let id = id.to_string();
        match self.editor.edit(|doc| doc.remove_target(&id)) {
            Ok(()) => {
                self.editor.set_form_error("");
                self.reload();
            }
            Err(err) => self.editor.set_form_error(&err),
        }
    }
}
