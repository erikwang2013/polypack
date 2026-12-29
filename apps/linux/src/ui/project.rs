//! 项目页：只读概览 + 保注释表单编辑 / 原始 TOML + 保存前校验与原子替换。

use std::cell::RefCell;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::project_edit::ProjectDoc;
use crate::ui::project_form::FormView;
use crate::ui::project_info::render_info;
use crate::ui::project_raw::RawView;
use crate::ui::project_save::{request_reload, request_save, request_toggle_mode};
use crate::ui::project_state::{Editor, PendingAfterSave};
use crate::ui::project_validation::ValidationView;
use crate::ui::{Ctx, widgets};

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let banner = adw::Banner::new("");
    banner.set_revealed(false);
    let root = widgets::vbox(0);
    root.append(&banner);

    let page = adw::PreferencesPage::new();
    root.append(&widgets::scrolled(&page, true));

    // 工程概览
    let info_group = adw::PreferencesGroup::new();
    ctx.bind_text_or(&info_group, "project.info_title", "工程信息", "Project");
    page.add(&info_group);

    // 编辑操作区
    let actions_group = adw::PreferencesGroup::new();
    ctx.bind_text_or(&actions_group, "project.edit_title", "编辑", "Edit");
    page.add(&actions_group);
    let edit_hint = widgets::dim(&ctx.t_or(
        "project.edit_hint",
        "修改后点击「保存」；保存前会经 sidecar 校验，通过后才原子替换原文件。",
        "Click Save after editing; the candidate is validated via sidecar before atomically replacing the file.",
    ));
    ctx.bind_text_or(
        &edit_hint,
        "project.edit_hint",
        "修改后点击「保存」；保存前会经 sidecar 校验，通过后才原子替换原文件。",
        "Click Save after editing; the candidate is validated via sidecar before atomically replacing the file.",
    );
    let buttons = widgets::hbox(8);
    let save_btn = gtk::Button::with_label("");
    ctx.bind_text(&save_btn, "common.save");
    save_btn.add_css_class("suggested");
    save_btn.set_sensitive(false);
    let cancel_btn = gtk::Button::with_label("");
    ctx.bind_text(&cancel_btn, "common.cancel");
    cancel_btn.add_css_class("flat");
    cancel_btn.set_sensitive(false);
    let reload_btn = gtk::Button::with_label("");
    ctx.bind_text_or(&reload_btn, "project.reload", "重新加载", "Reload");
    reload_btn.add_css_class("flat");
    reload_btn.set_sensitive(false);
    let switch_btn = gtk::Button::with_label("");
    ctx.bind_text_or(&switch_btn, "project.raw_toggle", "原始 TOML", "Raw TOML");
    switch_btn.add_css_class("flat");
    switch_btn.set_sensitive(false);
    buttons.append(&save_btn);
    buttons.append(&cancel_btn);
    buttons.append(&reload_btn);
    buttons.append(&switch_btn);
    actions_group.add(&buttons);
    actions_group.add(&edit_hint);
    let dirty_label = widgets::dim("");
    dirty_label.set_visible(false);
    actions_group.add(&dirty_label);
    let status_label = widgets::wrap("");
    status_label.set_visible(false);
    actions_group.add(&status_label);
    let form_error = widgets::error_label("");
    form_error.set_visible(false);
    actions_group.add(&form_error);

    let editor = Editor::new(
        ctx.clone(),
        dirty_label.clone(),
        form_error.clone(),
        status_label.clone(),
    );
    let validation = ValidationView::build(ctx, &page, banner.clone());
    let form = FormView::build(&editor, &page);
    let raw = RawView::build(&editor, &page);

    {
        let editor = editor.clone();
        let form = form.clone();
        let raw = raw.clone();
        save_btn.connect_clicked(move |_| {
            request_save(&editor, &form, &raw, PendingAfterSave::None);
        });
    }
    {
        let editor = editor.clone();
        let form = form.clone();
        let raw = raw.clone();
        cancel_btn.connect_clicked(move |_| request_reload(&editor, &form, &raw));
    }
    {
        let editor = editor.clone();
        let form = form.clone();
        let raw = raw.clone();
        reload_btn.connect_clicked(move |_| request_reload(&editor, &form, &raw));
    }
    {
        let editor = editor.clone();
        let form = form.clone();
        let raw = raw.clone();
        switch_btn.connect_clicked(move |_| request_toggle_mode(&editor, &form, &raw));
    }

    let info_rows: Rc<RefCell<Vec<gtk::Widget>>> = Rc::new(RefCell::new(Vec::new()));

    {
        let info_group = info_group.clone();
        let info_rows = info_rows.clone();
        let actions_group = actions_group.clone();
        let editor = editor.clone();
        let form = form.clone();
        let raw = raw.clone();
        let validation = validation.clone();
        let save_btn = save_btn.clone();
        let cancel_btn = cancel_btn.clone();
        let reload_btn = reload_btn.clone();
        let switch_btn = switch_btn.clone();
        let ctx_state = ctx.clone();

        ctx.register(move |state| {
            // 工程切换 / 首次打开：从磁盘装载工作文档。
            let project_path = state.project.as_ref().map(|p| p.config_path.clone());
            let (loaded_path, has_doc) = {
                let st = editor.state.borrow();
                (st.loaded_path.clone(), st.doc.is_some())
            };
            match &project_path {
                None => {
                    if has_doc {
                        {
                            let mut st = editor.state.borrow_mut();
                            st.doc = None;
                            st.loaded_path = None;
                            st.saved_text.clear();
                            st.dirty = false;
                            st.saving = false;
                            st.raw_mode = false;
                            st.raw_error = None;
                            st.save_issues.clear();
                            st.save_failure = None;
                            st.status = None;
                            st.pending_after_save = PendingAfterSave::None;
                        }
                        editor.sync_dirty_label(false);
                        editor.set_form_error("");
                        editor.set_status(None);
                        raw.clear_error();
                        raw.set_text_suppressed("");
                        form.reload();
                        editor.ctx.state.borrow_mut().project_save.invalidate();
                    }
                }
                Some(path) => {
                    if loaded_path.as_ref() != Some(path) {
                        let loaded = ProjectDoc::load(path);
                        match loaded {
                            Ok(doc) => {
                                let saved = doc.original.clone();
                                {
                                    let mut st = editor.state.borrow_mut();
                                    st.doc = Some(doc);
                                    st.loaded_path = Some(path.clone());
                                    st.saved_text = saved.clone();
                                    st.dirty = false;
                                    st.saving = false;
                                    st.raw_mode = false;
                                    st.raw_error = None;
                                    st.save_issues.clear();
                                    st.save_failure = None;
                                    st.status = None;
                                    st.pending_after_save = PendingAfterSave::None;
                                }
                                {
                                    let mut app = ctx_state.state.borrow_mut();
                                    app.project_dirty = false;
                                    app.project_save.invalidate();
                                }
                                editor.sync_dirty_label(false);
                                editor.set_form_error("");
                                editor.set_status(None);
                                raw.clear_error();
                                raw.set_text_suppressed(&saved);
                                form.reload();
                            }
                            Err(err) => {
                                editor.set_form_error(&err);
                            }
                        }
                    } else {
                        let lang = state.lang().to_string();
                        let changed = {
                            let mut st = editor.state.borrow_mut();
                            if st.last_lang != lang {
                                st.last_lang = lang;
                                true
                            } else {
                                false
                            }
                        };
                        if changed {
                            let (dirty, saving, loaded) = {
                                let st = editor.state.borrow();
                                (st.dirty, st.saving, st.doc.is_some())
                            };
                            if !dirty && !saving && loaded {
                                form.reload();
                            }
                        }
                    }
                }
            }

            let (kind, raw_mode, saving, dirty, has_doc) = {
                let st = editor.state.borrow();
                (
                    st.doc.as_ref().map(ProjectDoc::kind),
                    st.raw_mode,
                    st.saving || state.project_save.saving(),
                    st.dirty,
                    st.doc.is_some(),
                )
            };
            editor.sync_dirty_label(dirty);

            form.set_mode_visible(raw_mode, if has_doc { kind } else { None });
            raw.set_active(raw_mode && has_doc, saving);
            save_btn.set_sensitive(has_doc && dirty && !saving);
            cancel_btn.set_sensitive(has_doc && dirty && !saving);
            reload_btn.set_sensitive(has_doc && !saving);
            switch_btn.set_sensitive(has_doc && !saving);
            switch_btn.set_label(&if raw_mode {
                state.t_or("project.form_toggle", "返回表单", "Back to form")
            } else {
                state.t_or("project.raw_toggle", "原始 TOML", "Raw TOML")
            });

            // 工程概览
            actions_group.set_visible(has_doc);
            render_info(state, &info_group, &info_rows);

            raw.render_error();
            validation.render(&editor, state);
        });
    }

    root.upcast()
}
