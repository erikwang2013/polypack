//! 仓库发布页静态布局：目标勾选、仓库目录、凭据引用与按目标覆盖、动作按钮与输出/历史挂载。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::release::DEFAULT_REPO_DIR;
use crate::ui::{Ctx, widgets};

use super::history;

pub(crate) struct ReleasePage {
    pub(crate) repo_entry: gtk::Entry,
    pub(crate) repo_btn: gtk::Button,
    pub(crate) targets_box: gtk::Box,
    pub(crate) targets_empty: gtk::Label,
    pub(crate) cred_entry: gtk::Entry,
    pub(crate) cred_hint: gtk::Label,
    pub(crate) overrides_box: gtk::Box,
    pub(crate) add_override_btn: gtk::Button,
    pub(crate) changed_check: gtk::CheckButton,
    pub(crate) since_entry: gtk::Entry,
    pub(crate) since_hint: gtk::Label,
    pub(crate) dry_run_btn: gtk::Button,
    pub(crate) release_btn: gtk::Button,
    pub(crate) cancel_btn: gtk::Button,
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

pub(crate) fn build(ctx: &Ctx) -> (gtk::Widget, ReleasePage) {
    let root = widgets::vbox(10);

    let targets_section = widgets::section("");
    ctx.bind_text_or(
        &targets_section,
        "release.targets",
        "发布目标",
        "Release targets",
    );
    root.append(&targets_section);
    let targets_hint = widgets::dim("");
    ctx.bind_text_or(
        &targets_hint,
        "release.targets_hint",
        "仅列出可走仓库发布的声明目标，以及目录内 deb / rpm / pkg / pkgsrc 目标。",
        "Lists declared targets that can publish to a repository, plus catalog deb / rpm / pkg / pkgsrc targets.",
    );
    root.append(&targets_hint);
    let targets_box = widgets::vbox(4);
    root.append(&targets_box);
    let targets_empty = widgets::dim("");
    targets_empty.set_visible(false);
    root.append(&targets_empty);

    let repo_row = widgets::hbox(6);
    let repo_entry = gtk::Entry::new();
    repo_entry.set_text(DEFAULT_REPO_DIR);
    repo_entry.set_placeholder_text(Some(DEFAULT_REPO_DIR));
    repo_entry.set_hexpand(true);
    let repo_btn = gtk::Button::with_label(&ctx.tr("common.choose_folder"));
    repo_row.append(&repo_entry);
    repo_row.append(&repo_btn);
    root.append(&field(
        ctx,
        "release.repo_dir",
        "仓库目录（--repo）",
        "Repository directory (--repo)",
        &repo_row,
    ));

    let changed_check = gtk::CheckButton::with_label("");
    ctx.bind_text_or(
        &changed_check,
        "release.changed_only",
        "只发布变更目标（--changed）",
        "Publish changed targets only (--changed)",
    );
    changed_check.set_tooltip_text(Some(&ctx.t_or(
        "release.changed_tip",
        "按回执 manifest_digest / cache_key 判定，未变更目标跳过并记为 release-skipped。",
        "Uses receipt manifest_digest / cache_key; unchanged targets are skipped as release-skipped.",
    )));
    root.append(&changed_check);

    let since_label = widgets::label("");
    ctx.bind_text_or(
        &since_label,
        "release.since_label",
        "变更基线（--since，已禁用）",
        "Change base (--since, disabled)",
    );
    root.append(&since_label);
    let since_entry = gtk::Entry::new();
    since_entry.set_sensitive(false);
    since_entry.set_placeholder_text(Some("E_PLAN_0002"));
    since_entry.set_tooltip_text(Some(&ctx.t_or(
        "release.since_unavailable",
        "当前模式不可用（E_PLAN_0002）：发布不构建，回执没有按目标的源码/包路径映射；请改用 --changed 或手动勾选 --target。",
        "Unavailable in this mode (E_PLAN_0002): publishing does not build and receipts have no per-target source/package path mapping. Use --changed or select --target manually.",
    )));
    root.append(&since_entry);
    let since_hint = widgets::dim("");
    since_hint.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    root.append(&since_hint);

    let cred_section = widgets::section("");
    ctx.bind_text_or(
        &cred_section,
        "release.credential",
        "凭据引用",
        "Credential references",
    );
    root.append(&cred_section);
    let cred_hint = widgets::dim("");
    ctx.bind_text_or(
        &cred_hint,
        "release.credential_hint",
        "写 env:变量名 / keyring[:条目] / vault[:条目]；值只经 sidecar extra_env 注入，不进命令行。",
        "Use env:VAR / keyring[:entry] / vault[:entry]; values are injected via sidecar extra_env only, never argv.",
    );
    root.append(&cred_hint);
    let cred_entry = gtk::Entry::new();
    cred_entry.set_placeholder_text(Some("env:VAR / keyring[:name] / vault[:name]"));
    root.append(&field(
        ctx,
        "release.credential_global",
        "全局凭据引用（--credential REF）",
        "Global credential reference (--credential REF)",
        &cred_entry,
    ));

    let override_label = widgets::label("");
    ctx.bind_text_or(
        &override_label,
        "release.credential_overrides",
        "按目标覆盖（TARGET=REF）",
        "Per-target overrides (TARGET=REF)",
    );
    root.append(&override_label);
    let overrides_box = widgets::vbox(4);
    root.append(&overrides_box);
    let add_override_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &add_override_btn,
        "release.add_override",
        "添加按目标覆盖",
        "Add per-target override",
    );
    add_override_btn.set_halign(gtk::Align::Start);
    root.append(&add_override_btn);

    let actions = widgets::hbox(8);
    let dry_run_btn = gtk::Button::with_label("");
    ctx.bind_text_or(&dry_run_btn, "release.dry_run", "预演", "Preview");
    dry_run_btn.add_css_class("suggested");
    let release_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &release_btn,
        "release.publish_button",
        "发布到仓库",
        "Publish to repository",
    );
    let cancel_btn = gtk::Button::with_label("");
    ctx.bind_text(&cancel_btn, "common.cancel");
    cancel_btn.add_css_class("destructive");
    cancel_btn.set_sensitive(false);
    actions.append(&dry_run_btn);
    actions.append(&release_btn);
    actions.append(&cancel_btn);
    root.append(&actions);

    let dry_note = widgets::dim("");
    ctx.bind_text_or(
        &dry_note,
        "release.dry_run_note",
        "预演只读取构建产物并给出回执预览，不写入仓库；正式发布前会二次确认。",
        "Preview reads built artifacts and shows receipt previews without writing to the repo; publishing asks for confirmation.",
    );
    root.append(&dry_note);

    let status_label = widgets::title("");
    root.append(&status_label);
    let output_box = widgets::vbox(6);
    root.append(&output_box);
    root.append(&history::build(ctx));

    let page = ReleasePage {
        repo_entry,
        repo_btn,
        targets_box,
        targets_empty,
        cred_entry,
        cred_hint,
        overrides_box,
        add_override_btn,
        changed_check,
        since_entry,
        since_hint,
        dry_run_btn,
        release_btn,
        cancel_btn,
        status_label,
        output_box,
    };
    (widgets::scrolled(&root, true).upcast(), page)
}
