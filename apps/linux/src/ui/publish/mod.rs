//! 商店提审页：服务层状态与事件绑定、表单/运行/输出/材料编辑/回执历史组合。
//!
//! 凭据只从系统钥匙串经 sidecar `extra_env` 注入；界面只展示档案名、环境变量名与字段名。

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::gtk;
use libadwaita as adw;

use crate::publish::{CredentialError, PackageCandidate, Platform, PublishFinished};
use crate::ui::Ctx;

mod cards;
mod form;
mod history;
mod meta;
mod meta_dialog;
mod output;
mod refresh;
mod result;
mod run;
mod run_input;
mod wire;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MaterialsChoice {
    MetadataDir,
    MaterialsFile,
    None,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunKind {
    DryRun,
    Submit,
    CheckMetadata,
}

pub(crate) struct Running {
    pub(crate) active: bool,
    pub(crate) cancelling: bool,
    pub(crate) cancel: Option<crate::cancel::CancelHandle>,
}

#[derive(Clone)]
pub(crate) struct LastRun {
    pub(crate) kind: RunKind,
    pub(crate) args: Vec<String>,
    pub(crate) cwd: PathBuf,
    pub(crate) profile: String,
    pub(crate) channel: String,
    pub(crate) appid: String,
    pub(crate) version: String,
    pub(crate) root: PathBuf,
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
        LocalError {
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
pub(crate) enum OutputView {
    Credential(CredentialError),
    Local(LocalError),
    Run {
        kind: RunKind,
        finished: Box<PublishFinished>,
    },
}

#[derive(Clone)]
pub(crate) struct Shared {
    pub(crate) ctx: Ctx,
    pub(crate) page: form::PageWidgets,
    pub(crate) selected_target: Rc<RefCell<Option<String>>>,
    pub(crate) selected_channel: Rc<RefCell<Option<String>>>,
    pub(crate) selected_materials: Rc<RefCell<MaterialsChoice>>,
    pub(crate) selected_locale: Rc<RefCell<Option<String>>>,
    pub(crate) rendered_targets: Rc<RefCell<Vec<String>>>,
    pub(crate) rendered_channels: Rc<RefCell<Vec<String>>>,
    pub(crate) rendered_modes: Rc<RefCell<Vec<MaterialsChoice>>>,
    pub(crate) rendered_modes_key: Rc<RefCell<String>>,
    pub(crate) rendered_locales: Rc<RefCell<(Option<Platform>, Vec<String>)>>,
    pub(crate) rendered_platform: Rc<RefCell<Option<Platform>>>,
    pub(crate) rendered_project: Rc<RefCell<Option<PathBuf>>>,
    pub(crate) suppress: Rc<Cell<bool>>,
    pub(crate) package_manual: Rc<Cell<bool>>,
    pub(crate) package_auto: Rc<RefCell<Option<PackageCandidate>>>,
    pub(crate) package_target: Rc<RefCell<Option<String>>>,
    pub(crate) running: Rc<RefCell<Running>>,
    pub(crate) output: Rc<RefCell<Option<OutputView>>>,
    pub(crate) last_request: Rc<RefCell<Option<LastRun>>>,
}

pub(crate) fn build(ctx: &Ctx) -> gtk::Widget {
    let (widget, page) = form::build(ctx);
    let shared = Shared {
        ctx: ctx.clone(),
        page,
        selected_target: Rc::new(RefCell::new(None)),
        selected_channel: Rc::new(RefCell::new(None)),
        selected_materials: Rc::new(RefCell::new(MaterialsChoice::MetadataDir)),
        selected_locale: Rc::new(RefCell::new(None)),
        rendered_targets: Rc::new(RefCell::new(Vec::new())),
        rendered_channels: Rc::new(RefCell::new(Vec::new())),
        rendered_modes: Rc::new(RefCell::new(Vec::new())),
        rendered_modes_key: Rc::new(RefCell::new(String::new())),
        rendered_locales: Rc::new(RefCell::new((None, Vec::new()))),
        rendered_platform: Rc::new(RefCell::new(None)),
        rendered_project: Rc::new(RefCell::new(None)),
        suppress: Rc::new(Cell::new(false)),
        package_manual: Rc::new(Cell::new(false)),
        package_auto: Rc::new(RefCell::new(None)),
        package_target: Rc::new(RefCell::new(None)),
        running: Rc::new(RefCell::new(Running {
            active: false,
            cancelling: false,
            cancel: None,
        })),
        output: Rc::new(RefCell::new(None)),
        last_request: Rc::new(RefCell::new(None)),
    };
    wire::wire(&shared);
    let shared_refresh = shared.clone();
    ctx.register(move |state| refresh::refresh_page(&shared_refresh, state));
    widget
}
