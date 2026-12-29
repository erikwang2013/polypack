//! 部署页静态布局：配置路径、结构化 / 原始 TOML 编辑、保存/重置/模板、静态目录与运行按钮。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::deploy::DEFAULT_STATIC_DIR;
use crate::ui::{Ctx, widgets};

pub(crate) struct DeployPage {
    pub(crate) config_entry: gtk::Entry,
    pub(crate) config_btn: gtk::Button,
    pub(crate) save_btn: gtk::Button,
    pub(crate) reset_btn: gtk::Button,
    pub(crate) template_btn: gtk::Button,
    pub(crate) file_status: gtk::Label,
    pub(crate) issues_label: gtk::Label,
    pub(crate) io_error_label: gtk::Label,
    pub(crate) form_toggle: gtk::ToggleButton,
    pub(crate) raw_toggle: gtk::ToggleButton,
    pub(crate) stack: gtk::Stack,
    pub(crate) liff_id_entry: gtk::Entry,
    pub(crate) endpoint_entry: gtk::Entry,
    pub(crate) channel_id_entry: gtk::Entry,
    pub(crate) scopes_entry: gtk::Entry,
    pub(crate) raw_view: gtk::TextView,
    pub(crate) dir_entry: gtk::Entry,
    pub(crate) dir_btn: gtk::Button,
    pub(crate) run_btn: gtk::Button,
    pub(crate) status_label: gtk::Label,
    pub(crate) output_box: gtk::Box,
}

fn field(
    ctx: &Ctx,
    key: &'static str,
    zh: &'static str,
    en: &'static str,
    child: &impl IsA<gtk::Widget>,
) -> gtk::Box {
    let box_ = widgets::vbox(4);
    let label = widgets::label("");
    ctx.bind_text_or(&label, key, zh, en);
    box_.append(&label);
    box_.append(child);
    box_
}

pub(crate) fn build(ctx: &Ctx) -> (gtk::Widget, DeployPage) {
    let root = widgets::vbox(10);

    let heading = widgets::heading("");
    ctx.bind_text_or(
        &heading,
        "deploy.title",
        "部署（LINE LIFF）",
        "Deploy (LINE LIFF)",
    );
    root.append(&heading);
    let intro = widgets::dim("");
    ctx.bind_text_or(
        &intro,
        "deploy.intro",
        "编辑工程根目录下的 line-liff.toml；保存前做与 CLI 一致的本地校验并原子写入。「校验配置」运行 polypack deploy line-liff，只做本地 dry-run 校验。",
        "Edit line-liff.toml in the project root; saving validates locally like the CLI and writes atomically. Validate config runs polypack deploy line-liff, a local dry-run validation only.",
    );
    root.append(&intro);

    let config_section = widgets::section("");
    ctx.bind_text_or(&config_section, "deploy.config", "LIFF 配置", "LIFF config");
    root.append(&config_section);
    let config_row = widgets::hbox(6);
    let config_entry = gtk::Entry::new();
    config_entry.set_hexpand(true);
    config_entry.set_placeholder_text(Some("line-liff.toml"));
    let config_btn = gtk::Button::with_label(&ctx.t_or("deploy.choose_config", "选择…", "Choose…"));
    config_row.append(&config_entry);
    config_row.append(&config_btn);
    root.append(&config_row);

    let buttons = widgets::hbox(8);
    let save_btn = gtk::Button::with_label("");
    ctx.bind_text(&save_btn, "common.save");
    save_btn.add_css_class("suggested");
    let reset_btn = gtk::Button::with_label("");
    ctx.bind_text_or(&reset_btn, "deploy.reset", "重置", "Reset");
    let template_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &template_btn,
        "deploy.template",
        "示例模板",
        "Example template",
    );
    buttons.append(&save_btn);
    buttons.append(&reset_btn);
    buttons.append(&template_btn);
    root.append(&buttons);

    let file_status = widgets::wrap("");
    file_status.set_visible(false);
    root.append(&file_status);
    let issues_label = widgets::error_label("");
    issues_label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    issues_label.set_visible(false);
    root.append(&issues_label);
    let io_error_label = widgets::error_label("");
    io_error_label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    io_error_label.set_visible(false);
    root.append(&io_error_label);

    let modes = widgets::hbox(0);
    modes.add_css_class("linked");
    modes.set_halign(gtk::Align::Start);
    let form_toggle = gtk::ToggleButton::with_label("");
    ctx.bind_text_or(
        &form_toggle,
        "deploy.mode_form",
        "结构化表单",
        "Structured form",
    );
    let raw_toggle = gtk::ToggleButton::with_label("");
    ctx.bind_text_or(&raw_toggle, "deploy.mode_raw", "原始 TOML", "Raw TOML");
    raw_toggle.set_group(Some(&form_toggle));
    form_toggle.set_active(true);
    modes.append(&form_toggle);
    modes.append(&raw_toggle);
    root.append(&modes);

    let stack = gtk::Stack::new();
    let form_box = widgets::vbox(8);
    let schema_note = widgets::dim("");
    ctx.bind_text_or(
        &schema_note,
        "deploy.schema_fixed",
        "schema = 1（CLI 只支持 schema = 1）。",
        "schema = 1 (the CLI supports schema = 1 only).",
    );
    form_box.append(&schema_note);
    let liff_id_entry = gtk::Entry::new();
    liff_id_entry.set_placeholder_text(Some("1657038298-AbCdEfgh"));
    form_box.append(&field(
        ctx,
        "deploy.field_liff_id",
        "liff_id",
        "liff_id",
        &liff_id_entry,
    ));
    let endpoint_entry = gtk::Entry::new();
    endpoint_entry.set_placeholder_text(Some("https://example.com/liff/"));
    form_box.append(&field(
        ctx,
        "deploy.field_endpoint",
        "endpoint（HTTPS，不含 #fragment）",
        "endpoint (HTTPS, no #fragment)",
        &endpoint_entry,
    ));
    let channel_id_entry = gtk::Entry::new();
    channel_id_entry.set_placeholder_text(Some("1657038298"));
    form_box.append(&field(
        ctx,
        "deploy.field_channel_id",
        "channel_id（仅数字）",
        "channel_id (digits only)",
        &channel_id_entry,
    ));
    let scopes_entry = gtk::Entry::new();
    scopes_entry.set_placeholder_text(Some("profile, openid"));
    form_box.append(&field(
        ctx,
        "deploy.field_scopes",
        "scopes（逗号分隔，非空）",
        "scopes (comma separated, non-empty)",
        &scopes_entry,
    ));
    let raw_view = widgets::editable_text_view(true);
    let raw_scroller = widgets::scrolled_text(&raw_view, 240);
    stack.add_named(&form_box, Some("form"));
    stack.add_named(&raw_scroller, Some("raw"));
    stack.set_visible_child_name("form");
    root.append(&stack);

    let dir_row = widgets::hbox(6);
    let dir_entry = gtk::Entry::new();
    dir_entry.set_text(DEFAULT_STATIC_DIR);
    dir_entry.set_hexpand(true);
    dir_entry.set_placeholder_text(Some(DEFAULT_STATIC_DIR));
    let dir_btn = gtk::Button::with_label(&ctx.tr("common.choose_folder"));
    dir_row.append(&dir_entry);
    dir_row.append(&dir_btn);
    root.append(&field(
        ctx,
        "deploy.static_dir",
        "静态目录（--dir）",
        "Static directory (--dir)",
        &dir_row,
    ));
    let dir_hint = widgets::dim("");
    ctx.bind_text_or(
        &dir_hint,
        "deploy.static_dir_hint",
        "相对工程根目录（默认 dist）；请先运行 polypack build --target web 生成构建产物。",
        "Relative to the project root (default dist); run polypack build --target web first to produce build output.",
    );
    root.append(&dir_hint);

    let run_note = widgets::dim("");
    ctx.bind_text_or(
        &run_note,
        "deploy.dry_run_note",
        "仅本地校验，不联网、不上传。",
        "Local validation only; no network and no upload.",
    );
    root.append(&run_note);
    let run_btn = gtk::Button::with_label("");
    ctx.bind_text_or(&run_btn, "deploy.validate", "校验配置", "Validate config");
    run_btn.add_css_class("suggested");
    run_btn.set_halign(gtk::Align::Start);
    root.append(&run_btn);
    let status_label = widgets::title("");
    root.append(&status_label);
    let output_box = widgets::vbox(6);
    root.append(&output_box);

    let page = DeployPage {
        config_entry,
        config_btn,
        save_btn,
        reset_btn,
        template_btn,
        file_status,
        issues_label,
        io_error_label,
        form_toggle,
        raw_toggle,
        stack,
        liff_id_entry,
        endpoint_entry,
        channel_id_entry,
        scopes_entry,
        raw_view,
        dir_entry,
        dir_btn,
        run_btn,
        status_label,
        output_box,
    };
    (widgets::scrolled(&root, true).upcast(), page)
}
