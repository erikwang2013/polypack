//! 构建页：目标选择、工作区、模式/高级选项、结果卡片、独立重签、取消与完成通知。

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::build_state::BuildUiState;
use crate::sidecar::CancelHandle;
use crate::ui::{Ctx, widgets};

use super::build_choices::CheckItem;
use super::build_handlers::wire_handlers;
use super::build_members::MemberItem;
use super::build_output::{PageWidgets, refresh_output};
use super::build_resign::{ResignUi, ResignWidgets, build_panel, wire_resign};

pub(crate) struct Running {
    pub(crate) active: bool,
    pub(crate) cancelling: bool,
    pub(crate) cancel: Option<CancelHandle>,
}

#[derive(Clone)]
pub(crate) struct BuildShared {
    pub(crate) ctx: Ctx,
    pub(crate) page: PageWidgets,
    pub(crate) running: Rc<RefCell<Running>>,
    pub(crate) ui_state: Rc<RefCell<BuildUiState>>,
    pub(crate) last_log: Rc<RefCell<String>>,
    pub(crate) checkboxes: Rc<RefCell<Vec<CheckItem>>>,
    pub(crate) selection: Rc<RefCell<BTreeMap<String, bool>>>,
    pub(crate) suppress_checks: Rc<Cell<bool>>,
    pub(crate) all_reachable: Rc<Cell<bool>>,
    pub(crate) rendered_sig: Rc<RefCell<String>>,
    pub(crate) rendered_project: Rc<RefCell<String>>,
    pub(crate) members: Rc<RefCell<Vec<MemberItem>>>,
    pub(crate) selected_member: Rc<RefCell<Option<String>>>,
    pub(crate) rendered_members_sig: Rc<RefCell<String>>,
    pub(crate) suppress_members: Rc<Cell<bool>>,
    pub(crate) profile: Rc<Cell<u32>>,
    pub(crate) suppress_profile: Rc<Cell<bool>>,
    pub(crate) suppress_mode: Rc<Cell<bool>>,
    pub(crate) formats_sig: Rc<RefCell<String>>,
    pub(crate) format_saving: Rc<Cell<bool>>,
    pub(crate) suppress_formats: Rc<Cell<bool>>,
    pub(crate) durations: Rc<RefCell<HashMap<String, u64>>>,
    pub(crate) digests: Rc<RefCell<HashMap<String, Option<String>>>>,
    pub(crate) digest_inflight: Rc<RefCell<HashSet<String>>>,
    pub(crate) resign: ResignWidgets,
    pub(crate) resign_ui: Rc<RefCell<ResignUi>>,
}

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let root = widgets::vbox(12);
    root.set_margin_top(24);
    root.set_margin_bottom(24);
    root.set_margin_start(24);
    root.set_margin_end(24);

    // 头部：标题 + 模式切换（简单/高级）+ 配置标签
    let header = widgets::hbox(10);
    let title = widgets::heading(&ctx.tr("build.title"));
    ctx.bind_text(&title, "build.title");
    title.set_hexpand(true);
    header.append(&title);
    let mode_label = widgets::dim(&ctx.t_or("build.mode", "模式", "Mode"));
    ctx.bind_text_or(&mode_label, "build.mode", "模式", "Mode");
    header.append(&mode_label);
    let simple_btn =
        gtk::ToggleButton::with_label(&ctx.t_or("build.simple_mode", "简单", "Simple"));
    ctx.bind_text_or(&simple_btn, "build.simple_mode", "简单", "Simple");
    let advanced_btn =
        gtk::ToggleButton::with_label(&ctx.t_or("build.advanced_mode", "高级", "Advanced"));
    ctx.bind_text_or(&advanced_btn, "build.advanced_mode", "高级", "Advanced");
    advanced_btn.set_group(Some(&simple_btn));
    simple_btn.set_active(true);
    let mode_box = widgets::hbox(0);
    mode_box.add_css_class("linked");
    mode_box.append(&simple_btn);
    mode_box.append(&advanced_btn);
    header.append(&mode_box);
    let profile_label = widgets::dim("");
    header.append(&profile_label);
    root.append(&header);

    let choose = widgets::section(&ctx.tr("build.choose_targets"));
    ctx.bind_text(&choose, "build.choose_targets");
    root.append(&choose);

    // 工作区成员选择
    let member_box = widgets::hbox(8);
    let member_label = gtk::Label::new(Some(&ctx.t_or("build.workspace_member", "成员", "Member")));
    ctx.bind_text_or(&member_label, "build.workspace_member", "成员", "Member");
    let member_dd = gtk::DropDown::from_strings(&["—"]);
    member_dd.set_hexpand(true);
    member_box.append(&member_label);
    member_box.append(&member_dd);
    member_box.set_visible(false);
    root.append(&member_box);

    let target_hint = widgets::dim("");
    root.append(&target_hint);
    let checks_box = widgets::vbox(4);
    root.append(&checks_box);
    let excluded_label = widgets::dim("");
    excluded_label.set_wrap(true);
    excluded_label.set_visible(false);
    root.append(&excluded_label);

    let selection_row = widgets::hbox(8);
    let select_all_btn = gtk::Button::with_label(&ctx.t_or(
        "build.select_all_reachable",
        "选择全部可达目标",
        "Select all reachable targets",
    ));
    ctx.bind_text_or(
        &select_all_btn,
        "build.select_all_reachable",
        "选择全部可达目标",
        "Select all reachable targets",
    );
    select_all_btn.set_halign(gtk::Align::Start);
    select_all_btn.set_visible(false);
    selection_row.append(&select_all_btn);
    root.append(&selection_row);

    let controls = widgets::hbox(8);
    let start_btn = gtk::Button::with_label(&ctx.trf("build.start_button", &[("count", "0")]));
    start_btn.add_css_class("suggested");
    let cancel_btn = gtk::Button::with_label(&ctx.tr("common.cancel"));
    ctx.bind_text(&cancel_btn, "common.cancel");
    cancel_btn.add_css_class("destructive");
    cancel_btn.set_sensitive(false);
    controls.append(&start_btn);
    controls.append(&cancel_btn);
    root.append(&controls);

    let status_label = widgets::title("");
    root.append(&status_label);
    let meta_label = widgets::dim("");
    root.append(&meta_label);

    // 高级模式面板（仅 settings.mode == advanced 可见）
    let advanced_box = widgets::vbox(10);
    advanced_box.set_visible(false);
    let adv_title = widgets::section(&ctx.t_or("build.advanced_mode", "高级模式", "Advanced"));
    ctx.bind_text_or(&adv_title, "build.advanced_mode", "高级模式", "Advanced");
    advanced_box.append(&adv_title);

    let profile_row = widgets::hbox(8);
    let profile_section = gtk::Label::new(Some(&ctx.t_or("build.profile", "构建配置", "Profile")));
    ctx.bind_text_or(&profile_section, "build.profile", "构建配置", "Profile");
    let profile_dd = gtk::DropDown::from_strings(&["local", "ci"]);
    profile_dd.set_selected(0);
    profile_row.append(&profile_section);
    profile_row.append(&profile_dd);
    advanced_box.append(&profile_row);

    let format_title = widgets::section(&ctx.t_or(
        "build.target_formats",
        "目标格式覆盖",
        "Target format overrides",
    ));
    ctx.bind_text_or(
        &format_title,
        "build.target_formats",
        "目标格式覆盖",
        "Target format overrides",
    );
    advanced_box.append(&format_title);
    let format_box = widgets::vbox(4);
    advanced_box.append(&format_box);
    let format_status = widgets::dim("");
    format_status.set_wrap(true);
    advanced_box.append(&format_status);

    let config_title = widgets::section(&ctx.t_or(
        "build.budget_retention",
        "体积预算与保留",
        "Size budget & retention",
    ));
    ctx.bind_text_or(
        &config_title,
        "build.budget_retention",
        "体积预算与保留",
        "Size budget & retention",
    );
    advanced_box.append(&config_title);
    let config_summary = widgets::wrap("");
    advanced_box.append(&config_summary);
    let config_btn = gtk::Button::with_label(&ctx.t_or(
        "build.open_project_settings",
        "在项目页编辑",
        "Edit on Project page",
    ));
    config_btn.set_halign(gtk::Align::Start);
    advanced_box.append(&config_btn);

    let cmd_title = widgets::section(&ctx.tr("build.equivalent_command"));
    ctx.bind_text(&cmd_title, "build.equivalent_command");
    advanced_box.append(&cmd_title);
    let cmd_label = widgets::wrap("—");
    cmd_label.add_css_class("monospace");
    cmd_label.set_selectable(true);
    advanced_box.append(&cmd_label);
    let copy_cmd_btn =
        gtk::Button::with_label(&ctx.t_or("common.copy_command", "复制命令", "Copy command"));
    ctx.bind_text_or(
        &copy_cmd_btn,
        "common.copy_command",
        "复制命令",
        "Copy command",
    );
    copy_cmd_btn.set_halign(gtk::Align::Start);
    advanced_box.append(&copy_cmd_btn);

    let (resign, resign_widget) = build_panel(ctx);
    advanced_box.append(&resign_widget);
    root.append(&advanced_box);

    let result_box = widgets::vbox(6);
    root.append(&result_box);

    let log_view = widgets::text_view(true);
    let log_expander = gtk::Expander::new(Some(&ctx.tr("build.event_stream")));
    ctx.bind_fn({
        let expander = log_expander.clone();
        move |state| expander.set_label(Some(&state.tr("build.event_stream")))
    });
    log_expander.set_expanded(true);
    let log_scroll = widgets::scrolled_text(&log_view, 220);
    log_expander.set_child(Some(&log_scroll));
    root.append(&log_expander);

    let page = PageWidgets {
        start_btn,
        cancel_btn,
        status_label,
        meta_label,
        result_box,
        target_hint,
        checks_box,
        excluded_label,
        log_view,
        log_expander,
        simple_btn,
        advanced_btn,
        profile_label,
        member_box,
        member_dd,
        select_all_btn,
        advanced_box,
        profile_dd,
        format_box,
        format_status,
        config_summary,
        config_btn,
        cmd_label,
        copy_cmd_btn,
    };

    let shared = BuildShared {
        ctx: ctx.clone(),
        page,
        running: Rc::new(RefCell::new(Running {
            active: false,
            cancelling: false,
            cancel: None,
        })),
        ui_state: Rc::new(RefCell::new(BuildUiState::new())),
        last_log: Rc::new(RefCell::new(String::new())),
        checkboxes: Rc::new(RefCell::new(Vec::new())),
        selection: Rc::new(RefCell::new(BTreeMap::new())),
        suppress_checks: Rc::new(Cell::new(false)),
        all_reachable: Rc::new(Cell::new(false)),
        rendered_sig: Rc::new(RefCell::new(String::new())),
        rendered_project: Rc::new(RefCell::new(String::new())),
        members: Rc::new(RefCell::new(Vec::new())),
        selected_member: Rc::new(RefCell::new(None)),
        rendered_members_sig: Rc::new(RefCell::new(String::new())),
        suppress_members: Rc::new(Cell::new(false)),
        profile: Rc::new(Cell::new(
            if ctx.state.borrow().settings.default_profile == "ci" {
                1
            } else {
                0
            },
        )),
        suppress_profile: Rc::new(Cell::new(false)),
        suppress_mode: Rc::new(Cell::new(false)),
        formats_sig: Rc::new(RefCell::new(String::new())),
        format_saving: Rc::new(Cell::new(false)),
        suppress_formats: Rc::new(Cell::new(false)),
        durations: Rc::new(RefCell::new(HashMap::new())),
        digests: Rc::new(RefCell::new(HashMap::new())),
        digest_inflight: Rc::new(RefCell::new(HashSet::new())),
        resign,
        resign_ui: Rc::new(RefCell::new(ResignUi::default())),
    };

    wire_handlers(&shared);
    wire_resign(&shared);

    {
        let shared_r = shared.clone();
        ctx.register(move |state| {
            shared_r.render_members(state);
            let ready = shared_r.render_choices(state);
            let pending = if ready {
                shared_r.ctx.state.borrow_mut().pending_build.take()
            } else {
                None
            };
            let mut start_now = false;
            if let Some(pending) = pending {
                shared_r.apply_pending(&pending.targets);
                start_now = pending.start;
            }
            shared_r.render_advanced(state);
            shared_r.update_controls();
            shared_r.update_command();
            let ui = shared_r.ui_state.borrow().clone();
            let (active, cancelling) = {
                let r = shared_r.running.borrow();
                (r.active, r.cancelling)
            };
            refresh_output(&shared_r, &ui, active, cancelling, true);
            if start_now {
                shared_r.start_build();
            }
        });
    }

    widgets::scrolled(&root, true).upcast()
}
