//! 表单分区填充：包 / 界面 / 核心、发布、预算与保留策略。

use adw::prelude::*;
use libadwaita as adw;

use crate::project_edit::app::format_budget_mb;
use crate::project_edit::{
    BUDGET_POLICIES, BudgetInputError, DEFAULT_BUDGET_POLICY, DEFAULT_CORE_CRATE,
    DEFAULT_PACKAGE_NAME, DEFAULT_PACKAGE_VERSION, DEFAULT_RETENTION_ARTIFACT_BUILDS,
    DEFAULT_RETENTION_CACHE_DAYS, DEFAULT_RETENTION_CACHE_GIB, DEFAULT_UI_ENTRY,
    DEFAULT_UI_FRAMEWORK, FieldId, ProjectDoc, UI_FRAMEWORKS, parse_budget_size_input,
};
use crate::ui::Ctx;
use crate::ui::project_form::FormView;

impl FormView {
    pub(crate) fn populate_app(&self, doc: &ProjectDoc) {
        let ctx = &self.editor.ctx;
        let root = doc.root();

        // [package]
        let group = &self.app_groups[0];
        self.text_field(
            group,
            FieldId::PackageName,
            &ctx.t_or("project.package_name", "包名", "Package name"),
            &ctx.t_or(
                "project.form.name_desc",
                "应用名称（[package].name），合法性由 sidecar 校验。",
                "App name ([package].name); legality is checked by the sidecar.",
            ),
            &doc.package_name(),
            |form, entry, text| {
                let value = text.to_string();
                form.apply_entry(entry, |doc| doc.set_package_name(&value));
            },
            |form, entry| {
                form.reset_entry(entry, DEFAULT_PACKAGE_NAME, |doc| {
                    doc.set_package_name(DEFAULT_PACKAGE_NAME)
                });
            },
        );
        self.text_field(
            group,
            FieldId::PackageVersion,
            &ctx.t_or("project.package_version", "版本", "Version"),
            &ctx.t_or(
                "project.form.version_desc",
                "版本号（[package].version），须符合 CLI 校验规则。",
                "Version ([package].version); must satisfy CLI validation.",
            ),
            &doc.package_version(),
            |form, entry, text| {
                let value = text.to_string();
                form.apply_entry(entry, |doc| doc.set_package_version(&value));
            },
            |form, entry| {
                form.reset_entry(entry, DEFAULT_PACKAGE_VERSION, |doc| {
                    doc.set_package_version(DEFAULT_PACKAGE_VERSION)
                });
            },
        );

        // [ui]
        let group = &self.app_groups[1];
        let current = doc.ui_framework();
        let mut choices: Vec<String> = UI_FRAMEWORKS.iter().map(|s| s.to_string()).collect();
        if !current.is_empty() && !choices.contains(&current) {
            choices.push(current.clone());
        }
        let selected = choices.iter().position(|c| *c == current).unwrap_or(0);
        self.dropdown_field(
            group,
            FieldId::UiFramework,
            &ctx.t_or("project.ui_framework", "UI 框架", "UI framework"),
            &ctx.t_or(
                "project.form.framework_desc",
                "前端框架（[ui].framework）：react / swiftui / vanilla。",
                "Frontend framework ([ui].framework): react / swiftui / vanilla.",
            ),
            choices,
            selected,
            |form, choice| {
                let value = choice.to_string();
                form.apply_selection(|doc| doc.set_ui_framework(&value));
            },
            |form, drop| {
                form.reset_dropdown(drop, 0, |doc| doc.set_ui_framework(DEFAULT_UI_FRAMEWORK));
            },
        );
        self.text_field(
            group,
            FieldId::UiEntry,
            &ctx.t_or("project.ui_entry", "UI 入口", "UI entry"),
            &ctx.t_or(
                "project.form.entry_desc",
                "前端入口文件相对路径（[ui].entry），如 ui/index.html。",
                "Relative UI entry file ([ui].entry), e.g. ui/index.html.",
            ),
            &doc.ui_entry(),
            |form, entry, text| {
                let value = text.to_string();
                form.apply_entry(entry, |doc| doc.set_ui_entry(&value));
            },
            |form, entry| {
                form.reset_entry(entry, DEFAULT_UI_ENTRY, |doc| {
                    doc.set_ui_entry(DEFAULT_UI_ENTRY)
                });
            },
        );
        self.theme_color_row(group, doc);

        // [core]
        let group = &self.app_groups[2];
        let base_desc = ctx.t_or(
            "project.form.core_desc",
            "Rust 核心 crate 目录（[core].crate），相对于工程根。",
            "Rust core crate directory ([core].crate), relative to the project root.",
        );
        let crate_value = doc.core_crate();
        let initial_desc = format!("{base_desc}\n{}", core_hint(ctx, &root, &crate_value));
        let (row, core_entry) = self.text_field(
            group,
            FieldId::CoreCrate,
            &ctx.t_or("project.core_crate", "核心 crate", "Core crate"),
            &initial_desc,
            &crate_value,
            |form, entry, text| {
                let value = text.to_string();
                form.apply_entry(entry, |doc| doc.set_core_crate(&value));
            },
            |form, entry| {
                form.reset_entry(entry, DEFAULT_CORE_CRATE, |doc| {
                    doc.set_core_crate(DEFAULT_CORE_CRATE)
                });
            },
        );
        {
            let form = self.clone();
            let row = row.clone();
            let root = root.clone();
            let base_desc = base_desc.clone();
            let ctx_cb = ctx.clone();
            core_entry.connect_changed(move |entry| {
                row.set_subtitle(&format!(
                    "{base_desc}\n{}",
                    core_hint(&ctx_cb, &root, &entry.text())
                ));
            });
            let _ = form;
        }

        self.target_rows(doc, &root);
        self.populate_publish_budget_retention(doc);
    }

    pub(crate) fn populate_publish_budget_retention(&self, doc: &ProjectDoc) {
        let ctx = &self.editor.ctx;

        // [publish]
        let group = &self.app_groups[4];
        self.text_field(
            group,
            FieldId::PublishStores,
            &ctx.t_or("project.form.publish_stores", "发布商店", "Publish stores"),
            &ctx.t_or(
                "project.form.publish_desc",
                "发布目标商店 id（[publish].stores），用逗号分隔，如 web, apt。",
                "Publish store ids ([publish].stores), comma-separated, e.g. web, apt.",
            ),
            &doc.publish_stores().join(", "),
            |form, entry, text| {
                let stores: Vec<String> = text
                    .split(',')
                    .map(|store| store.trim().to_string())
                    .filter(|store| !store.is_empty())
                    .collect();
                form.apply_entry(entry, |doc| doc.set_publish_stores(&stores));
            },
            |form, entry| {
                form.reset_entry(entry, "", |doc| doc.set_publish_stores(&[]));
            },
        );

        // [budget]
        let group = &self.app_groups[5];
        let size_text = doc.budget_size().map(format_budget_mb).unwrap_or_default();
        self.text_field(
            group,
            FieldId::BudgetSize,
            &ctx.t_or("project.form.budget_size", "体积上限", "Size limit"),
            &ctx.t_or(
                "project.form.budget_desc",
                "安装包体积上限，单位 MB（可写 1.5 或 4096B）；留空不启用。写入 [budget].size（字节）。",
                "Package size limit in MB (accepts 1.5 or 4096B); empty disables it. Stored as [budget].size in bytes.",
            ),
            &size_text,
            |form, entry, text| match parse_budget_size_input(text) {
                Ok(bytes) => form.apply_entry(entry, |doc| doc.set_budget_size(bytes)),
                Err(err) => {
                    entry.add_css_class("error");
                    form.editor.set_form_error(&budget_error_text(&form.editor.ctx, err));
                }
            },
            |form, entry| {
                form.reset_entry(entry, "", |doc| doc.set_budget_size(None));
            },
        );
        let policy = doc.budget_policy();
        let choices: Vec<String> = BUDGET_POLICIES.iter().map(|s| s.to_string()).collect();
        let selected = choices.iter().position(|c| *c == policy).unwrap_or(0);
        self.dropdown_field(
            group,
            FieldId::BudgetPolicy,
            &ctx.t_or("project.form.budget_policy", "超限策略", "Policy"),
            &ctx.t_or(
                "project.form.budget_policy_desc",
                "超出体积上限时：warn 仅告警，fail 判定构建失败（[budget].policy）。",
                "When over budget: warn only warns, fail fails the build ([budget].policy).",
            ),
            choices,
            selected,
            |form, choice| {
                let value = choice.to_string();
                form.apply_selection(|doc| doc.set_budget_policy(&value));
            },
            |form, drop| {
                form.reset_dropdown(drop, 0, |doc| doc.set_budget_policy(DEFAULT_BUDGET_POLICY));
            },
        );

        // [retention]
        let group = &self.app_groups[6];
        type RetentionField = (
            &'static str,
            &'static str,
            &'static str,
            &'static str,
            &'static str,
            u32,
            FieldId,
            fn(&mut ProjectDoc, u32) -> Result<(), String>,
        );
        let retention_fields: [RetentionField; 3] = [
            (
                "project.form.retention_days",
                "缓存保留天数",
                "Cache days",
                "构建缓存保留天数（[retention].cache_days）。",
                "Days to keep build cache ([retention].cache_days).",
                DEFAULT_RETENTION_CACHE_DAYS,
                FieldId::RetentionCacheDays,
                |doc, value| doc.set_retention_cache_days(value),
            ),
            (
                "project.form.retention_gib",
                "缓存大小上限（GiB）",
                "Cache limit (GiB)",
                "构建缓存总大小上限，单位 GiB（[retention].cache_gib）。",
                "Total build cache limit in GiB ([retention].cache_gib).",
                DEFAULT_RETENTION_CACHE_GIB,
                FieldId::RetentionCacheGib,
                |doc, value| doc.set_retention_cache_gib(value),
            ),
            (
                "project.form.retention_builds",
                "保留构建数",
                "Artifact builds",
                "每个应用保留的构建产物数量（[retention].artifact_builds）。",
                "Artifact builds kept per app ([retention].artifact_builds).",
                DEFAULT_RETENTION_ARTIFACT_BUILDS,
                FieldId::RetentionArtifactBuilds,
                |doc, value| doc.set_retention_artifact_builds(value),
            ),
        ];
        let current_values = [
            doc.retention_cache_days(),
            doc.retention_cache_gib(),
            doc.retention_artifact_builds(),
        ];
        for (index, (key, zh, en, desc_zh, desc_en, default, field, setter)) in
            retention_fields.into_iter().enumerate()
        {
            let value = current_values[index].to_string();
            self.text_field(
                group,
                field,
                &ctx.t_or(key, zh, en),
                &ctx.t_or(&format!("{key}_desc"), desc_zh, desc_en),
                &value,
                move |form, entry, text| match text.trim().parse::<u32>() {
                    Ok(parsed) => form.apply_entry(entry, |doc| setter(doc, parsed)),
                    Err(_) => {
                        entry.add_css_class("error");
                        form.editor.set_form_error(&form.editor.ctx.t_or(
                            "project.form.bad_number",
                            "请输入非负整数",
                            "Enter a non-negative integer",
                        ));
                    }
                },
                move |form, entry| {
                    form.reset_entry(entry, &default.to_string(), |doc| setter(doc, default));
                },
            );
        }
    }
}

fn core_hint(ctx: &Ctx, root: &std::path::Path, crate_name: &str) -> String {
    let trimmed = crate_name.trim();
    if trimmed.is_empty() {
        return ctx.t_or(
            "project.form.core_hint_empty",
            "未填写 crate 路径。",
            "Crate path is empty.",
        );
    }
    let manifest = root.join(trimmed).join("Cargo.toml");
    if manifest.is_file() {
        ctx.t_or(
            "project.form.core_hint_found",
            &format!("已找到 {}", manifest.display()),
            &format!("Found {}", manifest.display()),
        )
    } else {
        ctx.t_or(
            "project.form.core_hint_missing",
            &format!("未找到 {}", manifest.display()),
            &format!("Not found: {}", manifest.display()),
        )
    }
}

fn budget_error_text(ctx: &Ctx, err: BudgetInputError) -> String {
    match err {
        BudgetInputError::Invalid => ctx.t_or(
            "project.form.budget_invalid",
            "体积预算格式无效：请输入数字（MB）或 4096B",
            "Invalid size: enter a number (MB) or e.g. 4096B",
        ),
        BudgetInputError::NotPositive => ctx.t_or(
            "project.form.budget_not_positive",
            "体积预算必须大于 0",
            "Size limit must be greater than 0",
        ),
        BudgetInputError::TooLarge => ctx.t_or(
            "project.form.budget_too_large",
            "体积预算过大",
            "Size limit is too large",
        ),
    }
}
