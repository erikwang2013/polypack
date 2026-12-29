//! OTA 页事件绑定与运行：清单生成、清单校验（run_json + Vault 注入）、版本扫描与回滚。

use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::release::{DEFAULT_CHANNEL, DEFAULT_UPDATES_DIR, list_versions};
use crate::ui::{AppState, widgets};

use super::OtaShared;
use super::ota_cards;

pub(super) fn resolve(root: &Path, value: &str) -> PathBuf {
    let path = PathBuf::from(value.trim());
    if path.is_absolute() {
        path
    } else {
        root.join(path)
    }
}

fn choose_file(shared: &Rc<OtaShared>, entry: gtk::Entry, zh: &'static str, en: &'static str) {
    let chooser = gtk::FileDialog::new();
    chooser.set_title(&shared.ctx.t_or("release.choose_file_title", zh, en));
    chooser.set_modal(true);
    let shared_pick = shared.clone();
    chooser.open(
        Some(&shared_pick.ctx.window),
        None::<&adw::gio::Cancellable>,
        move |result| {
            if let Ok(file) = result
                && let Some(path) = file.path()
            {
                entry.set_text(&path.display().to_string());
            }
        },
    );
}

fn choose_folder(shared: &Rc<OtaShared>, entry: gtk::Entry) {
    let chooser = gtk::FileDialog::new();
    chooser.set_title(&shared.ctx.t_or(
        "release.choose_package_dir_title",
        "选择包目录",
        "Choose package directory",
    ));
    chooser.set_modal(true);
    let shared_pick = shared.clone();
    chooser.select_folder(
        Some(&shared_pick.ctx.window),
        None::<&adw::gio::Cancellable>,
        move |result| {
            if let Ok(file) = result
                && let Some(path) = file.path()
            {
                entry.set_text(&path.display().to_string());
            }
        },
    );
}

pub(crate) fn wire(shared: &Rc<OtaShared>) {
    {
        let shared_btn = shared.clone();
        let entry = shared.page.package_entry.clone();
        shared.page.package_btn.connect_clicked(move |_| {
            choose_folder(&shared_btn, entry.clone());
        });
    }
    {
        let shared_btn = shared.clone();
        let entry = shared.page.artifact_sig_entry.clone();
        shared.page.artifact_sig_btn.connect_clicked(move |_| {
            choose_file(
                &shared_btn,
                entry.clone(),
                "选择产物签名",
                "Choose artifact signature",
            );
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.generate_btn.connect_clicked(move |_| {
            super::ota_ops::generate_clicked(&shared_btn);
        });
    }
    {
        let shared_btn = shared.clone();
        let entry = shared.page.check_manifest_entry.clone();
        shared.page.check_manifest_btn.connect_clicked(move |_| {
            choose_file(
                &shared_btn,
                entry.clone(),
                "选择清单 JSON",
                "Choose manifest JSON",
            );
        });
    }
    {
        let shared_btn = shared.clone();
        let entry = shared.page.check_sig_entry.clone();
        shared.page.check_sig_btn.connect_clicked(move |_| {
            choose_file(
                &shared_btn,
                entry.clone(),
                "选择签名文件",
                "Choose signature file",
            );
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.check_btn.connect_clicked(move |_| {
            super::ota_ops::check_clicked(&shared_btn);
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.reload_btn.connect_clicked(move |_| {
            shared_btn.ctx.refresh();
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.updates_entry.connect_activate(move |_| {
            shared_btn.ctx.refresh();
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.channel_browse_entry.connect_activate(move |_| {
            shared_btn.ctx.refresh();
        });
    }
    {
        let shared_sel = shared.clone();
        shared
            .page
            .versions_list
            .connect_row_selected(move |_, row| {
                if shared_sel.list_suppress.get() {
                    return;
                }
                let picked = row.and_then(|row| {
                    let index = row.index() as usize;
                    shared_sel
                        .versions
                        .borrow()
                        .as_ref()
                        .and_then(|versions| versions.versions.get(index).cloned())
                });
                *shared_sel.selected_version.borrow_mut() = picked;
                update_controls(&shared_sel);
            });
    }
    {
        let shared_btn = shared.clone();
        shared.page.rollback_btn.connect_clicked(move |_| {
            super::ota_rollback::rollback_clicked(&shared_btn);
        });
    }
}

pub(crate) fn refresh(shared: &Rc<OtaShared>, state: &AppState) {
    let root = state.project.as_ref().map(|project| project.root.clone());
    if *shared.rendered_project.borrow() != root {
        *shared.rendered_project.borrow_mut() = root.clone();
        if root.is_some() {
            shared.suppress.set(true);
            shared.page.updates_entry.set_text(DEFAULT_UPDATES_DIR);
            shared.page.channel_browse_entry.set_text(DEFAULT_CHANNEL);
            shared.suppress.set(false);
        }
        *shared.versions_output.borrow_mut() = None;
        *shared.selected_version.borrow_mut() = None;
    }
    refresh_versions(shared);
    update_controls(shared);
    ota_cards::render_manifest(shared);
    ota_cards::render_check(shared);
    ota_cards::render_versions_output(shared);
}

fn refresh_versions(shared: &Rc<OtaShared>) {
    let page = &shared.page;
    let prev = shared
        .selected_version
        .borrow()
        .clone()
        .map(|version| version.manifest);
    let root = shared
        .ctx
        .state
        .borrow()
        .project
        .as_ref()
        .map(|project| project.root.clone());
    shared.list_suppress.set(true);
    widgets::clear_list(&page.versions_list);
    *shared.versions.borrow_mut() = None;
    *shared.selected_version.borrow_mut() = None;
    page.versions_errors.set_text("");
    page.versions_errors.set_visible(false);
    let Some(root) = root else {
        page.versions_empty.set_text(&shared.ctx.t_or(
            "release.open_project_first",
            "请先打开工程。",
            "Open a project first.",
        ));
        page.versions_empty.set_visible(true);
        shared.list_suppress.set(false);
        return;
    };
    let updates_text = page.updates_entry.text().trim().to_string();
    let updates_root = if updates_text.is_empty() {
        root.join(DEFAULT_UPDATES_DIR)
    } else {
        resolve(&root, &updates_text)
    };
    let channel_text = page.channel_browse_entry.text().trim().to_string();
    let channel = if channel_text.is_empty() {
        DEFAULT_CHANNEL.to_string()
    } else {
        channel_text
    };
    let result = list_versions(&updates_root, &channel);
    let lang = shared.ctx.state.borrow().lang().to_string();
    page.versions_errors
        .set_text(&crate::ui::diagnostics::scrub(
            &shared.ctx,
            &result.errors.join("\n"),
        ));
    page.versions_errors.set_visible(!result.errors.is_empty());
    if result.versions.is_empty() {
        page.versions_empty.set_text(&format!(
            "{}: {}",
            shared.ctx.t_or(
                "release.no_versions",
                "该渠道目录暂无版本副本（<version>.json）。",
                "No version copies (<version>.json) in this channel directory.",
            ),
            crate::ui::diagnostics::scrub(&shared.ctx, &result.channel_dir.to_string_lossy())
        ));
        page.versions_empty.set_visible(true);
    } else {
        page.versions_empty.set_visible(false);
    }
    for version in &result.versions {
        page.versions_list
            .append(&ota_cards::version_row(&shared.ctx, version, &lang));
    }
    *shared.versions.borrow_mut() = Some(result);
    if let Some(prev_path) = prev {
        let found = shared.versions.borrow().as_ref().and_then(|versions| {
            versions
                .versions
                .iter()
                .enumerate()
                .find(|(_, version)| version.manifest == prev_path)
                .map(|(index, version)| (index as i32, version.clone()))
        });
        if let Some((index, version)) = found {
            *shared.selected_version.borrow_mut() = Some(version);
            if let Some(row) = page.versions_list.row_at_index(index) {
                page.versions_list.select_row(Some(&row));
            }
        }
    }
    shared.list_suppress.set(false);
}

pub(crate) fn update_controls(shared: &Rc<OtaShared>) {
    let page = &shared.page;
    let ctx = &shared.ctx;
    let has_project = ctx.state.borrow().project.is_some();
    let (active, _op) = {
        let running = shared.running.borrow();
        (running.active, running.op)
    };
    let editable = !active;
    page.channel_entry.set_sensitive(editable);
    page.version_entry.set_sensitive(editable);
    page.platform_dd.set_sensitive(editable);
    page.arch_dd.set_sensitive(editable);
    page.base_url_entry.set_sensitive(editable);
    page.notes_entry.set_sensitive(editable);
    page.package_entry.set_sensitive(editable);
    page.package_btn.set_sensitive(editable);
    page.artifact_entry.set_sensitive(editable);
    page.artifact_sig_entry.set_sensitive(editable);
    page.artifact_sig_btn.set_sensitive(editable);
    page.pub_date_entry.set_sensitive(editable);
    page.output_entry.set_sensitive(editable);
    page.cred_entry.set_sensitive(editable);
    page.check_manifest_entry.set_sensitive(editable);
    page.check_manifest_btn.set_sensitive(editable);
    page.check_sig_entry.set_sensitive(editable);
    page.check_sig_btn.set_sensitive(editable);
    page.trust_root_entry.set_sensitive(editable);
    page.updates_entry.set_sensitive(editable);
    page.channel_browse_entry.set_sensitive(editable);
    page.generate_btn.set_sensitive(has_project && !active);
    page.check_btn.set_sensitive(has_project && !active);
    page.reload_btn.set_sensitive(!active);
    let selected = shared.selected_version.borrow().clone();
    let hint = if active {
        ctx.t_or("release.running", "正在运行…", "Running…")
    } else {
        match &selected {
            None => ctx.t_or(
                "release.select_version_hint",
                "选择一个旧版本以回滚（需与 .sig 同目录）。",
                "Select an old version to roll back (its .sig must exist alongside).",
            ),
            Some(version) if version.is_latest => ctx.t_or(
                "release.already_latest",
                "所选版本已是当前 latest.json。",
                "The selected version is already latest.json.",
            ),
            Some(version) if !version.has_signature => ctx.t_or(
                "release.sig_missing_hint",
                "所选版本缺少 .sig，无法回滚（签名随字节复用）。",
                "The selected version has no .sig and cannot be rolled back (signature bytes are reused).",
            ),
            Some(version) => {
                let name = version
                    .manifest
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_default();
                if ctx.state.borrow().lang() == "en" {
                    format!("Will copy {name} and .sig bytes to latest.json / latest.json.sig.")
                } else {
                    format!("将把 {name} 与 .sig 字节复制为 latest.json / latest.json.sig。")
                }
            }
        }
    };
    page.selection_hint.set_text(&hint);
    let can_rollback = has_project
        && !active
        && selected
            .as_ref()
            .is_some_and(|version| !version.is_latest && version.has_signature);
    page.rollback_btn.set_sensitive(can_rollback);
}
