//! 农场页：本机 `farm worker` 长驻服务与 `farm submit` 任务投递。
//!
//! worker 为长驻子进程，启动后经流式事件实时解析注册 / 任务完成 / 失败并显示状态卡；
//! 停止与关闭窗口都会经取消注册表终止子进程组。S3 / 凭据只从应用进程环境按变量名转发，
//! 界面与日志只显示变量名，绝不显示或保存值。

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::farm::{FarmSubmitFinished, FarmWorkerFinished, FarmWorkerStatus};
use crate::ui::plugins::RunSlot;
use crate::ui::{Ctx, widgets};

mod cards;
mod form;
mod refresh;
mod run;
mod submit_cards;

#[derive(Default)]
pub(crate) struct WorkerState {
    pub(crate) started: bool,
    pub(crate) configured_id: String,
    pub(crate) status: FarmWorkerStatus,
    pub(crate) finished: Option<FarmWorkerFinished>,
    pub(crate) error: Option<String>,
}

#[derive(Default)]
pub(crate) struct SubmitState {
    pub(crate) error: Option<String>,
    pub(crate) finished: Option<FarmSubmitFinished>,
    pub(crate) farm_dir: Option<PathBuf>,
    pub(crate) last_project_root: Option<PathBuf>,
}

pub(crate) struct FarmPage {
    pub(crate) worker: form::WorkerTab,
    pub(crate) submit: form::SubmitTab,
}

pub(crate) struct FarmShared {
    pub(crate) ctx: Ctx,
    pub(crate) page: FarmPage,
    pub(crate) worker_state: Rc<RefCell<WorkerState>>,
    pub(crate) worker_running: Rc<RefCell<RunSlot>>,
    pub(crate) submit_state: Rc<RefCell<SubmitState>>,
    pub(crate) submit_running: Rc<RefCell<RunSlot>>,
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
    ctx.bind_text_or(&heading, "farm.title", "农场", "Farm");
    root.append(&heading);
    let intro = widgets::dim("");
    ctx.bind_text_or(
        &intro,
        "farm.intro",
        "本机 worker 在农场目录注册并执行任务；submit 向同一农场目录投递任务并回收结果与产物清单。凭据只填变量名，值从应用进程环境注入子进程。",
        "The local worker registers in the farm directory and runs jobs; submit dispatches jobs to the same farm directory and collects results and artifacts. Credentials are referenced by variable name only; values are forwarded from the app process environment.",
    );
    root.append(&intro);

    let tabs = widgets::hbox(0);
    tabs.add_css_class("linked");
    let tab_worker = gtk::ToggleButton::with_label("");
    ctx.bind_text_or(&tab_worker, "farm.worker", "worker 服务", "Worker service");
    let tab_submit = gtk::ToggleButton::with_label("");
    ctx.bind_text_or(&tab_submit, "farm.submit", "提交任务", "Submit job");
    tab_submit.set_group(Some(&tab_worker));
    tab_worker.set_active(true);
    tabs.append(&tab_worker);
    tabs.append(&tab_submit);
    root.append(&tabs);

    let stack = gtk::Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    let (worker_widget, worker) = form::build_worker(ctx);
    let (submit_widget, submit) = form::build_submit(ctx);
    stack.add_named(&widgets::scrolled(&worker_widget, true), Some("worker"));
    stack.add_named(&widgets::scrolled(&submit_widget, true), Some("submit"));
    {
        let stack = stack.clone();
        tab_worker.connect_toggled(move |btn| {
            if btn.is_active() {
                stack.set_visible_child_name("worker");
            }
        });
    }
    {
        let stack = stack.clone();
        tab_submit.connect_toggled(move |btn| {
            if btn.is_active() {
                stack.set_visible_child_name("submit");
            }
        });
    }
    root.append(&stack);

    let shared = Rc::new(FarmShared {
        ctx: ctx.clone(),
        page: FarmPage { worker, submit },
        worker_state: Rc::new(RefCell::new(WorkerState::default())),
        worker_running: Rc::new(RefCell::new(RunSlot::default())),
        submit_state: Rc::new(RefCell::new(SubmitState::default())),
        submit_running: Rc::new(RefCell::new(RunSlot::default())),
    });
    form::wire(&shared);
    {
        let shared = shared.clone();
        ctx.register(move |state| refresh::refresh(&shared, state));
    }
    root.upcast()
}
