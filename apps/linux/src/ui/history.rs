//! 历史页：来源选择（当前工程/最近项目/目录）、工作区成员与目标筛选、条数控制、自动刷新与产物操作。

mod controls;
mod render;
mod view;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::glib;
use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::settings::RecentProject;
use crate::ui::{AppState, Ctx, widgets};

const LIMIT_VALUES: [usize; 5] = [5, 10, 20, 50, 0];

#[derive(Clone, Debug, PartialEq, Eq)]
enum Source {
    Project,
    Recent(RecentProject),
    Folder(PathBuf),
}

impl Source {
    fn root(&self, state: &AppState) -> Option<PathBuf> {
        match self {
            Self::Project => state.project.as_ref().map(|project| project.root.clone()),
            Self::Recent(entry) => Some(crate::home::root_for(entry)),
            Self::Folder(path) => Some(path.clone()),
        }
    }
}

fn source_choices(state: &AppState, current: &Source) -> Vec<(String, Source)> {
    let mut out = vec![(
        state.t_or("history.source_current", "当前工程", "Current project"),
        Source::Project,
    )];
    for entry in &state.settings.recent_projects {
        out.push((
            crate::home::display_name(entry),
            Source::Recent(entry.clone()),
        ));
    }
    if let Source::Folder(path) = current {
        out.push((path.display().to_string(), Source::Folder(path.clone())));
    }
    out
}

struct State {
    source: RefCell<Source>,
    source_list: RefCell<Vec<Source>>,
    member: RefCell<Option<String>>,
    member_list: RefCell<Vec<String>>,
    target: RefCell<Option<String>>,
    target_list: RefCell<Vec<String>>,
    limit: Cell<usize>,
    selected: RefCell<Option<String>>,
    focus_build: RefCell<Option<String>>,
    shown: RefCell<Vec<String>>,
    active_file: RefCell<Option<PathBuf>>,
    current_root: RefCell<Option<PathBuf>>,
    last_sig: RefCell<String>,
    suppress: Cell<bool>,
    auto: Cell<bool>,
    timer: RefCell<Option<glib::SourceId>>,
}

impl State {
    fn new() -> Self {
        Self {
            source: RefCell::new(Source::Project),
            source_list: RefCell::new(vec![Source::Project]),
            member: RefCell::new(None),
            member_list: RefCell::new(Vec::new()),
            target: RefCell::new(None),
            target_list: RefCell::new(Vec::new()),
            limit: Cell::new(10),
            selected: RefCell::new(None),
            focus_build: RefCell::new(None),
            shown: RefCell::new(Vec::new()),
            active_file: RefCell::new(None),
            current_root: RefCell::new(None),
            last_sig: RefCell::new(String::new()),
            suppress: Cell::new(false),
            auto: Cell::new(false),
            timer: RefCell::new(None),
        }
    }

    fn stop_auto(&self, ui: &Ui) {
        self.auto.set(false);
        if let Some(id) = self.timer.borrow_mut().take() {
            id.remove();
        }
        if ui.auto_switch.is_active() {
            self.suppress.set(true);
            ui.auto_switch.set_active(false);
            self.suppress.set(false);
        }
    }
}

#[derive(Clone)]
struct Ui {
    source_dd: gtk::DropDown,
    choose_btn: gtk::Button,
    member_row: gtk::Box,
    member_dd: gtk::DropDown,
    filter_row: gtk::Box,
    target_dd: gtk::DropDown,
    limit_dd: gtk::DropDown,
    open_file_btn: gtk::Button,
    open_dir_btn: gtk::Button,
    list: gtk::ListBox,
    detail_box: gtk::Box,
    source_label: gtk::Label,
    note_label: gtk::Label,
    error_label: gtk::Label,
    auto_switch: gtk::Switch,
}

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let root = widgets::vbox(12);
    root.set_margin_top(24);
    root.set_margin_bottom(24);
    root.set_margin_start(24);
    root.set_margin_end(24);

    let title_row = widgets::hbox(12);
    let title = widgets::heading(&ctx.tr("history.title"));
    ctx.bind_text(&title, "history.title");
    title.set_hexpand(true);
    let refresh_btn = gtk::Button::with_label(&ctx.tr("common.refresh"));
    ctx.bind_text(&refresh_btn, "common.refresh");
    {
        let ctx_btn = ctx.clone();
        refresh_btn.connect_clicked(move |_| ctx_btn.refresh());
    }
    let auto_label = widgets::label("");
    ctx.bind_text_or(
        &auto_label,
        "history.auto_refresh",
        "自动刷新",
        "Auto refresh",
    );
    let auto_switch = gtk::Switch::new();
    auto_switch.set_valign(gtk::Align::Center);
    title_row.append(&title);
    title_row.append(&refresh_btn);
    title_row.append(&auto_label);
    title_row.append(&auto_switch);
    root.append(&title_row);

    let controls = widgets::vbox(8);
    let source_row = widgets::hbox(8);
    let source_title = widgets::label("");
    ctx.bind_text_or(
        &source_title,
        "history.source",
        "历史来源",
        "History source",
    );
    let initial_source = ctx.t_or("history.source_current", "当前工程", "Current project");
    let source_dd = gtk::DropDown::from_strings(&[initial_source.as_str()]);
    source_dd.set_hexpand(true);
    let choose_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &choose_btn,
        "history.choose_source_dir",
        "选择目录…",
        "Choose folder…",
    );
    source_row.append(&source_title);
    source_row.append(&source_dd);
    source_row.append(&choose_btn);
    controls.append(&source_row);
    let source_label = widgets::dim("");
    controls.append(&source_label);

    let member_row = widgets::hbox(8);
    let member_title = widgets::label("");
    ctx.bind_text_or(
        &member_title,
        "history.workspace_member",
        "工作区成员",
        "Workspace member",
    );
    let member_all = ctx.t_or("history.member_all", "全部成员", "All members");
    let member_dd = gtk::DropDown::from_strings(&[member_all.as_str()]);
    member_row.append(&member_title);
    member_row.append(&member_dd);
    member_row.set_visible(false);
    controls.append(&member_row);

    let filter_row = widgets::hbox(8);
    let filter_title = widgets::label("");
    ctx.bind_text(&filter_title, "history.filter_target");
    let target_all = ctx.t_or("history.all_targets", "全部目标", "All targets");
    let target_dd = gtk::DropDown::from_strings(&[target_all.as_str()]);
    filter_row.append(&filter_title);
    filter_row.append(&target_dd);
    controls.append(&filter_row);

    let limit_row = widgets::hbox(8);
    let limit_title = widgets::label("");
    ctx.bind_text_or(
        &limit_title,
        "history.limit",
        "每目标条数",
        "Records per target",
    );
    let limit_all = ctx.t_or("history.limit_all", "全部", "All");
    let limit_dd = gtk::DropDown::from_strings(&["5", "10", "20", "50", limit_all.as_str()]);
    limit_row.append(&limit_title);
    limit_row.append(&limit_dd);
    controls.append(&limit_row);
    root.append(&controls);

    let open_row = widgets::hbox(8);
    let open_file_btn = gtk::Button::with_label(&ctx.tr("history.open_file"));
    ctx.bind_text(&open_file_btn, "history.open_file");
    let open_dir_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &open_dir_btn,
        "history.open_dir",
        "打开历史目录",
        "Open history folder",
    );
    open_file_btn.set_visible(false);
    open_dir_btn.set_visible(false);
    open_row.append(&open_file_btn);
    open_row.append(&open_dir_btn);
    root.append(&open_row);

    let note_label = widgets::dim("");
    root.append(&note_label);
    let error_label = widgets::error_label("");
    error_label.set_visible(false);
    root.append(&error_label);

    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    root.append(&list);
    let detail_box = widgets::vbox(6);
    root.append(&detail_box);

    let ui = Ui {
        source_dd,
        choose_btn,
        member_row,
        member_dd,
        filter_row,
        target_dd,
        limit_dd,
        open_file_btn,
        open_dir_btn,
        list,
        detail_box,
        source_label,
        note_label,
        error_label,
        auto_switch,
    };
    let state = Rc::new(State::new());
    controls::wire(ctx, &ui, &state);
    view::register(ctx, &ui, &state);
    let page = widgets::scrolled(&root, true);
    {
        let state_unmap = state.clone();
        let ui_unmap = ui.clone();
        page.connect_unmap(move |_| state_unmap.stop_auto(&ui_unmap));
        let state_destroy = state.clone();
        let ui_destroy = ui.clone();
        page.connect_destroy(move |_| state_destroy.stop_auto(&ui_destroy));
    }
    page.upcast()
}
