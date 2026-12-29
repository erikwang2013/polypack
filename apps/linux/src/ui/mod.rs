//! GTK4 + libadwaita 主窗口、共享状态与后台任务调度；sidecar 调用在工作线程，主线程每 100 ms 轮询。

mod actions;
pub mod bridge;
pub mod build;
mod build_advanced;
mod build_choice_list;
mod build_choices;
mod build_handlers;
mod build_members;
mod build_output;
mod build_resign;
mod build_resign_result;
mod build_results;
mod build_run;
mod close_guard;
pub mod deploy;
mod diagnostics;
pub mod farm;
mod header;
mod help;
pub mod history;
pub mod home;
mod home_recent;
mod jobs;
mod nav;
mod new_project_wizard;
mod onboarding;
mod palette;
pub mod plugins;
pub mod project;
mod project_form;
mod project_info;
mod project_raw;
mod project_save;
mod project_sections;
mod project_state;
mod project_targets;
mod project_theme;
mod project_validation;
mod project_workspace;
pub mod publish;
pub mod release;
mod save_gate;
pub mod settings;
mod shortcuts;
mod sidebar;
pub mod signing;
mod signing_cards;
mod signing_fields;
mod signing_rows;
mod signing_wizard;
pub mod stream;
pub mod targets;
mod targets_detail;
mod targets_filters;
mod task_dock;
pub mod task_gate;
pub mod toolbox;
pub mod verify;
mod verify_output;
mod verify_run;
pub mod widgets;
use crate::doctor::DoctorReport;
use crate::error_codes::{ErrorCodes, ErrorInfo};
use crate::i18n::Strings;
use crate::project::{ConfigValidation, OpenedProject};
use crate::settings::{self as app_settings, Settings};
use crate::sidecar::{CancelRegistry, Sidecar};
use crate::targets::TargetsCatalog;
use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

/// 主线程轮询后台结果的间隔（毫秒），与协议建议的 ~100 ms 刷新节流一致。
pub const POLL_MS: u64 = 100;
pub use nav::NAV_ITEMS;
/// 全局共享状态快照（页面刷新回调只读它）。
#[derive(Clone)]
pub struct AppState {
    pub strings: Rc<Strings>,
    pub codes: Rc<ErrorCodes>,
    pub settings: Settings,
    pub settings_path: PathBuf,
    pub sidecar: Result<Sidecar, String>,
    pub project: Option<OpenedProject>,
    pub doctor: Option<DoctorReport>,
    pub doctor_error: Option<String>,
    pub doctor_loading: bool,
    pub targets_catalog: Option<TargetsCatalog>,
    pub targets_error: Option<String>,
    pub cli_version: Option<String>,
    pub cli_version_error: Option<String>,
    pub validation: Option<ConfigValidation>,
    pub validation_error: Option<String>,
    pub validation_loading: bool,
    pub targets_generation: u64,
    /// 工程代次：打开/切换/关闭工程时递增，异步回调据此丢弃旧工程结果。
    pub project_generation: u64,
    /// 体检与配置校验的请求序号（丢弃较旧请求的迟到结果）。
    pub doctor_request: u64,
    pub validation_request: u64,
    /// 全局任务闸门：同一时刻仅一个长任务。
    pub task_gate: task_gate::TaskGate,
    /// 启动时发现的上次未完成任务提示（可关闭）。
    pub last_task_notice: Option<app_settings::LastTask>,
    /// 项目页是否有未保存的表单 / 原始 TOML 修改（换项目与关窗前确认）。
    pub project_dirty: bool,
    /// 共享保存锁与工程代次（项目/插件配置保存串行化，切换工程使旧结果失效）。
    pub project_save: save_gate::SaveGate,
    /// 首次引导进行中（窗口内容为引导页，无侧栏）。
    pub onboarding_active: bool,
    /// 引导完成后交给构建页的一次性目标选择 / 自动开始请求。
    pub pending_build: Option<onboarding::PendingBuild>,
    /// 首页最近构建点击后交给历史页聚焦的 build_id。
    pub history_focus: Option<String>,
}
impl AppState {
    fn load() -> Self {
        let settings_path = app_settings::default_path();
        let settings = app_settings::load(&settings_path);
        let onboarding_active = !settings.onboarding_done;
        let last_task_notice = settings.last_task.clone();
        let sidecar = Sidecar::locate();
        Self {
            strings: Rc::new(Strings::load()),
            codes: Rc::new(ErrorCodes::load()),
            settings,
            settings_path,
            sidecar,
            project: None,
            doctor: None,
            doctor_error: None,
            doctor_loading: false,
            targets_catalog: None,
            targets_error: None,
            cli_version: None,
            cli_version_error: None,
            validation: None,
            validation_error: None,
            validation_loading: false,
            targets_generation: 0,
            project_generation: 0,
            doctor_request: 0,
            validation_request: 0,
            task_gate: task_gate::TaskGate::default(),
            last_task_notice,
            project_dirty: false,
            project_save: save_gate::SaveGate::default(),
            onboarding_active,
            pending_build: None,
            history_focus: None,
        }
    }

    pub fn lang(&self) -> &str {
        self.settings.effective_lang()
    }

    pub fn tr(&self, key: &str) -> String {
        self.strings.get(self.lang(), key)
    }

    /// 优先用 `ui-strings.json` 的键；缺失时按当前语言退回代码内字面量。
    pub fn t_or(&self, key: &str, zh: &str, en: &str) -> String {
        let lang = self.lang();
        if self.strings.has(key) {
            self.strings.get(lang, key)
        } else if lang == "zh" {
            zh.to_string()
        } else {
            en.to_string()
        }
    }

    pub fn trf(&self, key: &str, args: &[(&str, &str)]) -> String {
        self.strings.format(self.lang(), key, args)
    }

    pub fn describe(&self, code: &str) -> Option<ErrorInfo> {
        self.codes.describe(code, self.lang())
    }

    pub fn env_and_path(&self) -> (BTreeMap<String, String>, Vec<String>) {
        (
            self.settings.env_overrides.clone(),
            self.settings.extra_path.clone(),
        )
    }
}

/// 页面刷新回调（语言、工程、设置或后台结果变化时触发）。
type RefreshCallback = Rc<dyn Fn(&AppState)>;

/// 页面共享上下文：状态句柄、导航、活动任务句柄与刷新注册表。
#[derive(Clone)]
pub struct Ctx {
    pub state: Rc<RefCell<AppState>>,
    pub stack: gtk::Stack,
    pub window: adw::ApplicationWindow,
    pub cancels: CancelRegistry,
    nav_list: gtk::ListBox,
    nav_rows: Rc<RefCell<Vec<gtk::ListBoxRow>>>,
    /// 跨页跳转请求：从任务坞打开工具箱指定面板（刷新时消费一次）。
    pub(crate) toolbox_panel: Rc<RefCell<Option<&'static str>>>,
    refreshers: Rc<RefCell<Vec<RefreshCallback>>>,
}

impl Ctx {
    pub fn tr(&self, key: &str) -> String {
        self.state.borrow().tr(key)
    }

    pub fn t_or(&self, key: &str, zh: &str, en: &str) -> String {
        self.state.borrow().t_or(key, zh, en)
    }

    pub fn trf(&self, key: &str, args: &[(&str, &str)]) -> String {
        self.state.borrow().trf(key, args)
    }

    pub fn describe(&self, code: &str) -> Option<ErrorInfo> {
        self.state.borrow().describe(code)
    }

    /// 注册一个页面刷新回调（语言、工程、设置、后台结果变化时触发）。
    pub fn register(&self, refresh: impl Fn(&AppState) + 'static) {
        self.refreshers.borrow_mut().push(Rc::new(refresh));
    }

    /// 注册静态控件的文案绑定：立即设置并在每次 `refresh`（含语言切换）时重设。
    pub fn bind_text<T: widgets::StaticText>(&self, target: &T, key: &'static str) {
        let target = target.clone();
        {
            let state = self.state.borrow();
            target.set_static_text(&state.tr(key));
        }
        self.register(move |state| target.set_static_text(&state.tr(key)));
    }

    /// 同 [`Self::bind_text`]，文案键缺失时按当前语言退回代码内字面量。
    pub fn bind_text_or<T: widgets::StaticText>(
        &self,
        target: &T,
        key: &'static str,
        zh: &'static str,
        en: &'static str,
    ) {
        let target = target.clone();
        {
            let state = self.state.borrow();
            target.set_static_text(&state.t_or(key, zh, en));
        }
        self.register(move |state| target.set_static_text(&state.t_or(key, zh, en)));
    }

    /// 注册任意刷新逻辑（立即执行一次，之后随 `refresh` 重跑）。
    pub fn bind_fn(&self, update: impl Fn(&AppState) + 'static) {
        {
            let snapshot = self.state.borrow().clone();
            update(&snapshot);
        }
        self.register(update);
    }

    pub fn refresh(&self) {
        let snapshot = self.state.borrow().clone();
        let callbacks: Vec<RefreshCallback> = self.refreshers.borrow().clone();
        for callback in callbacks {
            callback(&snapshot);
        }
    }

    pub fn navigate(&self, name: &str) {
        self.stack.set_visible_child_name(name);
        if let Some(index) = NAV_ITEMS.iter().position(|(id, _)| *id == name)
            && let Some(row) = self.nav_rows.borrow().get(index)
        {
            self.nav_list.select_row(Some(row));
        }
        self.refresh();
    }

    pub fn persist(&self) -> Result<(), String> {
        let (path, settings) = {
            let mut state = self.state.borrow_mut();
            state.settings.normalize();
            (state.settings_path.clone(), state.settings.clone())
        };
        app_settings::save(&path, &settings)
    }

    pub fn sidecar(&self) -> Result<Sidecar, String> {
        self.state.borrow().sidecar.clone()
    }

    pub fn env_and_path(&self) -> (BTreeMap<String, String>, Vec<String>) {
        self.state.borrow().env_and_path()
    }

    pub fn show_message(&self, heading: &str, body: &str) {
        let close = self.tr("common.close");
        let body = diagnostics::scrub(self, body);
        widgets::message(&self.window, heading, &body, &close);
    }
}

pub use jobs::{
    adopt_project, open_project_path, reload_cli_version, reload_doctor, reload_targets,
    run_validation, sidecar_failure_text, spawn_job, status_text,
};

/// 单实例入口：已有窗口时仅呈现（置前），不重复创建窗口、状态与任务注册表。
pub fn activate(app: &adw::Application, slot: &std::cell::OnceCell<adw::ApplicationWindow>) {
    if let Some(window) = slot.get() {
        window.present();
        return;
    }
    let _ = slot.set(build_window(app));
}

/// 创建主窗口并挂载全部页面。
pub fn build_window(app: &adw::Application) -> adw::ApplicationWindow {
    let state = AppState::load();
    crate::applog::enable_disk_log();
    crate::applog::record_gui("GUI started");
    widgets::apply_theme(&state.settings.theme);
    let default_width = state.settings.window_width;
    let default_height = state.settings.window_height;
    let maximized = state.settings.window_maximized;
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("PolyPack")
        .default_width(default_width)
        .default_height(default_height)
        .build();
    window.set_size_request(960, 640);
    let stack = gtk::Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    let nav_list = gtk::ListBox::new();
    nav_list.add_css_class("navigation-sidebar");
    let ctx = Ctx {
        state: Rc::new(RefCell::new(state)),
        stack: stack.clone(),
        window: window.clone(),
        cancels: CancelRegistry::default(),
        nav_list: nav_list.clone(),
        nav_rows: Rc::new(RefCell::new(Vec::new())),
        toolbox_panel: Rc::new(RefCell::new(None)),
        refreshers: Rc::new(RefCell::new(Vec::new())),
    };
    let sidebar_page = sidebar::build(&ctx);
    let header = header::build(&ctx);
    stack.add_named(&home::build(&ctx), Some("home"));
    stack.add_named(&project::build(&ctx), Some("project"));
    stack.add_named(&build::build(&ctx), Some("build"));
    stack.add_named(&verify::verify(&ctx), Some("verify"));
    stack.add_named(&bridge::build(&ctx), Some("bridge"));
    stack.add_named(&signing::signing(&ctx), Some("signing"));
    stack.add_named(&publish::build(&ctx), Some("publish"));
    stack.add_named(&release::build(&ctx), Some("release"));
    stack.add_named(&deploy::build(&ctx), Some("deploy"));
    stack.add_named(&plugins::build(&ctx), Some("plugins"));
    stack.add_named(&targets::build(&ctx), Some("targets"));
    stack.add_named(&farm::build(&ctx), Some("farm"));
    stack.add_named(&toolbox::build(&ctx), Some("toolbox"));
    stack.add_named(&history::build(&ctx), Some("history"));
    stack.add_named(&settings::build(&ctx), Some("settings"));
    let content = widgets::vbox(0);
    content.append(&stack);
    content.append(&task_dock::build(&ctx));
    let content_toolbar = adw::ToolbarView::new();
    content_toolbar.add_top_bar(&header);
    content_toolbar.set_content(Some(&content));
    let content_page = adw::NavigationPage::new(&content_toolbar, "PolyPack");
    let split = adw::NavigationSplitView::new();
    split.set_min_sidebar_width(210.0);
    split.set_max_sidebar_width(260.0);
    split.set_sidebar(Some(&sidebar_page));
    split.set_content(Some(&content_page));
    onboarding::mount(&ctx, &window, &split);
    close_guard::wire_close_guard(&ctx, &window);
    actions::wire_actions(app, &ctx);
    let cancels = ctx.cancels.clone();
    app.connect_shutdown(move |_| {
        crate::cancel::cancel_all_and_wait(&cancels, Duration::from_secs(1))
    });
    ctx.navigate(jobs::startup_restore(&ctx));
    window.present();
    if maximized {
        window.maximize();
    }
    reload_cli_version(&ctx);
    reload_doctor(&ctx);
    reload_targets(&ctx, None, false);
    window
}
