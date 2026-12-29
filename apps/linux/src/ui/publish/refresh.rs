//! 商店提审页刷新：项目/目标/渠道联动、材料模式与 locale、代码包信息、控件敏感度。

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::publish::{
    ChannelKind, DEFAULT_LOCALE, channel_state, channels_for_target, credential_ref,
    default_target, fallback_warning, format_bytes, inspect_package, locale_choices, locale_files,
    locate_package, locate_warning, normalize_locale, publish_stores, target_choices,
};
use crate::ui::AppState;

use super::{MaterialsChoice, Shared, output};

fn reconcile(
    cell: &Rc<RefCell<Option<String>>>,
    options: &[String],
    fallback: Option<String>,
) -> Option<String> {
    let mut current = cell.borrow_mut();
    if current
        .as_ref()
        .is_some_and(|value| options.iter().any(|option| option == value))
    {
        return current.clone();
    }
    *current = fallback;
    current.clone()
}

pub(crate) fn refresh_package_info(shared: &Shared, state: &AppState) {
    let page = &shared.page;
    let text = page.package_entry.text().trim().to_string();
    if text.is_empty() {
        page.package_info.set_text(&state.t_or(
            "publish.package_empty_hint",
            "留空时由 CLI 按默认位置查找 .rpk；目录载体请手动选择或自动定位。",
            "Leave empty to let the CLI locate .rpk in the default location; choose a directory explicitly for dir carriers.",
        ));
        page.package_warning.set_visible(false);
        return;
    }
    let path = PathBuf::from(&text);
    match inspect_package(&path) {
        Some(candidate) => {
            let kind = if candidate.is_dir {
                state.t_or("publish.package_dir", "目录", "Directory")
            } else {
                state.t_or("publish.package_file", "文件", "File")
            };
            let mut info = format!("{kind}: {}", candidate.path.display());
            if let Some(bytes) = candidate.bytes {
                info.push_str(&format!(" · {}", format_bytes(bytes)));
            }
            page.package_info.set_text(&info);
            let warning = if shared.package_manual.get() {
                None
            } else {
                shared
                    .package_auto
                    .borrow()
                    .as_ref()
                    .and_then(locate_warning)
            };
            match warning {
                Some(warning) => {
                    page.package_warning.set_text(&warning);
                    page.package_warning.set_visible(true);
                }
                None => page.package_warning.set_visible(false),
            }
        }
        None => {
            page.package_info.set_text(&format!(
                "{}: {}",
                state.t_or(
                    "publish.package_missing",
                    "代码包路径不存在",
                    "Package path does not exist"
                ),
                path.display()
            ));
            page.package_warning.set_visible(false);
        }
    }
}

pub(crate) fn refresh_page(shared: &Shared, state: &AppState) {
    let page = &shared.page;
    let project = state.project.as_ref();
    let has_project = project.is_some();
    page.empty_label.set_visible(!has_project);
    page.empty_label.set_text(&state.t_or(
        "publish.no_project",
        "请先打开工程。",
        "Open a project first.",
    ));

    let project_root = project.map(|project| project.root.clone());
    if *shared.rendered_project.borrow() != project_root {
        *shared.rendered_project.borrow_mut() = project_root.clone();
        *shared.selected_target.borrow_mut() = None;
        *shared.selected_channel.borrow_mut() = None;
        *shared.selected_materials.borrow_mut() = MaterialsChoice::MetadataDir;
        *shared.selected_locale.borrow_mut() = None;
        *shared.rendered_targets.borrow_mut() = Vec::new();
        *shared.rendered_channels.borrow_mut() = Vec::new();
        *shared.rendered_modes.borrow_mut() = Vec::new();
        *shared.rendered_modes_key.borrow_mut() = String::new();
        *shared.rendered_locales.borrow_mut() = (None, Vec::new());
        *shared.rendered_platform.borrow_mut() = None;
        shared.package_manual.set(false);
        *shared.package_auto.borrow_mut() = None;
        *shared.package_target.borrow_mut() = None;
        *shared.output.borrow_mut() = None;
        *shared.last_request.borrow_mut() = None;
        shared.suppress.set(true);
        page.appid_entry.set_text("");
        page.description_entry.set_text("");
        page.api_base_entry.set_text("");
        page.package_entry.set_text("");
        page.materials_entry.set_text("");
        page.version_entry.set_text(
            project
                .map(|project| project.summary.package_version.clone())
                .unwrap_or_default()
                .as_str(),
        );
        shared.suppress.set(false);
    }

    let catalog = state.targets_catalog.as_ref();
    let target_options = if let Some(project) = project {
        target_choices(catalog, &project.summary.declared_targets)
    } else {
        Vec::new()
    };
    let target = reconcile(
        &shared.selected_target,
        &target_options,
        default_target(&target_options),
    );
    if *shared.rendered_targets.borrow() != target_options {
        *shared.rendered_targets.borrow_mut() = target_options.clone();
        let labels: Vec<&str> = if target_options.is_empty() {
            vec!["—"]
        } else {
            target_options.iter().map(String::as_str).collect()
        };
        let index = target
            .as_ref()
            .and_then(|value| target_options.iter().position(|item| item == value))
            .unwrap_or(0) as u32;
        shared.suppress.set(true);
        page.target_dd
            .set_model(Some(&gtk::StringList::new(&labels)));
        page.target_dd.set_selected(index);
        shared.suppress.set(false);
    }

    let stores = project
        .map(|project| publish_stores(&project.config_path))
        .unwrap_or_default();
    let channel_options = target
        .as_ref()
        .map(|target| channels_for_target(catalog, target, &stores))
        .unwrap_or_default();
    let channel = reconcile(
        &shared.selected_channel,
        &channel_options,
        channel_options.first().cloned(),
    );
    if *shared.rendered_channels.borrow() != channel_options {
        *shared.rendered_channels.borrow_mut() = channel_options.clone();
        let labels: Vec<&str> = if channel_options.is_empty() {
            vec!["—"]
        } else {
            channel_options.iter().map(String::as_str).collect()
        };
        let index = channel
            .as_ref()
            .and_then(|value| channel_options.iter().position(|item| item == value))
            .unwrap_or(0) as u32;
        shared.suppress.set(true);
        page.channel_dd
            .set_model(Some(&gtk::StringList::new(&labels)));
        page.channel_dd.set_selected(index);
        shared.suppress.set(false);
    }

    let cs = channel_state(
        target.as_deref().unwrap_or(""),
        channel.as_deref().unwrap_or(""),
    );
    let platform = cs.metadata_platform;
    let modes_key = format!(
        "{}|{}",
        state.lang(),
        platform.map(|value| value.id()).unwrap_or("-")
    );
    if *shared.rendered_modes_key.borrow() != modes_key {
        let mut options: Vec<MaterialsChoice> = Vec::new();
        let mut labels: Vec<String> = Vec::new();
        if platform.is_some() {
            options.push(MaterialsChoice::MetadataDir);
            labels.push(state.t_or(
                "publish.mode_metadata_dir",
                "商店材料目录（--metadata-dir）",
                "Store metadata directory (--metadata-dir)",
            ));
        }
        options.push(MaterialsChoice::MaterialsFile);
        labels.push(state.t_or(
            "publish.mode_materials_file",
            "材料 JSON 文件（--materials）",
            "Materials JSON file (--materials)",
        ));
        options.push(MaterialsChoice::None);
        labels.push(state.t_or("publish.mode_none", "不使用材料", "No materials"));
        let mut choice = *shared.selected_materials.borrow();
        let prev_platform = *shared.rendered_platform.borrow();
        if platform.is_some() && prev_platform.is_none() && choice == MaterialsChoice::None {
            choice = MaterialsChoice::MetadataDir;
        }
        if !options.contains(&choice) {
            choice = if platform.is_some() {
                MaterialsChoice::MetadataDir
            } else {
                MaterialsChoice::None
            };
        }
        *shared.selected_materials.borrow_mut() = choice;
        let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        let index = options.iter().position(|item| *item == choice).unwrap_or(0) as u32;
        shared.suppress.set(true);
        page.materials_dd
            .set_model(Some(&gtk::StringList::new(&refs)));
        page.materials_dd.set_selected(index);
        shared.suppress.set(false);
        *shared.rendered_modes.borrow_mut() = options;
        *shared.rendered_modes_key.borrow_mut() = modes_key;
    }
    *shared.rendered_platform.borrow_mut() = platform;

    let meta_root = project_root
        .as_ref()
        .map(|root| root.join("store").join("metadata"));
    if let (Some(platform), Some(root)) = (platform, meta_root.as_ref()) {
        let choices = locale_choices(root, platform);
        let current = shared.selected_locale.borrow().clone();
        let chosen = current
            .as_ref()
            .and_then(|locale| {
                let key = normalize_locale(locale);
                choices
                    .iter()
                    .find(|choice| normalize_locale(choice) == key)
                    .cloned()
            })
            .or_else(|| choices.first().cloned());
        *shared.selected_locale.borrow_mut() = chosen.clone();
        if *shared.rendered_locales.borrow() != (Some(platform), choices.clone()) {
            let labels: Vec<&str> = choices.iter().map(String::as_str).collect();
            let index = chosen
                .as_ref()
                .and_then(|value| choices.iter().position(|choice| choice == value))
                .unwrap_or(0) as u32;
            shared.suppress.set(true);
            page.locale_dd
                .set_model(Some(&gtk::StringList::new(&labels)));
            page.locale_dd.set_selected(index);
            shared.suppress.set(false);
            *shared.rendered_locales.borrow_mut() = (Some(platform), choices);
        }
        let locale = chosen.unwrap_or_else(|| DEFAULT_LOCALE.to_string());
        page.metadata_hint.set_text(&format!(
            "{}: {} · {}/{}.toml",
            state.t_or(
                "publish.metadata_dir",
                "商店材料目录",
                "Store metadata directory"
            ),
            root.display(),
            platform.id(),
            normalize_locale(&locale)
        ));
        let files = locale_files(root, platform);
        match fallback_warning(&locale, &files) {
            Some(warning) => {
                page.fallback_label.set_text(&warning);
                page.fallback_label.set_visible(true);
            }
            None => page.fallback_label.set_visible(false),
        }
    } else {
        *shared.rendered_locales.borrow_mut() = (None, Vec::new());
        page.metadata_hint.set_text("");
        page.fallback_label.set_visible(false);
    }

    if *shared.package_target.borrow() != target {
        *shared.package_target.borrow_mut() = target.clone();
        shared.package_manual.set(false);
        *shared.package_auto.borrow_mut() = None;
    }
    if !shared.package_manual.get() {
        let candidate = match (project_root.as_ref(), target.as_deref()) {
            (Some(root), Some(target)) if !target.is_empty() => locate_package(root, target),
            _ => None,
        };
        let text = candidate
            .as_ref()
            .map(|item| item.path.display().to_string())
            .unwrap_or_default();
        if page.package_entry.text().as_str() != text {
            shared.suppress.set(true);
            page.package_entry.set_text(&text);
            shared.suppress.set(false);
        }
        *shared.package_auto.borrow_mut() = candidate;
    }
    refresh_package_info(shared, state);

    match cs.kind {
        ChannelKind::Submittable => page.channel_notice.set_visible(false),
        ChannelKind::QuickAppConsole => {
            let title = state.t_or(
                "publish.quickapp_unavailable",
                "快应用联盟商店提审客户端尚未接入，请在网页控制台人工提交。",
                "QuickApp Union Store publishing is not wired yet; submit manually in the web console.",
            );
            let detail = state.t_or(
                "publish.quickapp_detail",
                "CLI 无默认端点，请显式填写 --api-base；可先用 dry-run 预演，代码包定位与回执查看仍可用。",
                "The CLI has no default endpoint; fill --api-base explicitly. Dry-run, package locate and receipts remain available.",
            );
            page.channel_notice.set_text(&format!("{title}\n{detail}"));
            page.channel_notice.set_visible(true);
        }
        ChannelKind::OemPlaceholder => {
            let text = state.t_or(
                "publish.oem_unavailable",
                "OEM / 车厂渠道（占位 Publisher）需要车厂凭据引用，真实提交会返回 E_PUB_0006；可先用 dry-run 预演输入，或前往「签名与凭据」准备车厂凭据并查阅文档。",
                "OEM / vehicle channels (placeholder publisher) need vehicle credential references; real submit returns E_PUB_0006. Use dry-run, or prepare OEM credentials on Signing & Credentials and check the docs.",
            );
            page.channel_notice.set_text(&text);
            page.channel_notice.set_visible(true);
        }
        ChannelKind::Unsupported => {
            if channel.is_none() {
                page.channel_notice.set_text(&state.t_or(
                    "publish.no_channel",
                    "请选择目标与渠道。",
                    "Choose a target and channel.",
                ));
                page.channel_notice.set_visible(has_project);
            } else {
                page.channel_notice.set_text(&state.t_or(
                    "publish.unsupported_channel",
                    "该渠道未接入 CLI 提审客户端（E_PUBLISH_0002），请在对应网页控制台人工提交。",
                    "This channel has no CLI publish client (E_PUBLISH_0002); submit manually in its web console.",
                ));
                page.channel_notice.set_visible(true);
            }
        }
    }

    match cs.credential {
        Some(spec) => {
            let reference = credential_ref(spec.env_var);
            let text = if state.lang() == "zh" {
                format!(
                    "凭据档案：{} · 命令引用：{} · 注入变量：{}（系统钥匙串 → sidecar extra_env）",
                    spec.profile, reference, spec.env_var
                )
            } else {
                format!(
                    "Credential profile: {} · Command reference: {} · Injected variable: {} (system keychain → sidecar extra_env)",
                    spec.profile, reference, spec.env_var
                )
            };
            page.credential_label.set_text(&text);
            page.signing_btn.set_visible(true);
        }
        None => {
            page.credential_label.set_text(&state.t_or(
                "publish.no_credential",
                "该渠道未定义发布凭据档案。",
                "No publish credential profile is defined for this channel.",
            ));
            page.signing_btn.set_visible(false);
        }
    }

    let api_hint = if cs.requires_api_base {
        state.t_or(
            "publish.api_base_required",
            "快应用联盟商店必填且无默认域名：请显式填写 API 端点 URL。",
            "Required for QuickApp Union Store and has no default domain: enter the API endpoint URL explicitly.",
        )
    } else {
        state.t_or(
            "publish.api_base_optional",
            "可选：显式注入平台 API 端点（无默认值）。",
            "Optional: explicitly set the platform API endpoint (no default).",
        )
    };
    page.api_base_hint.set_text(&api_hint);

    let choice = *shared.selected_materials.borrow();
    page.metadata_box
        .set_visible(choice == MaterialsChoice::MetadataDir);
    page.materials_box
        .set_visible(choice == MaterialsChoice::MaterialsFile);

    update_controls(shared);
    output::render(shared);
}

pub(crate) fn update_controls(shared: &Shared) {
    let page = &shared.page;
    let state = shared.ctx.state.borrow();
    let active = shared.running.borrow().active;
    let cancelling = shared.running.borrow().cancelling;
    let has_project = state.project.is_some();
    let target = shared.selected_target.borrow().clone().unwrap_or_default();
    let channel = shared.selected_channel.borrow().clone().unwrap_or_default();
    let cs = channel_state(&target, &channel);
    let editable = has_project && !active;
    page.target_dd
        .set_sensitive(editable && !shared.rendered_targets.borrow().is_empty());
    page.channel_dd
        .set_sensitive(editable && !shared.rendered_channels.borrow().is_empty());
    page.appid_entry.set_sensitive(editable);
    page.version_entry.set_sensitive(editable);
    page.description_entry.set_sensitive(editable);
    page.package_entry.set_sensitive(editable);
    page.package_btn.set_sensitive(editable);
    page.choose_file_btn.set_sensitive(editable);
    page.choose_dir_btn.set_sensitive(editable);
    page.api_base_entry.set_sensitive(editable);
    page.materials_dd.set_sensitive(editable);
    page.locale_dd
        .set_sensitive(editable && cs.metadata_platform.is_some());
    page.edit_metadata_btn
        .set_sensitive(editable && cs.metadata_platform.is_some());
    page.materials_entry.set_sensitive(editable);
    page.materials_choose_btn.set_sensitive(editable);
    let has_channel = !target.is_empty() && !channel.is_empty();
    let metadata_mode = *shared.selected_materials.borrow() == MaterialsChoice::MetadataDir;
    page.check_btn
        .set_sensitive(editable && has_channel && cs.metadata_platform.is_some() && metadata_mode);
    page.dry_run_btn
        .set_sensitive(editable && has_channel && cs.dry_run_enabled);
    page.submit_btn
        .set_sensitive(editable && has_channel && cs.submit_enabled);
    page.cancel_btn
        .set_sensitive(active && !cancelling && shared.running.borrow().cancel.is_some());
    let has_last = shared.last_request.borrow().is_some();
    page.rerun_btn.set_visible(has_last);
    page.rerun_note.set_visible(has_last);
    page.rerun_btn
        .set_sensitive(has_project && !active && has_last);
}
