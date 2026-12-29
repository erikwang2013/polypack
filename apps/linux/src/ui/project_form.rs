//! 项目配置表单：按 section 分组，字段补丁写回 `ProjectDoc`，支持逐字段恢复默认。

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::project_edit::{DocKind, FieldId, ProjectDoc};
use crate::ui::project_state::Editor;
use crate::ui::{Ctx, widgets};

#[derive(Clone)]
pub struct FormView {
    pub editor: Editor,
    pub app_groups: Vec<adw::PreferencesGroup>,
    pub workspace_group: adw::PreferencesGroup,
    pub(crate) suppress: Rc<Cell<bool>>,
    rows: Rc<RefCell<Vec<(adw::PreferencesGroup, gtk::Widget)>>>,
}

impl FormView {
    pub fn build(editor: &Editor, page: &adw::PreferencesPage) -> Self {
        let ctx = &editor.ctx;
        let group = |key: &'static str, zh: &'static str, en: &'static str| {
            let g = adw::PreferencesGroup::new();
            ctx.bind_text_or(&g, key, zh, en);
            page.add(&g);
            g
        };
        let package = group("project.form.package", "包信息", "Package");
        let ui = group("project.form.ui", "界面", "UI");
        let core = group("project.form.core", "核心", "Core");
        let targets = group("project.form.targets", "目标", "Targets");
        let publish = group("project.form.publish", "发布", "Publish");
        let budget = group("project.form.budget", "体积预算", "Budget");
        let retention = group("project.form.retention", "保留策略", "Retention");
        let workspace = group(
            "project.form.workspace_members",
            "工作区成员",
            "Workspace members",
        );
        let app_groups = vec![package, ui, core, targets, publish, budget, retention];
        for g in &app_groups {
            g.set_visible(false);
        }
        workspace.set_visible(false);
        Self {
            editor: editor.clone(),
            app_groups,
            workspace_group: workspace,
            suppress: Rc::new(Cell::new(false)),
            rows: Rc::new(RefCell::new(Vec::new())),
        }
    }

    pub fn set_mode_visible(&self, raw_mode: bool, kind: Option<DocKind>) {
        let show_app = !raw_mode && kind == Some(DocKind::App);
        let show_ws = !raw_mode && kind == Some(DocKind::Workspace);
        for group in &self.app_groups {
            group.set_visible(show_app);
        }
        self.workspace_group.set_visible(show_ws);
    }

    pub fn reload(&self) {
        let doc = self.editor.state.borrow().doc.clone();
        self.suppress.set(true);
        for (group, widget) in self.rows.borrow_mut().drain(..) {
            group.remove(&widget);
        }
        self.editor.clear_field_errors();
        self.editor.focus.borrow_mut().clear();
        if let Some(doc) = &doc {
            match doc.kind() {
                DocKind::Workspace => crate::ui::project_workspace::populate_workspace(self, doc),
                DocKind::App => self.populate_app(doc),
            }
        }
        self.suppress.set(false);
    }

    pub(crate) fn add_row(&self, group: &adw::PreferencesGroup, row: &impl IsA<gtk::Widget>) {
        group.add(row);
        self.rows
            .borrow_mut()
            .push((group.clone(), row.clone().upcast::<gtk::Widget>()));
    }

    pub(crate) fn register_focus(&self, field: FieldId, widget: &impl IsA<gtk::Widget>) {
        self.editor
            .focus
            .borrow_mut()
            .insert(field, widget.clone().upcast::<gtk::Widget>());
    }

    pub(crate) fn set_entry_text(&self, entry: &gtk::Entry, text: &str) {
        self.suppress.set(true);
        entry.set_text(text);
        self.suppress.set(false);
    }

    pub(crate) fn apply_entry(
        &self,
        entry: &gtk::Entry,
        apply: impl FnOnce(&mut ProjectDoc) -> Result<(), String>,
    ) {
        match self.editor.edit(apply) {
            Ok(()) => {
                entry.remove_css_class("error");
                self.editor.set_form_error("");
            }
            Err(err) => {
                entry.add_css_class("error");
                self.editor.set_form_error(&err);
            }
        }
    }

    pub(crate) fn apply_selection(
        &self,
        apply: impl FnOnce(&mut ProjectDoc) -> Result<(), String>,
    ) {
        match self.editor.edit(apply) {
            Ok(()) => self.editor.set_form_error(""),
            Err(err) => self.editor.set_form_error(&err),
        }
    }

    pub(crate) fn reset_entry(
        &self,
        entry: &gtk::Entry,
        text: &str,
        apply: impl FnOnce(&mut ProjectDoc) -> Result<(), String>,
    ) {
        self.set_entry_text(entry, text);
        self.apply_entry(entry, apply);
    }

    pub(crate) fn reset_dropdown(
        &self,
        drop: &gtk::DropDown,
        index: usize,
        apply: impl FnOnce(&mut ProjectDoc) -> Result<(), String>,
    ) {
        self.suppress.set(true);
        drop.set_selected(index as u32);
        self.suppress.set(false);
        self.apply_selection(apply);
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn text_field(
        &self,
        group: &adw::PreferencesGroup,
        field: FieldId,
        title: &str,
        desc: &str,
        value: &str,
        on_change: impl Fn(&FormView, &gtk::Entry, &str) + 'static,
        on_reset: impl Fn(&FormView, &gtk::Entry) + 'static,
    ) -> (adw::ActionRow, gtk::Entry) {
        let row = adw::ActionRow::new();
        row.set_title(title);
        row.set_subtitle(desc);
        row.set_subtitle_lines(0);
        let entry = gtk::Entry::new();
        entry.set_text(value);
        entry.set_width_chars(22);
        entry.set_valign(gtk::Align::Center);
        let reset_btn = reset_button(&self.editor.ctx);
        let suffix = widgets::hbox(6);
        suffix.set_valign(gtk::Align::Center);
        suffix.append(&entry);
        suffix.append(&reset_btn);
        row.add_suffix(&suffix);
        self.add_row(group, &row);
        self.register_focus(field, &entry);

        let form = self.clone();
        entry.connect_changed(move |entry| {
            if form.suppress.get() {
                return;
            }
            let text = entry.text().to_string();
            on_change(&form, entry, &text);
        });
        let form = self.clone();
        let entry_cb = entry.clone();
        reset_btn.connect_clicked(move |_| {
            if form.suppress.get() {
                return;
            }
            on_reset(&form, &entry_cb);
        });
        (row, entry)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn dropdown_field(
        &self,
        group: &adw::PreferencesGroup,
        field: FieldId,
        title: &str,
        desc: &str,
        choices: Vec<String>,
        selected: usize,
        on_select: impl Fn(&FormView, &str) + 'static,
        on_reset: impl Fn(&FormView, &gtk::DropDown) + 'static,
    ) -> gtk::DropDown {
        let row = adw::ActionRow::new();
        row.set_title(title);
        row.set_subtitle(desc);
        row.set_subtitle_lines(0);
        let drop = build_dropdown(&choices, selected);
        let reset_btn = reset_button(&self.editor.ctx);
        let suffix = widgets::hbox(6);
        suffix.set_valign(gtk::Align::Center);
        suffix.append(&drop);
        suffix.append(&reset_btn);
        row.add_suffix(&suffix);
        self.add_row(group, &row);
        self.register_focus(field, &drop);

        let form = self.clone();
        let drop_cb = drop.clone();
        drop.connect_selected_notify(move |drop| {
            if form.suppress.get() {
                return;
            }
            let index = drop.selected() as usize;
            if let Some(choice) = choices.get(index) {
                on_select(&form, choice);
            }
        });
        let form = self.clone();
        reset_btn.connect_clicked(move |_| {
            if form.suppress.get() {
                return;
            }
            on_reset(&form, &drop_cb);
        });
        drop
    }
}

pub(crate) fn reset_button(ctx: &Ctx) -> gtk::Button {
    let button = gtk::Button::with_label(&ctx.t_or("project.reset_default", "恢复默认", "Reset"));
    button.add_css_class("flat");
    button.set_valign(gtk::Align::Center);
    button
}

pub(crate) fn build_dropdown(choices: &[String], selected: usize) -> gtk::DropDown {
    let refs: Vec<&str> = choices.iter().map(String::as_str).collect();
    let drop = gtk::DropDown::from_strings(&refs);
    if selected < choices.len() {
        drop.set_selected(selected as u32);
    }
    drop.set_valign(gtk::Align::Center);
    drop
}
