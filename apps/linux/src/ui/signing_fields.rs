//! 凭据向导的动态字段行（掩码口令、文件选择）与取值收集。

use std::collections::BTreeMap;

use adw::prelude::*;
use adw::{gio, gtk};
use libadwaita as adw;

use crate::credentials::payload::{CredentialKind, FieldSource, FieldSpec, FieldValue, fields};
use crate::ui::{Ctx, widgets};

const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

fn file_error(lang: &str, path: &std::path::Path, err: &std::io::Error) -> String {
    if lang == "zh" {
        format!("无法读取文件 {}：{err}", path.display())
    } else {
        format!("Cannot read file {}: {err}", path.display())
    }
}

fn file_too_large(lang: &str, path: &std::path::Path) -> String {
    if lang == "zh" {
        format!("文件过大（上限 16 MiB）：{}", path.display())
    } else {
        format!("File too large (limit 16 MiB): {}", path.display())
    }
}

/// 重建表单字段行，返回 (字段定义, 输入框) 列表供保存时收集。
pub(crate) fn build_field_rows(
    ctx: &Ctx,
    kind: CredentialKind,
    update_mode: bool,
    fields_box: &gtk::Box,
) -> Vec<(FieldSpec, gtk::Entry)> {
    let lang = ctx.state.borrow().lang().to_string();
    widgets::clear_box(fields_box);
    let mut collected = Vec::new();
    let keep_placeholder = ctx.t_or(
        "signing.keep_existing_short",
        "留空保留现有值",
        "Leave blank to keep existing",
    );
    let file_placeholder = ctx.t_or(
        "signing.file_path",
        "文件路径（或选择文件…）",
        "File path (or choose a file…)",
    );
    let choose_label = ctx.t_or("signing.choose_file", "选择文件…", "Choose file…");
    for spec in fields(kind) {
        let row = widgets::vbox(3);
        row.append(&widgets::label(spec.label(&lang)));
        let entry = gtk::Entry::new();
        if update_mode {
            entry.set_placeholder_text(Some(&keep_placeholder));
        }
        match spec.source {
            FieldSource::Secret => {
                entry.set_visibility(false);
                entry.set_input_purpose(gtk::InputPurpose::Password);
                row.append(&entry);
            }
            FieldSource::Text => {
                row.append(&entry);
            }
            FieldSource::FileBase64 | FieldSource::FileText => {
                entry.set_placeholder_text(Some(&file_placeholder));
                entry.set_hexpand(true);
                let picker_row = widgets::hbox(6);
                let choose = gtk::Button::with_label(&choose_label);
                let ctx = ctx.clone();
                let entry_c = entry.clone();
                let title = choose_label.clone();
                choose.connect_clicked(move |_| {
                    let chooser = gtk::FileDialog::new();
                    chooser.set_title(&title);
                    chooser.set_modal(true);
                    let entry_c = entry_c.clone();
                    chooser.open(
                        Some(&ctx.window),
                        None::<&gio::Cancellable>,
                        move |result| {
                            if let Ok(file) = result
                                && let Some(path) = file.path()
                            {
                                entry_c.set_text(&path.to_string_lossy());
                            }
                        },
                    );
                });
                picker_row.append(&entry);
                picker_row.append(&choose);
                row.append(&picker_row);
            }
        }
        fields_box.append(&row);
        collected.push((*spec, entry));
    }
    collected
}

/// 收集非空字段：文本 trim、口令原样、文件按上限读取。
pub(crate) fn collect_values(
    fields: &[(FieldSpec, gtk::Entry)],
    lang: &str,
) -> Result<BTreeMap<String, FieldValue>, String> {
    let mut values = BTreeMap::new();
    for (spec, entry) in fields {
        let raw = entry.text().to_string();
        if raw.trim().is_empty() {
            continue;
        }
        let value = match spec.source {
            FieldSource::Text => FieldValue::Text(raw.trim().to_string()),
            FieldSource::Secret => FieldValue::Text(raw),
            FieldSource::FileBase64 => {
                let path = std::path::Path::new(raw.trim());
                let meta = std::fs::metadata(path).map_err(|err| file_error(lang, path, &err))?;
                if meta.len() > MAX_FILE_BYTES {
                    return Err(file_too_large(lang, path));
                }
                let bytes = std::fs::read(path).map_err(|err| file_error(lang, path, &err))?;
                FieldValue::FileBytes(bytes)
            }
            FieldSource::FileText => {
                let path = std::path::Path::new(raw.trim());
                let meta = std::fs::metadata(path).map_err(|err| file_error(lang, path, &err))?;
                if meta.len() > MAX_FILE_BYTES {
                    return Err(file_too_large(lang, path));
                }
                let text =
                    std::fs::read_to_string(path).map_err(|err| file_error(lang, path, &err))?;
                FieldValue::FileText(text)
            }
        };
        values.insert(spec.key.to_string(), value);
    }
    Ok(values)
}
