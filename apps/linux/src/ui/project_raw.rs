//! 原始 TOML 编辑模式：整份文件编辑，语法错误带行列，保存复用校验闸门。

use std::cell::Cell;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::project_edit::parse_toml;
use crate::ui::project_state::Editor;
use crate::ui::widgets;

#[derive(Clone)]
pub struct RawView {
    pub editor: Editor,
    pub group: adw::PreferencesGroup,
    pub view: gtk::TextView,
    pub error: gtk::Label,
    suppress: Rc<Cell<bool>>,
}

impl RawView {
    pub fn build(editor: &Editor, page: &adw::PreferencesPage) -> Self {
        let ctx = &editor.ctx;
        let group = adw::PreferencesGroup::new();
        ctx.bind_text_or(&group, "project.raw_title", "原始 TOML", "Raw TOML");
        page.add(&group);

        let desc = adw::ActionRow::new();
        desc.set_title(&ctx.t_or(
            "project.raw_desc_title",
            "直接编辑整份配置",
            "Edit the whole config directly",
        ));
        desc.set_subtitle(&ctx.t_or(
            "project.raw_desc",
            "表单无法表达的配置可在此编辑；保存前仍会先经 sidecar 校验，再原子替换原文件。",
            "Use raw TOML for settings the form does not expose; save still validates via sidecar and replaces atomically.",
        ));
        desc.set_subtitle_lines(0);
        group.add(&desc);

        let view = widgets::editable_text_view(true);
        let scrolled = widgets::scrolled_text(&view, 320);
        group.add(&scrolled);

        let error = widgets::error_label("");
        error.set_visible(false);
        group.add(&error);

        let raw = Self {
            editor: editor.clone(),
            group,
            view,
            error,
            suppress: Rc::new(Cell::new(false)),
        };
        raw.wire_events();
        raw
    }

    fn wire_events(&self) {
        let editor = self.editor.clone();
        let error = self.error.clone();
        let suppress = self.suppress.clone();
        self.view.buffer().connect_changed(move |buffer| {
            if suppress.get() {
                return;
            }
            let raw_mode = editor.state.borrow().raw_mode;
            if !raw_mode {
                return;
            }
            let text = buffer
                .text(&buffer.start_iter(), &buffer.end_iter(), false)
                .to_string();
            let saved = editor.state.borrow().saved_text.clone();
            editor.set_dirty(text != saved);
            match parse_toml(&text) {
                Ok(_) => {
                    editor.state.borrow_mut().raw_error = None;
                    error.set_text("");
                    error.set_visible(false);
                }
                Err(err) => {
                    let message = editor.format_raw_error(&err);
                    editor.state.borrow_mut().raw_error = Some(err);
                    error.set_text(&message);
                    error.set_visible(true);
                }
            }
            editor.ctx.refresh();
        });
    }

    pub fn text(&self) -> String {
        let buffer = self.view.buffer();
        buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), false)
            .to_string()
    }

    pub fn set_text_suppressed(&self, text: &str) {
        self.suppress.set(true);
        widgets::set_buffer_text(&self.view, text);
        self.suppress.set(false);
    }

    /// 按编辑状态刷新语法错误横幅（不触发脏标记）。
    pub fn render_error(&self) {
        let err = self.editor.state.borrow().raw_error.clone();
        match err {
            Some(err) => {
                self.error.set_text(&self.editor.format_raw_error(&err));
                self.error.set_visible(true);
            }
            None => {
                self.error.set_text("");
                self.error.set_visible(false);
            }
        }
    }

    pub fn set_active(&self, active: bool, saving: bool) {
        self.group.set_visible(active);
        self.view.set_editable(active && !saving);
        self.view.set_sensitive(!saving);
    }

    pub fn clear_error(&self) {
        self.editor.state.borrow_mut().raw_error = None;
        self.error.set_text("");
        self.error.set_visible(false);
    }
}
