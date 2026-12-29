//! 农场页 worker / submit 两个标签的表单控件与事件接线。

use std::cell::RefCell;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::ui::plugins::pick_folder;
use crate::ui::{Ctx, widgets};

use super::{FarmShared, run};

pub(crate) struct WorkerTab {
    pub(crate) dir: gtk::Entry,
    pub(crate) id: gtk::Entry,
    pub(crate) targets: gtk::Entry,
    pub(crate) jobs: gtk::Entry,
    pub(crate) idle_secs: gtk::Entry,
    pub(crate) cache_mode: gtk::DropDown,
    pub(crate) cache_entry: gtk::Entry,
    pub(crate) s3_note: gtk::Label,
    pub(crate) work_dir: gtk::Entry,
    pub(crate) cred_box: gtk::Box,
    pub(crate) cred_entries: Rc<RefCell<Vec<gtk::Entry>>>,
    pub(crate) add_cred_btn: gtk::Button,
    pub(crate) start_btn: gtk::Button,
    pub(crate) stop_btn: gtk::Button,
    pub(crate) status_label: gtk::Label,
    pub(crate) error_label: gtk::Label,
    pub(crate) output_box: gtk::Box,
}

pub(crate) struct SubmitTab {
    pub(crate) dir: gtk::Entry,
    pub(crate) targets: gtk::Entry,
    pub(crate) profile: gtk::DropDown,
    pub(crate) wait_secs: gtk::Entry,
    pub(crate) retries: gtk::Entry,
    pub(crate) project_dir: gtk::Entry,
    pub(crate) config_label: gtk::Label,
    pub(crate) cache: gtk::Entry,
    pub(crate) submit_note: gtk::Label,
    pub(crate) submit_btn: gtk::Button,
    pub(crate) cancel_btn: gtk::Button,
    pub(crate) status_label: gtk::Label,
    pub(crate) error_label: gtk::Label,
    pub(crate) output_box: gtk::Box,
}

fn tab_root() -> gtk::Box {
    let root = widgets::vbox(8);
    root.set_margin_top(12);
    root.set_margin_bottom(12);
    root.set_margin_start(4);
    root.set_margin_end(4);
    root
}

fn section(ctx: &Ctx, key: &'static str, zh: &'static str, en: &'static str) -> gtk::Label {
    let label = widgets::section("");
    ctx.bind_text_or(&label, key, zh, en);
    label
}

fn note(ctx: &Ctx, key: &'static str, zh: &'static str, en: &'static str) -> gtk::Label {
    let label = widgets::dim("");
    ctx.bind_text_or(&label, key, zh, en);
    label
}

fn entry_field(
    ctx: &Ctx,
    root: &gtk::Box,
    key: &'static str,
    zh: &'static str,
    en: &'static str,
    placeholder: &str,
) -> gtk::Entry {
    root.append(&section(ctx, key, zh, en));
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some(placeholder));
    root.append(&entry);
    entry
}

fn picker_entry(
    ctx: &Ctx,
    root: &gtk::Box,
    key: &'static str,
    zh: &'static str,
    en: &'static str,
    placeholder: &str,
) -> gtk::Entry {
    let title = ctx.t_or(key, zh, en);
    root.append(&section(ctx, key, zh, en));
    let row = widgets::hbox(6);
    let entry = gtk::Entry::new();
    entry.set_hexpand(true);
    entry.set_placeholder_text(Some(placeholder));
    let btn = gtk::Button::with_label(&ctx.tr("common.choose_folder"));
    row.append(&entry);
    row.append(&btn);
    let ctx_pick = ctx.clone();
    let entry_pick = entry.clone();
    btn.connect_clicked(move |_| pick_folder(&ctx_pick, &title, &entry_pick));
    root.append(&row);
    entry
}

fn profile_dropdown(ctx: &Ctx, root: &gtk::Box) -> gtk::DropDown {
    root.append(&section(
        ctx,
        "farm.profile",
        "profile（--profile）",
        "Profile (--profile)",
    ));
    let dropdown = gtk::DropDown::from_strings(&["local", "ci"]);
    dropdown.set_selected(0);
    dropdown.set_halign(gtk::Align::Start);
    root.append(&dropdown);
    dropdown
}

fn add_cred_row(ctx: &Ctx, box_: &gtk::Box, entries: &Rc<RefCell<Vec<gtk::Entry>>>, initial: &str) {
    let row = widgets::hbox(6);
    let entry = gtk::Entry::new();
    entry.set_hexpand(true);
    entry.set_placeholder_text(Some("profile=env:VAR"));
    entry.set_text(initial);
    let remove = gtk::Button::with_label(&ctx.tr("common.remove"));
    row.append(&entry);
    row.append(&remove);
    entries.borrow_mut().push(entry.clone());
    let entries_remove = entries.clone();
    let row_remove = row.clone();
    let box_remove = box_.clone();
    let entry_key = entry.clone();
    remove.connect_clicked(move |_| {
        let mut list = entries_remove.borrow_mut();
        if list.len() <= 1 {
            return;
        }
        if let Some(pos) = list.iter().position(|item| item == &entry_key) {
            list.remove(pos);
            drop(list);
            box_remove.remove(&row_remove);
        }
    });
    box_.append(&row);
}

fn sync_worker_cache(
    mode: &gtk::DropDown,
    entry: &gtk::Entry,
    pick: &gtk::Button,
    s3_note: &gtk::Label,
) {
    match mode.selected() {
        0 => {
            entry.set_sensitive(false);
            entry.set_text("");
            entry.set_placeholder_text(Some("local"));
            pick.set_sensitive(false);
            s3_note.set_visible(false);
        }
        1 => {
            entry.set_sensitive(true);
            entry.set_placeholder_text(Some("/shared/cache"));
            pick.set_sensitive(true);
            s3_note.set_visible(false);
        }
        _ => {
            entry.set_sensitive(true);
            entry.set_placeholder_text(Some("s3://<bucket>[/<prefix>]"));
            pick.set_sensitive(false);
            s3_note.set_visible(true);
        }
    }
}

pub(crate) fn build_worker(ctx: &Ctx) -> (gtk::Widget, WorkerTab) {
    let root = tab_root();
    let dir = picker_entry(
        ctx,
        &root,
        "farm.dir",
        "农场目录（--dir，缺省 .polypack-farm）",
        "Farm dir (--dir, default .polypack-farm)",
        ".polypack-farm",
    );
    let id = entry_field(
        ctx,
        &root,
        "farm.worker_id",
        "worker 标识（--id，可选）",
        "Worker ID (--id, optional)",
        "<os>-<pid>",
    );
    let targets = entry_field(
        ctx,
        &root,
        "farm.targets",
        "声明目标（--target，可多选）",
        "Declared targets (--target, multi-select)",
        "id1, id2",
    );
    root.append(&note(
        ctx,
        "farm.targets_note",
        "留空 = 不限（按本机宿主接受任务）；逗号分隔多个目标 id。",
        "Empty = unrestricted (accept jobs reachable from this host); separate multiple target ids with commas.",
    ));
    let jobs = entry_field(
        ctx,
        &root,
        "farm.max_jobs",
        "最多任务数（--jobs；0 = 不限）",
        "Max jobs (--jobs; 0 = unlimited)",
        "0",
    );
    let idle_secs = entry_field(
        ctx,
        &root,
        "farm.idle_secs",
        "空闲秒数（--idle）",
        "Idle seconds (--idle)",
        "60",
    );

    root.append(&section(
        ctx,
        "farm.cache",
        "缓存后端（--cache）",
        "Cache backend (--cache)",
    ));
    let shared_label = ctx.t_or("farm.cache_shared", "共享目录", "Shared dir");
    let mode = gtk::DropDown::from_strings(&["local", shared_label.as_str(), "s3://…"]);
    mode.set_selected(0);
    mode.set_halign(gtk::Align::Start);
    root.append(&mode);
    let cache_row = widgets::hbox(6);
    let cache_entry = gtk::Entry::new();
    cache_entry.set_hexpand(true);
    let cache_pick_title = ctx.t_or("farm.cache_pick", "选择缓存目录", "Choose cache dir");
    let cache_pick = gtk::Button::with_label(&ctx.tr("common.choose_folder"));
    cache_row.append(&cache_entry);
    cache_row.append(&cache_pick);
    root.append(&cache_row);
    {
        let ctx_pick = ctx.clone();
        let entry_pick = cache_entry.clone();
        cache_pick.connect_clicked(move |_| {
            pick_folder(&ctx_pick, &cache_pick_title, &entry_pick);
        });
    }
    root.append(&note(
        ctx,
        "farm.cache_note",
        "local = 工程本地；共享目录 = 多构建地共用；s3:// 的端点与凭据从应用进程环境按变量名转发，界面只显示变量名。",
        "local = project-local; shared dir = shared across build hosts; for s3:// the endpoint and credentials are forwarded from the app process environment by variable name only.",
    ));
    let s3_note = widgets::dim("");
    s3_note.set_visible(false);
    root.append(&s3_note);
    {
        let entry = cache_entry.clone();
        let pick = cache_pick.clone();
        let s3_clone = s3_note.clone();
        mode.connect_selected_notify(move |dd| sync_worker_cache(dd, &entry, &pick, &s3_clone));
    }
    sync_worker_cache(&mode, &cache_entry, &cache_pick, &s3_note);

    let work_dir = picker_entry(
        ctx,
        &root,
        "farm.work_dir",
        "一次性工作目录父路径（--work-dir，可选；留空 = 系统临时目录）",
        "Scratch work dir parent (--work-dir, optional; empty = system temp)",
        "/tmp/polypack-work",
    );

    root.append(&section(
        ctx,
        "farm.credentials",
        "凭据下发映射（只填名字，不填值）",
        "Credential dispatch mappings (names only, never values)",
    ));
    root.append(&note(
        ctx,
        "farm.credentials_note",
        "每行 `<档案名>=env:<变量名>`（仅 env: 来源）；值从应用进程环境注入 worker，不进 argv / 日志 / 磁盘，界面与日志只显示名字。",
        "One `<profile>=env:<VAR>` per row (env: source only); values are forwarded from the app process environment to the worker and never enter argv, logs or disk; the UI and logs show variable names only.",
    ));
    let cred_box = widgets::vbox(6);
    root.append(&cred_box);
    let cred_entries: Rc<RefCell<Vec<gtk::Entry>>> = Rc::new(RefCell::new(Vec::new()));
    add_cred_row(ctx, &cred_box, &cred_entries, "");
    let add_cred_btn = gtk::Button::with_label(&ctx.t_or("farm.cred_add", "添加", "Add"));
    add_cred_btn.set_halign(gtk::Align::Start);
    root.append(&add_cred_btn);

    let actions = widgets::hbox(8);
    let start_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &start_btn,
        "farm.start_worker",
        "启动 worker",
        "Start worker",
    );
    start_btn.add_css_class("suggested-action");
    let stop_btn = gtk::Button::with_label("");
    ctx.bind_text_or(&stop_btn, "farm.stop_worker", "停止 worker", "Stop worker");
    stop_btn.set_sensitive(false);
    actions.append(&start_btn);
    actions.append(&stop_btn);
    root.append(&actions);
    let status_label = widgets::dim("");
    root.append(&status_label);
    let error_label = widgets::error_label("");
    error_label.set_visible(false);
    root.append(&error_label);
    let output_box = widgets::vbox(8);
    root.append(&output_box);

    (
        root.upcast(),
        WorkerTab {
            dir,
            id,
            targets,
            jobs,
            idle_secs,
            cache_mode: mode,
            cache_entry,
            s3_note,
            work_dir,
            cred_box,
            cred_entries,
            add_cred_btn,
            start_btn,
            stop_btn,
            status_label,
            error_label,
            output_box,
        },
    )
}

pub(crate) fn build_submit(ctx: &Ctx) -> (gtk::Widget, SubmitTab) {
    let root = tab_root();
    let dir = picker_entry(
        ctx,
        &root,
        "farm.dir",
        "农场目录（--dir，缺省 .polypack-farm）",
        "Farm dir (--dir, default .polypack-farm)",
        ".polypack-farm",
    );
    let targets = entry_field(
        ctx,
        &root,
        "farm.targets",
        "目标（--target，可多选）",
        "Targets (--target, multi-select)",
        "id1, id2",
    );
    root.append(&note(
        ctx,
        "farm.submit_targets_note",
        "留空 = 本宿主可达的全部已声明目标（CLI 缺省）；显式目标不受发起地宿主过滤，由 worker 准入把关。",
        "Empty = all declared targets reachable from this host (CLI default); explicit targets are not filtered by the initiator host and are gated by worker admission.",
    ));
    let profile = profile_dropdown(ctx, &root);
    let wait_secs = entry_field(
        ctx,
        &root,
        "farm.wait",
        "等待上限秒（--wait）",
        "Wait limit seconds (--wait)",
        "120",
    );
    let retries = entry_field(
        ctx,
        &root,
        "farm.retries",
        "重试次数（--retries）",
        "Retries (--retries)",
        "1",
    );
    let project_dir = picker_entry(
        ctx,
        &root,
        "farm.project_dir",
        "构建地工程路径（--project-dir，可选）",
        "Build-site project path (--project-dir, optional)",
        "",
    );
    root.append(&note(
        ctx,
        "farm.project_dir_note",
        "留空 = 构建地配置所在工程根；跨机布局不同时请显式填写构建地上的工程路径（相对路径按各 worker 当前目录解析）。",
        "Empty = the project root of the build-site config; when layouts differ across machines, fill in the project path on the build host (relative paths resolve against each worker's cwd).",
    ));
    let config_label = widgets::dim("");
    root.append(&config_label);
    let cache = entry_field(
        ctx,
        &root,
        "farm.cache",
        "缓存后端（--cache）",
        "Cache backend (--cache)",
        "local / /shared/cache / s3://bucket/prefix",
    );
    cache.set_text("local");
    root.append(&note(
        ctx,
        "farm.submit_cache_note",
        "submit 只校验并回显缓存后端，实际写入由 worker 的 --cache 决定。",
        "submit only validates and echoes the cache backend; actual writes use the worker's --cache.",
    ));
    let submit_note = widgets::dim("");
    root.append(&submit_note);

    let actions = widgets::hbox(8);
    let submit_btn = gtk::Button::with_label("");
    ctx.bind_text_or(&submit_btn, "farm.submit_action", "提交", "Submit");
    submit_btn.add_css_class("suggested-action");
    let cancel_btn = gtk::Button::with_label("");
    ctx.bind_text(&cancel_btn, "common.cancel");
    cancel_btn.set_sensitive(false);
    actions.append(&submit_btn);
    actions.append(&cancel_btn);
    root.append(&actions);
    let status_label = widgets::dim("");
    root.append(&status_label);
    let error_label = widgets::error_label("");
    error_label.set_visible(false);
    root.append(&error_label);
    let output_box = widgets::vbox(8);
    root.append(&output_box);

    (
        root.upcast(),
        SubmitTab {
            dir,
            targets,
            profile,
            wait_secs,
            retries,
            project_dir,
            config_label,
            cache,
            submit_note,
            submit_btn,
            cancel_btn,
            status_label,
            error_label,
            output_box,
        },
    )
}

pub(crate) fn wire(shared: &Rc<FarmShared>) {
    let page = &shared.page;
    {
        let shared = shared.clone();
        page.worker.start_btn.connect_clicked(move |_| {
            run::start_worker(shared.clone());
        });
    }
    {
        let shared = shared.clone();
        page.worker.stop_btn.connect_clicked(move |_| {
            run::stop_worker(&shared);
        });
    }
    {
        let ctx = shared.ctx.clone();
        let box_ = page.worker.cred_box.clone();
        let entries = page.worker.cred_entries.clone();
        page.worker.add_cred_btn.connect_clicked(move |_| {
            add_cred_row(&ctx, &box_, &entries, "");
        });
    }
    {
        let shared = shared.clone();
        page.submit.submit_btn.connect_clicked(move |_| {
            run::start_submit(shared.clone());
        });
    }
    {
        let shared = shared.clone();
        page.submit.cancel_btn.connect_clicked(move |_| {
            run::cancel_submit(&shared);
        });
    }
}
