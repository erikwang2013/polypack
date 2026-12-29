//! 仓库发布与 OTA 更新页：发布表单/流式运行/结果卡片/回执历史，以及 OTA 清单/校验/回滚。
//!
//! 凭据只填引用（`env:` / `keyring:` / `vault:` / `TARGET=REF`），值仅经 sidecar `extra_env` 注入。

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::release::{
    OtaVersion, OtaVersions, ReleaseFinished, RepoTargetChoice, RollbackError, RollbackResult,
    UpdateFinished, VaultEnvError,
};
use crate::ui::{Ctx, widgets};

mod cards;
mod form;
mod history;
mod ota;
mod ota_cards;
mod ota_ops;
mod ota_rollback;
mod ota_run;
mod refresh;
mod report;
mod run;
mod wire;

#[derive(Clone)]
pub(crate) struct Running {
    pub(crate) active: bool,
    pub(crate) cancelling: bool,
    pub(crate) cancel: Option<crate::cancel::CancelHandle>,
}

#[derive(Clone)]
pub(crate) struct LocalError {
    pub(crate) code: &'static str,
    zh: String,
    en: String,
    hint_zh: Option<String>,
    hint_en: Option<String>,
}

impl LocalError {
    pub(crate) fn new(code: &'static str, zh: impl Into<String>, en: impl Into<String>) -> Self {
        Self {
            code,
            zh: zh.into(),
            en: en.into(),
            hint_zh: None,
            hint_en: None,
        }
    }

    pub(crate) fn with_hint(mut self, zh: &str, en: &str) -> Self {
        self.hint_zh = Some(zh.to_string());
        self.hint_en = Some(en.to_string());
        self
    }

    pub(crate) fn message(&self, lang: &str) -> &str {
        if lang == "en" { &self.en } else { &self.zh }
    }

    pub(crate) fn hint(&self, lang: &str) -> Option<&str> {
        let hint = if lang == "en" {
            self.hint_en.as_deref()
        } else {
            self.hint_zh.as_deref()
        };
        hint.filter(|value| !value.trim().is_empty())
    }
}

#[derive(Clone)]
pub(crate) enum ReleaseOutput {
    Vault(VaultEnvError),
    Local(LocalError),
    Run(Box<ReleaseFinished>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum UpdateOp {
    Manifest,
    Check,
}

#[derive(Clone)]
pub(crate) enum UpdateOutput {
    Vault(VaultEnvError),
    Local(LocalError),
    Run {
        op: UpdateOp,
        finished: Box<UpdateFinished>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum OtaOp {
    Manifest,
    Check,
    Rollback,
}

pub(crate) struct OtaRunning {
    pub(crate) active: bool,
    pub(crate) op: Option<OtaOp>,
}

#[derive(Clone)]
pub(crate) enum VersionOutput {
    Local(LocalError),
    RolledBack(RollbackResult),
    RollbackFailed(RollbackError),
}

pub(crate) struct OverrideRow {
    pub(crate) target: gtk::Entry,
    pub(crate) reference: gtk::Entry,
    pub(crate) row: gtk::Box,
}

pub(crate) struct ReleaseShared {
    pub(crate) ctx: Ctx,
    pub(crate) page: form::ReleasePage,
    pub(crate) selected: Rc<RefCell<Vec<String>>>,
    pub(crate) rendered: Rc<RefCell<Vec<RepoTargetChoice>>>,
    pub(crate) rendered_key: Rc<RefCell<String>>,
    pub(crate) rendered_project: Rc<RefCell<Option<PathBuf>>>,
    pub(crate) checkboxes: Rc<RefCell<Vec<(String, gtk::CheckButton)>>>,
    pub(crate) overrides: Rc<RefCell<Vec<OverrideRow>>>,
    pub(crate) suppress: Rc<Cell<bool>>,
    pub(crate) running: Rc<RefCell<Running>>,
    pub(crate) output: Rc<RefCell<Option<ReleaseOutput>>>,
}

pub(crate) struct OtaShared {
    pub(crate) ctx: Ctx,
    pub(crate) page: ota::OtaPage,
    pub(crate) rendered_project: Rc<RefCell<Option<PathBuf>>>,
    pub(crate) suppress: Rc<Cell<bool>>,
    pub(crate) list_suppress: Rc<Cell<bool>>,
    pub(crate) running: Rc<RefCell<OtaRunning>>,
    pub(crate) manifest_output: Rc<RefCell<Option<UpdateOutput>>>,
    pub(crate) check_output: Rc<RefCell<Option<UpdateOutput>>>,
    pub(crate) versions_output: Rc<RefCell<Option<VersionOutput>>>,
    pub(crate) versions: Rc<RefCell<Option<OtaVersions>>>,
    pub(crate) selected_version: Rc<RefCell<Option<OtaVersion>>>,
}

pub(crate) fn build(ctx: &Ctx) -> gtk::Widget {
    let root = widgets::vbox(10);
    root.set_margin_top(18);
    root.set_margin_bottom(24);
    root.set_margin_start(24);
    root.set_margin_end(24);
    root.set_hexpand(true);
    root.set_vexpand(true);

    let heading = widgets::heading("");
    ctx.bind_text_or(&heading, "release.title", "仓库与 OTA", "Repository & OTA");
    root.append(&heading);

    let tabs = widgets::hbox(0);
    tabs.add_css_class("linked");
    let repo_tab = gtk::ToggleButton::with_label("");
    ctx.bind_text_or(
        &repo_tab,
        "release.tab_repo",
        "仓库发布",
        "Repository release",
    );
    let ota_tab = gtk::ToggleButton::with_label("");
    ctx.bind_text_or(&ota_tab, "release.tab_ota", "OTA 更新", "OTA updates");
    ota_tab.set_group(Some(&repo_tab));
    repo_tab.set_active(true);
    tabs.append(&repo_tab);
    tabs.append(&ota_tab);
    root.append(&tabs);

    let stack = gtk::Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);

    let (repo_widget, page) = form::build(ctx);
    let release_shared = Rc::new(ReleaseShared {
        ctx: ctx.clone(),
        page,
        selected: Rc::new(RefCell::new(Vec::new())),
        rendered: Rc::new(RefCell::new(Vec::new())),
        rendered_key: Rc::new(RefCell::new(String::new())),
        rendered_project: Rc::new(RefCell::new(None)),
        checkboxes: Rc::new(RefCell::new(Vec::new())),
        overrides: Rc::new(RefCell::new(Vec::new())),
        suppress: Rc::new(Cell::new(false)),
        running: Rc::new(RefCell::new(Running {
            active: false,
            cancelling: false,
            cancel: None,
        })),
        output: Rc::new(RefCell::new(None)),
    });
    wire::wire(&release_shared);
    {
        let shared = release_shared.clone();
        ctx.register(move |state| refresh::refresh(&shared, state));
    }
    stack.add_named(&repo_widget, Some("repo"));

    let (ota_widget, ota_page) = ota::build(ctx);
    let ota_shared = Rc::new(OtaShared {
        ctx: ctx.clone(),
        page: ota_page,
        rendered_project: Rc::new(RefCell::new(None)),
        suppress: Rc::new(Cell::new(false)),
        list_suppress: Rc::new(Cell::new(false)),
        running: Rc::new(RefCell::new(OtaRunning {
            active: false,
            op: None,
        })),
        manifest_output: Rc::new(RefCell::new(None)),
        check_output: Rc::new(RefCell::new(None)),
        versions_output: Rc::new(RefCell::new(None)),
        versions: Rc::new(RefCell::new(None)),
        selected_version: Rc::new(RefCell::new(None)),
    });
    ota_run::wire(&ota_shared);
    {
        let shared = ota_shared.clone();
        ctx.register(move |state| ota_run::refresh(&shared, state));
    }
    stack.add_named(&ota_widget, Some("ota"));

    {
        let stack_tab = stack.clone();
        repo_tab.connect_toggled(move |btn| {
            if btn.is_active() {
                stack_tab.set_visible_child_name("repo");
            }
        });
    }
    {
        let stack_tab = stack.clone();
        ota_tab.connect_toggled(move |btn| {
            if btn.is_active() {
                stack_tab.set_visible_child_name("ota");
            }
        });
    }
    root.append(&stack);
    root.upcast()
}
