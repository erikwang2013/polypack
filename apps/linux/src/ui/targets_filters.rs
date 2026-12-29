//! 目标浏览器筛选控件：搜索、tier/headless 服务端筛选、本机宿主/就绪度/能力/插件筛选与重置。

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::targets::{ReadinessFilter, TargetFilters};
use crate::ui::{AppState, Ctx, reload_targets, widgets};

#[derive(Default)]
pub(crate) struct FilterState {
    pub tier_index: u32,
    pub headless: bool,
    pub search: String,
    pub host_compatible_only: bool,
    pub readiness_index: u32,
    pub has_verify: bool,
    pub has_publish: bool,
    pub experimental_only: bool,
    pub plugin_only: bool,
}

impl FilterState {
    pub fn to_target_filters(&self) -> TargetFilters {
        TargetFilters {
            search: self.search.clone(),
            tier: if self.tier_index == 0 {
                None
            } else {
                Some(self.tier_index)
            },
            host_compatible_only: self.host_compatible_only,
            readiness: match self.readiness_index {
                1 => ReadinessFilter::Ready,
                2 => ReadinessFilter::NotReady,
                _ => ReadinessFilter::Any,
            },
            has_verify: self.has_verify,
            has_publish: self.has_publish,
            experimental_only: self.experimental_only,
            plugin_only: self.plugin_only,
        }
    }

    pub fn query_args(&self) -> (Option<u32>, bool) {
        let tier = if self.tier_index == 0 {
            None
        } else {
            Some(self.tier_index)
        };
        (tier, self.headless)
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

#[derive(Clone)]
pub(crate) struct FilterWidgets {
    search_entry: gtk::SearchEntry,
    tier_dd: gtk::DropDown,
    headless_check: gtk::CheckButton,
    host_check: gtk::CheckButton,
    readiness_dd: gtk::DropDown,
    verify_check: gtk::CheckButton,
    publish_check: gtk::CheckButton,
    experimental_check: gtk::CheckButton,
    plugin_check: gtk::CheckButton,
}

/// 语言切换时重建下拉模型（保留选中项）。
pub(crate) fn sync_models(
    widgets: &FilterWidgets,
    state: &AppState,
    filters: &FilterState,
    suppress: &Cell<bool>,
) {
    suppress.set(true);
    let tier_all = state.t_or("targets.tier_all", "全部", "All");
    let tier_labels = [
        tier_all.as_str(),
        "Tier 1",
        "Tier 2",
        "Tier 3",
        "Tier 4",
        "Tier 5",
        "Tier 6",
    ];
    widgets
        .tier_dd
        .set_model(Some(&gtk::StringList::new(&tier_labels)));
    widgets.tier_dd.set_selected(filters.tier_index.min(6));
    let any = state.t_or("targets.readiness_any", "全部就绪度", "Any readiness");
    let ready = state.t_or("targets.ready", "就绪", "Ready");
    let not_ready = state.t_or("targets.not_ready", "未就绪", "Not ready");
    let readiness_labels = [any.as_str(), ready.as_str(), not_ready.as_str()];
    widgets
        .readiness_dd
        .set_model(Some(&gtk::StringList::new(&readiness_labels)));
    widgets
        .readiness_dd
        .set_selected(filters.readiness_index.min(2));
    suppress.set(false);
}

pub(crate) fn build(
    ctx: &Ctx,
    filters: Rc<RefCell<FilterState>>,
    suppress: Rc<Cell<bool>>,
) -> (FilterWidgets, gtk::Box) {
    let box_ = widgets::vbox(8);
    let filter_row = widgets::hbox(10);
    let search_entry = gtk::SearchEntry::new();
    search_entry.set_placeholder_text(Some(&ctx.t_or(
        "targets.search_placeholder",
        "搜索目标、格式、校验器…",
        "Search targets, formats, verifiers…",
    )));
    search_entry.set_width_chars(22);
    filter_row.append(&search_entry);
    let tier_all = ctx.t_or("targets.tier_all", "全部", "All");
    let tier_dd = gtk::DropDown::from_strings(&[
        &tier_all, "Tier 1", "Tier 2", "Tier 3", "Tier 4", "Tier 5", "Tier 6",
    ]);
    tier_dd.set_selected(0);
    filter_row.append(&tier_dd);
    let headless_check =
        gtk::CheckButton::with_label(&ctx.t_or("targets.headless", "仅无头目标", "Headless only"));
    ctx.bind_text_or(
        &headless_check,
        "targets.headless",
        "仅无头目标",
        "Headless only",
    );
    let host_check = gtk::CheckButton::with_label(&ctx.t_or(
        "targets.host_compatible",
        "兼容本机宿主",
        "Compatible with this host",
    ));
    ctx.bind_text_or(
        &host_check,
        "targets.host_compatible",
        "兼容本机宿主",
        "Compatible with this host",
    );
    let readiness_any = ctx.t_or("targets.readiness_any", "全部就绪度", "Any readiness");
    let readiness_ready = ctx.t_or("targets.ready", "就绪", "Ready");
    let readiness_not = ctx.t_or("targets.not_ready", "未就绪", "Not ready");
    let readiness_dd =
        gtk::DropDown::from_strings(&[&readiness_any, &readiness_ready, &readiness_not]);
    readiness_dd.set_selected(0);
    filter_row.append(&headless_check);
    filter_row.append(&host_check);
    filter_row.append(&readiness_dd);
    box_.append(&filter_row);

    let filter_row2 = widgets::hbox(10);
    let verify_check = gtk::CheckButton::with_label(&ctx.t_or(
        "targets.filter_verify",
        "有校验器",
        "Has verifier",
    ));
    ctx.bind_text_or(
        &verify_check,
        "targets.filter_verify",
        "有校验器",
        "Has verifier",
    );
    let publish_check =
        gtk::CheckButton::with_label(&ctx.t_or("targets.filter_publish", "可发布", "Has publish"));
    ctx.bind_text_or(
        &publish_check,
        "targets.filter_publish",
        "可发布",
        "Has publish",
    );
    let experimental_check = gtk::CheckButton::with_label(&ctx.t_or(
        "targets.filter_experimental",
        "仅实验性",
        "Experimental only",
    ));
    ctx.bind_text_or(
        &experimental_check,
        "targets.filter_experimental",
        "仅实验性",
        "Experimental only",
    );
    let plugin_check = gtk::CheckButton::with_label(&ctx.t_or(
        "targets.filter_plugin",
        "仅插件目标",
        "Plugin targets only",
    ));
    ctx.bind_text_or(
        &plugin_check,
        "targets.filter_plugin",
        "仅插件目标",
        "Plugin targets only",
    );
    let reset_btn =
        gtk::Button::with_label(&ctx.t_or("targets.reset_filters", "重置筛选", "Reset filters"));
    ctx.bind_text_or(
        &reset_btn,
        "targets.reset_filters",
        "重置筛选",
        "Reset filters",
    );
    filter_row2.append(&verify_check);
    filter_row2.append(&publish_check);
    filter_row2.append(&experimental_check);
    filter_row2.append(&plugin_check);
    filter_row2.append(&reset_btn);
    box_.append(&filter_row2);

    let widgets_ = FilterWidgets {
        search_entry: search_entry.clone(),
        tier_dd: tier_dd.clone(),
        headless_check: headless_check.clone(),
        host_check: host_check.clone(),
        readiness_dd: readiness_dd.clone(),
        verify_check: verify_check.clone(),
        publish_check: publish_check.clone(),
        experimental_check: experimental_check.clone(),
        plugin_check: plugin_check.clone(),
    };

    {
        let ctx = ctx.clone();
        let filters = filters.clone();
        let suppress = suppress.clone();
        search_entry.connect_search_changed(move |entry| {
            if suppress.get() {
                return;
            }
            filters.borrow_mut().search = entry.text().to_string();
            ctx.refresh();
        });
    }
    {
        let ctx = ctx.clone();
        let filters = filters.clone();
        let suppress = suppress.clone();
        tier_dd.connect_selected_notify(move |dd| {
            if suppress.get() {
                return;
            }
            filters.borrow_mut().tier_index = dd.selected();
            let (tier, headless) = filters.borrow().query_args();
            reload_targets(&ctx, tier, headless);
        });
    }
    {
        let ctx = ctx.clone();
        let filters = filters.clone();
        let suppress = suppress.clone();
        headless_check.connect_toggled(move |check| {
            if suppress.get() {
                return;
            }
            filters.borrow_mut().headless = check.is_active();
            let (tier, headless) = filters.borrow().query_args();
            reload_targets(&ctx, tier, headless);
        });
    }
    {
        let ctx = ctx.clone();
        let filters = filters.clone();
        let suppress = suppress.clone();
        host_check.connect_toggled(move |check| {
            if suppress.get() {
                return;
            }
            filters.borrow_mut().host_compatible_only = check.is_active();
            ctx.refresh();
        });
    }
    {
        let ctx = ctx.clone();
        let filters = filters.clone();
        let suppress = suppress.clone();
        readiness_dd.connect_selected_notify(move |dd| {
            if suppress.get() {
                return;
            }
            filters.borrow_mut().readiness_index = dd.selected();
            ctx.refresh();
        });
    }
    for (check, which) in [
        (&verify_check, "verify"),
        (&publish_check, "publish"),
        (&experimental_check, "experimental"),
        (&plugin_check, "plugin"),
    ] {
        let ctx = ctx.clone();
        let filters = filters.clone();
        let suppress = suppress.clone();
        check.connect_toggled(move |btn| {
            if suppress.get() {
                return;
            }
            let mut f = filters.borrow_mut();
            match which {
                "verify" => f.has_verify = btn.is_active(),
                "publish" => f.has_publish = btn.is_active(),
                "experimental" => f.experimental_only = btn.is_active(),
                _ => f.plugin_only = btn.is_active(),
            }
            drop(f);
            ctx.refresh();
        });
    }
    {
        let ctx = ctx.clone();
        let filters_clone = filters.clone();
        let suppress = suppress.clone();
        let widgets_reset = widgets_.clone();
        reset_btn.connect_clicked(move |_| {
            filters_clone.borrow_mut().reset();
            suppress.set(true);
            widgets_reset.search_entry.set_text("");
            widgets_reset.tier_dd.set_selected(0);
            widgets_reset.headless_check.set_active(false);
            widgets_reset.host_check.set_active(false);
            widgets_reset.readiness_dd.set_selected(0);
            widgets_reset.verify_check.set_active(false);
            widgets_reset.publish_check.set_active(false);
            widgets_reset.experimental_check.set_active(false);
            widgets_reset.plugin_check.set_active(false);
            suppress.set(false);
            reload_targets(&ctx, None, false);
        });
    }
    (widgets_, box_)
}
