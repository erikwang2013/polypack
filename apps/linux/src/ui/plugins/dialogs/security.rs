//! 安全字段（signature / trust_root）编辑对话框，强调 E_PLUGIN_0008 成对规则。

use std::path::Path;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::plugins::{
    PluginConfigEntry, TrustRootRef, default_trust_profile, format_credential_ref,
    normalize_security, parse_credential_ref, security_confirmation, security_summary,
    update_security,
};
use crate::ui::{Ctx, widgets};

use super::super::config_save::request_edit;
use super::super::{PluginsShared, base_dir};
use super::{dialog_content, lang_of, present_dialog};

pub(super) fn normalize_signature_text(raw: &str, root: &Path) -> Result<Option<String>, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Ok(None);
    }
    let path = Path::new(value);
    if path.is_absolute() {
        let rel = path.strip_prefix(root).map_err(|_| {
            format!(
                "签名文件必须位于工程根内：{}（请放到工程目录下并使用相对路径）",
                path.display()
            )
        })?;
        return Ok(Some(rel.to_string_lossy().replace('\\', "/")));
    }
    Ok(Some(value.to_string()))
}

pub(super) fn pick_relative_file(ctx: &Ctx, root: &Path, entry: &gtk::Entry) {
    let chooser = gtk::FileDialog::new();
    let title = ctx.t_or(
        "plugins.choose_signature",
        "选择签名文件",
        "Choose signature file",
    );
    chooser.set_title(&title);
    chooser.set_modal(true);
    let entry = entry.clone();
    let root = root.to_path_buf();
    chooser.open(
        Some(&ctx.window),
        None::<&adw::gio::Cancellable>,
        move |result| {
            if let Ok(file) = result
                && let Some(path) = file.path()
            {
                let shown = match path.strip_prefix(&root) {
                    Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
                    Err(_) => path.to_string_lossy().to_string(),
                };
                entry.set_text(&shown);
            }
        },
    );
}

pub(crate) fn open_security(shared: &Rc<PluginsShared>, entry: &PluginConfigEntry) {
    let ctx = shared.ctx.clone();
    let lang = lang_of(&ctx);
    let id = entry.id.clone();
    let current_sig = entry.signature.clone();
    let current_root = entry.trust_root.clone();
    let current = normalize_security(current_sig.as_deref(), current_root.as_ref())
        .unwrap_or((current_sig.clone(), current_root.clone()));
    let before_sig_show = current.0.clone().unwrap_or_default();
    let before_root_show = current
        .1
        .as_ref()
        .map(format_credential_ref)
        .unwrap_or_default();
    let default_name = entry
        .trust_root
        .as_ref()
        .map(|root| root.name.clone())
        .unwrap_or_else(|| default_trust_profile().to_string());
    let root_dir = base_dir(shared);

    let heading = format!(
        "{}: {id}",
        ctx.t_or("plugins.edit_security", "安全字段", "Security fields")
    );
    let content = dialog_content();
    content.append(&widgets::wrap(&security_summary(entry, &lang)));
    if let Some(sri) = &entry.sri {
        content.append(&widgets::dim(&format!("sri: {sri}")));
    }
    content.append(&widgets::dim(&ctx.t_or(
        "plugins.pair_rule",
        "signature 与 trust_root 必须成对配置，否则校验报 E_PLUGIN_0008。trust_root 只引用公钥（keyring / vault / env），不保存私钥。",
        "signature and trust_root must be set as a pair, otherwise validation reports E_PLUGIN_0008. trust_root references a public key only (keyring / vault / env), never a private key.",
    )));
    content.append(&widgets::section(&ctx.t_or(
        "plugins.signature_field",
        "签名文件（signature，相对工程根）",
        "Signature file (signature, relative to project root)",
    )));
    let sig_row = widgets::hbox(6);
    let sig_entry = gtk::Entry::new();
    sig_entry.set_hexpand(true);
    sig_entry.set_placeholder_text(Some("plugins/foo.sig"));
    sig_entry.set_text(&before_sig_show);
    let pick_btn =
        gtk::Button::with_label(&ctx.t_or("plugins.choose_file", "选择文件…", "Choose file…"));
    sig_row.append(&sig_entry);
    sig_row.append(&pick_btn);
    content.append(&sig_row);
    content.append(&widgets::dim(&ctx.t_or(
        "plugins.signature_hint",
        "留空表示不配置分离签名（此时 trust_root 也必须留空）。",
        "Leave empty for no detached signature (then trust_root must also be empty).",
    )));
    {
        let ctx_pick = ctx.clone();
        let sig_entry = sig_entry.clone();
        let root_dir = root_dir.clone();
        pick_btn.connect_clicked(move |_| pick_relative_file(&ctx_pick, &root_dir, &sig_entry));
    }
    content.append(&widgets::section(&ctx.t_or(
        "plugins.trust_root_field",
        "信任根引用（trust_root）",
        "Trust root reference (trust_root)",
    )));
    let tr_entry = gtk::Entry::new();
    tr_entry.set_placeholder_text(Some(
        "env:PLUGIN_TRUST_ROOT / keyring[:名称] / vault[:名称]",
    ));
    tr_entry.set_text(&before_root_show);
    content.append(&tr_entry);
    content.append(&widgets::dim(&ctx.t_or(
        "plugins.trust_root_hint",
        "env:变量名 / keyring[:档案名] / vault[:档案名]；省略档案名时使用 plugin-trust-root（已有配置沿用原档案名）。只写公开档案引用，不写密钥。",
        "env:VAR / keyring[:profile] / vault[:profile]; the profile defaults to plugin-trust-root (existing config keeps its profile name). Public references only, never key material.",
    )));
    let error = widgets::error_label("");
    error.set_visible(false);
    content.append(&error);

    let buttons = widgets::hbox(8);
    buttons.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label(&ctx.tr("common.cancel"));
    let save = gtk::Button::with_label(&ctx.tr("common.save"));
    save.add_css_class("suggested-action");
    buttons.append(&cancel);
    buttons.append(&save);
    content.append(&buttons);

    let dialog = present_dialog(&ctx, &heading, &content);
    {
        let weak = dialog.downgrade();
        cancel.connect_clicked(move |_| {
            if let Some(dialog) = weak.upgrade() {
                dialog.close();
            }
        });
    }
    {
        let weak = dialog.downgrade();
        let shared = shared.clone();
        let root_dir = root_dir.clone();
        let default_name = default_name.clone();
        save.connect_clicked(move |_| {
            let fail = |error: &gtk::Label, message: &str| {
                error.set_text(&crate::applog::scrub_text(message, None));
                error.set_visible(true);
            };
            let sig_rel = match normalize_signature_text(&sig_entry.text(), &root_dir) {
                Ok(value) => value,
                Err(err) => {
                    fail(&error, &err);
                    return;
                }
            };
            let tr_text = tr_entry.text().to_string();
            let tr_parsed: Option<TrustRootRef> = if tr_text.trim().is_empty() {
                None
            } else {
                match parse_credential_ref(&tr_text, &default_name) {
                    Ok(root) => Some(root),
                    Err(err) => {
                        fail(&error, &err);
                        return;
                    }
                }
            };
            let (sig, tr) = match normalize_security(sig_rel.as_deref(), tr_parsed.as_ref()) {
                Ok(pair) => pair,
                Err(err) => {
                    fail(&error, &err);
                    return;
                }
            };
            if sig == current.0 && tr == current.1 {
                fail(
                    &error,
                    &shared.ctx.t_or(
                        "plugins.security_no_change",
                        "安全字段没有变化。",
                        "No security field changes.",
                    ),
                );
                return;
            }
            let lang = lang_of(&shared.ctx);
            let after_sig = sig.clone().unwrap_or_default();
            let after_root = tr.as_ref().map(format_credential_ref).unwrap_or_default();
            let summary = security_confirmation(
                &lang,
                &before_sig_show,
                &after_sig,
                &before_root_show,
                &after_root,
            );
            if let Some(dialog) = weak.upgrade() {
                dialog.close();
            }
            let heading = shared.ctx.t_or(
                "plugins.confirm_security",
                "确认保存安全字段变更？",
                "Save security field changes?",
            );
            let id = id.clone();
            request_edit(
                &shared,
                &heading,
                summary,
                false,
                move |doc| update_security(doc, &id, sig.as_deref(), tr.as_ref()),
                None,
            );
        });
    }
}
