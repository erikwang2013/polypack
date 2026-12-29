//! 清理与存储总览：`clean` 参数 / 报告解析、`.polypack/` 分类目录大小（符号链接安全）。
//!
//! CLI 现实：`--artifacts` 同时清 `.polypack/artifacts` 与 `.polypack/packages`，没有独立的
//! `--packages` 开关；`clean` 没有 `--config`，以当前目录为工程根。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::sidecar::{Sidecar, SidecarOutput};

/// 存储总览的 `.polypack/` 子目录分类。
pub const STORAGE_KINDS: [&str; 7] = [
    "cache",
    "artifacts",
    "packages",
    "sbom",
    "publish",
    "repo",
    "plugin-index",
];

/// 清理范围勾选。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CleanSelection {
    pub cache: bool,
    pub artifacts: bool,
    pub packages: bool,
    pub all: bool,
}

impl CleanSelection {
    /// 默认勾选缓存 + 产物 + 打包产物（对应默认 `--cache --artifacts`，覆盖默认 clean 范围）。
    pub fn default_selection() -> Self {
        Self {
            cache: true,
            artifacts: true,
            packages: true,
            all: false,
        }
    }
}

/// 构建 `clean` 参数：`packages` 与 `artifacts` 共用 `--artifacts`；`all` 优先。
pub fn build_clean_args(selection: &CleanSelection, yes: bool) -> Result<Vec<String>, String> {
    let mut args = vec!["clean".to_string()];
    if selection.all {
        args.push("--all".to_string());
    } else {
        if selection.cache {
            args.push("--cache".to_string());
        }
        if selection.artifacts || selection.packages {
            args.push("--artifacts".to_string());
        }
        if args.len() == 1 {
            return Err("至少选择缓存或产物中的一项".to_string());
        }
    }
    if yes {
        args.push("--yes".to_string());
    }
    Ok(args)
}

/// clean 报告的 `kinds[]` 一项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CleanKind {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub entries: u64,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub storage: String,
}

/// `event:"clean"` 报告。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CleanReport {
    #[serde(default)]
    pub dry_run: bool,
    #[serde(default)]
    pub entries: u64,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub cache_entries: u64,
    #[serde(default)]
    pub artifact_snapshots: u64,
    #[serde(default)]
    pub package_dirs: u64,
    #[serde(default)]
    pub kinds: Vec<CleanKind>,
}

/// 取出最后一条 `event:"clean"` 报告。
pub fn parse_clean_report(events: &[Value]) -> Option<CleanReport> {
    events
        .iter()
        .rev()
        .find(|event| event.get("event").and_then(Value::as_str) == Some("clean"))
        .and_then(|event| serde_json::from_value::<CleanReport>(event.clone()).ok())
}

/// `.polypack/` 下一个分类目录的存储占用。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageCategory {
    pub kind: &'static str,
    pub path: PathBuf,
    pub exists: bool,
    pub files: u64,
    pub bytes: u64,
}

/// 工程 `.polypack/` 存储总览。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageOverview {
    pub polypack_dir: PathBuf,
    pub categories: Vec<StorageCategory>,
    pub total_files: u64,
    pub total_bytes: u64,
}

/// 统计工程根 `.polypack/{cache,artifacts,packages,sbom,publish,repo,plugin-index}` 占用。
pub fn storage_overview(root: &Path) -> StorageOverview {
    let polypack_dir = root.join(".polypack");
    let mut categories = Vec::with_capacity(STORAGE_KINDS.len());
    let (mut total_files, mut total_bytes) = (0u64, 0u64);
    for kind in STORAGE_KINDS {
        let path = polypack_dir.join(kind);
        let exists = std::fs::symlink_metadata(&path)
            .map(|meta| meta.is_dir())
            .unwrap_or(false);
        let (files, bytes) = if exists { dir_size(&path) } else { (0, 0) };
        total_files += files;
        total_bytes += bytes;
        categories.push(StorageCategory {
            kind,
            path,
            exists,
            files,
            bytes,
        });
    }
    StorageOverview {
        polypack_dir,
        categories,
        total_files,
        total_bytes,
    }
}

/// 符号链接安全的目录大小统计：不跟随符号链接（避免环 / 越界），只统计普通文件。
/// 返回 `(文件数, 字节数)`；不可读目录项尽力跳过。
pub fn dir_size(dir: &Path) -> (u64, u64) {
    if !std::fs::symlink_metadata(dir)
        .map(|meta| meta.is_dir())
        .unwrap_or(false)
    {
        return (0, 0);
    }
    let mut files = 0u64;
    let mut bytes = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                stack.push(entry.path());
            } else if file_type.is_file()
                && let Ok(meta) = entry.metadata()
            {
                files += 1;
                bytes += meta.len();
            }
        }
    }
    (files, bytes)
}

/// 运行 `clean`：`cwd` 必须是工程根（CLI 没有 `--config`，按当前目录解析 `.polypack/`）。
pub fn run_clean(
    sidecar: &Sidecar,
    selection: &CleanSelection,
    yes: bool,
    cwd: &Path,
    env: &BTreeMap<String, String>,
    extra_path: &[String],
) -> Result<SidecarOutput, String> {
    if !cwd.is_dir() {
        return Err("工程根目录不存在，无法执行清理".to_string());
    }
    let args = build_clean_args(selection, yes)?;
    sidecar.run_json(&args, Some(cwd), env, extra_path)
}
