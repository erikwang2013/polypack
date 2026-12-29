//! 新增 / 更新凭据向导：动态字段、掩码口令、文件选择、写钥匙串并自动测试读取。

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::credentials::keyring::{KeyringBackend, KeyringError, SystemKeyring};
use crate::credentials::payload::{
    CredentialKind, FieldSpec, build_payload, normalize_profile_name, update_payload,
};
use crate::credentials::{keyring_error_text, test_read, test_read_ok_text};
use crate::ui::signing_fields::{build_field_rows, collect_values};
use crate::ui::{Ctx, spawn_job, widgets};

#[derive(Clone)]
pub(crate) enum WizardMode {
    Add,
    Update {
        profile: String,
        kind: CredentialKind,
        existing: String,
    },
}

/// 保存并自动测试读取完成后的回调：档案名 + 结果（成功为类型，失败为可读原因）。
pub(crate) type SavedCallback = Rc<dyn Fn(String, Result<CredentialKind, String>)>;

#[derive(Clone)]
struct Wizard {
    ctx: Ctx,
    dialog: adw::glib::WeakRef<adw::Dialog>,
    mode: WizardMode,
    kind_dd: gtk::DropDown,
    profile_entry: gtk::Entry,
    fields_box: gtk::Box,
    fields: Rc<RefCell<Vec<(FieldSpec, gtk::Entry)>>>,
    last_default: Rc<RefCell<String>>,
    message: gtk::Label,
    save_btn: gtk::Button,
    suppress: Rc<Cell<bool>>,
    closed: Rc<Cell<bool>>,
    on_saved: SavedCallback,
}

pub(crate) fn open(ctx: &Ctx, mode: WizardMode, on_saved: SavedCallback) {
    let lang = ctx.state.borrow().lang().to_string();
    let content = widgets::vbox(10);
    content.set_margin_top(18);
    content.set_margin_bottom(18);
    content.set_margin_start(18);
    content.set_margin_end(18);

    let heading_text = match mode {
        WizardMode::Add => ctx.t_or("signing.add_credential", "新增凭据", "Add credential"),
        WizardMode::Update { .. } => {
            ctx.t_or("signing.update_title", "更新凭据", "Update credential")
        }
    };
    content.append(&widgets::title(&heading_text));
    content.append(&widgets::label(&ctx.t_or(
        "signing.kind",
        "凭据类型",
        "Credential kind",
    )));
    let kind_labels: Vec<String> = CredentialKind::ALL
        .iter()
        .map(|kind| kind.label(&lang).to_string())
        .collect();
    let kind_refs: Vec<&str> = kind_labels.iter().map(String::as_str).collect();
    let kind_dd = gtk::DropDown::from_strings(&kind_refs);
    content.append(&kind_dd);

    content.append(&widgets::label(&ctx.t_or(
        "signing.profile_name",
        "档案名",
        "Profile name",
    )));
    let profile_entry = gtk::Entry::new();
    profile_entry.set_placeholder_text(Some("my-profile"));
    profile_entry.set_max_length(64);
    content.append(&profile_entry);
    content.append(&widgets::dim(&ctx.t_or(
        "signing.profile_hint",
        "1–64 位 ASCII 字母、数字、-、_、.；同时作为钥匙串 account 与配置引用名。",
        "1-64 ASCII letters, digits, -, _, .; used as keychain account and config reference name.",
    )));

    let fields_box = widgets::vbox(6);
    content.append(&fields_box);
    let keep_note = widgets::dim(&ctx.t_or(
        "signing.keep_existing",
        "更新时留空字段保留现有值；口令字段保持掩码、不显示、不落日志。",
        "Blank fields keep existing values on update; password fields stay masked and are never shown or logged.",
    ));
    keep_note.set_visible(matches!(mode, WizardMode::Update { .. }));
    content.append(&keep_note);
    let message = widgets::error_label("");
    message.set_visible(false);
    content.append(&message);

    let buttons = widgets::hbox(8);
    buttons.set_halign(gtk::Align::End);
    let cancel_btn = gtk::Button::with_label(&ctx.tr("common.cancel"));
    cancel_btn.add_css_class("flat");
    let save_btn = gtk::Button::with_label(&ctx.tr("common.save"));
    save_btn.add_css_class("suggested");
    buttons.append(&cancel_btn);
    buttons.append(&save_btn);
    content.append(&buttons);

    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_min_content_height(360);
    scroll.set_max_content_height(560);
    scroll.set_propagate_natural_height(true);
    scroll.set_child(Some(&content));

    let dialog = adw::Dialog::builder()
        .title(&heading_text)
        .content_width(560)
        .child(&scroll)
        .build();
    let wizard = Wizard {
        ctx: ctx.clone(),
        dialog: dialog.downgrade(),
        mode: mode.clone(),
        kind_dd: kind_dd.clone(),
        profile_entry: profile_entry.clone(),
        fields_box: fields_box.clone(),
        fields: Rc::new(RefCell::new(Vec::new())),
        last_default: Rc::new(RefCell::new(String::new())),
        message,
        save_btn,
        suppress: Rc::new(Cell::new(false)),
        closed: Rc::new(Cell::new(false)),
        on_saved,
    };
    {
        let closed = wizard.closed.clone();
        dialog.connect_closed(move |_| closed.set(true));
    }

    match &mode {
        WizardMode::Add => {
            let initial = CredentialKind::ALL[0];
            kind_dd.set_selected(0);
            profile_entry.set_text(initial.default_profile());
            *wizard.last_default.borrow_mut() = initial.default_profile().to_string();
            wizard.build_fields();
        }
        WizardMode::Update { profile, kind, .. } => {
            let index = CredentialKind::ALL
                .iter()
                .position(|item| item == kind)
                .unwrap_or(0) as u32;
            wizard.suppress.set(true);
            kind_dd.set_selected(index);
            wizard.suppress.set(false);
            kind_dd.set_sensitive(false);
            profile_entry.set_text(profile);
            profile_entry.set_sensitive(false);
            wizard.build_fields();
        }
    }

    {
        let wizard = wizard.clone();
        kind_dd.connect_selected_notify(move |dd| {
            if wizard.suppress.get() {
                return;
            }
            let kind = CredentialKind::ALL[(dd.selected() as usize) % CredentialKind::ALL.len()];
            let default = kind.default_profile();
            if matches!(wizard.mode, WizardMode::Add) {
                let current = wizard.profile_entry.text().to_string();
                let old_default = wizard.last_default.borrow().clone();
                if current.trim().is_empty() || current == old_default {
                    wizard.profile_entry.set_text(default);
                }
                *wizard.last_default.borrow_mut() = default.to_string();
            }
            wizard.build_fields();
        });
    }
    {
        let dialog_weak = dialog.downgrade();
        cancel_btn.connect_clicked(move |_| {
            if let Some(dialog) = dialog_weak.upgrade() {
                dialog.close();
            }
        });
    }
    {
        let wizard = wizard.clone();
        wizard
            .save_btn
            .clone()
            .connect_clicked(move |_| wizard.save_clicked());
    }

    dialog.present(Some(&ctx.window));
}

impl Wizard {
    fn selected_kind(&self) -> CredentialKind {
        CredentialKind::ALL[(self.kind_dd.selected() as usize) % CredentialKind::ALL.len()]
    }

    fn build_fields(&self) {
        let kind = self.selected_kind();
        let update_mode = matches!(self.mode, WizardMode::Update { .. });
        let collected = build_field_rows(&self.ctx, kind, update_mode, &self.fields_box);
        *self.fields.borrow_mut() = collected;
    }

    fn show_error(&self, text: &str) {
        if self.closed.get() {
            return;
        }
        let text = crate::ui::diagnostics::scrub(&self.ctx, text);
        self.message.set_text(&text);
        self.message.set_visible(true);
    }

    fn close(&self) {
        if let Some(dialog) = self.dialog.upgrade() {
            dialog.close();
        }
    }

    fn save_clicked(&self) {
        if self.closed.get() || !self.save_btn.is_sensitive() {
            return;
        }
        self.message.set_visible(false);
        let lang = self.ctx.state.borrow().lang().to_string();
        let values = match collect_values(&self.fields.borrow(), &lang) {
            Ok(values) => values,
            Err(err) => {
                self.show_error(&err);
                return;
            }
        };
        match self.mode.clone() {
            WizardMode::Add => {
                let kind = self.selected_kind();
                let profile = match normalize_profile_name(&self.profile_entry.text()) {
                    Ok(profile) => profile,
                    Err(err) => {
                        self.show_error(&err.text(&lang));
                        return;
                    }
                };
                let payload = match build_payload(kind, &values) {
                    Ok(payload) => payload,
                    Err(err) => {
                        self.show_error(&err.text(&lang));
                        return;
                    }
                };
                self.save_btn.set_sensitive(false);
                let this = self.clone();
                let this_fail = self.clone();
                let profile_worker = profile.clone();
                spawn_job(
                    move || SystemKeyring.get(&profile_worker),
                    move |result| {
                        if this.closed.get() {
                            return;
                        }
                        this.save_btn.set_sensitive(true);
                        match result {
                            Ok(_existing) => {
                                let this_confirm = this.clone();
                                let profile_confirm = profile.clone();
                                let payload_confirm = payload.clone();
                                let lang_confirm = lang.clone();
                                let heading = this.ctx.t_or(
                                    "signing.overwrite_title",
                                    "覆盖现有凭据？",
                                    "Overwrite existing credential?",
                                );
                                let body = this.ctx.t_or(
                                    "signing.overwrite_body",
                                    &format!("系统钥匙串中已有档案 {profile}，继续保存将覆盖现有载荷。"),
                                    &format!("The keychain already has profile {profile}; saving will overwrite it."),
                                );
                                let confirm_label = this.ctx.t_or(
                                    "signing.overwrite_confirm",
                                    "覆盖保存",
                                    "Overwrite",
                                );
                                let cancel_label = this.ctx.tr("common.cancel");
                                widgets::confirm(
                                    &this.ctx.window,
                                    &heading,
                                    &body,
                                    &confirm_label,
                                    &cancel_label,
                                    true,
                                    move || {
                                        this_confirm.write_payload(
                                            &profile_confirm,
                                            &payload_confirm,
                                            &lang_confirm,
                                        );
                                    },
                                );
                            }
                            Err(KeyringError::NotFound) => {
                                this.write_payload(&profile, &payload, &lang);
                            }
                            Err(err) => {
                                this.show_error(&keyring_error_text(&err, &lang));
                            }
                        }
                    },
                    move || {
                        if this_fail.closed.get() {
                            return;
                        }
                        this_fail.save_btn.set_sensitive(true);
                        let msg = this_fail.ctx.t_or(
                            "job.failed",
                            "后台任务异常中断",
                            "Background task failed unexpectedly",
                        );
                        this_fail.show_error(&msg);
                    },
                );
            }
            WizardMode::Update {
                profile, existing, ..
            } => {
                let payload = match update_payload(&profile, &existing, &values) {
                    Ok(payload) => payload,
                    Err(err) => {
                        self.show_error(&err.text(&lang));
                        return;
                    }
                };
                let this = self.clone();
                let heading = self.ctx.t_or(
                    "signing.update_confirm_title",
                    "确认更新凭据？",
                    "Confirm credential update",
                );
                let body = self.ctx.t_or(
                    "signing.update_confirm_body",
                    &format!("将覆盖系统钥匙串中档案 {profile} 的载荷（留空字段保持原值）。"),
                    &format!("This overwrites the payload for profile {profile} in the system keychain (blank fields keep existing values)."),
                );
                let confirm_label = self.ctx.t_or("signing.update_confirm", "更新", "Update");
                let cancel_label = self.ctx.tr("common.cancel");
                widgets::confirm(
                    &self.ctx.window,
                    &heading,
                    &body,
                    &confirm_label,
                    &cancel_label,
                    false,
                    move || {
                        this.write_payload(&profile, &payload, &lang);
                    },
                );
            }
        }
    }

    fn write_payload(&self, profile: &str, payload: &str, lang: &str) {
        if self.closed.get() || !self.save_btn.is_sensitive() {
            return;
        }
        self.save_btn.set_sensitive(false);
        self.message.set_visible(false);
        let this = self.clone();
        let this_fail = self.clone();
        let profile = profile.to_string();
        let payload = payload.to_string();
        let lang = lang.to_string();
        let profile_worker = profile.clone();
        let payload_worker = payload;
        spawn_job(
            move || SystemKeyring.set(&profile_worker, &payload_worker),
            move |result| match result {
                Ok(()) => {
                    if this.closed.get() {
                        return;
                    }
                    this.ctx.update_settings_or_show(|settings| {
                        if !settings
                            .credential_profiles
                            .iter()
                            .any(|item| item == &profile)
                        {
                            settings.credential_profiles.push(profile.clone());
                        }
                    });
                    let this_done = this.clone();
                    let this_read_fail = this.clone();
                    let profile_done = profile.clone();
                    let profile_worker2 = profile.clone();
                    let profile_fail = profile.clone();
                    let lang_done = lang.clone();
                    spawn_job(
                        move || test_read(&SystemKeyring, &profile_worker2),
                        move |result| {
                            if this_done.closed.get() {
                                return;
                            }
                            this_done.close();
                            let outcome = match result {
                                Ok(kind) => Ok(kind),
                                Err(err) => Err(err.text(&lang_done)),
                            };
                            (this_done.on_saved)(profile_done, outcome);
                        },
                        move || {
                            if this_read_fail.closed.get() {
                                return;
                            }
                            this_read_fail.close();
                            let msg = this_read_fail.ctx.t_or(
                                "job.failed",
                                "后台任务异常中断",
                                "Background task failed unexpectedly",
                            );
                            (this_read_fail.on_saved)(profile_fail, Err(msg));
                        },
                    );
                }
                Err(err) => {
                    this.save_btn.set_sensitive(true);
                    this.show_error(&keyring_error_text(&err, &lang));
                }
            },
            move || {
                if this_fail.closed.get() {
                    return;
                }
                this_fail.save_btn.set_sensitive(true);
                let msg = this_fail.ctx.t_or(
                    "job.failed",
                    "后台任务异常中断",
                    "Background task failed unexpectedly",
                );
                this_fail.show_error(&msg);
            },
        );
    }
}

/// 自动测试读取成功文案（供签名页复用）。
pub(crate) fn saved_ok_text(kind: CredentialKind, lang: &str) -> String {
    let ok = test_read_ok_text(lang);
    format!("{ok} · {}", kind.label(lang))
}
