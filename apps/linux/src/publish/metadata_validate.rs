//! metadata 本地校验：按 CLI 同码同序返回 schema / 字段 / URL / 截图违规。

use std::path::{Component, Path};

use super::metadata::{
    MetadataDoc, Platform, SCHEMA_VERSION, Violation, length_units, normalize_locale,
};

pub fn bad(out: &mut Vec<Violation>, locale: &str, code: &str, field: &str, message: &str) {
    out.push(Violation {
        code: code.to_string(),
        locale: locale.to_string(),
        field: field.to_string(),
        message: message.to_string(),
    });
}

fn check_text(
    out: &mut Vec<Violation>,
    locale: &str,
    key: &str,
    value: &str,
    rule: (usize, usize),
    missing: bool,
) {
    if missing {
        bad(
            out,
            locale,
            "metadata.field_missing",
            key,
            &format!("缺少必填字段 {key}"),
        );
        return;
    }
    let trimmed = value.trim();
    if trimmed.is_empty() {
        bad(
            out,
            locale,
            "metadata.field_empty",
            key,
            &format!("字段 {key} 为空"),
        );
        return;
    }
    let units = length_units(trimmed);
    let (min, max) = rule;
    if units < min {
        bad(
            out,
            locale,
            "metadata.field_too_short",
            key,
            &format!("字段 {key} 过短：{units} < {min}"),
        );
    }
    if units > max {
        bad(
            out,
            locale,
            "metadata.field_too_long",
            key,
            &format!("字段 {key} 超长：{units} > {max}"),
        );
    }
}

fn check_url(out: &mut Vec<Violation>, locale: &str, key: &str, value: &str, missing: bool) {
    if missing {
        bad(
            out,
            locale,
            "metadata.field_missing",
            key,
            &format!("缺少必填字段 {key}"),
        );
        return;
    }
    let trimmed = value.trim();
    if trimmed.is_empty() {
        bad(
            out,
            locale,
            "metadata.field_empty",
            key,
            &format!("字段 {key} 为空"),
        );
    } else if !valid_url(trimmed) {
        bad(
            out,
            locale,
            "metadata.url_invalid",
            key,
            &format!("非法 URL：{trimmed}"),
        );
    }
}

/// 本地校验一个 locale 文档（按 CLI 同码同序返回全部违规）。
pub fn validate_doc(
    platform: Platform,
    metadata_root: &Path,
    locale: &str,
    doc: &MetadataDoc,
) -> Vec<Violation> {
    validate_doc_with_missing(platform, metadata_root, locale, doc, &[])
}

pub(crate) fn validate_doc_with_missing(
    platform: Platform,
    metadata_root: &Path,
    locale: &str,
    doc: &MetadataDoc,
    missing: &[&str],
) -> Vec<Violation> {
    let rules = platform.rules();
    let locale = normalize_locale(locale);
    let mut out = Vec::new();
    match doc.schema {
        Some(schema) if schema == SCHEMA_VERSION => {}
        Some(other) => bad(
            &mut out,
            &locale,
            "metadata.schema_unsupported",
            "schema",
            &format!("schema {other} 不受支持（支持 {SCHEMA_VERSION}）"),
        ),
        None => bad(
            &mut out,
            &locale,
            "metadata.schema_missing",
            "schema",
            &format!("缺少 schema（支持 {SCHEMA_VERSION}）"),
        ),
    }
    check_text(
        &mut out,
        &locale,
        "title",
        &doc.title,
        rules.title,
        missing.contains(&"title"),
    );
    check_text(
        &mut out,
        &locale,
        "short_description",
        &doc.short_description,
        rules.short_description,
        missing.contains(&"short_description"),
    );
    check_text(
        &mut out,
        &locale,
        "full_description",
        &doc.full_description,
        rules.full_description,
        missing.contains(&"full_description"),
    );

    let (min_items, max_items) = rules.keyword_items;
    if doc.keywords.len() < min_items {
        bad(
            &mut out,
            &locale,
            "metadata.keywords_too_few",
            "keywords",
            &format!("keywords 少于 {min_items} 项"),
        );
    }
    if doc.keywords.len() > max_items {
        bad(
            &mut out,
            &locale,
            "metadata.keywords_too_many",
            "keywords",
            &format!("keywords 多于 {max_items} 项"),
        );
    }
    let (min_units, max_units) = rules.keyword_units;
    for (index, item) in doc.keywords.iter().enumerate() {
        let field = format!("keywords[{index}]");
        let trimmed = item.trim();
        if trimmed.is_empty() {
            bad(
                &mut out,
                &locale,
                "metadata.keyword_empty",
                &field,
                &format!("{field} 为空"),
            );
            continue;
        }
        let units = length_units(trimmed);
        if units < min_units || units > max_units {
            bad(
                &mut out,
                &locale,
                "metadata.keyword_too_long",
                &field,
                &format!("{field} 长度越界"),
            );
        }
    }

    let count = doc.screenshots.len();
    if count < rules.screenshots_min {
        let code = if count == 0 && rules.screenshots_required {
            "metadata.screenshots_required"
        } else {
            "metadata.screenshots_too_few"
        };
        bad(
            &mut out,
            &locale,
            code,
            "screenshots",
            &format!("screenshots 至少需要 {} 个", rules.screenshots_min),
        );
    }
    if count > rules.screenshots_max {
        bad(
            &mut out,
            &locale,
            "metadata.screenshots_too_many",
            "screenshots",
            &format!("screenshots 多于 {} 个", rules.screenshots_max),
        );
    }
    for (index, item) in doc.screenshots.iter().enumerate() {
        let field = format!("screenshots[{index}]");
        let path = item.trim();
        if !relative_posix_path(path) {
            bad(
                &mut out,
                &locale,
                "metadata.screenshot_path_invalid",
                &field,
                &format!("{field} 不是相对 POSIX 路径：{path}"),
            );
            continue;
        }
        let ext = Path::new(path)
            .extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if !rules.screenshot_extensions.contains(&ext.as_str()) {
            bad(
                &mut out,
                &locale,
                "metadata.screenshot_extension",
                &field,
                &format!("{field} 扩展名 .{ext} 不支持"),
            );
        }
        match inspect_screenshot(metadata_root, platform, path) {
            ScreenshotStatus::Safe(_) => {}
            ScreenshotStatus::Symlink => bad(
                &mut out,
                &locale,
                "metadata.screenshot_path_invalid",
                &field,
                &format!("{field} 指向符号链接或越出平台目录：{path}"),
            ),
            ScreenshotStatus::Missing => bad(
                &mut out,
                &locale,
                "metadata.screenshot_path_missing",
                &field,
                &format!("{field} 文件不存在：{path}"),
            ),
        }
    }

    check_url(
        &mut out,
        &locale,
        "privacy_url",
        &doc.privacy_url,
        missing.contains(&"privacy_url"),
    );
    check_url(
        &mut out,
        &locale,
        "support_url",
        &doc.support_url,
        missing.contains(&"support_url"),
    );

    out.sort_by(|a, b| {
        (&a.locale, &a.field, &a.code, &a.message).cmp(&(&b.locale, &b.field, &b.code, &b.message))
    });
    out
}

fn relative_posix_path(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && Path::new(path)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

pub use super::metadata_fs::{
    ScreenshotStatus, copy_screenshot, inspect_screenshot, screenshots_dir_checked,
};

fn valid_url(value: &str) -> bool {
    let Some(rest) = value
        .strip_prefix("https://")
        .or_else(|| value.strip_prefix("http://"))
    else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let (host, port) = authority.rsplit_once(':').unwrap_or((authority, ""));
    !host.is_empty()
        && !host.starts_with('.')
        && !host.ends_with('.')
        && host.contains('.')
        && host
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '-')
        && !authority.contains('@')
        && (port.is_empty() || port.parse::<u16>().is_ok_and(|port| port > 0))
        && !value
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
}
