//! 新建项目向导：模板选择、实时标识符 / 校验 / polypack.toml 摘要、冲突检测与异步 init。

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::gio::prelude::FileExt;
use adw::prelude::*;
use adw::{gio, gtk};
use libadwaita as adw;

use crate::new_project::{self, Template, TemplatePreview};
use crate::ui::{Ctx, widgets};

/// 向导打开参数。
pub struct WizardOptions {
    pub template: Template,
    pub initial_dir: Option<PathBuf>,
}

impl WizardOptions {
    pub fn new(template: Template, initial_dir: Option<PathBuf>) -> Self {
        Self {
            template,
            initial_dir,
        }
    }
}

mod create;

pub(super) type OnCreated = Rc<dyn Fn(&Ctx, &Path)>;

pub(super) struct FormState {
    template: Cell<Template>,
    dir: RefCell<Option<PathBuf>>,
    running: Cell<bool>,
    completed: Cell<bool>,
    sync: Cell<bool>,
    conflict_key: RefCell<String>,
}

/// 打开新建项目对话框；`on_created` 在用户点击「进入项目」时以工程根目录回调。
pub fn present(ctx: &Ctx, options: WizardOptions, on_created: impl Fn(&Ctx, &Path) + 'static) {
    let on_created: OnCreated = Rc::new(on_created);
    let content = widgets::vbox(12);
    content.set_margin_top(16);
    content.set_margin_bottom(16);
    content.set_margin_start(18);
    content.set_margin_end(18);

    // 模板
    let template_label = widgets::section(&ctx.t_or("new_project.template", "模板", "Template"));
    let app_label = ctx.t_or(
        "new_project.template_app",
        "全栈示例应用（app）",
        "Full-stack sample app (app)",
    );
    let watch_label = ctx.t_or(
        "new_project.template_watchos",
        "watchOS 伴生模板（实验）（watchos）",
        "watchOS companion template (experimental) (watchos)",
    );
    let template_dd = gtk::DropDown::from_strings(&[app_label.as_str(), watch_label.as_str()]);
    template_dd.set_selected(if options.template == Template::Watchos {
        1
    } else {
        0
    });

    // 名称 / 版本
    let name_entry = gtk::Entry::new();
    name_entry.set_text(options.template.default_name());
    name_entry.set_placeholder_text(Some("pax-notes"));
    let version_entry = gtk::Entry::new();
    version_entry.set_text(options.template.default_version());
    let id_label = widgets::dim("");
    let name_box = widgets::vbox(4);
    name_box.append(&widgets::label(&ctx.t_or(
        "new_project.name",
        "应用名",
        "App name",
    )));
    name_box.append(&name_entry);
    name_box.append(&id_label);
    let version_box = widgets::vbox(4);
    version_box.append(&widgets::label(&ctx.t_or(
        "new_project.version",
        "版本",
        "Version",
    )));
    version_box.append(&version_entry);

    // 保存位置
    let folder_label = widgets::dim("");
    folder_label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    let folder_btn = gtk::Button::with_label(&ctx.tr("common.choose_folder"));
    let folder_row = widgets::hbox(8);
    folder_row.append(&folder_btn);
    folder_row.append(&folder_label);
    let dir_entry = gtk::Entry::new();
    dir_entry.set_placeholder_text(Some("/path/to/project"));
    let advanced = gtk::Expander::new(Some(&ctx.t_or("new_project.advanced", "高级", "Advanced")));
    let advanced_box = widgets::vbox(4);
    advanced_box.append(&widgets::dim(&ctx.t_or(
        "new_project.dir_override",
        "目标路径（可直接编辑，等同于保存位置）",
        "Target path (editable; same as save location)",
    )));
    advanced_box.append(&dir_entry);
    advanced.set_child(Some(&advanced_box));

    // 摘要
    let preview_box = widgets::vbox(4);
    preview_box.add_css_class("card");
    let preview_inner = widgets::vbox(4);
    preview_inner.set_margin_top(10);
    preview_inner.set_margin_bottom(10);
    preview_inner.set_margin_start(12);
    preview_inner.set_margin_end(12);
    preview_inner.append(&widgets::section(&ctx.t_or(
        "new_project.preview_title",
        "polypack.toml 摘要（以 CLI 实际生成为准）",
        "polypack.toml summary (CLI output is authoritative)",
    )));
    let preview_label = widgets::wrap("");
    preview_label.add_css_class("monospace");
    preview_inner.append(&preview_label);
    preview_box.append(&preview_inner);

    // 冲突
    let conflicts_box = widgets::vbox(4);
    let conflicts_label = widgets::wrap("");
    conflicts_label.add_css_class("error");
    let force_check = gtk::CheckButton::with_label(&ctx.t_or(
        "new_project.force",
        "覆盖已有文件",
        "Overwrite existing files",
    ));
    conflicts_box.append(&conflicts_label);
    conflicts_box.append(&force_check);
    conflicts_box.set_visible(false);

    let validation_label = widgets::error_label("");
    validation_label.set_visible(false);
    let status_label = widgets::dim("");
    let error_box = widgets::vbox(6);

    let buttons = widgets::hbox(8);
    buttons.set_halign(gtk::Align::End);
    let back_btn = gtk::Button::with_label(&ctx.t_or("common.back", "返回", "Back"));
    back_btn.add_css_class("flat");
    let create_btn = gtk::Button::with_label(&ctx.t_or("new_project.create", "创建", "Create"));
    create_btn.add_css_class("suggested");
    buttons.append(&back_btn);
    buttons.append(&create_btn);

    content.append(&template_label);
    content.append(&template_dd);
    content.append(&name_box);
    content.append(&version_box);
    content.append(&widgets::label(&ctx.t_or(
        "new_project.location",
        "保存位置",
        "Save location",
    )));
    content.append(&folder_row);
    content.append(&advanced);
    content.append(&preview_box);
    content.append(&conflicts_box);
    content.append(&validation_label);
    content.append(&status_label);
    content.append(&error_box);
    content.append(&buttons);

    let form_scroll = widgets::scrolled(&content, true);
    let result_box = gtk::Box::new(gtk::Orientation::Vertical, 10);
    result_box.set_margin_top(18);
    result_box.set_margin_bottom(18);
    result_box.set_margin_start(18);
    result_box.set_margin_end(18);
    let result_scroll = widgets::scrolled(&result_box, true);
    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    stack.add_named(&form_scroll, Some("form"));
    stack.add_named(&result_scroll, Some("result"));

    let dialog = adw::Dialog::builder()
        .title(ctx.t_or("new_project.title", "新建项目", "New project"))
        .content_width(640)
        .content_height(620)
        .child(&stack)
        .build();

    let initial_dir = options
        .initial_dir
        .clone()
        .filter(|path| !path.as_os_str().is_empty());
    if let Some(dir) = &initial_dir {
        let text = dir.to_string_lossy().to_string();
        folder_label.set_text(&text);
        dir_entry.set_text(&text);
    }
    let state = Rc::new(FormState {
        template: Cell::new(options.template),
        dir: RefCell::new(initial_dir),
        running: Cell::new(false),
        completed: Cell::new(false),
        sync: Cell::new(false),
        conflict_key: RefCell::new(String::new()),
    });

    // 表单刷新：标识符、摘要、校验、冲突与按钮可用性
    let refresh: Rc<dyn Fn()> = {
        let ctx = ctx.clone();
        let state = state.clone();
        let name_entry = name_entry.clone();
        let version_entry = version_entry.clone();
        let id_label = id_label.clone();
        let preview_label = preview_label.clone();
        let conflicts_box = conflicts_box.clone();
        let conflicts_label = conflicts_label.clone();
        let force_check = force_check.clone();
        let validation_label = validation_label.clone();
        let create_btn = create_btn.clone();
        Rc::new(move || {
            let name = name_entry.text().to_string();
            let version = version_entry.text().to_string();
            let template = state.template.get();
            let identifier = new_project::identifier_for(&name);
            id_label.set_text(&format!(
                "{}: {identifier}",
                ctx.t_or(
                    "new_project.identifier",
                    "标识符预览（仅展示）",
                    "Identifier preview (display only)"
                )
            ));
            preview_label.set_text(&preview_text(&new_project::preview(
                template, &name, &version,
            )));
            let mut problem: Option<String> = None;
            if let Err(err) = new_project::validate_name(&name) {
                problem = Some(err.message(state_lang(&ctx)));
            } else if let Err(err) = new_project::validate_version(&version) {
                problem = Some(err.message(state_lang(&ctx)));
            }
            let dir = state.dir.borrow().clone();
            let mut conflicts = Vec::new();
            if problem.is_none() {
                match &dir {
                    None => {
                        problem =
                            Some(new_project::TargetDirError::NotSet.message(state_lang(&ctx)))
                    }
                    Some(dir) => match new_project::check_target_dir(dir) {
                        Err(err) => problem = Some(err.message(state_lang(&ctx))),
                        Ok(()) => {
                            conflicts = new_project::conflicts(dir, template);
                        }
                    },
                }
            }
            let key = conflicts.join("\n");
            if *state.conflict_key.borrow() != key {
                *state.conflict_key.borrow_mut() = key;
                state.sync.set(true);
                force_check.set_active(false);
                state.sync.set(false);
            }
            conflicts_box.set_visible(!conflicts.is_empty());
            if !conflicts.is_empty() {
                conflicts_label.set_text(&format!(
                    "{}\n{}",
                    ctx.t_or(
                        "new_project.conflicts_title",
                        "目标目录已存在以下模板文件：",
                        "These template files already exist in the target folder:"
                    ),
                    conflicts.join("\n")
                ));
                if problem.is_none() && !force_check.is_active() {
                    problem = Some(ctx.t_or(
                        "new_project.conflicts_block",
                        "存在冲突：勾选「覆盖已有文件」或更换保存位置。",
                        "Conflicts found: tick Overwrite existing files or change the location.",
                    ));
                }
            }
            match &problem {
                Some(text) => {
                    validation_label.set_text(&crate::ui::diagnostics::scrub(&ctx, text));
                    validation_label.set_visible(true);
                }
                None => validation_label.set_visible(false),
            }
            let enabled = problem.is_none() && !state.running.get() && !state.completed.get();
            create_btn.set_sensitive(enabled);
        })
    };
    refresh();

    // 保存位置选择与路径覆盖
    {
        let ctx = ctx.clone();
        let state = state.clone();
        let folder_label = folder_label.clone();
        let dir_entry = dir_entry.clone();
        let refresh = refresh.clone();
        folder_btn.connect_clicked(move |_| {
            let chooser = gtk::FileDialog::new();
            chooser.set_title(&ctx.tr("common.choose_folder"));
            chooser.set_modal(true);
            let state = state.clone();
            let folder_label = folder_label.clone();
            let dir_entry = dir_entry.clone();
            let refresh = refresh.clone();
            chooser.select_folder(
                Some(&ctx.window),
                None::<&gio::Cancellable>,
                move |result| {
                    if let Ok(file) = result
                        && let Some(path) = file.path()
                    {
                        let text = path.to_string_lossy().to_string();
                        *state.dir.borrow_mut() = Some(path);
                        folder_label.set_text(&text);
                        state.sync.set(true);
                        dir_entry.set_text(&text);
                        state.sync.set(false);
                        refresh();
                    }
                },
            );
        });
    }
    {
        let state = state.clone();
        let folder_label = folder_label.clone();
        let refresh = refresh.clone();
        dir_entry.connect_changed(move |entry| {
            if state.sync.get() {
                return;
            }
            let text = entry.text().trim().to_string();
            folder_label.set_text(&text);
            *state.dir.borrow_mut() = if text.is_empty() {
                None
            } else {
                Some(PathBuf::from(text))
            };
            refresh();
        });
    }
    {
        let state = state.clone();
        let name_entry = name_entry.clone();
        let refresh = refresh.clone();
        template_dd.connect_selected_notify(move |dd| {
            let next = if dd.selected() == 1 {
                Template::Watchos
            } else {
                Template::App
            };
            let prev = state.template.get();
            if prev == next {
                return;
            }
            let current = name_entry.text().trim().to_string();
            if current.is_empty() || current == prev.default_name() {
                name_entry.set_text(next.default_name());
            }
            state.template.set(next);
            refresh();
        });
    }
    {
        let refresh = refresh.clone();
        name_entry.connect_changed(move |_| refresh());
    }
    {
        let refresh = refresh.clone();
        version_entry.connect_changed(move |_| refresh());
    }
    {
        let state = state.clone();
        let refresh = refresh.clone();
        force_check.connect_toggled(move |_| {
            if !state.sync.get() {
                refresh();
            }
        });
    }
    {
        let dialog_weak = dialog.downgrade();
        back_btn.connect_clicked(move |_| {
            if let Some(dialog) = dialog_weak.upgrade() {
                dialog.close();
            }
        });
    }

    // 创建（异步 init）
    create::wire(create::CreateUi {
        ctx: ctx.clone(),
        state: state.clone(),
        dialog: dialog.downgrade(),
        name_entry: name_entry.clone(),
        version_entry: version_entry.clone(),
        force_check: force_check.clone(),
        status_label: status_label.clone(),
        error_box: error_box.clone(),
        refresh: refresh.clone(),
        stack: stack.clone(),
        result_box: result_box.clone(),
        on_created: on_created.clone(),
        create_btn: create_btn.clone(),
    });

    dialog.present(Some(&ctx.window));
}

fn state_lang(ctx: &Ctx) -> &'static str {
    if ctx.state.borrow().lang() == "zh" {
        "zh"
    } else {
        "en"
    }
}

fn preview_text(preview: &TemplatePreview) -> String {
    let mut lines = vec![
        "[package]".to_string(),
        format!("name = {:?}", preview.package_name),
        format!("version = {:?}", preview.package_version),
        "[ui]".to_string(),
        format!("framework = {:?}", preview.ui_framework),
        format!("entry = {:?}", preview.ui_entry),
        "[core]".to_string(),
        format!("crate = {:?}", preview.core_crate),
        "[targets]".to_string(),
    ];
    for (target, format) in &preview.targets {
        lines.push(format!("{target} = {{ format = {format:?} }}"));
    }
    lines.push("[retention]".to_string());
    lines.push(format!("cache_days = {}", preview.retention_cache_days));
    lines.push(format!("cache_gib = {}", preview.retention_cache_gib));
    lines.push(format!(
        "artifact_builds = {}",
        preview.retention_artifact_builds
    ));
    lines.join("\n")
}
