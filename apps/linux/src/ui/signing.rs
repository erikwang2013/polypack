//! 签名与凭据页：档案状态、测试读取、更新/删除、新增向导与 Vault/Apple/发布/矩阵卡片。

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::credentials::keyring::{KeyringAvailability, KeyringBackend, SystemKeyring};
use crate::credentials::{
    EnvState, ProfileStatus, collect_profiles, inspect_keyring_with, row_status,
    vault_token_present,
};
use crate::ui::{AppState, Ctx, spawn_job, widgets};

use super::signing_cards::{self, MatrixCard, VaultCard};
use super::signing_rows::{RowActions, RowMessage, row_card};
use super::signing_wizard::{self, WizardMode};

#[derive(Clone, PartialEq, Eq)]
struct SnapshotRequest {
    names: Vec<String>,
    lang: String,
    epoch: u64,
}

#[derive(Clone)]
struct KeyringSnapshot {
    request: SnapshotRequest,
    statuses: BTreeMap<String, ProfileStatus>,
    vault_token: bool,
    keyring_failure: Option<ProfileStatus>,
}

fn load_snapshot(request: SnapshotRequest) -> KeyringSnapshot {
    let backend = SystemKeyring;
    let availability = backend.probe();
    let mut statuses = BTreeMap::new();
    for name in &request.names {
        statuses.insert(
            name.clone(),
            inspect_keyring_with(&availability, &backend, name, &request.lang),
        );
    }
    let (vault_token, keyring_failure) = match &availability {
        KeyringAvailability::Available => (vault_token_present(&SystemKeyring), None),
        KeyringAvailability::Unavailable(reason) => {
            (false, Some(ProfileStatus::Unreadable(reason.clone())))
        }
    };
    KeyringSnapshot {
        request,
        statuses,
        vault_token,
        keyring_failure,
    }
}

pub fn signing(ctx: &Ctx) -> gtk::Widget {
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_vexpand(true);
    scroll.set_hexpand(true);
    let root = widgets::vbox(12);
    root.set_margin_top(24);
    root.set_margin_bottom(24);
    root.set_margin_start(24);
    root.set_margin_end(24);
    scroll.set_child(Some(&root));

    let title_row = widgets::hbox(8);
    let title = widgets::heading(&ctx.tr("signing.title"));
    ctx.bind_text(&title, "signing.title");
    title.set_hexpand(true);
    title_row.append(&title);
    let add_btn = gtk::Button::with_label(&ctx.tr("signing.add_credential"));
    ctx.bind_text(&add_btn, "signing.add_credential");
    add_btn.add_css_class("suggested");
    title_row.append(&add_btn);
    root.append(&title_row);
    let intro = widgets::dim("");
    ctx.bind_text_or(
        &intro,
        "signing.intro",
        "凭据载荷以 base64(JSON) 存入系统钥匙串（service polypack，account=档案名）；界面与日志不显示、不记录机密值。",
        "Credential payloads are stored as base64(JSON) in the system keychain (service polypack, account=profile name); secret values are never shown or logged.",
    );
    root.append(&intro);
    let summary_label = widgets::dim("");
    root.append(&summary_label);
    let rows_box = widgets::vbox(6);
    root.append(&rows_box);

    let snapshot: Rc<RefCell<Option<KeyringSnapshot>>> = Rc::new(RefCell::new(None));
    let inflight: Rc<RefCell<Option<SnapshotRequest>>> = Rc::new(RefCell::new(None));
    let messages: Rc<RefCell<BTreeMap<String, RowMessage>>> =
        Rc::new(RefCell::new(BTreeMap::new()));
    let epoch: Rc<Cell<u64>> = Rc::new(Cell::new(0));
    let invalidate: Rc<dyn Fn()> = {
        let ctx = ctx.clone();
        let epoch = epoch.clone();
        Rc::new(move || {
            epoch.set(epoch.get().saturating_add(1));
            ctx.refresh();
        })
    };
    let actions = RowActions {
        ctx: ctx.clone(),
        invalidate: invalidate.clone(),
        messages: messages.clone(),
    };
    {
        let ctx_btn = ctx.clone();
        let on_saved = actions.saved_callback();
        add_btn.connect_clicked(move |_| {
            signing_wizard::open(&ctx_btn, WizardMode::Add, on_saved.clone());
        });
    }

    let vault_card = signing_cards::build_vault_card(ctx, invalidate);
    root.append(&vault_card.root);
    let apple_card = signing_cards::build_apple_card(ctx);
    root.append(&apple_card);
    let publish_card = signing_cards::build_publish_card(ctx);
    root.append(&publish_card);
    let matrix_card = signing_cards::build_matrix_card(ctx);
    root.append(&matrix_card.root);

    {
        let ctx_ref = ctx.clone();
        let rows_box = rows_box.clone();
        let summary_label = summary_label.clone();
        let vault_card = vault_card.clone();
        let matrix_card = matrix_card.clone();
        ctx.register(move |state| {
            refresh_page(
                &ctx_ref,
                state,
                &rows_box,
                &summary_label,
                &vault_card,
                &matrix_card,
                &snapshot,
                &inflight,
                &epoch,
                &actions,
            );
        });
    }
    scroll.upcast()
}

#[allow(clippy::too_many_arguments)]
fn refresh_page(
    ctx: &Ctx,
    state: &AppState,
    rows_box: &gtk::Box,
    summary_label: &gtk::Label,
    vault_card: &VaultCard,
    matrix_card: &MatrixCard,
    snapshot: &Rc<RefCell<Option<KeyringSnapshot>>>,
    inflight: &Rc<RefCell<Option<SnapshotRequest>>>,
    epoch: &Rc<Cell<u64>>,
    actions: &RowActions,
) {
    let rows = collect_profiles(state.project.as_ref(), &state.settings.credential_profiles);
    let lang = state.lang().to_string();
    let request = SnapshotRequest {
        names: rows
            .iter()
            .filter(|row| row.keyring_actions())
            .map(|row| row.name.clone())
            .collect(),
        lang: lang.clone(),
        epoch: epoch.get(),
    };
    let current = snapshot
        .borrow()
        .as_ref()
        .filter(|snap| snap.request == request)
        .cloned();
    let current = match current {
        Some(snap) => Some(snap),
        None => {
            let should_start = inflight.borrow().as_ref() != Some(&request);
            if should_start {
                *inflight.borrow_mut() = Some(request.clone());
                let req_worker = request.clone();
                let req_fail = request.clone();
                let snapshot_done = snapshot.clone();
                let snapshot_fail = snapshot.clone();
                let inflight_done = inflight.clone();
                let inflight_fail = inflight.clone();
                let ctx_done = ctx.clone();
                let ctx_fail = ctx.clone();
                spawn_job(
                    move || load_snapshot(req_worker),
                    move |snap| {
                        *snapshot_done.borrow_mut() = Some(snap);
                        *inflight_done.borrow_mut() = None;
                        ctx_done.refresh();
                    },
                    move || {
                        let msg = ctx_fail.t_or(
                            "job.failed",
                            "后台任务异常中断",
                            "Background task failed unexpectedly",
                        );
                        let status = ProfileStatus::Unreadable(msg.clone());
                        let snap = KeyringSnapshot {
                            statuses: req_fail
                                .names
                                .iter()
                                .map(|name| (name.clone(), status.clone()))
                                .collect(),
                            request: req_fail.clone(),
                            vault_token: false,
                            keyring_failure: Some(status),
                        };
                        *snapshot_fail.borrow_mut() = Some(snap);
                        *inflight_fail.borrow_mut() = None;
                        ctx_fail.refresh();
                    },
                );
            }
            None
        }
    };
    let snapshot_ready = current.is_some();
    let env = EnvState::new(
        state.settings.env_overrides.clone(),
        current.as_ref().is_some_and(|snap| snap.vault_token),
    );
    widgets::clear_box(rows_box);
    let mut available = 0usize;
    for row in &rows {
        let keyring_status = current
            .as_ref()
            .and_then(|snap| snap.statuses.get(&row.name).cloned())
            .unwrap_or(ProfileStatus::Unconfigured);
        let status = row_status(row, &keyring_status, &env);
        if matches!(status, ProfileStatus::Available) {
            available += 1;
        }
        let message = actions.messages.borrow().get(&row.name).cloned();
        rows_box.append(&row_card(
            ctx,
            row,
            &status,
            &keyring_status,
            &lang,
            snapshot_ready,
            message,
            actions,
        ));
    }
    let summary = if snapshot_ready {
        format!(
            "{} {available} / {}",
            ctx.t_or("signing.summary", "可用档案", "Available profiles"),
            rows.len()
        )
    } else {
        ctx.t_or(
            "signing.keyring_loading",
            "正在读取系统钥匙串…",
            "Reading system keychain…",
        )
    };
    summary_label.set_text(&summary);
    signing_cards::update_matrix_box(ctx, &matrix_card.matrix_box);
    signing_cards::update_vault_card(
        ctx,
        vault_card,
        &env,
        snapshot_ready,
        current
            .as_ref()
            .and_then(|snap| snap.keyring_failure.as_ref()),
    );
}
