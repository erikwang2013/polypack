//! 设置页 · 环境与工具路径：结构化非机密工具覆盖、PATH 补全列表与生效来源、通用未知变量编辑。

mod helpers;

use helpers::{buffer_text, choose_path, row_status_text, wire_entry};

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use adw::gio;
use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::settings::{
    TOOL_ENV_KEYS, ValueKind, effective_path_string, format_path_sources, validate_tool_value,
};
use crate::ui::{Ctx, reload_cli_version, reload_doctor, reload_targets, widgets};

use super::{EnvParseError, EnvReject, parse_env_overrides};
use crate::settings::{is_known_tool_key, is_secret_env_key};

pub(super) fn add(ctx: &Ctx, page: &adw::PreferencesPage) {
    let (env_initial, extra_initial, initial_lang) = {
        let state = ctx.state.borrow();
        (
            state.settings.env_overrides.clone(),
            state.settings.extra_path.clone(),
            state.lang().to_string(),
        )
    };
    let zh_initial = initial_lang == "zh";

    let group = adw::PreferencesGroup::new();
    ctx.bind_text(&group, "settings.env_title");
    page.add(&group);

    let intro = widgets::dim("");
    ctx.bind_text_or(
        &intro,
        "settings.env_scope_note",
        "以下覆盖与 PATH 补全只注入 sidecar 子进程环境，不改变系统或 GUI 进程；机密变量不会显示或保存，请使用凭据 / 钥匙串。",
        "Overrides and PATH additions are injected into the sidecar child environment only; they never modify the system or GUI process. Secret-looking keys are neither shown nor saved — use credentials/keyring instead.",
    );
    group.add(&intro);

    let dirty = Rc::new(Cell::new(false));
    let error_label = widgets::error_label("");
    error_label.set_visible(false);
    let status_label = widgets::dim("");
    let doctor_label = widgets::dim("");
    let extra = Rc::new(RefCell::new(extra_initial));

    let tools_title = widgets::section("");
    ctx.bind_text_or(
        &tools_title,
        "settings.tool_paths_section",
        "工具路径覆盖（已知变量）",
        "Tool path overrides (known variables)",
    );
    group.add(&tools_title);

    let mut entries: Vec<(&'static str, gtk::Entry, gtk::Label)> = Vec::new();
    for meta in TOOL_ENV_KEYS {
        let row = adw::ActionRow::new();
        row.set_title(meta.key);
        {
            let row_desc = row.clone();
            ctx.bind_fn(move |state| {
                row_desc.set_subtitle(if state.lang() == "zh" {
                    meta.zh
                } else {
                    meta.en
                });
            });
        }
        let initial = env_initial.get(meta.key).map(String::as_str).unwrap_or("");
        let suffix = widgets::hbox(6);
        let row_status = gtk::Label::new(Some(row_status_text(zh_initial, initial)));
        row_status.add_css_class("dim-label");
        suffix.append(&row_status);
        let entry = gtk::Entry::new();
        entry.set_width_chars(22);
        entry.set_placeholder_text(Some(&ctx.t_or(
            "settings.env_inherit_placeholder",
            "继承系统",
            "Inherited",
        )));
        entry.set_text(initial);
        suffix.append(&entry);
        if matches!(meta.kind, ValueKind::Dir | ValueKind::File) {
            let choose = gtk::Button::with_label("");
            if meta.kind == ValueKind::Dir {
                ctx.bind_text_or(
                    &choose,
                    "common.choose_folder",
                    "选择目录…",
                    "Choose folder…",
                );
            } else {
                ctx.bind_text_or(&choose, "common.choose_file", "选择文件…", "Choose file…");
            }
            let entry_choose = entry.clone();
            let ctx_choose = ctx.clone();
            let kind = meta.kind;
            choose.connect_clicked(move |_| choose_path(&ctx_choose, &entry_choose, kind));
            suffix.append(&choose);
        }
        let reset = gtk::Button::with_label("");
        ctx.bind_text_or(&reset, "settings.reset_default", "恢复默认", "Reset");
        let entry_reset = entry.clone();
        reset.connect_clicked(move |_| {
            if !entry_reset.text().is_empty() {
                entry_reset.set_text("");
            }
        });
        suffix.append(&reset);
        row.add_suffix(&suffix);
        group.add(&row);
        wire_entry(
            &entry,
            &row_status,
            ctx,
            &dirty,
            &error_label,
            &status_label,
        );
        entries.push((meta.key, entry, row_status));
    }

    // PATH 补全列表
    let path_title = widgets::section("");
    ctx.bind_text(&path_title, "settings.path_augment");
    group.add(&path_title);
    let path_hint = widgets::dim("");
    ctx.bind_text_or(
        &path_hint,
        "settings.path_augment_hint",
        "追加目录会前置到 sidecar 子进程的 PATH；仅影响子进程，不影响系统或 GUI 进程。",
        "Extra directories are prepended to the sidecar child PATH only; the system and GUI process are unaffected.",
    );
    group.add(&path_hint);
    let path_rows = widgets::vbox(4);
    group.add(&path_rows);
    let path_buttons = widgets::hbox(8);
    let add_btn = gtk::Button::with_label("");
    ctx.bind_text_or(
        &add_btn,
        "settings.path_add_folder",
        "添加目录…",
        "Add folder…",
    );
    path_buttons.append(&add_btn);
    group.add(&path_buttons);
    {
        let ctx_btn = ctx.clone();
        let extra_add = extra.clone();
        let dirty = dirty.clone();
        let error_label = error_label.clone();
        let status_label = status_label.clone();
        add_btn.connect_clicked(move |_| {
            let dialog = gtk::FileDialog::new();
            dialog.set_title(&ctx_btn.t_or("common.choose_folder", "选择目录…", "Choose folder…"));
            dialog.set_modal(true);
            let ctx_done = ctx_btn.clone();
            let extra_done = extra_add.clone();
            let dirty_done = dirty.clone();
            let error_done = error_label.clone();
            let status_done = status_label.clone();
            dialog.select_folder(
                Some(&ctx_btn.window),
                None::<&gio::Cancellable>,
                move |result| {
                    let Ok(file) = result else {
                        return;
                    };
                    let Some(path) = file.path() else {
                        return;
                    };
                    let text = path.to_string_lossy().to_string();
                    if text.trim().is_empty() {
                        return;
                    }
                    {
                        let mut list = extra_done.borrow_mut();
                        if !list.iter().any(|dir| dir == &text) {
                            list.push(text);
                        }
                    }
                    dirty_done.set(true);
                    error_done.set_visible(false);
                    status_done.set_text(&ctx_done.t_or(
                        "settings.unsaved",
                        "有未保存的更改",
                        "Unsaved changes",
                    ));
                    ctx_done.refresh();
                },
            );
        });
    }

    // 生效 PATH 来源（只读）
    let sources_title = widgets::section("");
    ctx.bind_text_or(
        &sources_title,
        "settings.path_sources",
        "生效 PATH 来源（只读，仅 sidecar）",
        "Effective PATH sources (read-only, sidecar only)",
    );
    group.add(&sources_title);
    let path_sources = widgets::wrap("");
    path_sources.add_css_class("monospace");
    group.add(&path_sources);
    let copy_path = gtk::Button::with_label("");
    ctx.bind_text_or(
        &copy_path,
        "settings.copy_effective_path",
        "复制生效 PATH",
        "Copy effective PATH",
    );
    copy_path.set_halign(gtk::Align::Start);
    {
        let ctx_btn = ctx.clone();
        let extra_copy = extra.clone();
        copy_path.connect_clicked(move |_| {
            let baseline = std::env::var("PATH").unwrap_or_default();
            let text = effective_path_string(&baseline, &extra_copy.borrow());
            ctx_btn.window.clipboard().set_text(&text);
        });
    }
    group.add(&copy_path);

    // 高级：通用非机密环境变量覆盖（保留未知键）
    let expander = gtk::Expander::new(None);
    {
        let exp = expander.clone();
        ctx.bind_fn(move |state| {
            exp.set_label(Some(&state.t_or(
                "settings.env_advanced",
                "高级：通用环境变量覆盖（非机密）",
                "Advanced: generic non-secret env overrides",
            )));
        });
    }
    let generic_box = widgets::vbox(6);
    let generic_hint = widgets::dim("");
    ctx.bind_text_or(
        &generic_hint,
        "settings.env_hint",
        "每行一个 KEY=VALUE，仅注入 sidecar 子进程环境；已知工具路径请用上方结构化覆盖，此处保留其他非机密变量。",
        "One KEY=VALUE per line, injected into the sidecar child environment only; use the structured overrides above for known tool paths, and keep other non-secret variables here.",
    );
    generic_box.append(&generic_hint);
    let generic = widgets::editable_text_view(true);
    let generic_initial = env_initial
        .iter()
        .filter(|(key, _)| !is_known_tool_key(key) && !is_secret_env_key(key))
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("\n");
    widgets::set_buffer_text(&generic, &generic_initial);
    generic_box.append(&widgets::scrolled_text(&generic, 70));
    expander.set_child(Some(&generic_box));
    group.add(&expander);
    {
        let ctx_ui = ctx.clone();
        let dirty = dirty.clone();
        let error_label = error_label.clone();
        let status_label = status_label.clone();
        generic.buffer().connect_changed(move |_| {
            dirty.set(true);
            error_label.set_visible(false);
            status_label.set_text(&ctx_ui.t_or(
                "settings.unsaved",
                "有未保存的更改",
                "Unsaved changes",
            ));
        });
    }

    let buttons = widgets::hbox(8);
    let save_btn = gtk::Button::with_label("");
    ctx.bind_text(&save_btn, "common.save");
    save_btn.add_css_class("suggested");
    let recheck_btn = gtk::Button::with_label("");
    ctx.bind_text(&recheck_btn, "common.recheck");
    buttons.append(&save_btn);
    buttons.append(&recheck_btn);
    group.add(&buttons);
    group.add(&error_label);
    group.add(&status_label);
    group.add(&doctor_label);
    let secrets_note = widgets::dim("");
    ctx.bind_text(&secrets_note, "settings.secrets_in_keychain");
    group.add(&secrets_note);

    {
        let ctx_btn = ctx.clone();
        let entries = entries.clone();
        let generic = generic.clone();
        let extra = extra.clone();
        let dirty = dirty.clone();
        let error_label = error_label.clone();
        let status_label = status_label.clone();
        save_btn.connect_clicked(move |_| {
            let lang = ctx_btn.state.borrow().lang().to_string();
            let zh = lang == "zh";
            let mut known: BTreeMap<String, String> = BTreeMap::new();
            for (key, entry, _) in &entries {
                let value = entry.text().trim().to_string();
                if value.is_empty() {
                    continue;
                }
                if let Err(err) = validate_tool_value(key, &value) {
                    error_label.set_text(&err.message(&lang, key));
                    error_label.set_visible(true);
                    return;
                }
                known.insert((*key).to_string(), value);
            }
            let generic_text = buffer_text(&generic);
            let mut merged = match parse_env_overrides(&generic_text) {
                Ok(map) => map,
                Err(EnvParseError { line, key, reason }) => {
                    let text = match (zh, reason) {
                        (true, EnvReject::Secret) => format!(
                            "第 {line} 行变量 {key} 是机密类变量名，已拒绝写入设置文件（不显示变量值）。"
                        ),
                        (true, EnvReject::Dangerous) => format!(
                            "第 {line} 行变量 {key} 是受保护的系统进程变量，不能覆盖。"
                        ),
                        (true, EnvReject::Invalid) => format!(
                            "第 {line} 行格式无效（需为 UPPER_SNAKE 形式的 KEY=VALUE）：{key}"
                        ),
                        (false, EnvReject::Secret) => format!(
                            "Line {line}: {key} looks like a secret key and was rejected (value not shown)."
                        ),
                        (false, EnvReject::Dangerous) => format!(
                            "Line {line}: {key} is a protected process variable and cannot be overridden."
                        ),
                        (false, EnvReject::Invalid) => format!(
                            "Line {line} is invalid (expected UPPER_SNAKE KEY=VALUE): {key}"
                        ),
                    };
                    error_label.set_text(&text);
                    error_label.set_visible(true);
                    return;
                }
            };
            for meta in TOOL_ENV_KEYS {
                merged.remove(meta.key);
            }
            merged.extend(known);
            let extra_path = extra.borrow().clone();
            match ctx_btn.update_settings(move |settings| {
                settings.extra_path = extra_path;
                settings.env_overrides = merged;
            }) {
                Ok(()) => {
                    dirty.set(false);
                    error_label.set_visible(false);
                    status_label.set_text(&ctx_btn.t_or("settings.saved", "已保存", "Saved"));
                }
                Err(err) => {
                    error_label.set_text(&crate::ui::diagnostics::scrub(&ctx_btn, &err));
                    error_label.set_visible(true);
                }
            }
        });
    }
    {
        let ctx_btn = ctx.clone();
        recheck_btn.connect_clicked(move |_| {
            reload_cli_version(&ctx_btn);
            reload_doctor(&ctx_btn);
            reload_targets(&ctx_btn, None, false);
        });
    }

    let ctx_ref = ctx.clone();
    ctx.register(move |state| {
        let zh = state.lang() == "zh";
        let placeholder = state.t_or("settings.env_inherit_placeholder", "继承系统", "Inherited");
        for (_, entry, label) in &entries {
            label.set_text(row_status_text(zh, &entry.text()));
            entry.set_placeholder_text(Some(&placeholder));
        }
        let baseline = std::env::var("PATH").unwrap_or_default();
        let list = extra.borrow().clone();
        widgets::clear_box(&path_rows);
        if list.is_empty() {
            path_rows.append(&widgets::dim(&state.t_or(
                "settings.path_empty",
                "未追加目录（沿用继承 PATH）。",
                "No extra directories (inherits PATH).",
            )));
        } else {
            for (index, dir) in list.iter().enumerate() {
                let row = widgets::hbox(6);
                let label = widgets::wrap(dir);
                label.set_hexpand(true);
                row.append(&label);
                let remove =
                    gtk::Button::with_label(&state.t_or("common.remove", "移除", "Remove"));
                let ctx_btn = ctx_ref.clone();
                let extra = extra.clone();
                let dirty = dirty.clone();
                let error = error_label.clone();
                let status = status_label.clone();
                remove.connect_clicked(move |_| {
                    {
                        let mut list = extra.borrow_mut();
                        if index < list.len() {
                            list.remove(index);
                        }
                    }
                    dirty.set(true);
                    error.set_visible(false);
                    status.set_text(&ctx_btn.t_or(
                        "settings.unsaved",
                        "有未保存的更改",
                        "Unsaved changes",
                    ));
                    ctx_btn.refresh();
                });
                row.append(&remove);
                path_rows.append(&row);
            }
        }
        path_sources.set_text(&format_path_sources(&baseline, &list, state.lang()));
        let doctor_text = if state.doctor_loading {
            state.t_or(
                "settings.rechecking",
                "正在重新检测环境与工具…",
                "Rechecking environment and tools…",
            )
        } else if let Some(err) = &state.doctor_error {
            if zh {
                format!("重新检测失败：{err}")
            } else {
                format!("Recheck failed: {err}")
            }
        } else if let Some(doctor) = &state.doctor {
            if zh {
                format!(
                    "环境体检：找到 {} / 缺失 {}（共 {} 项），就绪目标 {} 个。",
                    doctor.summary.found,
                    doctor.summary.missing,
                    doctor.summary.probes,
                    doctor.summary.targets_ready
                )
            } else {
                format!(
                    "Environment check: {} found / {} missing ({} probes), {} targets ready.",
                    doctor.summary.found,
                    doctor.summary.missing,
                    doctor.summary.probes,
                    doctor.summary.targets_ready
                )
            }
        } else {
            state.t_or(
                "settings.doctor_not_run",
                "尚未检测环境。",
                "Environment check has not run yet.",
            )
        };
        doctor_label.set_text(&doctor_text);
    });
}
