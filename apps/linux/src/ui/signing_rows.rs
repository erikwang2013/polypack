//! 签名页的档案行卡片与测试读取 / 更新 / 删除操作。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::credentials::keyring::{KeyringBackend, KeyringError, SystemKeyring};
use crate::credentials::payload::payload_kind;
use crate::credentials::vault::vault_path;
use crate::credentials::{ProfileRow, ProfileStatus, RefSource, keyring_error_text, test_read};
use crate::ui::{Ctx, spawn_job, widgets};

use super::signing_wizard::{self, SavedCallback, WizardMode};

#[derive(Clone)]
pub(crate) struct RowMessage {
    pub(crate) text: String,
    pub(crate) ok: bool,
}

#[derive(Clone)]
pub(crate) struct RowActions {
    pub(crate) ctx: Ctx,
    pub(crate) invalidate: Rc<dyn Fn()>,
    pub(crate) messages: Rc<RefCell<BTreeMap<String, RowMessage>>>,
}

impl RowActions {
    fn set_message(&self, profile: &str, text: &str, ok: bool) {
        let text = crate::ui::diagnostics::scrub(&self.ctx, text);
        self.messages
            .borrow_mut()
            .insert(profile.to_string(), RowMessage { text, ok });
        self.ctx.refresh();
    }

    pub(crate) fn saved_callback(&self) -> SavedCallback {
        let actions = self.clone();
        Rc::new(move |profile, result| {
            let lang = actions.ctx.state.borrow().lang().to_string();
            let message = match result {
                Ok(kind) => RowMessage {
                    text: signing_wizard::saved_ok_text(kind, &lang),
                    ok: true,
                },
                Err(err) => RowMessage {
                    text: crate::ui::diagnostics::scrub(&actions.ctx, &err),
                    ok: false,
                },
            };
            actions.messages.borrow_mut().insert(profile, message);
            (actions.invalidate)();
        })
    }
}

pub(crate) fn status_class(status: &ProfileStatus) -> &'static str {
    match status {
        ProfileStatus::Available => "success",
        ProfileStatus::Unconfigured => "dim-label",
        ProfileStatus::Unreadable(_) => "error",
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn row_card(
    ctx: &Ctx,
    row: &ProfileRow,
    status: &ProfileStatus,
    keyring_status: &ProfileStatus,
    lang: &str,
    snapshot_ready: bool,
    message: Option<RowMessage>,
    actions: &RowActions,
) -> gtk::Box {
    let card = widgets::vbox(5);
    card.add_css_class("card");
    card.set_margin_top(2);
    card.set_margin_bottom(2);
    card.set_margin_start(2);
    card.set_margin_end(2);

    let header = widgets::hbox(8);
    header.append(&widgets::section(&row.name));
    let loading = !snapshot_ready && row.keyring_actions();
    let badge_text = if loading {
        ctx.t_or("state.running", "运行中", "Running")
    } else {
        status.label(lang)
    };
    let badge = widgets::label(&badge_text);
    badge.add_css_class(if loading {
        "dim-label"
    } else {
        status_class(status)
    });
    header.append(&badge);
    card.append(&header);
    if !loading && let Some(reason) = status.reason() {
        card.append(&widgets::error_label(reason));
    }

    if row.guidance_only() {
        card.append(&widgets::wrap(&ctx.t_or(
            "signing.apple_row",
            "macOS notarytool 钥匙串档案（不是 base64 JSON 载荷）；构建签名需在 macOS 钥匙串中配置，详见下方 Apple 公证指引。",
            "macOS notarytool keychain profile (not a base64 JSON payload); configure it in the macOS keychain for build signing; see Apple guidance below.",
        )));
        if !row.build_targets.is_empty() {
            card.append(&widgets::dim(&format!(
                "{}: {}",
                ctx.t_or(
                    "signing.build_targets",
                    "构建签名目标",
                    "Build signing targets"
                ),
                row.build_targets.join(", ")
            )));
        }
    } else {
        if let Some(env_name) = &row.publish_env {
            card.append(&widgets::wrap(&format!(
                "{}: {} → env:{env_name}（publish 侧车只接受 env 引用；App 从钥匙串读取后注入，值不显示、不落日志）",
                ctx.t_or("signing.publish_source", "发布凭据来源", "Publish credential source"),
                ctx.tr("signing.source_keyring"),
            )));
        }
        if !row.build_targets.is_empty() {
            card.append(&widgets::dim(&format!(
                "{}（{}）: {}",
                ctx.t_or("signing.build_signing", "构建签名", "Build signing"),
                ctx.tr("signing.source_keyring"),
                row.build_targets.join(", ")
            )));
            if row.build_requires_keychain(keyring_status) {
                let hint = widgets::wrap(&ctx.tr("signing.build_requires_keychain"));
                hint.add_css_class("warning");
                card.append(&hint);
            }
        }
        for item in &row.config_refs {
            let mut line = format!(
                "{}: {}",
                ctx.tr("signing.credential_ref"),
                item.source.label(lang)
            );
            match &item.source {
                RefSource::Vault => line.push_str(&format!(" → {}", vault_path(&row.name))),
                RefSource::Keyring => {
                    line.push_str(&format!(" → {}", ctx.tr("signing.source_keyring")))
                }
                RefSource::Env(_) => {}
            }
            card.append(&widgets::wrap(&line));
        }
        if row.name == crate::credentials::PLUGIN_TRUST_PROFILE {
            card.append(&widgets::dim(&ctx.t_or(
                "signing.trust_root_note",
                "插件信任根按 polypack.toml 的 [[plugins]].trust_root 引用解析（env / keyring / vault）；构建签名不使用该档案。",
                "Plugin trust root resolves via [[plugins]].trust_root in polypack.toml (env / keyring / vault); build signing does not use this profile.",
            )));
        } else if row.builtin && !row.is_publish() {
            card.append(&widgets::dim(&ctx.t_or(
                "signing.release_sources",
                "release / OTA / retry：env / keyring / vault（缺省 keyring）；retry --from sign（仅 Android）可用 env / keyring / vault 覆盖构建签名。",
                "release / OTA / retry: env / keyring / vault (default keyring); retry --from sign (Android only) can override build signing via env / keyring / vault.",
            )));
        }
        if !row.keyring_actions() {
            card.append(&widgets::dim(&ctx.t_or(
                "signing.readonly_ref",
                "该档案来自配置引用（env / Vault）；本应用不显示也不代管该来源的机密值。",
                "This profile comes from a config reference (env / Vault); this app neither shows nor manages that source's secret values.",
            )));
        }
    }

    if row.keyring_actions() {
        let buttons = widgets::hbox(8);
        let test_btn = gtk::Button::with_label(&ctx.tr("signing.test_read"));
        test_btn.add_css_class("flat");
        let update_btn = gtk::Button::with_label(&ctx.t_or("signing.update", "更新", "Update"));
        update_btn.add_css_class("flat");
        let delete_btn = gtk::Button::with_label(&ctx.t_or("signing.delete", "删除", "Delete"));
        delete_btn.add_css_class("flat");
        test_btn.set_sensitive(snapshot_ready);
        update_btn.set_sensitive(snapshot_ready);
        delete_btn.set_sensitive(
            snapshot_ready && (row.saved || !matches!(keyring_status, ProfileStatus::Unconfigured)),
        );
        buttons.append(&test_btn);
        buttons.append(&update_btn);
        buttons.append(&delete_btn);
        card.append(&buttons);

        attach_test_read(&test_btn, row, actions);
        attach_update(&update_btn, row, actions);
        attach_delete(ctx, &delete_btn, row, actions);

        if let Some(message) = message {
            let label = widgets::wrap(&message.text);
            label.add_css_class(if message.ok { "success" } else { "error" });
            card.append(&label);
        }
    }
    card
}

fn attach_test_read(button: &gtk::Button, row: &ProfileRow, actions: &RowActions) {
    let actions = actions.clone();
    let profile = row.name.clone();
    button.connect_clicked(move |_| {
        let actions_done = actions.clone();
        let actions_fail = actions.clone();
        let profile_worker = profile.clone();
        let profile_done = profile.clone();
        let profile_fail = profile.clone();
        spawn_job(
            move || test_read(&SystemKeyring, &profile_worker),
            move |result| match result {
                Ok(kind) => {
                    let lang = actions_done.ctx.state.borrow().lang().to_string();
                    actions_done.set_message(
                        &profile_done,
                        &signing_wizard::saved_ok_text(kind, &lang),
                        true,
                    );
                }
                Err(err) => {
                    let lang = actions_done.ctx.state.borrow().lang().to_string();
                    actions_done.set_message(&profile_done, &err.text(&lang), false);
                }
            },
            move || {
                let msg = actions_fail.ctx.t_or(
                    "job.failed",
                    "后台任务异常中断",
                    "Background task failed unexpectedly",
                );
                actions_fail.set_message(&profile_fail, &msg, false);
            },
        );
    });
}

fn attach_update(button: &gtk::Button, row: &ProfileRow, actions: &RowActions) {
    let actions = actions.clone();
    let profile = row.name.clone();
    button.connect_clicked(move |_| {
        let actions_done = actions.clone();
        let actions_fail = actions.clone();
        let profile_worker = profile.clone();
        let profile_done = profile.clone();
        let profile_fail = profile.clone();
        spawn_job(
            move || SystemKeyring.get(&profile_worker),
            move |result| match result {
                Ok(payload) => match payload_kind(&profile_done, &payload) {
                    Ok(kind) => signing_wizard::open(
                        &actions_done.ctx,
                        WizardMode::Update {
                            profile: profile_done.clone(),
                            kind,
                            existing: payload,
                        },
                        actions_done.saved_callback(),
                    ),
                    Err(err) => {
                        let lang = actions_done.ctx.state.borrow().lang().to_string();
                        actions_done.set_message(&profile_done, &err.text(&lang), false);
                    }
                },
                Err(KeyringError::NotFound) => {
                    let msg = actions_done.ctx.t_or(
                        "signing.update_missing",
                        "钥匙串中没有该档案的条目，请用「新增凭据」。",
                        "No keychain entry for this profile; use Add credential.",
                    );
                    actions_done.set_message(&profile_done, &msg, false);
                }
                Err(err) => {
                    let lang = actions_done.ctx.state.borrow().lang().to_string();
                    actions_done.set_message(
                        &profile_done,
                        &keyring_error_text(&err, &lang),
                        false,
                    );
                }
            },
            move || {
                let msg = actions_fail.ctx.t_or(
                    "job.failed",
                    "后台任务异常中断",
                    "Background task failed unexpectedly",
                );
                actions_fail.set_message(&profile_fail, &msg, false);
            },
        );
    });
}

fn delete_body(ctx: &Ctx, row: &ProfileRow) -> String {
    let lang = ctx.state.borrow().lang().to_string();
    let zh = lang == "zh";
    let mut parts = Vec::new();
    parts.push(if zh {
        format!(
            "档案 {} 将从系统钥匙串（service polypack）删除，并移出本应用档案列表。",
            row.name
        )
    } else {
        format!(
            "Profile {} will be deleted from the system keychain (service polypack) and removed from this app's profile list.",
            row.name
        )
    });
    if !row.build_targets.is_empty() {
        parts.push(if zh {
            format!("受影响构建目标：{}", row.build_targets.join(", "))
        } else {
            format!("Affected build targets: {}", row.build_targets.join(", "))
        });
    }
    for item in &row.config_refs {
        parts.push(if zh {
            format!("配置引用：{}", item.source.label(&lang))
        } else {
            format!("Config reference: {}", item.source.label(&lang))
        });
    }
    if let Some(env) = &row.publish_env {
        parts.push(if zh {
            format!("发布引用：env:{env} 对应的发布凭据将缺失")
        } else {
            format!("Publish reference: env:{env} will have no keychain payload")
        });
    }
    if row.build_targets.is_empty() && row.config_refs.is_empty() && row.publish_env.is_none() {
        parts.push(if zh {
            "没有构建目标或配置引用依赖该档案。".to_string()
        } else {
            "No build targets or config refs depend on this profile.".to_string()
        });
    }
    parts.join("\n")
}

fn attach_delete(ctx: &Ctx, button: &gtk::Button, row: &ProfileRow, actions: &RowActions) {
    let actions = actions.clone();
    let profile = row.name.clone();
    let body = delete_body(ctx, row);
    let heading = ctx.t_or("signing.delete_title", "删除凭据？", "Delete credential?");
    let confirm_label = ctx.t_or("signing.delete", "删除", "Delete");
    let cancel_label = ctx.tr("common.cancel");
    let parent = ctx.window.clone();
    button.connect_clicked(move |_| {
        let actions = actions.clone();
        let profile = profile.clone();
        let heading = heading.clone();
        let body = body.clone();
        let confirm_label = confirm_label.clone();
        let cancel_label = cancel_label.clone();
        widgets::confirm(
            &parent,
            &heading,
            &body,
            &confirm_label,
            &cancel_label,
            true,
            move || {
                let actions_done = actions.clone();
                let actions_fail = actions.clone();
                let profile_worker = profile.clone();
                let profile_done = profile.clone();
                let profile_fail = profile.clone();
                spawn_job(
                    move || SystemKeyring.delete(&profile_worker),
                    move |result| match result {
                        Ok(()) => {
                            actions_done.ctx.update_settings_or_show(|settings| {
                                settings
                                    .credential_profiles
                                    .retain(|item| item != &profile_done);
                            });
                            actions_done.messages.borrow_mut().remove(&profile_done);
                            (actions_done.invalidate)();
                        }
                        Err(err) => {
                            let lang = actions_done.ctx.state.borrow().lang().to_string();
                            actions_done.set_message(
                                &profile_done,
                                &keyring_error_text(&err, &lang),
                                false,
                            );
                        }
                    },
                    move || {
                        let msg = actions_fail.ctx.t_or(
                            "job.failed",
                            "后台任务异常中断",
                            "Background task failed unexpectedly",
                        );
                        actions_fail.set_message(&profile_fail, &msg, false);
                    },
                );
            },
        );
    });
}
