//! 「从签名索引安装」页：本地索引参数、搜索与安装结果输出（仅本地文件）。

use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::plugins::DEFAULT_STATE_DIR;
use crate::ui::{Ctx, widgets};

use super::{PluginsShared, install_run, pick_file, pick_folder};

pub(crate) struct InstallPage {
    pub(crate) spec_entry: gtk::Entry,
    pub(crate) index_entry: gtk::Entry,
    pub(crate) index_sig_entry: gtk::Entry,
    pub(crate) revocations_entry: gtk::Entry,
    pub(crate) revocations_sig_entry: gtk::Entry,
    pub(crate) trust_root_entry: gtk::Entry,
    pub(crate) revocations_trust_root_entry: gtk::Entry,
    pub(crate) publisher_key_entry: gtk::Entry,
    pub(crate) state_entry: gtk::Entry,
    pub(crate) query_entry: gtk::Entry,
    pub(crate) search_btn: gtk::Button,
    pub(crate) add_btn: gtk::Button,
    pub(crate) cancel_btn: gtk::Button,
    pub(crate) error_label: gtk::Label,
    pub(crate) status_label: gtk::Label,
    pub(crate) results_box: gtk::Box,
    pub(crate) results_empty: gtk::Label,
    pub(crate) output_box: gtk::Box,
}

fn text_field(
    ctx: &Ctx,
    parent: &gtk::Box,
    label_key: &'static str,
    zh: &'static str,
    en: &'static str,
    placeholder: &str,
    initial: &str,
) -> gtk::Entry {
    parent.append(&widgets::section(&ctx.t_or(label_key, zh, en)));
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some(placeholder));
    if !initial.is_empty() {
        entry.set_text(initial);
    }
    parent.append(&entry);
    entry
}

fn picker_field(
    ctx: &Ctx,
    parent: &gtk::Box,
    label_key: &'static str,
    zh: &'static str,
    en: &'static str,
    placeholder: &str,
    is_file: bool,
) -> gtk::Entry {
    let title = ctx.t_or(label_key, zh, en);
    parent.append(&widgets::section(&title));
    let row = widgets::hbox(6);
    let entry = gtk::Entry::new();
    entry.set_hexpand(true);
    entry.set_placeholder_text(Some(placeholder));
    let chooser_label = if is_file {
        ctx.t_or("plugins.choose_file", "选择文件…", "Choose file…")
    } else {
        ctx.tr("common.choose_folder")
    };
    let btn = gtk::Button::with_label(&chooser_label);
    row.append(&entry);
    row.append(&btn);
    let ctx_pick = ctx.clone();
    let entry_pick = entry.clone();
    btn.connect_clicked(move |_| {
        if is_file {
            pick_file(&ctx_pick, &title, &entry_pick);
        } else {
            pick_folder(&ctx_pick, &title, &entry_pick);
        }
    });
    parent.append(&row);
    entry
}

pub(crate) fn build(ctx: &Ctx) -> (gtk::Widget, InstallPage) {
    let root = widgets::vbox(8);
    root.set_margin_top(12);
    root.set_margin_bottom(12);
    root.set_margin_start(4);
    root.set_margin_end(4);

    root.append(&widgets::section(&ctx.t_or(
        "plugins.install_params",
        "安装参数（仅本地文件，不支持 URL）",
        "Install parameters (local files only, no URLs)",
    )));
    let spec_entry = text_field(
        ctx,
        &root,
        "plugins.spec",
        "插件规格（id 或 id@version）",
        "Plugin spec (id or id@version)",
        "dev.polypack.example@0.1.0",
        "",
    );
    let index_entry = picker_field(
        ctx,
        &root,
        "plugins.index_path",
        "索引文件或目录（本地）",
        "Index file or directory (local)",
        "/path/to/index.json 或索引目录",
        true,
    );
    let index_sig_entry = picker_field(
        ctx,
        &root,
        "plugins.index_signature",
        "索引签名（可选，缺省 <索引>.asc）",
        "Index signature (optional, default <index>.asc)",
        "/path/to/index.json.asc",
        true,
    );
    let revocations_entry = picker_field(
        ctx,
        &root,
        "plugins.revocations",
        "吊销快照（可选，缺省 <索引目录>/revocations.json）",
        "Revocations snapshot (optional, default <index dir>/revocations.json)",
        "/path/to/revocations.json",
        true,
    );
    let revocations_sig_entry = picker_field(
        ctx,
        &root,
        "plugins.revocations_signature",
        "吊销快照签名（可选，缺省 <吊销快照>.asc）",
        "Revocations signature (optional, default <revocations>.asc)",
        "/path/to/revocations.json.asc",
        true,
    );
    let trust_root_entry = text_field(
        ctx,
        &root,
        "plugins.trust_root",
        "索引信任根引用（--trust-root）",
        "Index trust root reference (--trust-root)",
        "keyring:plugin-index / env:PLUGIN_INDEX_KEY / vault:plugin-index",
        "",
    );
    root.append(&widgets::dim(&ctx.t_or(
        "plugins.independent_keys",
        "索引信任根与吊销信任根必须使用相互独立的密钥（同一密钥会在验签时报 E_PLUGIN_0011）；只写公开凭据引用，不写密钥。",
        "Index and revocations trust roots must use independent keys (the same key fails verification with E_PLUGIN_0011); public credential references only, never key material.",
    )));
    let revocations_trust_root_entry = text_field(
        ctx,
        &root,
        "plugins.revocations_trust_root",
        "吊销信任根引用（--revocations-trust-root）",
        "Revocations trust root reference (--revocations-trust-root)",
        "keyring:plugin-revocations / env:PLUGIN_REVOCATIONS_KEY",
        "",
    );
    let publisher_key_entry = text_field(
        ctx,
        &root,
        "plugins.publisher_key",
        "发布者公钥引用（--publisher-key）",
        "Publisher key reference (--publisher-key)",
        "keyring:plugin-publisher / env:PLUGIN_PUBLISHER_KEY",
        "",
    );
    let state_entry = text_field(
        ctx,
        &root,
        "plugins.state_dir",
        "状态目录（--state，默认 .polypack/plugin-index）",
        "State directory (--state, default .polypack/plugin-index)",
        DEFAULT_STATE_DIR,
        DEFAULT_STATE_DIR,
    );

    root.append(&widgets::section(&ctx.t_or(
        "plugins.search",
        "搜索插件",
        "Search plugins",
    )));
    let search_row = widgets::hbox(6);
    let query_entry = gtk::Entry::new();
    query_entry.set_hexpand(true);
    query_entry.set_placeholder_text(Some("留空列出全部；可按 id / 名称 / 摘要过滤"));
    let search_btn = gtk::Button::with_label(&ctx.t_or("plugins.search_action", "搜索", "Search"));
    search_row.append(&query_entry);
    search_row.append(&search_btn);
    root.append(&search_row);
    let results_empty = widgets::dim(&ctx.t_or(
        "plugins.search_empty",
        "索引中没有匹配且未被吊销的插件。",
        "No matching, non-revoked plugins in the index.",
    ));
    results_empty.set_visible(false);
    root.append(&results_empty);
    let results_box = widgets::vbox(6);
    root.append(&results_box);

    let actions = widgets::hbox(8);
    let add_btn = gtk::Button::with_label(&ctx.t_or(
        "plugins.install_action",
        "安装到本地状态目录",
        "Install to local state",
    ));
    add_btn.add_css_class("suggested-action");
    let cancel_btn = gtk::Button::with_label(&ctx.tr("common.cancel"));
    cancel_btn.set_sensitive(false);
    actions.append(&add_btn);
    actions.append(&cancel_btn);
    root.append(&actions);

    let status_label = widgets::dim("");
    root.append(&status_label);
    let error_label = widgets::error_label("");
    error_label.set_visible(false);
    root.append(&error_label);
    let output_box = widgets::vbox(8);
    root.append(&output_box);

    let scrolled = widgets::scrolled(&root, true);
    let page = InstallPage {
        spec_entry,
        index_entry,
        index_sig_entry,
        revocations_entry,
        revocations_sig_entry,
        trust_root_entry,
        revocations_trust_root_entry,
        publisher_key_entry,
        state_entry,
        query_entry,
        search_btn,
        add_btn,
        cancel_btn,
        error_label,
        status_label,
        results_box,
        results_empty,
        output_box,
    };
    (scrolled.upcast(), page)
}

pub(crate) fn wire(shared: &Rc<PluginsShared>) {
    let page = &shared.page.install;
    {
        let ctx = shared.ctx.clone();
        let state_entry = page.state_entry.clone();
        state_entry.connect_changed(move |_| ctx.refresh());
    }
    {
        let shared = shared.clone();
        let btn = page.search_btn.clone();
        btn.connect_clicked(move |_| install_run::search_clicked(&shared));
    }
    {
        let shared = shared.clone();
        let entry = page.query_entry.clone();
        entry.connect_activate(move |_| install_run::search_clicked(&shared));
    }
    {
        let shared = shared.clone();
        let btn = page.add_btn.clone();
        btn.connect_clicked(move |_| install_run::add_clicked(&shared));
    }
    {
        let shared = shared.clone();
        let btn = page.cancel_btn.clone();
        btn.connect_clicked(move |_| install_run::cancel_clicked(&shared));
    }
}
