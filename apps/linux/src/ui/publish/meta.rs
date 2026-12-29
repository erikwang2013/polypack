//! 商店材料编辑器对话框：平台/locale 切换、字段计数、截图选择、校验保存与 CLI 材料校验。

use std::cell::{Cell, RefCell};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

use adw::gio::prelude::FileExt;
use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::publish::metadata_validate::{copy_screenshot, screenshots_dir_checked};
use crate::publish::{
    CHANNEL_ALIPAY, CHANNEL_WECHAT, DEFAULT_LOCALE, MetadataDoc, MetadataSaveError, Platform,
    build_check_metadata_args, fallback_warning, length_units, load_locale_doc, locale_choices,
    locale_files, normalize_locale, save_validated, validate_metadata_dir,
};
use crate::ui::{Ctx, spawn_job, widgets};

use super::meta_dialog::rules_text;

#[derive(Clone)]
pub(super) struct Meta {
    pub(super) ctx: Ctx,
    pub(super) zh: bool,
    pub(super) config_path: PathBuf,
    pub(super) root: PathBuf,
    pub(super) platform: Rc<Cell<Platform>>,
    pub(super) locale: Rc<RefCell<String>>,
    pub(super) screenshots: Rc<RefCell<Vec<String>>>,
    pub(super) platform_dd: gtk::DropDown,
    pub(super) locale_dd: gtk::DropDown,
    pub(super) rendered_locales: Rc<RefCell<Vec<String>>>,
    pub(super) title_entry: gtk::Entry,
    pub(super) short_entry: gtk::Entry,
    pub(super) full_view: gtk::TextView,
    pub(super) keywords_entry: gtk::Entry,
    pub(super) privacy_entry: gtk::Entry,
    pub(super) support_entry: gtk::Entry,
    pub(super) screenshots_box: gtk::Box,
    pub(super) screenshots_count: gtk::Label,
    pub(super) title_counter: gtk::Label,
    pub(super) short_counter: gtk::Label,
    pub(super) full_counter: gtk::Label,
    pub(super) keywords_counter: gtk::Label,
    pub(super) rules_label: gtk::Label,
    pub(super) violations_label: gtk::Label,
    pub(super) fallback_label: gtk::Label,
    pub(super) message: gtk::Label,
    pub(super) check_btn: gtk::Button,
    pub(super) save_btn: gtk::Button,
    pub(super) add_shot_btn: gtk::Button,
    pub(super) blocked: Rc<Cell<bool>>,
    pub(super) suppress: Rc<Cell<bool>>,
    pub(super) on_saved: Rc<dyn Fn(String)>,
}

impl Meta {
    fn collect_doc(&self) -> MetadataDoc {
        let buffer = self.full_view.buffer();
        let full = buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), false)
            .to_string();
        let keywords: Vec<String> = self
            .keywords_entry
            .text()
            .split([',', '，'])
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_string)
            .collect();
        MetadataDoc {
            schema: Some(1),
            title: self.title_entry.text().trim().to_string(),
            short_description: self.short_entry.text().trim().to_string(),
            full_description: full.trim().to_string(),
            keywords,
            screenshots: self.screenshots.borrow().clone(),
            privacy_url: self.privacy_entry.text().trim().to_string(),
            support_url: self.support_entry.text().trim().to_string(),
        }
    }

    fn set_message(&self, text: &str, error: bool) {
        for class in ["error", "success"] {
            self.message.remove_css_class(class);
        }
        self.message
            .add_css_class(if error { "error" } else { "success" });
        let text = crate::ui::diagnostics::scrub(&self.ctx, text);
        self.message.set_text(&text);
        self.message.set_visible(!text.is_empty());
    }

    fn apply_doc(&self, doc: &MetadataDoc) {
        self.suppress.set(true);
        self.title_entry.set_text(&doc.title);
        self.short_entry.set_text(&doc.short_description);
        widgets::set_buffer_text(&self.full_view, &doc.full_description);
        self.keywords_entry.set_text(&doc.keywords.join(", "));
        self.privacy_entry.set_text(&doc.privacy_url);
        self.support_entry.set_text(&doc.support_url);
        *self.screenshots.borrow_mut() = doc.screenshots.clone();
        self.suppress.set(false);
        self.rebuild_screenshots();
        self.update_live();
    }

    pub(super) fn update_live(&self) {
        let platform = self.platform.get();
        let rules = platform.rules();
        let doc = self.collect_doc();
        let locale = self.locale.borrow().clone();
        self.title_counter.set_text(&format!(
            "{} / {}–{}",
            length_units(&doc.title),
            rules.title.0,
            rules.title.1
        ));
        self.short_counter.set_text(&format!(
            "{} / {}–{}",
            length_units(&doc.short_description),
            rules.short_description.0,
            rules.short_description.1
        ));
        self.full_counter.set_text(&format!(
            "{} / {}–{}",
            length_units(&doc.full_description),
            rules.full_description.0,
            rules.full_description.1
        ));
        self.keywords_counter.set_text(&format!(
            "{} / {}–{}",
            doc.keywords.len(),
            rules.keyword_items.0,
            rules.keyword_items.1
        ));
        self.screenshots_count.set_text(&format!(
            "{} / {}–{}",
            doc.screenshots.len(),
            rules.screenshots_min,
            rules.screenshots_max
        ));
        self.rules_label.set_text(&rules_text(platform, self.zh));
        let violations = if self.blocked.get() {
            validate_metadata_dir(&self.root, platform)
        } else {
            crate::publish::metadata_set::validate_set(&self.root, platform, Some((&locale, &doc)))
        };
        if violations.is_empty() {
            self.violations_label.set_text(if self.zh {
                "校验通过"
            } else {
                "Validation passed"
            });
        } else {
            let lines: Vec<String> = violations
                .iter()
                .map(|violation| {
                    format!(
                        "[{}] {}: {} ({})",
                        violation.locale,
                        violation.field,
                        crate::ui::diagnostics::scrub(&self.ctx, &violation.message),
                        violation.code
                    )
                })
                .collect();
            self.violations_label.set_text(&lines.join("\n"));
        }
        let files = locale_files(&self.root, platform);
        match fallback_warning(&locale, &files) {
            Some(warning) => {
                self.fallback_label.set_text(&warning);
                self.fallback_label.set_visible(true);
            }
            None => self.fallback_label.set_visible(false),
        }
    }

    pub(super) fn rebuild_locale_choices(&self, prefer: Option<&str>) {
        let platform = self.platform.get();
        let choices = locale_choices(&self.root, platform);
        let current = prefer
            .map(str::to_string)
            .or_else(|| Some(self.locale.borrow().clone()));
        let chosen = current
            .as_ref()
            .and_then(|locale| {
                let key = normalize_locale(locale);
                choices
                    .iter()
                    .find(|choice| normalize_locale(choice) == key)
                    .cloned()
            })
            .or_else(|| choices.first().cloned())
            .unwrap_or_else(|| DEFAULT_LOCALE.to_string());
        *self.locale.borrow_mut() = chosen.clone();
        *self.rendered_locales.borrow_mut() = choices.clone();
        let labels: Vec<&str> = choices.iter().map(String::as_str).collect();
        let index = choices
            .iter()
            .position(|choice| choice == &chosen)
            .unwrap_or(0) as u32;
        self.suppress.set(true);
        self.locale_dd
            .set_model(Some(&gtk::StringList::new(&labels)));
        self.locale_dd.set_selected(index);
        self.suppress.set(false);
    }

    fn set_blocked(&self, blocked: bool) {
        self.blocked.set(blocked);
        self.title_entry.set_sensitive(!blocked);
        self.short_entry.set_sensitive(!blocked);
        self.full_view.set_sensitive(!blocked);
        self.keywords_entry.set_sensitive(!blocked);
        self.privacy_entry.set_sensitive(!blocked);
        self.support_entry.set_sensitive(!blocked);
        self.add_shot_btn.set_sensitive(!blocked);
        self.save_btn.set_sensitive(!blocked);
    }

    pub(super) fn load_locale(&self) {
        let platform = self.platform.get();
        let locale = self.locale.borrow().clone();
        match load_locale_doc(&self.root, platform, &locale) {
            Ok(Some(doc)) => {
                self.set_blocked(false);
                self.apply_doc(&doc);
            }
            Ok(None) => {
                self.set_blocked(false);
                self.apply_doc(&MetadataDoc::default());
            }
            Err(err) => {
                // 既有文件无法解析/类型错误：禁止编辑与覆盖保存，保留原文件。
                self.set_blocked(true);
                self.apply_doc(&MetadataDoc::default());
                self.set_message(&err, true);
            }
        }
    }

    pub(super) fn on_platform_changed(&self) {
        let platform = if self.platform_dd.selected() == 1 {
            Platform::Alipay
        } else {
            Platform::Wechat
        };
        self.platform.set(platform);
        self.set_message("", false);
        self.rebuild_locale_choices(None);
        self.load_locale();
    }

    pub(super) fn on_locale_changed(&self) {
        let index = self.locale_dd.selected() as usize;
        let locale = self.rendered_locales.borrow().get(index).cloned();
        if let Some(locale) = locale {
            *self.locale.borrow_mut() = locale;
            self.set_message("", false);
            self.load_locale();
        }
    }

    fn rebuild_screenshots(&self) {
        widgets::clear_box(&self.screenshots_box);
        let shots = self.screenshots.borrow().clone();
        if shots.is_empty() {
            self.screenshots_box.append(&widgets::dim(if self.zh {
                "尚未添加截图。"
            } else {
                "No screenshots yet."
            }));
            return;
        }
        for (index, shot) in shots.iter().enumerate() {
            let row = widgets::hbox(6);
            let label = widgets::wrap(shot);
            label.set_hexpand(true);
            let remove = gtk::Button::with_label(&self.ctx.tr("common.remove"));
            remove.add_css_class("flat");
            let meta = self.clone();
            remove.connect_clicked(move |_| {
                {
                    let mut current = meta.screenshots.borrow_mut();
                    if index < current.len() {
                        current.remove(index);
                    }
                }
                meta.rebuild_screenshots();
                meta.update_live();
            });
            row.append(&label);
            row.append(&remove);
            self.screenshots_box.append(&row);
        }
    }

    fn add_screenshot_path(&self, path: &Path) -> Result<String, String> {
        let platform = self.platform.get();
        let (platform_canon, _) = screenshots_dir_checked(&self.root, platform)?;
        let platform_dir = self.root.join(platform.id());
        let source_meta = std::fs::symlink_metadata(path)
            .map_err(|err| format!("无法读取截图 {}：{err}", path.display()))?;
        if source_meta.file_type().is_symlink() {
            return Err(format!("截图不能是符号链接：{}", path.display()));
        }
        if !source_meta.is_file() {
            return Err(format!("截图路径不是普通文件：{}", path.display()));
        }
        if let Ok(relative_raw) = path.strip_prefix(&platform_dir) {
            let mut current = platform_dir.clone();
            for component in relative_raw.components() {
                let Component::Normal(part) = component else {
                    return Err("截图路径不是安全的相对路径".to_string());
                };
                current.push(part);
                let meta = std::fs::symlink_metadata(&current)
                    .map_err(|err| format!("无法读取截图 {}：{err}", current.display()))?;
                if meta.file_type().is_symlink() {
                    return Err(format!("截图路径包含符号链接：{}", current.display()));
                }
            }
        }
        let source_canon = std::fs::canonicalize(path)
            .map_err(|err| format!("无法解析截图路径 {}：{err}", path.display()))?;
        if let Ok(relative) = source_canon.strip_prefix(&platform_canon) {
            let parts: Vec<String> = relative
                .components()
                .filter_map(|component| match component {
                    Component::Normal(value) => Some(value.to_string_lossy().to_string()),
                    _ => None,
                })
                .collect();
            if !parts.is_empty() && parts.len() == relative.components().count() {
                return Ok(parts.join("/"));
            }
        }
        let dest = copy_screenshot(path, &self.root, platform)?;
        let name = dest
            .file_name()
            .ok_or_else(|| "截图目标缺少文件名".to_string())?
            .to_string_lossy()
            .to_string();
        Ok(format!("screenshots/{name}"))
    }

    pub(super) fn pick_screenshot(&self) {
        let chooser = gtk::FileDialog::new();
        chooser.set_title(&self.ctx.t_or(
            "publish.choose_screenshot",
            "选择截图",
            "Choose screenshot",
        ));
        chooser.set_modal(true);
        let meta = self.clone();
        chooser.open(
            Some(&self.ctx.window),
            None::<&adw::gio::Cancellable>,
            move |result| {
                if let Ok(file) = result
                    && let Some(path) = file.path()
                {
                    match meta.add_screenshot_path(&path) {
                        Ok(relative) => {
                            meta.screenshots.borrow_mut().push(relative);
                            meta.rebuild_screenshots();
                            meta.update_live();
                        }
                        Err(err) => meta.set_message(&err, true),
                    }
                }
            },
        );
    }

    pub(super) fn save_clicked(&self) {
        if self.blocked.get() {
            self.set_message(
                if self.zh {
                    "当前 locale 文件无法解析，已禁止覆盖保存；请先修复文件内容。"
                } else {
                    "This locale file cannot be parsed; overwriting is blocked. Fix the file first."
                },
                true,
            );
            return;
        }
        let locale = self.locale.borrow().clone();
        let doc = self.collect_doc();
        let platform = self.platform.get();
        match save_validated(&self.root, platform, &locale, &doc) {
            Ok(path) => {
                let text = if self.zh {
                    format!("已保存：{}", path.display())
                } else {
                    format!("Saved: {}", path.display())
                };
                (self.on_saved)(locale.clone());
                self.rebuild_locale_choices(Some(&locale));
                self.update_live();
                self.set_message(&text, false);
            }
            Err(err) => {
                let mut text = err.text(if self.zh { "zh" } else { "en" });
                if let MetadataSaveError::Invalid(violations) = err {
                    for violation in violations {
                        text.push_str(&format!(
                            "\n[{}] {}: {} ({})",
                            violation.locale, violation.field, violation.message, violation.code
                        ));
                    }
                }
                self.set_message(&text, true);
            }
        }
    }

    pub(super) fn check_clicked(&self) {
        if !self.ctx.require_saved_project() {
            return;
        }
        let channel = match self.platform.get() {
            Platform::Wechat => CHANNEL_WECHAT,
            Platform::Alipay => CHANNEL_ALIPAY,
        };
        let sidecar = match self.ctx.sidecar() {
            Ok(sidecar) => sidecar,
            Err(err) => {
                self.set_message(&err, true);
                return;
            }
        };
        let Some(token) = self.ctx.begin_task("polypack publish --check-metadata") else {
            return;
        };
        let generation = self.ctx.project_generation();
        let args = build_check_metadata_args(&self.config_path, channel, &self.root);
        let cwd = self
            .root
            .parent()
            .and_then(|path| path.parent())
            .map(Path::to_path_buf);
        let (env, extra_path) = self.ctx.env_and_path();
        let meta = self.clone();
        let meta_failed = self.clone();
        let token_done = token.clone();
        let token_fail = token;
        self.check_btn.set_sensitive(false);
        self.set_message(
            &self.ctx.t_or(
                "publish.checking_metadata",
                "正在校验材料…",
                "Checking materials…",
            ),
            false,
        );
        spawn_job(
            move || sidecar.run_json(&args, cwd.as_deref(), &env, &extra_path),
            move |result| {
                let current = meta.ctx.project_is_current(generation);
                meta.check_btn.set_sensitive(true);
                if current {
                    match result {
                        Ok(output) => {
                            let (ok, text) = super::meta_dialog::check_result(&meta.ctx, &output);
                            meta.set_message(&text, !ok);
                        }
                        Err(err) => meta.set_message(&err, true),
                    }
                }
                meta.ctx.end_task(&token_done);
            },
            move || {
                let current = meta_failed.ctx.project_is_current(generation);
                meta_failed.check_btn.set_sensitive(true);
                if current {
                    meta_failed.set_message(
                        if meta_failed.zh {
                            "材料校验后台任务失败。"
                        } else {
                            "Materials check background task failed."
                        },
                        true,
                    );
                }
                meta_failed.ctx.end_task(&token_fail);
            },
        );
    }
}
