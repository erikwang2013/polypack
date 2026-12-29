//! 工程配置保注释编辑服务（不改 CLI 真值源，保存前经 sidecar 校验）。
//!
//! 纯服务层，不依赖 GTK：加载原始 TOML → `toml_edit` 补丁字段 → 校验临时文件 → 原子替换。

pub mod app;
pub mod doc;
pub mod formats;
pub mod save;
pub mod workspace;

pub use app::{BudgetInputError, format_budget_mb, normalize_hex_color, parse_budget_size_input};
pub use doc::{DocKind, ProjectDoc, RawParseError, parse_toml};
pub use formats::{add_target_options, format_choices, supported_formats};
pub use save::{SaveError, SaveIssue, ValidationReport, save_validated};
pub use workspace::{
    MemberError, MemberStatus, member_status, normalize_member, validate_workspace_members,
};

/// 模板默认值（与 `crates/polypack-cli/templates/app/polypack.toml` 对齐）。
pub const DEFAULT_PACKAGE_NAME: &str = "polypack-app";
pub const DEFAULT_PACKAGE_VERSION: &str = "0.1.0";
pub const DEFAULT_UI_FRAMEWORK: &str = "react";
pub const DEFAULT_UI_ENTRY: &str = "ui/index.html";
pub const DEFAULT_THEME_COLOR: &str = "#ea580c";
pub const DEFAULT_CORE_CRATE: &str = "core";
pub const DEFAULT_BUDGET_POLICY: &str = "warn";
pub const DEFAULT_RETENTION_CACHE_DAYS: u32 = 30;
pub const DEFAULT_RETENTION_CACHE_GIB: u32 = 20;
pub const DEFAULT_RETENTION_ARTIFACT_BUILDS: u32 = 10;

/// `[ui].framework` 可选项（与 CLI 校验同表）。
pub const UI_FRAMEWORKS: [&str; 3] = ["react", "swiftui", "vanilla"];
/// `[budget].policy` 可选项。
pub const BUDGET_POLICIES: [&str; 2] = ["warn", "fail"];

/// 可定位的表单字段（校验失败时用于聚焦 / 标红）。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FieldId {
    PackageName,
    PackageVersion,
    UiFramework,
    UiEntry,
    ThemeColor,
    CoreCrate,
    TargetFormat(String),
    PublishStores,
    BudgetSize,
    BudgetPolicy,
    RetentionCacheDays,
    RetentionCacheGib,
    RetentionArtifactBuilds,
    WorkspaceMembers,
}

/// 按 CLI 诊断文本 `message` 推测出错字段（尽力而为，认不出返回 `None`）。
pub fn field_for_error(message: &str) -> Option<FieldId> {
    let msg = message;
    if let Some(rest) = msg.split("[targets.").nth(1) {
        let id: String = rest.chars().take_while(|ch| *ch != ']').collect();
        if !id.is_empty() && rest.contains(']') {
            return Some(FieldId::TargetFormat(id));
        }
    }
    if msg.contains("目标 ") && msg.contains("不支持格式") {
        let id = msg
            .split("目标 ")
            .nth(1)?
            .split_whitespace()
            .next()?
            .trim_matches('`');
        if !id.is_empty() {
            return Some(FieldId::TargetFormat(id.to_string()));
        }
    }
    if msg.contains("[package].name") || msg.contains("product.name") || msg.contains("名称") {
        return Some(FieldId::PackageName);
    }
    if msg.contains("[package].version") || msg.contains("product.version") || msg.contains("版本")
    {
        return Some(FieldId::PackageVersion);
    }
    if msg.contains("[ui].framework") || msg.contains("framework") {
        return Some(FieldId::UiFramework);
    }
    if msg.contains("[ui].entry") {
        return Some(FieldId::UiEntry);
    }
    if msg.contains("theme_color") {
        return Some(FieldId::ThemeColor);
    }
    if msg.contains("[core].crate") {
        return Some(FieldId::CoreCrate);
    }
    if msg.contains("[publish]") {
        return Some(FieldId::PublishStores);
    }
    if msg.contains("[budget]") {
        if msg.contains("policy") {
            return Some(FieldId::BudgetPolicy);
        }
        return Some(FieldId::BudgetSize);
    }
    if msg.contains("[retention]")
        || msg.contains("cache_days")
        || msg.contains("cache_gib")
        || msg.contains("artifact_builds")
    {
        if msg.contains("cache_days") {
            return Some(FieldId::RetentionCacheDays);
        }
        if msg.contains("cache_gib") {
            return Some(FieldId::RetentionCacheGib);
        }
        if msg.contains("artifact_builds") {
            return Some(FieldId::RetentionArtifactBuilds);
        }
        return Some(FieldId::RetentionCacheDays);
    }
    if msg.contains("[workspace]") || msg.contains("工作区") {
        return Some(FieldId::WorkspaceMembers);
    }
    None
}

/// 将字节偏移换算成 1 起的行列号。
pub(crate) fn offset_to_line_col(text: &str, offset: usize) -> (usize, usize) {
    let mut end = offset.min(text.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let before = &text[..end];
    let line = before.bytes().filter(|b| *b == b'\n').count() + 1;
    let line_start = before.rfind('\n').map(|index| index + 1).unwrap_or(0);
    let column = before[line_start..].chars().count() + 1;
    (line, column)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_error_messages_to_fields() {
        assert_eq!(
            field_for_error("polypack.toml 字段非法：字段 product.name 非法"),
            Some(FieldId::PackageName)
        );
        assert_eq!(
            field_for_error("[ui].framework = \"x\" 不受支持"),
            Some(FieldId::UiFramework)
        );
        assert_eq!(
            field_for_error("目标 linux 不支持格式 weird"),
            Some(FieldId::TargetFormat("linux".into()))
        );
        assert_eq!(
            field_for_error("[targets.web].format 必须是字符串"),
            Some(FieldId::TargetFormat("web".into()))
        );
        assert_eq!(
            field_for_error("工作区 [workspace].members 不能为空"),
            Some(FieldId::WorkspaceMembers)
        );
        assert_eq!(field_for_error("未知错误"), None);
    }

    #[test]
    fn line_col_is_one_based() {
        assert_eq!(offset_to_line_col("a = 1\nb = 2\n", 6), (2, 1));
        assert_eq!(offset_to_line_col("a = 1\nb = [", 10), (2, 5));
    }
}
