//! 项目编辑页共享状态：工作文档、脏标记、字段聚焦与错误展示。

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::project_edit::{FieldId, ProjectDoc, RawParseError, SaveIssue, field_for_error};
use crate::ui::Ctx;

/// 保存成功后需要继续执行的模式切换动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PendingAfterSave {
    #[default]
    None,
    Raw,
}

/// 项目编辑页的运行态（仅主线程访问）。
#[derive(Debug, Clone)]
pub struct EditorState {
    pub doc: Option<ProjectDoc>,
    pub loaded_path: Option<PathBuf>,
    pub saved_text: String,
    pub dirty: bool,
    pub saving: bool,
    pub raw_mode: bool,
    pub raw_error: Option<RawParseError>,
    pub save_issues: Vec<SaveIssue>,
    pub save_failure: Option<String>,
    pub status: Option<String>,
    pub pending_after_save: PendingAfterSave,
    pub last_lang: String,
}

impl EditorState {
    fn new(lang: &str) -> Self {
        Self {
            doc: None,
            loaded_path: None,
            saved_text: String::new(),
            dirty: false,
            saving: false,
            raw_mode: false,
            raw_error: None,
            save_issues: Vec::new(),
            save_failure: None,
            status: None,
            pending_after_save: PendingAfterSave::None,
            last_lang: lang.to_string(),
        }
    }
}

/// 编辑页控制器（克隆共享状态句柄）。
#[derive(Clone)]
pub struct Editor {
    pub ctx: Ctx,
    pub state: Rc<RefCell<EditorState>>,
    pub focus: Rc<RefCell<HashMap<FieldId, gtk::Widget>>>,
    dirty_label: gtk::Label,
    form_error: gtk::Label,
    status_label: gtk::Label,
}

impl Editor {
    pub fn new(
        ctx: Ctx,
        dirty_label: gtk::Label,
        form_error: gtk::Label,
        status_label: gtk::Label,
    ) -> Self {
        let lang = ctx.state.borrow().lang().to_string();
        Self {
            ctx,
            state: Rc::new(RefCell::new(EditorState::new(&lang))),
            focus: Rc::new(RefCell::new(HashMap::new())),
            dirty_label,
            form_error,
            status_label,
        }
    }

    /// 更新脏标记并同步到全局状态（供换项目 / 关窗确认）与页内指示器。
    pub fn set_dirty(&self, dirty: bool) {
        {
            let mut state = self.state.borrow_mut();
            state.dirty = dirty;
        }
        self.ctx.state.borrow_mut().project_dirty = dirty;
        let text = self
            .ctx
            .t_or("project.unsaved", "● 未保存的修改", "● Unsaved changes");
        self.dirty_label.set_text(&text);
        self.dirty_label.set_visible(dirty);
    }

    pub fn sync_dirty_label(&self, dirty: bool) {
        self.set_dirty(dirty);
    }

    pub fn set_saving(&self, saving: bool) {
        self.state.borrow_mut().saving = saving;
        self.ctx.refresh();
    }

    /// 对当前文档做一次补丁编辑；失败时不置脏。
    pub fn edit(
        &self,
        apply: impl FnOnce(&mut ProjectDoc) -> Result<(), String>,
    ) -> Result<(), String> {
        {
            let mut state = self.state.borrow_mut();
            let doc = state
                .doc
                .as_mut()
                .ok_or_else(|| "尚未打开工程".to_string())?;
            apply(doc)?;
            state.dirty = true;
        }
        self.ctx.state.borrow_mut().project_dirty = true;
        let text = self
            .ctx
            .t_or("project.unsaved", "● 未保存的修改", "● Unsaved changes");
        self.dirty_label.set_text(&text);
        self.dirty_label.set_visible(true);
        self.ctx.refresh();
        Ok(())
    }

    pub fn set_form_error(&self, message: &str) {
        let message = crate::ui::diagnostics::scrub(&self.ctx, message);
        self.form_error.set_text(&message);
        self.form_error.set_visible(!message.is_empty());
    }

    pub fn set_status(&self, message: Option<String>) {
        let message = message.map(|text| crate::ui::diagnostics::scrub(&self.ctx, &text));
        self.state.borrow_mut().status = message.clone();
        self.status_label.set_text(message.as_deref().unwrap_or(""));
        self.status_label
            .set_visible(message.as_deref().is_some_and(|text| !text.is_empty()));
    }

    pub fn clear_field_errors(&self) {
        for widget in self.focus.borrow().values() {
            widget.remove_css_class("error");
        }
    }

    /// 根据诊断 message 推测字段并标红 / 聚焦（认不出时仅展示错误列表）。
    pub fn flag_issues(&self, issues: &[SaveIssue]) {
        self.clear_field_errors();
        let mut focused = false;
        let focus = self.focus.borrow();
        for issue in issues {
            let Some(field) = field_for_error(&issue.message) else {
                continue;
            };
            let Some(widget) = focus.get(&field) else {
                continue;
            };
            widget.add_css_class("error");
            if !focused {
                widget.grab_focus();
                focused = true;
            }
        }
    }

    pub fn format_raw_error(&self, err: &RawParseError) -> String {
        let message = crate::ui::diagnostics::scrub(&self.ctx, &err.message);
        if self.ctx.state.borrow().lang() == "zh" {
            format!(
                "TOML 语法错误：第 {} 行，第 {} 列：{message}",
                err.line, err.column
            )
        } else {
            format!(
                "TOML syntax error at line {}, column {}: {message}",
                err.line, err.column
            )
        }
    }
}
