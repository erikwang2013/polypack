//! 首次引导：四步向导（环境检查 → 项目 → 选目标 → 完成），无侧栏，可随时跳过。

use std::cell::RefCell;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::ui::{Ctx, widgets};

pub mod done;
pub mod env;
pub mod project;
pub mod targets;

pub(crate) const STEP_NAMES: [&str; 4] = ["env", "project", "targets", "done"];

pub(crate) const STEP_LABELS: [(&str, &str, &str); 4] = [
    ("onboarding.step_env", "① 环境检查", "① Environment"),
    ("onboarding.step_project", "② 项目", "② Project"),
    ("onboarding.step_targets", "③ 选目标", "③ Targets"),
    ("onboarding.step_done", "④ 完成", "④ Done"),
];

/// 引导完成后由构建页消费的一次性构建请求。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PendingBuild {
    pub targets: Vec<String>,
    pub start: bool,
}

/// 设置窗口初始内容：首次运行显示引导页（无侧栏），否则直接显示主界面。
pub fn mount(ctx: &Ctx, window: &adw::ApplicationWindow, split: &adw::NavigationSplitView) {
    if ctx.state.borrow().onboarding_active {
        let view = build(ctx, split.clone());
        window.set_content(Some(&view));
    } else {
        window.set_content(Some(split));
    }
}

/// 引导流程共享句柄：步骤切换、完成 / 跳过与已选目标。
#[derive(Clone)]
pub(crate) struct Flow {
    pub ctx: Ctx,
    pub stack: gtk::Stack,
    pub steps: Vec<gtk::Label>,
    pub split: adw::NavigationSplitView,
    pub selected_targets: Rc<RefCell<Option<Vec<String>>>>,
}

impl Flow {
    /// 切换到第 `index` 步并更新步骤指示。
    pub fn go(&self, index: usize) {
        if let Some(name) = STEP_NAMES.get(index) {
            self.stack.set_visible_child_name(name);
        }
        for (position, label) in self.steps.iter().enumerate() {
            if position == index {
                label.remove_css_class("dim-label");
                label.add_css_class("heading");
            } else {
                label.remove_css_class("heading");
                label.add_css_class("dim-label");
            }
        }
    }

    /// 结束引导：标记完成并持久化，切回主界面并导航到 `page`；保存失败时留在引导页并提示。
    pub fn complete(&self, pending: Option<PendingBuild>, page: &str) {
        let saved = self
            .ctx
            .update_settings(|settings| settings.onboarding_done = true);
        if let Err(err) = saved {
            let heading = self.ctx.tr("error.title");
            let body = self
                .ctx
                .t_or(
                    "settings.persist_failed",
                    "保存设置失败：{err}",
                    "Failed to save settings: {err}",
                )
                .replace("{err}", &err);
            self.ctx.show_message(&heading, &body);
            return;
        }
        {
            let mut state = self.ctx.state.borrow_mut();
            state.onboarding_active = false;
            state.pending_build = pending;
        }
        self.ctx.window.set_content(Some(&self.split));
        self.ctx.navigate(page);
    }

    /// 跳过引导：标记完成并进入首页。
    pub fn skip(&self) {
        self.complete(None, "home");
    }
}

fn set_lang(ctx: &Ctx, lang: &str) {
    if ctx.state.borrow().settings.lang == lang {
        return;
    }
    ctx.update_settings_or_show(|settings| settings.lang = lang.to_string());
}

/// 构建引导窗口内容；`split` 为完成后要恢复的主界面。
pub fn build(ctx: &Ctx, split: adw::NavigationSplitView) -> gtk::Widget {
    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    let header_title = gtk::Label::new(Some("PolyPack"));
    header_title.add_css_class("title");
    header.set_title_widget(Some(&header_title));
    let skip_btn = gtk::Button::with_label(&ctx.t_or("onboarding.skip", "跳过引导", "Skip setup"));
    skip_btn.add_css_class("flat");
    header.pack_end(&skip_btn);
    toolbar.add_top_bar(&header);

    let body = widgets::vbox(16);
    body.set_margin_top(20);
    body.set_margin_bottom(28);
    body.set_margin_start(24);
    body.set_margin_end(24);

    // 品牌行 + 语言选择
    let brand_row = widgets::hbox(12);
    let brand = widgets::heading(&ctx.t_or(
        "onboarding.welcome_title",
        "把同一份代码，打包送到手机、桌面、电视和手表。",
        "Ship the same code to phones, desktops, TVs, and watches.",
    ));
    ctx.bind_text_or(
        &brand,
        "onboarding.welcome_title",
        "把同一份代码，打包送到手机、桌面、电视和手表。",
        "Ship the same code to phones, desktops, TVs, and watches.",
    );
    brand.set_hexpand(true);
    brand.set_wrap(true);
    let lang_box = widgets::hbox(0);
    lang_box.add_css_class("linked");
    lang_box.set_valign(gtk::Align::Start);
    let zh_btn = gtk::ToggleButton::with_label("中文");
    let en_btn = gtk::ToggleButton::with_label("English");
    zh_btn.set_active(ctx.state.borrow().lang() == "zh");
    en_btn.set_active(ctx.state.borrow().lang() == "en");
    lang_box.append(&zh_btn);
    lang_box.append(&en_btn);
    brand_row.append(&brand);
    brand_row.append(&lang_box);
    body.append(&brand_row);
    {
        let ctx = ctx.clone();
        zh_btn.connect_clicked(move |_| set_lang(&ctx, "zh"));
    }
    {
        let ctx = ctx.clone();
        en_btn.connect_clicked(move |_| set_lang(&ctx, "en"));
    }
    {
        let zh_btn = zh_btn.clone();
        let en_btn = en_btn.clone();
        ctx.register(move |state| {
            zh_btn.set_active(state.lang() == "zh");
            en_btn.set_active(state.lang() == "en");
        });
    }

    // 步骤指示
    let indicator = widgets::hbox(14);
    indicator.set_halign(gtk::Align::Start);
    let mut steps = Vec::new();
    for (index, (key, zh, en)) in STEP_LABELS.iter().enumerate() {
        let label = gtk::Label::new(Some(&ctx.t_or(key, zh, en)));
        label.set_xalign(0.0);
        if index == 0 {
            label.add_css_class("heading");
        } else {
            label.add_css_class("dim-label");
        }
        indicator.append(&label);
        steps.push(label);
    }
    {
        let steps_copy = steps.clone();
        ctx.register(move |state| {
            for (label, (key, zh, en)) in steps_copy.iter().zip(STEP_LABELS.iter()) {
                label.set_text(&state.t_or(key, zh, en));
            }
        });
    }
    body.append(&indicator);

    let stack = gtk::Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    body.append(&stack);

    let flow = Flow {
        ctx: ctx.clone(),
        stack: stack.clone(),
        steps,
        split,
        selected_targets: Rc::new(RefCell::new(None)),
    };
    stack.add_named(&env::build(&flow), Some("env"));
    stack.add_named(&project::build(&flow), Some("project"));
    stack.add_named(&targets::build(&flow), Some("targets"));
    stack.add_named(&done::build(&flow), Some("done"));
    flow.go(0);

    {
        let flow = flow.clone();
        skip_btn.connect_clicked(move |_| flow.skip());
    }

    let clamp = adw::Clamp::new();
    clamp.set_maximum_size(860);
    clamp.set_tightening_threshold(600);
    clamp.set_child(Some(&body));
    let scroll = widgets::scrolled(&clamp, true);
    toolbar.set_content(Some(&scroll));
    toolbar.upcast()
}
