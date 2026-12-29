//! 部署（LINE LIFF）页：配置加载/表单与原始 TOML 编辑、本地校验保存、dry-run 校验与结果卡片。

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::deploy::{
    DEFAULT_STATIC_DIR, DeployFinished, DeployIssue, DeploySaveError, LIFF_EXAMPLE_TEMPLATE,
    LiffConfig, apply_form, default_config_path, example_config, extract_fields, format_scopes,
    load_text, parse_config, parse_scopes, resolve_project_path, save_form, save_raw,
};
use crate::ui::release::LocalError;
use crate::ui::{AppState, Ctx, diagnostics};

mod cards;
mod form;
mod run;

pub(crate) use run::{choose_dir, run_clicked};

pub(crate) const E_DEPLOY_0001: &str = "polypack::E_DEPLOY_0001";

#[derive(Clone)]
pub(crate) enum FileNotice {
    Missing,
    Loaded(PathBuf),
    Saved(PathBuf),
}

#[derive(Clone)]
pub(crate) enum OutputView {
    Local(LocalError),
    MissingConfig(PathBuf),
    MissingDir(PathBuf),
    Run(Box<DeployFinished>),
}

pub(crate) struct DeployShared {
    pub(crate) ctx: Ctx,
    pub(crate) page: form::DeployPage,
    pub(crate) rendered_project: Rc<RefCell<Option<PathBuf>>>,
    pub(crate) suppress: Rc<Cell<bool>>,
    pub(crate) dirty: Rc<Cell<bool>>,
    pub(crate) raw_mode: Rc<Cell<bool>>,
    pub(crate) file_notice: Rc<RefCell<FileNotice>>,
    pub(crate) issues: Rc<RefCell<Vec<DeployIssue>>>,
    pub(crate) io_error: Rc<RefCell<Option<String>>>,
    pub(crate) running: Rc<Cell<bool>>,
    pub(crate) output: Rc<RefCell<Option<OutputView>>>,
}

pub(crate) fn build(ctx: &Ctx) -> gtk::Widget {
    let (widget, page) = form::build(ctx);
    let shared = Rc::new(DeployShared {
        ctx: ctx.clone(),
        page,
        rendered_project: Rc::new(RefCell::new(None)),
        suppress: Rc::new(Cell::new(false)),
        dirty: Rc::new(Cell::new(false)),
        raw_mode: Rc::new(Cell::new(false)),
        file_notice: Rc::new(RefCell::new(FileNotice::Missing)),
        issues: Rc::new(RefCell::new(Vec::new())),
        io_error: Rc::new(RefCell::new(None)),
        running: Rc::new(Cell::new(false)),
        output: Rc::new(RefCell::new(None)),
    });
    run::wire(&shared);
    let refresh_shared = shared.clone();
    ctx.register(move |state| refresh(&refresh_shared, state));
    widget
}

fn project_root(ctx: &Ctx) -> Option<PathBuf> {
    ctx.state
        .borrow()
        .project
        .as_ref()
        .map(|project| project.root.clone())
}

fn empty_config() -> LiffConfig {
    LiffConfig {
        schema: 1,
        liff_id: String::new(),
        endpoint: String::new(),
        channel_id: String::new(),
        scopes: Vec::new(),
    }
}

pub(crate) fn config_path(shared: &Rc<DeployShared>, root: &Path) -> PathBuf {
    let text = shared.page.config_entry.text().trim().to_string();
    if text.is_empty() {
        default_config_path(root)
    } else {
        resolve_project_path(root, &text)
    }
}

fn form_config(shared: &Rc<DeployShared>) -> LiffConfig {
    let page = &shared.page;
    LiffConfig {
        schema: 1,
        liff_id: page.liff_id_entry.text().to_string(),
        endpoint: page.endpoint_entry.text().to_string(),
        channel_id: page.channel_id_entry.text().to_string(),
        scopes: parse_scopes(&page.scopes_entry.text()),
    }
}

fn raw_text(shared: &Rc<DeployShared>) -> String {
    let buffer = shared.page.raw_view.buffer();
    buffer
        .text(&buffer.start_iter(), &buffer.end_iter(), false)
        .to_string()
}

fn set_raw_suppressed(shared: &Rc<DeployShared>, text: &str) {
    shared.suppress.set(true);
    let buffer = shared.page.raw_view.buffer();
    buffer.set_text(text);
    shared.suppress.set(false);
}

fn apply_fields_suppressed(shared: &Rc<DeployShared>, config: &LiffConfig) {
    shared.suppress.set(true);
    let page = &shared.page;
    page.liff_id_entry.set_text(&config.liff_id);
    page.endpoint_entry.set_text(&config.endpoint);
    page.channel_id_entry.set_text(&config.channel_id);
    page.scopes_entry.set_text(&format_scopes(&config.scopes));
    shared.suppress.set(false);
}

fn load_from_disk(shared: &Rc<DeployShared>) {
    let Some(root) = project_root(&shared.ctx) else {
        return;
    };
    let path = config_path(shared, &root);
    shared.issues.borrow_mut().clear();
    *shared.io_error.borrow_mut() = None;
    match load_text(&path) {
        Ok(Some(text)) => {
            set_raw_suppressed(shared, &text);
            let fields = extract_fields(&text);
            apply_fields_suppressed(shared, &fields);
            *shared.issues.borrow_mut() = parse_config(&text).err().into_iter().collect();
            *shared.file_notice.borrow_mut() = FileNotice::Loaded(path);
        }
        Ok(None) => {
            set_raw_suppressed(shared, LIFF_EXAMPLE_TEMPLATE);
            apply_fields_suppressed(shared, &example_config());
            *shared.file_notice.borrow_mut() = FileNotice::Missing;
        }
        Err(msg) => {
            set_raw_suppressed(shared, "");
            apply_fields_suppressed(shared, &empty_config());
            *shared.io_error.borrow_mut() = Some(msg);
            *shared.file_notice.borrow_mut() = FileNotice::Missing;
        }
    }
    shared.dirty.set(false);
}

fn apply_save_error(shared: &Rc<DeployShared>, err: &DeploySaveError) {
    match err {
        DeploySaveError::Validation(issue) => {
            *shared.io_error.borrow_mut() = None;
            *shared.issues.borrow_mut() = vec![issue.clone()];
        }
        DeploySaveError::Io(msg) => {
            shared.issues.borrow_mut().clear();
            *shared.io_error.borrow_mut() = Some(msg.clone());
        }
    }
}

fn save_done(shared: &Rc<DeployShared>, path: PathBuf) {
    shared.issues.borrow_mut().clear();
    *shared.io_error.borrow_mut() = None;
    shared.dirty.set(false);
    *shared.file_notice.borrow_mut() = FileNotice::Saved(path);
}

pub(crate) fn save_config(shared: &Rc<DeployShared>) -> bool {
    let Some(root) = project_root(&shared.ctx) else {
        *shared.io_error.borrow_mut() = Some(shared.ctx.t_or(
            "deploy.open_project_first",
            "请先打开工程。",
            "Open a project first.",
        ));
        return false;
    };
    let path = config_path(shared, &root);
    if shared.raw_mode.get() {
        let text = raw_text(shared);
        match save_raw(&path, &text) {
            Ok(config) => {
                apply_fields_suppressed(shared, &config);
                save_done(shared, path);
                true
            }
            Err(err) => {
                apply_save_error(shared, &err);
                false
            }
        }
    } else {
        let config = form_config(shared);
        let existing = raw_text(shared);
        match save_form(&path, &existing, &config) {
            Ok(candidate) => {
                set_raw_suppressed(shared, &candidate);
                save_done(shared, path);
                true
            }
            Err(err) => {
                apply_save_error(shared, &err);
                false
            }
        }
    }
}

fn apply_template(shared: &Rc<DeployShared>) {
    shared.issues.borrow_mut().clear();
    *shared.io_error.borrow_mut() = None;
    set_raw_suppressed(shared, LIFF_EXAMPLE_TEMPLATE);
    apply_fields_suppressed(shared, &example_config());
    shared.dirty.set(true);
    refresh_labels(shared);
}

fn switch_to_raw(shared: &Rc<DeployShared>) {
    let config = form_config(shared);
    let existing = raw_text(shared);
    match apply_form(&existing, &config) {
        Ok(text) => {
            set_raw_suppressed(shared, &text);
            shared.issues.borrow_mut().clear();
            *shared.io_error.borrow_mut() = None;
        }
        Err(issue) => {
            // 现有原始文档无法解析或已知键不是标量：保留原文并如实显示问题。
            *shared.issues.borrow_mut() = vec![issue];
        }
    }
    shared.raw_mode.set(true);
    shared.page.raw_toggle.set_active(true);
    shared.page.stack.set_visible_child_name("raw");
    refresh_labels(shared);
}

fn switch_to_form(shared: &Rc<DeployShared>) {
    let text = raw_text(shared);
    let fields = extract_fields(&text);
    apply_fields_suppressed(shared, &fields);
    *shared.issues.borrow_mut() = if text.trim().is_empty() {
        Vec::new()
    } else {
        parse_config(&text).err().into_iter().collect()
    };
    *shared.io_error.borrow_mut() = None;
    shared.raw_mode.set(false);
    shared.page.form_toggle.set_active(true);
    shared.page.stack.set_visible_child_name("form");
    refresh_labels(shared);
}

fn mark_dirty(shared: &Rc<DeployShared>) {
    if shared.suppress.get() {
        return;
    }
    if !shared.dirty.get() {
        shared.dirty.set(true);
    }
    refresh_labels(shared);
}

fn refresh_labels(shared: &Rc<DeployShared>) {
    let ctx = &shared.ctx;
    let lang = ctx.state.borrow().lang().to_string();
    let has_project = ctx.state.borrow().project.is_some();
    let page = &shared.page;
    if !has_project {
        page.file_status.set_text(&ctx.t_or(
            "deploy.open_project_first",
            "请先打开工程。",
            "Open a project first.",
        ));
        page.file_status.remove_css_class("warning");
    } else if shared.dirty.get() {
        page.file_status
            .set_text(&ctx.t_or("deploy.dirty", "有未保存修改", "Unsaved changes"));
        page.file_status.add_css_class("warning");
    } else {
        page.file_status.remove_css_class("warning");
        let notice = shared.file_notice.borrow().clone();
        let text = match notice {
            FileNotice::Missing => ctx.t_or(
                "deploy.missing_template",
                "未找到配置文件，已填入示例模板；保存后创建文件。",
                "Config file not found; example template loaded. Save to create it.",
            ),
            FileNotice::Loaded(path) => format!(
                "{}: {}",
                ctx.t_or("deploy.loaded", "已载入", "Loaded"),
                path.display()
            ),
            FileNotice::Saved(path) => format!(
                "{}: {}",
                ctx.t_or("deploy.saved", "已保存", "Saved"),
                path.display()
            ),
        };
        page.file_status.set_text(&diagnostics::scrub(ctx, &text));
    }
    page.file_status.set_visible(true);
    let issues = shared.issues.borrow();
    if issues.is_empty() {
        page.issues_label.set_visible(false);
    } else {
        let text = issues
            .iter()
            .map(|issue| issue.message(&lang))
            .collect::<Vec<_>>()
            .join("\n");
        page.issues_label.set_text(&diagnostics::scrub(ctx, &text));
        page.issues_label.set_visible(true);
    }
    drop(issues);
    match shared.io_error.borrow().as_ref() {
        Some(msg) => {
            page.io_error_label.set_text(&diagnostics::scrub(ctx, msg));
            page.io_error_label.set_visible(true);
        }
        None => page.io_error_label.set_visible(false),
    }
}

fn update_controls(shared: &Rc<DeployShared>, state: &AppState) {
    let page = &shared.page;
    let editable = state.project.is_some() && !shared.running.get();
    page.config_entry.set_sensitive(editable);
    page.config_btn.set_sensitive(editable);
    page.save_btn.set_sensitive(editable);
    page.reset_btn.set_sensitive(editable);
    page.template_btn.set_sensitive(editable);
    page.form_toggle.set_sensitive(editable);
    page.raw_toggle.set_sensitive(editable);
    page.liff_id_entry.set_sensitive(editable);
    page.endpoint_entry.set_sensitive(editable);
    page.channel_id_entry.set_sensitive(editable);
    page.scopes_entry.set_sensitive(editable);
    page.raw_view.set_sensitive(editable);
    page.raw_view.set_editable(editable);
    page.dir_entry.set_sensitive(editable);
    page.dir_btn.set_sensitive(editable);
    page.run_btn.set_sensitive(editable);
}

fn refresh(shared: &Rc<DeployShared>, state: &AppState) {
    let root = state.project.as_ref().map(|project| project.root.clone());
    if *shared.rendered_project.borrow() != root {
        *shared.rendered_project.borrow_mut() = root.clone();
        if let Some(root) = &root {
            shared.suppress.set(true);
            shared
                .page
                .config_entry
                .set_text(&default_config_path(root).display().to_string());
            shared.page.dir_entry.set_text(DEFAULT_STATIC_DIR);
            shared.suppress.set(false);
            load_from_disk(shared);
        } else {
            shared.suppress.set(true);
            shared.page.config_entry.set_text("");
            shared.page.dir_entry.set_text(DEFAULT_STATIC_DIR);
            shared.suppress.set(false);
            set_raw_suppressed(shared, "");
            apply_fields_suppressed(shared, &empty_config());
            shared.issues.borrow_mut().clear();
            *shared.io_error.borrow_mut() = None;
            shared.dirty.set(false);
            *shared.file_notice.borrow_mut() = FileNotice::Missing;
        }
        *shared.output.borrow_mut() = None;
        shared.running.set(false);
    }
    refresh_labels(shared);
    update_controls(shared, state);
    cards::render(shared);
}
