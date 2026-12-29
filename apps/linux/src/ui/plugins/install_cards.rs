//! 索引搜索结果卡片与安装结果卡片渲染。

use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::plugins::{InstalledPlugin, PluginAddReport, PluginSearchResult};
use crate::ui::{AppState, widgets};

use super::install_run::open_enable;
use super::{PluginsShared, cards};

pub(crate) fn result_card(
    shared: &Rc<PluginsShared>,
    result: &PluginSearchResult,
    running: bool,
) -> gtk::Box {
    let ctx = &shared.ctx;
    let card = cards::card_box();
    let mut title = format!("{} {}", result.id, result.version);
    if !result.name.is_empty() {
        title.push_str(&format!(" · {}", result.name));
    }
    card.append(&widgets::title(&title));
    if !result.summary.is_empty() {
        card.append(&widgets::dim(&result.summary));
    }
    let mut publisher = result.publisher_name.clone();
    if !result.publisher.is_empty() {
        if publisher.is_empty() {
            publisher = result.publisher.clone();
        } else {
            publisher.push_str(&format!(" ({})", result.publisher));
        }
    }
    cards::kv(
        &card,
        ctx,
        "plugins.field_publisher",
        "发布者",
        "Publisher",
        &publisher,
    );
    cards::kv(
        &card,
        ctx,
        "plugins.field_sri",
        "摘要",
        "Digest",
        &result.sri,
    );
    let btn = gtk::Button::with_label(&ctx.t_or(
        "plugins.fill_spec",
        "填入安装规格",
        "Use as install spec",
    ));
    btn.set_halign(gtk::Align::Start);
    btn.set_sensitive(!running);
    let spec = format!("{}@{}", result.id, result.version);
    let shared_click = shared.clone();
    btn.connect_clicked(move |_| {
        shared_click.page.install.spec_entry.set_text(&spec);
        let hint = shared_click.ctx.state.borrow().t_or(
            "plugins.spec_filled",
            &format!("已填入安装规格 {spec}；确认参数后点击「安装到本地状态目录」。"),
            &format!(
                "Filled install spec {spec}; review parameters and click “Install to local state”."
            ),
        );
        shared_click.install_state.borrow_mut().hint = Some(hint);
        shared_click.ctx.refresh();
    });
    card.append(&btn);
    card
}

pub(crate) fn append_add_report(
    shared: &Rc<PluginsShared>,
    state: &AppState,
    box_: &gtk::Box,
    report: &PluginAddReport,
    running: bool,
) {
    let ctx = &shared.ctx;
    let card = cards::card_box();
    card.append(&widgets::title(&format!(
        "{} {} · {}",
        report.id,
        report.version,
        state.t_or("plugins.installed_ok", "已安装", "Installed")
    )));
    let artifact = Path::new(&report.path);
    let dir = artifact
        .parent()
        .map(|path| path.display().to_string())
        .unwrap_or_default();
    cards::kv(
        &card,
        ctx,
        "plugins.field_install_dir",
        "安装目录",
        "Install dir",
        &dir,
    );
    cards::kv(
        &card,
        ctx,
        "plugins.field_entry",
        "条目文件",
        "Entry file",
        &report.entry,
    );
    cards::kv(
        &card,
        ctx,
        "plugins.field_sri",
        "摘要",
        "Digest",
        &report.sri,
    );
    cards::kv(
        &card,
        ctx,
        "plugins.field_publisher",
        "发布者",
        "Publisher",
        &report.publisher,
    );
    cards::kv(
        &card,
        ctx,
        "plugins.field_index_sequence",
        "索引序号",
        "Index seq",
        &report.index_sequence.to_string(),
    );
    card.append(&widgets::dim(&state.t_or(
        "plugins.install_note",
        "安装只验签并落盘，不执行插件；可在「启用到项目」中写入 [[plugins]] 并编辑授权。",
        "Install only verifies and stores; it does not execute the plugin. Use “Enable in project” to add [[plugins]] and edit grants.",
    )));
    let buttons = widgets::hbox(8);
    let enable =
        gtk::Button::with_label(&ctx.t_or("plugins.enable", "启用到项目", "Enable in project"));
    enable.add_css_class("suggested-action");
    enable.set_sensitive(!running);
    let open =
        gtk::Button::with_label(&ctx.t_or("plugins.open_dir", "打开安装目录", "Open install dir"));
    let copy = cards::copy_button(
        ctx,
        report.sri.clone(),
        "plugins.copy_digest",
        "复制摘要",
        "Copy digest",
    );
    buttons.append(&enable);
    buttons.append(&open);
    buttons.append(&copy);
    card.append(&buttons);
    {
        let shared = shared.clone();
        let plugin = InstalledPlugin {
            id: report.id.clone(),
            version: report.version.clone(),
            name: String::new(),
            summary: String::new(),
            sri: report.sri.clone(),
            publisher: report.publisher.clone(),
            publisher_name: String::new(),
            status: String::new(),
            artifact_path: artifact.to_path_buf(),
            entry_path: PathBuf::from(&report.entry),
            artifact_present: artifact.is_file(),
        };
        enable.connect_clicked(move |_| open_enable(&shared, &plugin));
    }
    {
        let ctx = ctx.clone();
        let dir = artifact.parent().map(|path| path.to_path_buf());
        open.connect_clicked(move |_| {
            if let Some(dir) = &dir {
                widgets::open_directory(&ctx, dir);
            }
        });
    }
    box_.append(&card);
}
