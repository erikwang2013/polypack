//! 插件页：项目 [[plugins]] 列表与授权/安全编辑、签名索引安装/搜索、脚手架/检查/摘要工具。
//!
//! 所有 sidecar 调用走流式异步并可取消；配置写回先展示差异与影响说明并确认，再经
//! `config validate` 校验闸门原子替换。仅本地文件，拒绝 URL / 协议前缀。

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::plugins::{
    PluginAddReport, PluginCheckReport, PluginDigestReport, PluginFinished, PluginNewReport,
    PluginSearchReport,
};
use crate::ui::{Ctx, widgets};

mod cards;
mod config_save;
mod dialogs;
mod install;
mod install_cards;
mod install_run;
mod project;
mod refresh;
mod run;
mod tools;
mod tools_cards;
mod tools_run;

pub(crate) use run::{RunKind, RunSlot};

/// 项目配置区的提示条（保存成功 / 校验阻止）。
#[derive(Debug, Clone)]
pub(crate) struct Notice {
    pub(crate) error: bool,
    pub(crate) message: String,
}

#[derive(Default)]
pub(crate) struct EditState {
    pub(crate) notice: Option<Notice>,
    pub(crate) saving: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InstallOp {
    Search,
    Add,
}

#[derive(Clone)]
pub(crate) enum AddOutput {
    Ok(Box<PluginAddReport>),
    Failed(Box<PluginFinished>),
}

#[derive(Default)]
pub(crate) struct InstallState {
    pub(crate) op: Option<InstallOp>,
    pub(crate) error: Option<String>,
    pub(crate) hint: Option<String>,
    pub(crate) search_results: Option<Box<PluginSearchReport>>,
    pub(crate) search_error: Option<Box<PluginFinished>>,
    pub(crate) add_output: Option<AddOutput>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolKind {
    New,
    Check,
    Digest,
}

#[derive(Clone)]
pub(crate) enum ToolOutput {
    New(Box<PluginNewReport>),
    Check(Box<PluginCheckReport>, Option<Box<PluginFinished>>),
    Digest(Box<PluginDigestReport>),
    Failed {
        kind: ToolKind,
        finished: Box<PluginFinished>,
    },
}

#[derive(Default)]
pub(crate) struct ToolsState {
    pub(crate) op: Option<ToolKind>,
    pub(crate) error: Option<String>,
    pub(crate) output: Option<ToolOutput>,
}

pub(crate) struct Page {
    pub(crate) project: project::ProjectPage,
    pub(crate) install: install::InstallPage,
    pub(crate) tools: tools::ToolsPage,
}

#[derive(Clone)]
pub(crate) struct PluginsShared {
    pub(crate) ctx: Ctx,
    pub(crate) page: Rc<Page>,
    pub(crate) edit_state: Rc<RefCell<EditState>>,
    pub(crate) install_state: Rc<RefCell<InstallState>>,
    pub(crate) tools_state: Rc<RefCell<ToolsState>>,
    pub(crate) install_running: Rc<RefCell<RunSlot>>,
    pub(crate) tools_running: Rc<RefCell<RunSlot>>,
}

impl PluginsShared {
    pub(crate) fn run_slot(&self, kind: RunKind) -> &Rc<RefCell<RunSlot>> {
        match kind {
            RunKind::Install => &self.install_running,
            RunKind::Tools => &self.tools_running,
        }
    }
}

/// 工程根；未打开工程时为应用当前目录（与 sidecar 无 cwd 时的基准一致）。
pub(crate) fn base_dir(shared: &PluginsShared) -> PathBuf {
    shared
        .ctx
        .state
        .borrow()
        .project
        .as_ref()
        .map(|project| project.root.clone())
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

pub(crate) fn pick_file(ctx: &Ctx, title: &str, entry: &gtk::Entry) {
    let chooser = gtk::FileDialog::new();
    chooser.set_title(title);
    chooser.set_modal(true);
    let entry = entry.clone();
    chooser.open(
        Some(&ctx.window),
        None::<&adw::gio::Cancellable>,
        move |result| {
            if let Ok(file) = result
                && let Some(path) = file.path()
            {
                entry.set_text(&path.to_string_lossy());
            }
        },
    );
}

pub(crate) fn pick_folder(ctx: &Ctx, title: &str, entry: &gtk::Entry) {
    let chooser = gtk::FileDialog::new();
    chooser.set_title(title);
    chooser.set_modal(true);
    let entry = entry.clone();
    chooser.select_folder(
        Some(&ctx.window),
        None::<&adw::gio::Cancellable>,
        move |result| {
            if let Ok(file) = result
                && let Some(path) = file.path()
            {
                entry.set_text(&path.to_string_lossy());
            }
        },
    );
}

pub(crate) fn build(ctx: &Ctx) -> gtk::Widget {
    let root = widgets::vbox(10);
    root.set_margin_top(18);
    root.set_margin_bottom(24);
    root.set_margin_start(24);
    root.set_margin_end(24);
    root.set_hexpand(true);
    root.set_vexpand(true);

    let heading = widgets::heading("");
    ctx.bind_text_or(&heading, "plugins.title", "插件", "Plugins");
    root.append(&heading);
    let intro = widgets::dim("");
    ctx.bind_text_or(
        &intro,
        "plugins.intro",
        "管理项目 [[plugins]] 授权与本地签名索引安装；默认沙箱无文件、无网络，全部命令只使用本地文件。",
        "Manage project [[plugins]] grants and local signed-index installs; sandboxed by default with no files or network, and all commands use local files only.",
    );
    root.append(&intro);

    let tabs = widgets::hbox(0);
    tabs.add_css_class("linked");
    let tab_project = gtk::ToggleButton::with_label("");
    ctx.bind_text_or(
        &tab_project,
        "plugins.installed",
        "已装插件",
        "Installed plugins",
    );
    let tab_install = gtk::ToggleButton::with_label("");
    ctx.bind_text_or(
        &tab_install,
        "plugins.add_from_index",
        "从签名索引安装",
        "Install from signed index",
    );
    let tab_tools = gtk::ToggleButton::with_label("");
    ctx.bind_text_or(
        &tab_tools,
        "plugins.tools_tab",
        "新建 / 检查 / 摘要",
        "New / Check / Digest",
    );
    tab_install.set_group(Some(&tab_project));
    tab_tools.set_group(Some(&tab_project));
    tab_project.set_active(true);
    tabs.append(&tab_project);
    tabs.append(&tab_install);
    tabs.append(&tab_tools);
    root.append(&tabs);

    let stack = gtk::Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);

    let (project_widget, project_page) = project::build_tab(ctx);
    let (install_widget, install_page) = install::build(ctx);
    let (tools_widget, tools_page) = tools::build(ctx);
    stack.add_named(&project_widget, Some("project"));
    stack.add_named(&install_widget, Some("install"));
    stack.add_named(&tools_widget, Some("tools"));

    {
        let stack = stack.clone();
        tab_project.connect_toggled(move |btn| {
            if btn.is_active() {
                stack.set_visible_child_name("project");
            }
        });
    }
    {
        let stack = stack.clone();
        tab_install.connect_toggled(move |btn| {
            if btn.is_active() {
                stack.set_visible_child_name("install");
            }
        });
    }
    {
        let stack = stack.clone();
        tab_tools.connect_toggled(move |btn| {
            if btn.is_active() {
                stack.set_visible_child_name("tools");
            }
        });
    }

    let shared = Rc::new(PluginsShared {
        ctx: ctx.clone(),
        page: Rc::new(Page {
            project: project_page,
            install: install_page,
            tools: tools_page,
        }),
        edit_state: Rc::new(RefCell::new(EditState::default())),
        install_state: Rc::new(RefCell::new(InstallState::default())),
        tools_state: Rc::new(RefCell::new(ToolsState::default())),
        install_running: Rc::new(RefCell::new(RunSlot::default())),
        tools_running: Rc::new(RefCell::new(RunSlot::default())),
    });
    project::wire(&shared);
    install::wire(&shared);
    tools::wire(&shared);
    {
        let shared = shared.clone();
        ctx.register(move |state| refresh::refresh(&shared, state));
    }
    root.append(&stack);
    root.upcast()
}
