//! 商店提审表单 → 本地 LastRun 参数收集与校验。

use std::path::PathBuf;

use adw::prelude::*;
use libadwaita as adw;

use crate::publish::{
    DEFAULT_LOCALE, E_PUBLISH_0001, MaterialsMode, PublishArgsInput, build_publish_args,
    channel_state,
};

use super::{LastRun, LocalError, MaterialsChoice, RunKind, Shared};

pub(super) fn build_last_run(shared: &Shared, dry_run: bool) -> Result<LastRun, LocalError> {
    let state = shared.ctx.state.borrow();
    let project = state.project.as_ref().ok_or_else(|| {
        LocalError::new(E_PUBLISH_0001, "请先打开工程。", "Open a project first.")
    })?;
    let page = &shared.page;
    let target = shared
        .selected_target
        .borrow()
        .clone()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| LocalError::new(E_PUBLISH_0001, "请选择目标。", "Choose a target."))?;
    let channel = shared
        .selected_channel
        .borrow()
        .clone()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| LocalError::new(E_PUBLISH_0001, "请选择渠道。", "Choose a channel."))?;
    let cs = channel_state(&target, &channel);
    let appid = page.appid_entry.text().trim().to_string();
    if appid.is_empty() {
        return Err(LocalError::new(
            E_PUBLISH_0001,
            "请填写 appid。",
            "Enter the appid.",
        ));
    }
    let version = page.version_entry.text().trim().to_string();
    if version.is_empty() {
        return Err(LocalError::new(
            E_PUBLISH_0001,
            "请填写版本。",
            "Enter the version.",
        ));
    }
    let api_base = page.api_base_entry.text().trim().to_string();
    if cs.requires_api_base && api_base.is_empty() {
        return Err(LocalError::new(
            E_PUBLISH_0001,
            "快应用联盟商店必须显式填写 --api-base（CLI 无默认端点）。",
            "QuickApp Union Store requires an explicit --api-base (no default endpoint).",
        )
        .with_hint(
            "可用 dry-run 验证端点与输入；正式提交仍请在网页控制台人工完成。",
            "Use dry-run to validate the endpoint and inputs; submit manually in the web console.",
        ));
    }
    let package_text = page.package_entry.text().trim().to_string();
    let package = if package_text.is_empty() {
        None
    } else {
        let path = PathBuf::from(&package_text);
        if !path.exists() {
            return Err(LocalError::new(
                E_PUBLISH_0001,
                format!("代码包路径不存在：{}", path.display()),
                format!("Package path does not exist: {}", path.display()),
            ));
        }
        Some(path)
    };
    let materials = match *shared.selected_materials.borrow() {
        MaterialsChoice::None => MaterialsMode::None,
        MaterialsChoice::MetadataDir => {
            if cs.metadata_platform.is_none() {
                return Err(LocalError::new(
                    E_PUBLISH_0001,
                    "当前渠道不支持 --metadata-dir（仅微信 / 支付宝）。",
                    "This channel does not support --metadata-dir (WeChat / Alipay only).",
                ));
            }
            let locale = shared
                .selected_locale
                .borrow()
                .clone()
                .unwrap_or_else(|| DEFAULT_LOCALE.to_string());
            MaterialsMode::MetadataDir {
                root: project.root.join("store").join("metadata"),
                locale,
            }
        }
        MaterialsChoice::MaterialsFile => {
            let text = page.materials_entry.text().trim().to_string();
            if text.is_empty() {
                return Err(LocalError::new(
                    E_PUBLISH_0001,
                    "请选择材料 JSON 文件或改用其他材料模式。",
                    "Choose a materials JSON file or another materials mode.",
                ));
            }
            let path = PathBuf::from(&text);
            if !path.is_file() {
                return Err(LocalError::new(
                    E_PUBLISH_0001,
                    format!("材料文件不存在：{}", path.display()),
                    format!("Materials file does not exist: {}", path.display()),
                ));
            }
            MaterialsMode::MaterialsFile { path }
        }
    };
    let spec = cs.credential.ok_or_else(|| {
        LocalError::new(
            E_PUBLISH_0001,
            "当前渠道没有可用的发布凭据档案。",
            "No publish credential profile for this channel.",
        )
    })?;
    let input = PublishArgsInput {
        config: project.config_path.clone(),
        target: target.clone(),
        channel: channel.clone(),
        appid: appid.clone(),
        version: version.clone(),
        description: page.description_entry.text().trim().to_string(),
        package,
        credential_env: Some(spec.env_var.to_string()),
        materials,
        api_base: if api_base.is_empty() {
            None
        } else {
            Some(api_base)
        },
        dry_run,
    };
    let args = build_publish_args(&input);
    Ok(LastRun {
        kind: if dry_run {
            RunKind::DryRun
        } else {
            RunKind::Submit
        },
        args,
        cwd: project.root.clone(),
        profile: spec.profile.to_string(),
        channel,
        appid,
        version,
        root: project.root.clone(),
    })
}
