//! 签名页的静态/引导卡片：Vault、Apple 公证指引、发布凭据说明与支持矩阵。

use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::credentials::keyring::SystemKeyring;
use crate::credentials::matrix::{ChainState, support_matrix};
use crate::credentials::vault::{ENV_VAULT_ADDR, ENV_VAULT_CACERT, probe_vault, vault_path};
use crate::credentials::{
    EnvState, NOTARY_COMMAND, PUBLISH_PROFILES, ProfileStatus, keyring_error_text, save_vault_token,
};
use crate::ui::{Ctx, spawn_job, widgets};

fn card_box() -> gtk::Box {
    let card = widgets::vbox(6);
    card.add_css_class("card");
    card.set_margin_top(6);
    card.set_margin_bottom(6);
    card.set_margin_start(4);
    card.set_margin_end(4);
    card
}

fn set_result(label: &gtk::Label, text: &str, class: &str) {
    for old in ["success", "error", "dim-label"] {
        label.remove_css_class(old);
    }
    label.add_css_class(class);
    label.set_text(&crate::applog::scrub_text(text, None));
}

fn clipboard_copy(ctx: &Ctx, text: &str) {
    ctx.window.clipboard().set_text(text);
}

// ------------------------------------------------------------------ Vault

#[derive(Clone)]
pub(crate) struct VaultCard {
    pub(crate) root: gtk::Box,
    pub(crate) addr_label: gtk::Label,
    pub(crate) cacert_label: gtk::Label,
    pub(crate) token_status: gtk::Label,
    pub(crate) save_btn: gtk::Button,
    pub(crate) test_btn: gtk::Button,
    pub(crate) path_label: gtk::Label,
}

#[derive(Clone)]
pub(crate) struct MatrixCard {
    pub(crate) root: gtk::Box,
    pub(crate) matrix_box: gtk::Box,
}

pub(crate) fn build_vault_card(ctx: &Ctx, on_changed: Rc<dyn Fn()>) -> VaultCard {
    let card = card_box();
    let title = widgets::section("");
    ctx.bind_text_or(
        &title,
        "signing.vault_title",
        "Vault 凭据",
        "Vault credentials",
    );
    card.append(&title);
    let intro = widgets::dim("");
    ctx.bind_text_or(
        &intro,
        "signing.vault_intro",
        "VAULT_ADDR / VAULT_CACERT 属于非机密设置，在「设置」页的环境变量覆盖中配置；VAULT_TOKEN 只存系统钥匙串。",
        "VAULT_ADDR / VAULT_CACERT are non-secret settings configured via env overrides in Settings; VAULT_TOKEN is stored only in the system keychain.",
    );
    card.append(&intro);

    let addr_label = widgets::wrap("");
    let cacert_label = widgets::wrap("");
    card.append(&addr_label);
    card.append(&cacert_label);

    let token_row = widgets::hbox(8);
    let token_entry = gtk::Entry::builder()
        .visibility(false)
        .input_purpose(gtk::InputPurpose::Password)
        .hexpand(true)
        .build();
    token_entry.set_placeholder_text(Some(&ctx.t_or(
        "signing.vault_token_placeholder",
        "输入 VAULT_TOKEN（仅保存到系统钥匙串）",
        "Enter VAULT_TOKEN (stored in system keychain only)",
    )));
    let save_btn =
        gtk::Button::with_label(&ctx.t_or("signing.vault_token_save", "保存 token", "Save token"));
    let test_btn =
        gtk::Button::with_label(&ctx.t_or("signing.vault_test", "测试连接", "Test connection"));
    token_row.append(&token_entry);
    token_row.append(&save_btn);
    token_row.append(&test_btn);
    card.append(&token_row);

    let token_status = widgets::wrap("");
    card.append(&token_status);
    let result_label = widgets::wrap("");
    result_label.set_visible(false);
    card.append(&result_label);
    let path_label = widgets::wrap("");
    card.append(&path_label);
    let note = widgets::dim("");
    ctx.bind_text_or(
        &note,
        "signing.vault_note",
        "KV v2 路径为 secret/data/<档案名>；引用 Vault 的档案在配置中写 source = \"vault\"。",
        "KV v2 path is secret/data/<profile>; reference it in config with source = \"vault\".",
    );
    card.append(&note);

    {
        let ctx_btn = ctx.clone();
        let on_changed = on_changed.clone();
        let token_entry = token_entry.clone();
        let result_label = result_label.clone();
        let save_trigger = save_btn.clone();
        let save_click_handle = save_btn.clone();
        save_trigger.connect_clicked(move |_| {
            let token = token_entry.text().to_string();
            let lang = ctx_btn.state.borrow().lang().to_string();
            if token.trim().is_empty() {
                result_label.set_visible(true);
                set_result(
                    &result_label,
                    &ctx_btn.t_or(
                        "signing.vault_token_empty",
                        "请输入 Vault token",
                        "Enter a Vault token",
                    ),
                    "error",
                );
                return;
            }
            result_label.set_visible(true);
            let save_click = save_click_handle.clone();
            save_click.set_sensitive(false);
            let ctx_done = ctx_btn.clone();
            let ctx_fail = ctx_btn.clone();
            let on_changed_done = on_changed.clone();
            let token_entry_done = token_entry.clone();
            let result_done = result_label.clone();
            let result_fail = result_label.clone();
            let save_done = save_click.clone();
            let save_fail = save_click.clone();
            spawn_job(
                move || save_vault_token(&SystemKeyring, &token),
                move |result| {
                    save_done.set_sensitive(true);
                    match result {
                        Ok(()) => {
                            token_entry_done.set_text("");
                            set_result(
                                &result_done,
                                &ctx_done.t_or(
                                    "signing.vault_token_saved",
                                    "Vault token 已保存到系统钥匙串",
                                    "Vault token saved to the system keychain",
                                ),
                                "success",
                            );
                            on_changed_done();
                        }
                        Err(err) => {
                            set_result(&result_done, &keyring_error_text(&err, &lang), "error");
                        }
                    }
                },
                move || {
                    save_fail.set_sensitive(true);
                    set_result(
                        &result_fail,
                        &ctx_fail.t_or(
                            "job.failed",
                            "后台任务异常中断",
                            "Background task failed unexpectedly",
                        ),
                        "error",
                    );
                },
            );
        });
    }
    {
        let ctx_btn = ctx.clone();
        let test_trigger = test_btn.clone();
        let test_click_handle = test_btn.clone();
        let result_label = result_label.clone();
        test_trigger.connect_clicked(move |_| {
            let lang = ctx_btn.state.borrow().lang().to_string();
            let env = EnvState::new(ctx_btn.state.borrow().settings.env_overrides.clone(), false);
            let Some(addr) = env.vault_addr().map(str::to_string) else {
                result_label.set_visible(true);
                set_result(
                    &result_label,
                    &ctx_btn.t_or(
                        "signing.vault_addr_missing",
                        "未设置 VAULT_ADDR：请先在设置页的环境变量覆盖中配置。",
                        "VAULT_ADDR is not set: configure it in Settings env overrides first.",
                    ),
                    "error",
                );
                return;
            };
            let cacert = env.vault_cacert().map(str::to_string);
            result_label.set_visible(true);
            set_result(
                &result_label,
                &ctx_btn.t_or(
                    "signing.vault_testing",
                    "正在连接 Vault…",
                    "Connecting to Vault…",
                ),
                "dim-label",
            );
            let test_click = test_click_handle.clone();
            test_click.set_sensitive(false);
            let ctx_fail = ctx_btn.clone();
            let test_done = test_click.clone();
            let test_fail = test_click.clone();
            let result_done = result_label.clone();
            let result_fail = result_label.clone();
            spawn_job(
                move || {
                    probe_vault(
                        &addr,
                        cacert.as_deref().map(Path::new),
                        Duration::from_secs(5),
                    )
                },
                move |result| {
                    test_done.set_sensitive(true);
                    match result {
                        Ok(ok) => set_result(&result_done, &ok.text(&lang), "success"),
                        Err(err) => set_result(&result_done, &err.text(&lang), "error"),
                    }
                },
                move || {
                    test_fail.set_sensitive(true);
                    set_result(
                        &result_fail,
                        &ctx_fail.t_or(
                            "job.failed",
                            "后台任务异常中断",
                            "Background task failed unexpectedly",
                        ),
                        "error",
                    );
                },
            );
        });
    }

    VaultCard {
        root: card,
        addr_label,
        cacert_label,
        token_status,
        save_btn,
        test_btn,
        path_label,
    }
}

pub(crate) fn update_vault_card(
    ctx: &Ctx,
    card: &VaultCard,
    env: &EnvState,
    snapshot_ready: bool,
    keyring_failure: Option<&ProfileStatus>,
) {
    let unset = ctx.t_or(
        "signing.vault_unset",
        "未设置（在设置页 env 覆盖中配置）",
        "Not set (configure in Settings env overrides)",
    );
    card.addr_label.set_text(&format!(
        "{}: {}",
        ENV_VAULT_ADDR,
        env.vault_addr().unwrap_or(&unset)
    ));
    card.cacert_label.set_text(&format!(
        "{}: {}",
        ENV_VAULT_CACERT,
        env.vault_cacert().unwrap_or(&unset)
    ));
    card.path_label.set_text(&format!(
        "{}: {}",
        ctx.t_or("signing.vault_kv_path", "KV v2 路径", "KV v2 path"),
        vault_path("<档案名>")
    ));
    if !snapshot_ready {
        card.token_status.set_text(&ctx.t_or(
            "signing.keyring_loading",
            "正在读取系统钥匙串…",
            "Reading system keychain…",
        ));
        card.save_btn.set_sensitive(false);
    } else if env.vault_token {
        card.token_status.set_text(&ctx.t_or(
            "signing.vault_token_present",
            "Vault token 已保存在系统钥匙串（值不显示、不落日志）。",
            "Vault token is stored in the system keychain (never shown or logged).",
        ));
        card.save_btn.set_sensitive(true);
    } else if let Some(ProfileStatus::Unreadable(reason)) = keyring_failure {
        let reason = crate::ui::diagnostics::scrub(ctx, reason);
        card.token_status.set_text(&format!(
            "{}: {reason}",
            ctx.t_or(
                "signing.keyring_unavailable",
                "系统钥匙串不可用",
                "System keychain unavailable"
            )
        ));
        card.save_btn.set_sensitive(false);
    } else {
        card.token_status.set_text(&ctx.t_or(
            "signing.vault_token_missing",
            "Vault token 未保存；保存后由 App 在调用 sidecar 时注入 VAULT_TOKEN。",
            "Vault token not saved; once saved the App injects VAULT_TOKEN into sidecar calls.",
        ));
        card.save_btn.set_sensitive(true);
    }
    card.test_btn.set_sensitive(env.vault_addr().is_some());
}

// ------------------------------------------------------------------ Apple / publish / matrix

pub(crate) fn build_apple_card(ctx: &Ctx) -> gtk::Box {
    let card = card_box();
    let title = widgets::section("");
    ctx.bind_text_or(
        &title,
        "signing.apple_title",
        "Apple 公证与签名指引（不自动执行）",
        "Apple notarization & signing guidance (not automated)",
    );
    card.append(&title);
    let step1 = widgets::dim("");
    ctx.bind_text_or(
        &step1,
        "signing.apple_step1",
        "apple-codesign 构建签名需要把凭据导入 macOS 钥匙串；Linux 无法读取或校验 macOS notarytool 档案。",
        "apple-codesign build signing requires a credential in the macOS keychain; Linux cannot read or verify macOS notarytool profiles.",
    );
    card.append(&step1);
    let step2 = widgets::dim("");
    ctx.bind_text_or(
        &step2,
        "signing.apple_step2",
        "CLI DAG 只做 ipa 的 codesign，不包含公证/装订（notarization/staple）；请在 macOS 上手动执行：",
        "The CLI DAG only codesigns ipa and does not run notarization/staple; run this manually on macOS:",
    );
    card.append(&step2);
    let command = widgets::wrap(NOTARY_COMMAND);
    command.add_css_class("monospace");
    card.append(&command);
    let row = widgets::hbox(8);
    let copy_btn = gtk::Button::with_label("");
    ctx.bind_text(&copy_btn, "common.copy_command");
    {
        let ctx_btn = ctx.clone();
        copy_btn.connect_clicked(move |_| clipboard_copy(&ctx_btn, NOTARY_COMMAND));
    }
    row.append(&copy_btn);
    card.append(&row);
    let note = widgets::dim("");
    ctx.bind_text_or(
        &note,
        "signing.apple_note",
        "本页不会执行该命令，也不代管 macOS 钥匙串或 Apple 公证材料；env 来源的 Apple 变量由 CLI 按配置读取。",
        "This page never runs the command and does not manage the macOS keychain or Apple notarization material; env-sourced Apple variables are read by the CLI as configured.",
    );
    card.append(&note);
    card
}

pub(crate) fn build_publish_card(ctx: &Ctx) -> gtk::Box {
    let card = card_box();
    let title = widgets::section("");
    ctx.bind_text_or(
        &title,
        "signing.publish_title",
        "发布凭据（微信 / 支付宝 / 抖音）",
        "Publish credentials (WeChat / Alipay / Douyin)",
    );
    card.append(&title);
    let note = widgets::wrap("");
    ctx.bind_text_or(
        &note,
        "signing.publish_note",
        "发布侧车只接受 env: 引用；App 从系统钥匙串读取档案载荷后注入环境变量，值不显示、不落日志。",
        "The publish sidecar only accepts env: references; the App reads credential payloads from the system keychain and injects env vars. Values are never shown or logged.",
    );
    card.append(&note);
    let env_names = PUBLISH_PROFILES
        .iter()
        .map(|(_, env)| *env)
        .collect::<Vec<_>>()
        .join("  ");
    let names_label = widgets::wrap(&env_names);
    names_label.add_css_class("monospace");
    card.append(&names_label);
    let value_note = widgets::wrap("");
    ctx.bind_text(&value_note, "signing.value_hidden");
    card.append(&value_note);
    let copy_btn = gtk::Button::with_label("");
    ctx.bind_text(&copy_btn, "signing.copy_env_names");
    {
        let ctx_btn = ctx.clone();
        copy_btn.connect_clicked(move |_| {
            let text = PUBLISH_PROFILES
                .iter()
                .map(|(profile, env)| format!("{profile}={env}"))
                .collect::<Vec<_>>()
                .join("\n");
            clipboard_copy(&ctx_btn, &text);
        });
    }
    let row = widgets::hbox(8);
    row.append(&copy_btn);
    card.append(&row);
    card
}

pub(crate) fn build_matrix_card(ctx: &Ctx) -> MatrixCard {
    let card = card_box();
    let title = widgets::section("");
    ctx.bind_text_or(
        &title,
        "signing.matrix_title",
        "签名支持矩阵（按 CLI 现状）",
        "Signing support matrix (current CLI state)",
    );
    card.append(&title);
    let intro = widgets::dim("");
    ctx.bind_text_or(
        &intro,
        "signing.matrix_intro",
        "老实标注每条链路的接入情况；桌面 dmg/msi 签名链未接入，web 无内建签名（仅 SRI 清单）。",
        "Honest status per chain; desktop dmg/msi signing chains are not integrated, and web has no built-in signing (SRI manifest only).",
    );
    card.append(&intro);
    let matrix_box = widgets::vbox(4);
    card.append(&matrix_box);
    update_matrix_box(ctx, &matrix_box);
    MatrixCard {
        root: card,
        matrix_box,
    }
}

pub(crate) fn update_matrix_box(ctx: &Ctx, matrix_box: &gtk::Box) {
    let lang = ctx.state.borrow().lang().to_string();
    widgets::clear_box(matrix_box);
    for row in support_matrix() {
        let entry = widgets::vbox(2);
        let header = widgets::hbox(8);
        header.append(&widgets::wrap(row.target));
        header.append(&widgets::dim(row.profile.unwrap_or("—")));
        let state_label = widgets::label(row.state.label(&lang));
        let class = match row.state {
            ChainState::Integrated | ChainState::ReleaseGpg => "success",
            ChainState::NotIntegrated | ChainState::PackagingLeg | ChainState::PlatformTool => {
                "warning"
            }
            ChainState::NoSigning => "dim-label",
        };
        state_label.add_css_class(class);
        header.append(&state_label);
        entry.append(&header);
        entry.append(&widgets::dim(&row.note(&lang)));
        matrix_box.append(&entry);
    }
}
