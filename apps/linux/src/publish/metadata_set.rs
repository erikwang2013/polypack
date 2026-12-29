//! metadata 平台目录整组扫描与校验（与 CLI `metadata::load` 同码同序）。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::metadata::{
    DEFAULT_LOCALE, MetadataDoc, Platform, Violation, normalize_locale, parse_doc_checked,
    platform_dir,
};
use super::metadata_validate::{bad, validate_doc_with_missing};

/// 校验整个平台目录：`default.toml` 必填，所有 locale 均需通过；解析/类型错误按违规回报。
pub fn validate_metadata_dir(metadata_root: &Path, platform: Platform) -> Vec<Violation> {
    validate_set(metadata_root, platform, None)
}

/// 校验目录；`override_doc` 用于保存前以候选文档替换目标 locale（目录中其余 locale 仍校验）。
pub fn validate_set(
    metadata_root: &Path,
    platform: Platform,
    override_doc: Option<(&str, &MetadataDoc)>,
) -> Vec<Violation> {
    let dir = platform_dir(metadata_root, platform);
    let mut out = Vec::new();
    let mut files: Vec<(String, String, PathBuf)> = Vec::new();
    match std::fs::read_dir(&dir) {
        Ok(entries) => {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file()
                    && path.extension().and_then(|ext| ext.to_str()) == Some("toml")
                    && let Some(stem) = path.file_stem().and_then(|stem| stem.to_str())
                {
                    files.push((stem.to_string(), normalize_locale(stem), path));
                }
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => bad(
            &mut out,
            "",
            "metadata.file_read",
            "",
            &format!("无法读取 {}：{err}", dir.display()),
        ),
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let override_key = override_doc.map(|(locale, _)| normalize_locale(locale));
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for (raw_name, key, path) in files {
        if let Some(previous) = seen.get(&key) {
            bad(
                &mut out,
                &key,
                "metadata.locale_duplicate",
                "",
                &format!("重复 locale：{previous}.toml / {raw_name}.toml"),
            );
            continue;
        }
        seen.insert(key.clone(), raw_name);
        let is_target = override_key.as_deref() == Some(key.as_str());
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) => {
                bad(
                    &mut out,
                    &key,
                    "metadata.file_read",
                    "",
                    &format!("{}：{err}", path.display()),
                );
                continue;
            }
        };
        let parsed = match parse_doc_checked(&text) {
            Ok(parsed) => parsed,
            Err(err) => {
                bad(
                    &mut out,
                    &key,
                    "metadata.parse",
                    "",
                    &format!("{}：{err}", path.display()),
                );
                continue;
            }
        };
        if is_target {
            let (_, doc) = override_doc.expect("override_key 来自 override_doc");
            out.extend(validate_doc_with_missing(
                platform,
                metadata_root,
                &key,
                doc,
                &[],
            ));
        } else {
            out.extend(validate_doc_with_missing(
                platform,
                metadata_root,
                &key,
                &parsed.doc,
                &parsed.missing_fields,
            ));
        }
    }
    if let Some((locale, doc)) = override_doc {
        let key = normalize_locale(locale);
        if !seen.contains_key(&key) {
            seen.insert(key.clone(), locale.to_string());
            out.extend(validate_doc_with_missing(
                platform,
                metadata_root,
                &key,
                doc,
                &[],
            ));
        }
    }
    if !seen.contains_key(DEFAULT_LOCALE) {
        bad(
            &mut out,
            "",
            "metadata.default_missing",
            "",
            "缺少 default.toml",
        );
    }
    out.sort_by(|a, b| {
        (&a.locale, &a.field, &a.code, &a.message).cmp(&(&b.locale, &b.field, &b.code, &b.message))
    });
    out
}
