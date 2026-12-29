//! 发布回执读取：`.polypack/release/<target>/<version>-<digest16>.json` 历史（最新在前）。
//!
//! 回执 schema v1 与 `crates/polypack-cli/src/release.rs` 对齐；结构只保留非机密字段。

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::events::ReleaseArtifact;

/// 回执 schema 版本（CLI 侧 `SCHEMA_VERSION`）。
pub const RELEASE_RECEIPT_SCHEMA_VERSION: u32 = 1;

/// 仓库发布回执（目标 + 版本 + 清单摘要一份；永久保留）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ReleaseReceipt {
    pub schema_version: u32,
    pub target: String,
    pub version: String,
    /// 仓库根（绝对路径；换仓库即不同发布）。
    pub repo: String,
    /// 回执里为 `deb` / `rpm` / `pkg` / `pkgsrc`；事件里为扩展名（如 `tgz`）。
    pub repo_kind: String,
    pub manifest_digest: String,
    pub cache_key: Option<String>,
    pub sbom_digest: Option<String>,
    pub artifacts: Vec<ReleaseArtifact>,
    pub runs: u64,
    pub first_unix: u64,
    pub last_unix: u64,
}

/// 回执及其文件路径。
#[derive(Debug, Clone, PartialEq)]
pub struct ReleaseReceiptRecord {
    pub path: PathBuf,
    pub receipt: ReleaseReceipt,
}

/// 一次回执扫描结果（坏文件只进 errors，不阻断列表）。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReleaseReceiptHistory {
    pub records: Vec<ReleaseReceiptRecord>,
    pub errors: Vec<String>,
}

/// 回执根目录 `<project root>/.polypack/release`。
pub fn release_receipt_root(project_root: &Path) -> PathBuf {
    project_root.join(".polypack").join("release")
}

/// 回执种类展示：事件里的扩展名 `tgz` 归一为 `pkgsrc (tgz)`，回执值原样展示。
pub fn repo_kind_display(raw: &str) -> String {
    match raw.trim() {
        "tgz" => "pkgsrc (tgz)".to_string(),
        other => other.to_string(),
    }
}

/// 读取单份回执：校验 schema 版本（不展示任何凭据字段）。
pub fn load_release_receipt(path: &Path) -> Result<ReleaseReceipt, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|err| format!("回执不可读（{}）：{err}", path.display()))?;
    let receipt: ReleaseReceipt = serde_json::from_str(&text)
        .map_err(|err| format!("回执解析失败（{}）：{err}", path.display()))?;
    if receipt.schema_version != RELEASE_RECEIPT_SCHEMA_VERSION {
        return Err(format!(
            "回执 schema {} 不受支持（支持 {RELEASE_RECEIPT_SCHEMA_VERSION}）：{}",
            receipt.schema_version,
            path.display()
        ));
    }
    Ok(receipt)
}

/// 扫描回执历史：跨目标收集 `.json`，按 `last_unix` 倒序（同刻按路径稳定排序）。
pub fn read_release_receipts(project_root: &Path) -> ReleaseReceiptHistory {
    let root = release_receipt_root(project_root);
    let mut history = ReleaseReceiptHistory::default();
    let Ok(entries) = std::fs::read_dir(&root) else {
        return history;
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    for dir in dirs {
        let Ok(files) = std::fs::read_dir(&dir) else {
            history
                .errors
                .push(format!("无法读取回执目录：{}", dir.display()));
            continue;
        };
        let mut paths: Vec<PathBuf> = files
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.is_file()
                    && path.extension().is_some_and(|ext| ext == "json")
                    && !path
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().ends_with(".tmp"))
            })
            .collect();
        paths.sort();
        for path in paths {
            match load_release_receipt(&path) {
                Ok(receipt) => history.records.push(ReleaseReceiptRecord { path, receipt }),
                Err(err) => history.errors.push(err),
            }
        }
    }
    history.records.sort_by(|left, right| {
        right
            .receipt
            .last_unix
            .cmp(&left.receipt.last_unix)
            .then_with(|| left.path.cmp(&right.path))
    });
    history
}
