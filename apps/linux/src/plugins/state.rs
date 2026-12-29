//! 本地索引状态与已安装插件读取（诚实反映实际落盘：`state.json` + `plugins/<id>/<version>/`）。
//!
//! CLI 布局：`<state>/state.json`（回滚基线）与 `<state>/plugins/<id>/<version>/plugin.wasm` + `entry.json`。
//! 安装不执行插件；缺少 `entry.json` 或制品时如实报告，不猜测。

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::model::DEFAULT_STATE_DIR;

/// `<state>/state.json` 的已验证索引 / 吊销基线。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct IndexState {
    pub index_sequence: u64,
    #[serde(default)]
    pub index_digest: String,
    pub revocations_sequence: u64,
    #[serde(default)]
    pub revocations_digest: String,
}

/// 一条已落盘的插件安装记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledPlugin {
    pub id: String,
    pub version: String,
    pub name: String,
    pub summary: String,
    pub sri: String,
    pub publisher: String,
    pub publisher_name: String,
    pub status: String,
    pub artifact_path: PathBuf,
    pub entry_path: PathBuf,
    pub artifact_present: bool,
}

impl InstalledPlugin {
    /// 相对工程根的安装目录展示（`plugins/<id>/<version>` 部分）。
    pub fn install_dir(&self) -> &Path {
        self.artifact_path
            .parent()
            .unwrap_or(self.artifact_path.as_path())
    }
}

/// 本地状态目录的读取结果（错误与缺失如实呈现）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InstalledListing {
    pub state: Option<IndexState>,
    pub state_error: Option<String>,
    pub plugins: Vec<InstalledPlugin>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct RawEntry {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    artifact: Option<RawArtifact>,
    #[serde(default)]
    publisher: Option<RawPublisher>,
    #[serde(default)]
    status: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawArtifact {
    #[serde(default)]
    sri: String,
}

#[derive(Debug, Default, Deserialize)]
struct RawPublisher {
    #[serde(default)]
    key_id: String,
    #[serde(default)]
    display_name: String,
}

/// 相对工程根展示路径（不在根下时原样显示）。
pub fn relative_to_root(root: &Path, path: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
        Err(_) => path.display().to_string(),
    }
}

/// 状态目录的落盘位置：空输入用 `.polypack/plugin-index`，相对路径相对工程根。
pub fn effective_state_dir(root: Option<&Path>, input: &str) -> PathBuf {
    let trimmed = input.trim();
    let path = if trimmed.is_empty() {
        PathBuf::from(DEFAULT_STATE_DIR)
    } else {
        PathBuf::from(trimmed)
    };
    if path.is_absolute() {
        return path;
    }
    match root {
        Some(root) => root.join(path),
        None => path,
    }
}

fn sorted_dirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    dirs
}

/// 读取 `<state_dir>` 下的状态基线与已安装插件（不抛错，问题进 `state_error` / `warnings`）。
pub fn read_installed(state_dir: &Path) -> InstalledListing {
    let mut listing = InstalledListing::default();
    let state_path = state_dir.join("state.json");
    if state_path.exists() {
        match std::fs::read_to_string(&state_path) {
            Ok(text) => match serde_json::from_str::<IndexState>(&text) {
                Ok(state) => listing.state = Some(state),
                Err(err) => {
                    listing.state_error = Some(format!(
                        "state.json 解析失败（{}）：{err}",
                        state_path.display()
                    ));
                }
            },
            Err(err) => {
                listing.state_error = Some(format!(
                    "无法读取 state.json（{}）：{err}",
                    state_path.display()
                ));
            }
        }
    }
    let plugins_dir = state_dir.join("plugins");
    if !plugins_dir.is_dir() {
        return listing;
    }
    for id_dir in sorted_dirs(&plugins_dir) {
        let dir_id = id_dir
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        for version_dir in sorted_dirs(&id_dir) {
            let dir_version = version_dir
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            let entry_path = version_dir.join("entry.json");
            let artifact_path = version_dir.join("plugin.wasm");
            let text = match std::fs::read_to_string(&entry_path) {
                Ok(text) => text,
                Err(_) => {
                    listing
                        .warnings
                        .push(format!("安装目录缺少 entry.json：{}", entry_path.display()));
                    continue;
                }
            };
            let raw: RawEntry = match serde_json::from_str(&text) {
                Ok(raw) => raw,
                Err(err) => {
                    listing.warnings.push(format!(
                        "entry.json 解析失败（{}）：{err}",
                        entry_path.display()
                    ));
                    continue;
                }
            };
            let artifact_present = artifact_path.is_file();
            if !artifact_present {
                listing.warnings.push(format!(
                    "安装目录缺少 plugin.wasm：{}",
                    artifact_path.display()
                ));
            }
            let artifact = raw.artifact.unwrap_or_default();
            let publisher = raw.publisher.unwrap_or_default();
            listing.plugins.push(InstalledPlugin {
                id: raw
                    .id
                    .filter(|v| !v.is_empty())
                    .unwrap_or_else(|| dir_id.clone()),
                version: raw.version.filter(|v| !v.is_empty()).unwrap_or(dir_version),
                name: raw.name.unwrap_or_default(),
                summary: raw.summary.unwrap_or_default(),
                sri: artifact.sri,
                publisher: publisher.key_id,
                publisher_name: publisher.display_name,
                status: raw.status.unwrap_or_default(),
                artifact_path,
                entry_path,
                artifact_present,
            });
        }
    }
    listing
        .plugins
        .sort_by(|a, b| (&a.id, &a.version).cmp(&(&b.id, &b.version)));
    listing
}
