//! 商店提审页的静态布局：表单控件、材料模式区、动作按钮与回执历史挂载。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::ui::{Ctx, widgets};

use super::history;

#[derive(Clone)]
pub(crate) struct PageWidgets {
    pub(crate) target_dd: gtk::DropDown,
    pub(crate) channel_dd: gtk::DropDown,
    pub(crate) appid_entry: gtk::Entry,
    pub(crate) version_entry: gtk::Entry,
    pub(crate) description_entry: gtk::Entry,
    pub(crate) package_entry: gtk::Entry,
    pub(crate) package_btn: gtk::Button,
    pub(crate) choose_file_btn: gtk::Button,
    pub(crate) choose_dir_btn: gtk::Button,
    pub(crate) package_info: gtk::Label,
    pub(crate) package_warning: gtk::Label,
    pub(crate) api_base_entry: gtk::Entry,
    pub(crate) api_base_hint: gtk::Label,
    pub(crate) credential_label: gtk::Label,
    pub(crate) signing_btn: gtk::Button,
    pub(crate) channel_notice: gtk::Label,
    pub(crate) materials_dd: gtk::DropDown,
    pub(crate) metadata_box: gtk::Box,
    pub(crate) locale_dd: gtk::DropDown,
    pub(crate) edit_metadata_btn: gtk::Button,
    pub(crate) metadata_hint: gtk::Label,
    pub(crate) fallback_label: gtk::Label,
    pub(crate) materials_box: gtk::Box,
    pub(crate) materials_entry: gtk::Entry,
    pub(crate) materials_choose_btn: gtk::Button,
    pub(crate) check_btn: gtk::Button,
    pub(crate) dry_run_btn: gtk::Button,
    pub(crate) submit_btn: gtk::Button,
    pub(crate) cancel_btn: gtk::Button,
    pub(crate) rerun_btn: gtk::Button,
    pub(crate) rerun_note: gtk::Label,
    pub(crate) status_label: gtk::Label,
    pub(crate) output_box: gtk::Box,
    pub(crate) empty_label: gtk::Label,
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

pub(crate) fn build(ctx: &Ctx) -> (gtk::Widget, PageWidgets) {
    let root = widgets::vbox(12);
    root.set_margin_top(24);
    root.set_margin_bottom(24);
    root.set_margin_start(24);
    root.set_margin_end(24);

    let title = widgets::heading(&ctx.tr("publish.title"));
    ctx.bind_text(&title, "publish.title");
    root.append(&title);
    let intro = widgets::dim("");
    ctx.bind_text_or(
        &intro,
        "publish.intro",
        "从代码包与提审材料生成预演或提交请求；提交前请确认渠道可用性、材料规则与凭据档案。",
        "Prepare a preview or submission from the package and store metadata; check channel availability, material rules and credential profile first.",
    );
    root.append(&intro);
    let empty_label = widgets::wrap("");
    empty_label.set_visible(false);
    root.append(&empty_label);

    let target_dd = gtk::DropDown::from_strings(&["—"]);
    target_dd.set_hexpand(true);
    root.append(&field(ctx, "publish.target", "目标", "Target", &target_dd));

    let channel_dd = gtk::DropDown::from_strings(&["—"]);
    channel_dd.set_hexpand(true);
    root.append(&field(
        ctx,
        "publish.channel",
        "渠道",
        "Channel",
        &channel_dd,
    ));
    let channel_notice = widgets::wrap("");
    channel_notice.set_visible(false);
    root.append(&channel_notice);

    let appid_entry = gtk::Entry::new();
    root.append(&field(
        ctx,
        "publish.appid",
        "应用 ID",
        "App ID",
        &appid_entry,
    ));
    let version_entry = gtk::Entry::new();
    root.append(&field(
        ctx,
        "publish.version",
        "版本",
        "Version",
        &version_entry,
    ));
    let description_entry = gtk::Entry::new();
    root.append(&field(
        ctx,
        "publish.description",
        "版本描述",
        "Description",
        &description_entry,
    ));

    let package_entry = gtk::Entry::new();
    package_entry.set_hexpand(true);
    let package_btn =
        gtk::Button::with_label(&ctx.t_or("publish.auto_locate", "自动定位", "Auto-locate"));
    let choose_file_btn =
        gtk::Button::with_label(&ctx.t_or("publish.choose_file", "选择文件…", "Choose file…"));
    let choose_dir_btn =
        gtk::Button::with_label(&ctx.t_or("publish.choose_folder", "选择目录…", "Choose folder…"));
    let package_row = widgets::hbox(6);
    package_row.append(&package_entry);
    package_row.append(&package_btn);
    package_row.append(&choose_file_btn);
    package_row.append(&choose_dir_btn);
    root.append(&field(
        ctx,
        "publish.package",
        "代码包",
        "Package",
        &package_row,
    ));
    let package_info = widgets::dim("");
    root.append(&package_info);
    let package_warning = widgets::wrap("");
    package_warning.add_css_class("warning");
    package_warning.set_visible(false);
    root.append(&package_warning);

    let api_base_entry = gtk::Entry::new();
    api_base_entry.set_placeholder_text(Some("https://…"));
    root.append(&field(
        ctx,
        "publish.api_base",
        "API 端点（--api-base）",
        "API endpoint (--api-base)",
        &api_base_entry,
    ));
    let api_base_hint = widgets::dim("");
    root.append(&api_base_hint);

    let cred_section = widgets::section("");
    ctx.bind_text_or(&cred_section, "publish.credential", "凭据", "Credential");
    root.append(&cred_section);
    let credential_label = widgets::wrap("");
    root.append(&credential_label);
    let credential_note = widgets::dim("");
    ctx.bind_text_or(
        &credential_note,
        "publish.credential_note",
        "凭据载荷只在运行前从系统钥匙串读取，并经 sidecar extra_env 注入；不进入命令行参数、界面或日志。缺失或无法解码时会引导到「签名与凭据」页，且不会运行 CLI。",
        "Payloads are read from the system keychain right before running and injected via sidecar extra_env only; never in argv, UI, or logs. Missing or undecodable payloads route you to Signing & Credentials without running the CLI.",
    );
    root.append(&credential_note);
    let signing_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &signing_btn,
        "publish.open_signing",
        "前往签名与凭据",
        "Open Signing & Credentials",
    );
    signing_btn.add_css_class("flat");
    signing_btn.set_halign(gtk::Align::Start);
    root.append(&signing_btn);

    let mat_section = widgets::section("");
    ctx.bind_text_or(
        &mat_section,
        "publish.materials",
        "提审材料",
        "Submission materials",
    );
    root.append(&mat_section);
    let materials_dd = gtk::DropDown::from_strings(&["—"]);
    root.append(&materials_dd);

    let metadata_box = widgets::vbox(4);
    let locale_row = widgets::hbox(8);
    let locale_label = widgets::dim("");
    ctx.bind_text_or(&locale_label, "publish.metadata_locale", "locale", "Locale");
    let locale_dd = gtk::DropDown::from_strings(&["default"]);
    locale_dd.set_hexpand(true);
    let edit_metadata_btn =
        gtk::Button::with_label(&ctx.t_or("publish.edit_metadata", "编辑材料", "Edit materials"));
    locale_row.append(&locale_label);
    locale_row.append(&locale_dd);
    locale_row.append(&edit_metadata_btn);
    metadata_box.append(&locale_row);
    let metadata_hint = widgets::dim("");
    metadata_box.append(&metadata_hint);
    let fallback_label = widgets::wrap("");
    fallback_label.add_css_class("warning");
    fallback_label.set_visible(false);
    metadata_box.append(&fallback_label);
    root.append(&metadata_box);

    let materials_box = widgets::vbox(4);
    let materials_row = widgets::hbox(6);
    let materials_entry = gtk::Entry::new();
    materials_entry.set_hexpand(true);
    let materials_choose_btn = gtk::Button::with_label(&ctx.t_or(
        "publish.choose_materials",
        "选择 JSON…",
        "Choose JSON…",
    ));
    materials_row.append(&materials_entry);
    materials_row.append(&materials_choose_btn);
    materials_box.append(&materials_row);
    let materials_hint = widgets::dim("");
    ctx.bind_text_or(
        &materials_hint,
        "publish.materials_hint",
        "旧单文件 JSON 提审材料（与商店材料目录互斥）。",
        "Legacy single-file JSON materials (mutually exclusive with the store metadata directory).",
    );
    materials_box.append(&materials_hint);
    root.append(&materials_box);

    let actions = widgets::hbox(8);
    let check_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &check_btn,
        "publish.check_metadata",
        "只校验材料",
        "Check materials only",
    );
    let dry_run_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &dry_run_btn,
        "publish.dry_run",
        "预演（dry-run）",
        "Preview (dry-run)",
    );
    let submit_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &submit_btn,
        "publish.submit_button",
        "提交提审",
        "Submit for review",
    );
    submit_btn.add_css_class("suggested");
    let cancel_btn = gtk::Button::with_label("");
    ctx.bind_text(&cancel_btn, "common.cancel");
    cancel_btn.add_css_class("destructive");
    cancel_btn.set_sensitive(false);
    actions.append(&check_btn);
    actions.append(&dry_run_btn);
    actions.append(&submit_btn);
    actions.append(&cancel_btn);
    root.append(&actions);

    let rerun_row = widgets::hbox(8);
    let rerun_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &rerun_btn,
        "publish.rerun",
        "重跑（续轮询）",
        "Re-run (resume polling)",
    );
    rerun_btn.set_visible(false);
    let rerun_note = widgets::dim("");
    ctx.bind_text_or(
        &rerun_note,
        "publish.rerun_note",
        "重跑复用上次参数，按回执键续走轮询，不会重复提交。",
        "Re-run reuses the last arguments and resumes polling by receipt key without re-submitting.",
    );
    rerun_note.set_visible(false);
    rerun_row.append(&rerun_btn);
    rerun_row.append(&rerun_note);
    root.append(&rerun_row);

    let status_label = widgets::title("");
    root.append(&status_label);
    let output_box = widgets::vbox(6);
    root.append(&output_box);

    root.append(&history::build(ctx));

    let page = PageWidgets {
        target_dd,
        channel_dd,
        appid_entry,
        version_entry,
        description_entry,
        package_entry,
        package_btn,
        choose_file_btn,
        choose_dir_btn,
        package_info,
        package_warning,
        api_base_entry,
        api_base_hint,
        credential_label,
        signing_btn,
        channel_notice,
        materials_dd,
        metadata_box,
        locale_dd,
        edit_metadata_btn,
        metadata_hint,
        fallback_label,
        materials_box,
        materials_entry,
        materials_choose_btn,
        check_btn,
        dry_run_btn,
        submit_btn,
        cancel_btn,
        rerun_btn,
        rerun_note,
        status_label,
        output_box,
        empty_label,
    };
    (widgets::scrolled(&root, true).upcast(), page)
}
