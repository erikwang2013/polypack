//! OTA 更新页静态布局：清单生成表单、`update check` 表单、版本副本列表与回滚。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::release::{DEFAULT_CHANNEL, DEFAULT_UPDATES_DIR, OTA_ARCH, OTA_OS};
use crate::ui::{Ctx, widgets};

pub(crate) struct OtaPage {
    pub(crate) channel_entry: gtk::Entry,
    pub(crate) version_entry: gtk::Entry,
    pub(crate) platform_dd: gtk::DropDown,
    pub(crate) arch_dd: gtk::DropDown,
    pub(crate) base_url_entry: gtk::Entry,
    pub(crate) notes_entry: gtk::Entry,
    pub(crate) package_entry: gtk::Entry,
    pub(crate) package_btn: gtk::Button,
    pub(crate) artifact_entry: gtk::Entry,
    pub(crate) artifact_sig_entry: gtk::Entry,
    pub(crate) artifact_sig_btn: gtk::Button,
    pub(crate) pub_date_entry: gtk::Entry,
    pub(crate) output_entry: gtk::Entry,
    pub(crate) cred_entry: gtk::Entry,
    pub(crate) generate_btn: gtk::Button,
    pub(crate) manifest_status: gtk::Label,
    pub(crate) manifest_output: gtk::Box,
    pub(crate) check_manifest_entry: gtk::Entry,
    pub(crate) check_manifest_btn: gtk::Button,
    pub(crate) check_sig_entry: gtk::Entry,
    pub(crate) check_sig_btn: gtk::Button,
    pub(crate) trust_root_entry: gtk::Entry,
    pub(crate) check_btn: gtk::Button,
    pub(crate) check_status: gtk::Label,
    pub(crate) check_output: gtk::Box,
    pub(crate) updates_entry: gtk::Entry,
    pub(crate) channel_browse_entry: gtk::Entry,
    pub(crate) reload_btn: gtk::Button,
    pub(crate) versions_errors: gtk::Label,
    pub(crate) versions_empty: gtk::Label,
    pub(crate) versions_list: gtk::ListBox,
    pub(crate) selection_hint: gtk::Label,
    pub(crate) rollback_btn: gtk::Button,
    pub(crate) versions_output: gtk::Box,
}

fn field(
    ctx: &Ctx,
    key: &'static str,
    zh: &'static str,
    en: &'static str,
    child: &impl IsA<gtk::Widget>,
) -> gtk::Box {
    let box_ = widgets::vbox(4);
    box_.set_hexpand(true);
    let label = widgets::label("");
    ctx.bind_text_or(&label, key, zh, en);
    box_.append(&label);
    box_.append(child);
    box_
}

fn pair(left: gtk::Box, right: gtk::Box) -> gtk::Box {
    let row = widgets::hbox(8);
    row.append(&left);
    row.append(&right);
    row
}

fn section(ctx: &Ctx, key: &'static str, zh: &'static str, en: &'static str) -> gtk::Label {
    let label = widgets::section("");
    ctx.bind_text_or(&label, key, zh, en);
    label
}

pub(crate) fn build(ctx: &Ctx) -> (gtk::Widget, OtaPage) {
    let root = widgets::vbox(10);

    let note = widgets::wrap("");
    note.add_css_class("dim-label");
    ctx.bind_text_or(
        &note,
        "release.ota_note",
        "OTA 更新清单面向你的用户，与应用自身更新不同。",
        "OTA manifests are for your users; this is separate from desktop app updates.",
    );
    root.append(&note);

    // ---- OTA 清单生成
    root.append(&section(
        ctx,
        "release.ota_manifest",
        "OTA 更新清单",
        "OTA update manifest",
    ));
    let manifest_hint = widgets::dim("");
    ctx.bind_text_or(
        &manifest_hint,
        "release.ota_manifest_hint",
        "调用 polypack update manifest 生成 latest.json、<version>.json 及各自 .sig（需签名凭据引用）。",
        "Runs polypack update manifest to write latest.json, <version>.json and their .sig files (needs a signing credential reference).",
    );
    root.append(&manifest_hint);

    let channel_entry = gtk::Entry::new();
    channel_entry.set_text(DEFAULT_CHANNEL);
    let version_entry = gtk::Entry::new();
    version_entry.set_placeholder_text(Some("1.2.3"));
    root.append(&pair(
        field(ctx, "publish.channel", "渠道", "Channel", &channel_entry),
        field(ctx, "publish.version", "版本", "Version", &version_entry),
    ));

    let platform_dd = gtk::DropDown::from_strings(&OTA_OS);
    let arch_dd = gtk::DropDown::from_strings(&OTA_ARCH);
    root.append(&pair(
        field(
            ctx,
            "release.ota_platform",
            "平台（--platform）",
            "Platform (--platform)",
            &platform_dd,
        ),
        field(
            ctx,
            "release.ota_arch",
            "架构（--arch）",
            "Arch (--arch)",
            &arch_dd,
        ),
    ));

    let base_url_entry = gtk::Entry::new();
    base_url_entry.set_placeholder_text(Some("https://downloads.example.test/updates/"));
    root.append(&field(
        ctx,
        "release.ota_base_url",
        "下载根地址（--base-url）",
        "Base URL (--base-url)",
        &base_url_entry,
    ));

    let notes_entry = gtk::Entry::new();
    notes_entry.set_placeholder_text(Some("Bug fixes and improvements"));
    root.append(&field(
        ctx,
        "release.ota_notes",
        "更新说明（--notes，可选）",
        "Release notes (--notes, optional)",
        &notes_entry,
    ));

    let package_row = widgets::hbox(6);
    let package_entry = gtk::Entry::new();
    package_entry.set_hexpand(true);
    package_entry.set_placeholder_text(Some("dist/ota"));
    let package_btn = gtk::Button::with_label("");
    ctx.bind_text(&package_btn, "common.choose_folder");
    package_row.append(&package_entry);
    package_row.append(&package_btn);
    root.append(&field(
        ctx,
        "release.ota_package_dir",
        "包目录（--package-dir）",
        "Package directory (--package-dir)",
        &package_row,
    ));

    let artifact_row = widgets::hbox(6);
    let artifact_entry = gtk::Entry::new();
    artifact_entry.set_hexpand(true);
    artifact_entry.set_placeholder_text(Some("app-1.2.3.tar.gz"));
    artifact_row.append(&artifact_entry);
    let sig_row = widgets::hbox(6);
    let artifact_sig_entry = gtk::Entry::new();
    artifact_sig_entry.set_hexpand(true);
    artifact_sig_entry.set_placeholder_text(Some("app-1.2.3.tar.gz.sig"));
    let artifact_sig_btn =
        gtk::Button::with_label(&ctx.t_or("release.choose_file", "选择…", "Choose…"));
    sig_row.append(&artifact_sig_entry);
    sig_row.append(&artifact_sig_btn);
    root.append(&pair(
        field(
            ctx,
            "release.ota_artifact",
            "产物文件名（--artifact）",
            "Artifact filename (--artifact)",
            &artifact_row,
        ),
        field(
            ctx,
            "release.ota_artifact_sig",
            "产物签名路径（--artifact-signature）",
            "Artifact signature path (--artifact-signature)",
            &sig_row,
        ),
    ));

    let pub_date_entry = gtk::Entry::new();
    pub_date_entry.set_placeholder_text(Some("2026-01-01T00:00:00Z"));
    let output_entry = gtk::Entry::new();
    output_entry.set_placeholder_text(Some("<package-dir>/<channel>/latest.json"));
    root.append(&pair(
        field(
            ctx,
            "release.ota_pub_date",
            "发布时间（--pub-date，可选）",
            "Publish date (--pub-date, optional)",
            &pub_date_entry,
        ),
        field(
            ctx,
            "release.ota_output",
            "输出路径（--output，可选）",
            "Output path (--output, optional)",
            &output_entry,
        ),
    ));

    let cred_entry = gtk::Entry::new();
    cred_entry.set_placeholder_text(Some("env:VAR / keyring[:name] / vault[:name]"));
    root.append(&field(
        ctx,
        "release.ota_credential",
        "签名凭据引用（--credential）",
        "Signing credential reference (--credential)",
        &cred_entry,
    ));

    let generate_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &generate_btn,
        "release.ota_generate",
        "生成 OTA 清单",
        "Generate OTA manifest",
    );
    generate_btn.add_css_class("suggested");
    generate_btn.set_halign(gtk::Align::Start);
    root.append(&generate_btn);
    let manifest_status = widgets::title("");
    root.append(&manifest_status);
    let manifest_output = widgets::vbox(6);
    root.append(&manifest_output);

    // ---- update check
    root.append(&section(
        ctx,
        "release.ota_check",
        "校验 OTA 清单",
        "Validate OTA manifest",
    ));
    let check_hint = widgets::dim("");
    ctx.bind_text_or(
        &check_hint,
        "release.ota_check_hint",
        "调用 polypack update check 读取清单；提供签名与信任根时验签，结果中的 signature_verified 如实反映是否已验签。",
        "Runs polypack update check to read a manifest; when signature and trust root are given it verifies the signature, and signature_verified honestly reports whether verification ran.",
    );
    root.append(&check_hint);

    let manifest_row = widgets::hbox(6);
    let check_manifest_entry = gtk::Entry::new();
    check_manifest_entry.set_hexpand(true);
    check_manifest_entry.set_placeholder_text(Some(".polypack/updates/stable/latest.json"));
    let check_manifest_btn =
        gtk::Button::with_label(&ctx.t_or("release.choose_file", "选择…", "Choose…"));
    manifest_row.append(&check_manifest_entry);
    manifest_row.append(&check_manifest_btn);
    root.append(&field(
        ctx,
        "release.ota_manifest_path",
        "清单路径（--manifest）",
        "Manifest path (--manifest)",
        &manifest_row,
    ));

    let check_sig_row = widgets::hbox(6);
    let check_sig_entry = gtk::Entry::new();
    check_sig_entry.set_hexpand(true);
    check_sig_entry.set_placeholder_text(Some("<manifest>.sig"));
    let check_sig_btn =
        gtk::Button::with_label(&ctx.t_or("release.choose_file", "选择…", "Choose…"));
    check_sig_row.append(&check_sig_entry);
    check_sig_row.append(&check_sig_btn);
    root.append(&field(
        ctx,
        "release.ota_signature_path",
        "签名路径（--signature，可选）",
        "Signature path (--signature, optional)",
        &check_sig_row,
    ));

    let trust_root_entry = gtk::Entry::new();
    trust_root_entry.set_placeholder_text(Some("env:VAR / keyring[:name] / vault[:name]"));
    root.append(&field(
        ctx,
        "release.ota_trust_root",
        "信任根引用（--trust-root，可选；给签名时必填）",
        "Trust root reference (--trust-root, optional; required with signature)",
        &trust_root_entry,
    ));

    let check_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &check_btn,
        "release.ota_check_button",
        "校验 OTA 清单",
        "Validate OTA manifest",
    );
    check_btn.set_halign(gtk::Align::Start);
    root.append(&check_btn);
    let check_status = widgets::title("");
    root.append(&check_status);
    let check_output = widgets::vbox(6);
    root.append(&check_output);

    // ---- 版本副本与回滚
    root.append(&section(
        ctx,
        "release.ota_versions",
        "版本副本与回滚",
        "Version copies & rollback",
    ));
    let versions_hint = widgets::dim("");
    ctx.bind_text_or(
        &versions_hint,
        "release.ota_versions_hint",
        "浏览 <更新目录>/<渠道>/ 下的 <version>.json 与 .sig；回滚会把所选版本的清单与签名原样复制为 latest.json 与 latest.json.sig。",
        "Browse <version>.json and .sig under <updates dir>/<channel>/; rollback copies the selected manifest and signature bytes as latest.json and latest.json.sig.",
    );
    root.append(&versions_hint);

    let updates_entry = gtk::Entry::new();
    updates_entry.set_text(DEFAULT_UPDATES_DIR);
    updates_entry.set_placeholder_text(Some(DEFAULT_UPDATES_DIR));
    let channel_browse_entry = gtk::Entry::new();
    channel_browse_entry.set_text(DEFAULT_CHANNEL);
    let reload_btn = gtk::Button::with_label("");
    ctx.bind_text(&reload_btn, "common.refresh");
    reload_btn.set_valign(gtk::Align::End);
    let browse_row = widgets::hbox(8);
    browse_row.append(&field(
        ctx,
        "release.ota_updates_dir",
        "更新目录（包含 <channel>/ 的父目录）",
        "Updates directory (parent of <channel>/)",
        &updates_entry,
    ));
    browse_row.append(&field(
        ctx,
        "publish.channel",
        "渠道",
        "Channel",
        &channel_browse_entry,
    ));
    browse_row.append(&reload_btn);
    root.append(&browse_row);

    let versions_errors = widgets::error_label("");
    versions_errors.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    versions_errors.set_visible(false);
    root.append(&versions_errors);
    let versions_empty = widgets::dim("");
    versions_empty.set_visible(false);
    root.append(&versions_empty);
    let versions_list = gtk::ListBox::new();
    versions_list.set_selection_mode(gtk::SelectionMode::Single);
    versions_list.add_css_class("boxed-list");
    root.append(&versions_list);
    let selection_hint = widgets::dim("");
    root.append(&selection_hint);
    let rollback_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &rollback_btn,
        "release.ota_rollback",
        "回滚为 latest.json",
        "Roll back to latest.json",
    );
    rollback_btn.set_halign(gtk::Align::Start);
    root.append(&rollback_btn);
    let versions_output = widgets::vbox(6);
    root.append(&versions_output);

    let page = OtaPage {
        channel_entry,
        version_entry,
        platform_dd,
        arch_dd,
        base_url_entry,
        notes_entry,
        package_entry,
        package_btn,
        artifact_entry,
        artifact_sig_entry,
        artifact_sig_btn,
        pub_date_entry,
        output_entry,
        cred_entry,
        generate_btn,
        manifest_status,
        manifest_output,
        check_manifest_entry,
        check_manifest_btn,
        check_sig_entry,
        check_sig_btn,
        trust_root_entry,
        check_btn,
        check_status,
        check_output,
        updates_entry,
        channel_browse_entry,
        reload_btn,
        versions_errors,
        versions_empty,
        versions_list,
        selection_hint,
        rollback_btn,
        versions_output,
    };
    (widgets::scrolled(&root, true).upcast(), page)
}
