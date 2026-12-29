//! OTA 更新清单版本目录：列出 `<channel>/<version>.json(.sig)` 并原子回滚为 `latest.json`。
//!
//! 回滚只复制字节（版本副本与签名随字节复用），不重新签名、不触网。

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// `<updates root>/<channel>` 目录。
pub fn channel_dir(updates_root: &Path, channel: &str) -> PathBuf {
    updates_root.join(channel.trim())
}

/// 与 CLI 一致：`<path>.sig`（追加到文件名，不覆盖原扩展名）。
pub fn version_sig_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_default();
    name.push(".sig");
    path.with_file_name(name)
}

/// 渠道名作为路径段的安全检查（空、分隔符与 `..` 一律拒绝）。
pub fn valid_channel_segment(channel: &str) -> bool {
    let channel = channel.trim();
    !channel.is_empty()
        && !channel.contains(['/', '\\'])
        && !channel.contains("..")
        && !channel.starts_with('.')
}

/// 版本副本条目。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtaVersion {
    pub version: String,
    pub manifest: PathBuf,
    pub signature: PathBuf,
    pub has_signature: bool,
    pub bytes: u64,
    pub modified_unix: u64,
    /// 与当前 `latest.json` 字节一致（即当前生效版本）。
    pub is_latest: bool,
}

/// 渠道目录扫描结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OtaVersions {
    pub channel: String,
    pub channel_dir: PathBuf,
    pub latest_manifest: Option<PathBuf>,
    pub latest_version: Option<String>,
    pub versions: Vec<OtaVersion>,
    pub errors: Vec<String>,
}

fn manifest_version(bytes: &[u8]) -> Option<String> {
    let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    value
        .get("version")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|version| !version.is_empty())
        .map(str::to_string)
}

fn version_key(version: &str) -> Vec<u64> {
    let stripped = version.trim().trim_start_matches('v');
    let core = stripped.split(['-', '+']).next().unwrap_or("");
    core.split('.')
        .map(|part| part.parse::<u64>().unwrap_or(0))
        .collect()
}

fn modified_unix(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

/// 列出渠道目录内的版本副本（最新在前；`latest.json` 单独给出当前版本）。
pub fn list_versions(updates_root: &Path, channel: &str) -> OtaVersions {
    let channel = channel.trim();
    let dir = channel_dir(updates_root, channel);
    let mut out = OtaVersions {
        channel: channel.to_string(),
        channel_dir: dir.clone(),
        ..OtaVersions::default()
    };
    if !valid_channel_segment(channel) {
        out.errors
            .push(format!("渠道名非法：{channel:?}（不得为空、包含 / 或 ..）"));
        return out;
    }
    let Ok(entries) = std::fs::read_dir(&dir) else {
        out.errors
            .push(format!("版本目录不存在或不可读：{}", dir.display()));
        return out;
    };
    let latest_path = dir.join("latest.json");
    let latest_bytes = std::fs::read(&latest_path).ok();
    let latest_sig_bytes = std::fs::read(dir.join("latest.json.sig")).ok();
    if latest_bytes.is_some() {
        out.latest_manifest = Some(latest_path.clone());
        out.latest_version = latest_bytes.as_deref().and_then(manifest_version);
    }
    let mut names: Vec<(PathBuf, String)> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter_map(|path| {
            let name = path.file_name()?.to_str()?.to_string();
            if name == "latest.json"
                || name.starts_with('.')
                || !name.ends_with(".json")
                || name.len() <= ".json".len()
            {
                return None;
            }
            let stem = name[..name.len() - ".json".len()].to_string();
            Some((path, stem))
        })
        .collect();
    names.sort();
    for (path, stem) in names {
        let Ok(meta) = std::fs::metadata(&path) else {
            out.errors
                .push(format!("无法读取版本清单：{}", path.display()));
            continue;
        };
        let bytes = std::fs::read(&path).unwrap_or_default();
        let version = manifest_version(&bytes).unwrap_or(stem);
        let signature = version_sig_path(&path);
        let has_signature = signature.is_file();
        let signature_bytes = std::fs::read(&signature).ok();
        let is_latest = latest_bytes
            .as_deref()
            .is_some_and(|latest| latest == bytes.as_slice())
            && latest_sig_bytes
                .as_deref()
                .zip(signature_bytes.as_deref())
                .is_some_and(|(latest_sig, version_sig)| latest_sig == version_sig);
        out.versions.push(OtaVersion {
            version,
            manifest: path,
            signature,
            has_signature,
            bytes: meta.len(),
            modified_unix: modified_unix(&meta),
            is_latest,
        });
    }
    out.versions.sort_by(|left, right| {
        version_key(&right.version)
            .cmp(&version_key(&left.version))
            .then_with(|| right.modified_unix.cmp(&left.modified_unix))
            .then_with(|| left.manifest.cmp(&right.manifest))
    });
    out
}

/// 回滚失败原因（不含任何凭据 / 内容）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RollbackError {
    InvalidTarget(String),
    MissingManifest(String),
    MissingSignature(String),
    Read { path: PathBuf, reason: String },
    Write { path: PathBuf, reason: String },
}

impl RollbackError {
    /// 当前语言文案。
    pub fn message(&self, lang: &str) -> String {
        let zh = lang == "zh";
        match self {
            Self::InvalidTarget(reason) => {
                if zh {
                    format!("回滚目标非法：{reason}")
                } else {
                    format!("Invalid rollback target: {reason}")
                }
            }
            Self::MissingManifest(path) => {
                if zh {
                    format!("版本清单不存在：{path}")
                } else {
                    format!("Versioned manifest not found: {path}")
                }
            }
            Self::MissingSignature(path) => {
                if zh {
                    format!("版本签名不存在：{path}（签名随清单字节复用，必须有 .sig）")
                } else {
                    format!(
                        "Version signature not found: {path} (rollback reuses the signature bytes and requires .sig)"
                    )
                }
            }
            Self::Read { path, reason } => {
                if zh {
                    format!("读取失败（{}）：{reason}", path.display())
                } else {
                    format!("Read failed ({}): {reason}", path.display())
                }
            }
            Self::Write { path, reason } => {
                if zh {
                    format!("写入失败（{}）：{reason}", path.display())
                } else {
                    format!("Write failed ({}): {reason}", path.display())
                }
            }
        }
    }
}

/// 回滚结果（目标路径与复制的清单字节数）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RollbackResult {
    pub source_manifest: PathBuf,
    pub source_signature: PathBuf,
    pub latest_manifest: PathBuf,
    pub latest_signature: PathBuf,
    pub bytes: u64,
}

fn write_error(path: &Path, err: std::io::Error) -> RollbackError {
    RollbackError::Write {
        path: path.to_path_buf(),
        reason: err.to_string(),
    }
}

fn regular_file_bytes(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() {
        return None;
    }
    std::fs::read(path).ok()
}

fn restore_latest_manifest(path: &Path, backup: &Option<Vec<u8>>) {
    match backup {
        Some(bytes) => {
            let _ = crate::fsutil::write_atomic(path, bytes, None);
        }
        None => {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// 校验更新根目录下的回滚目标：仅接受渠道子目录内的普通版本清单，目录从选中文件推导。
pub fn rollback_selected(
    updates_root: &Path,
    version_file: &Path,
) -> Result<RollbackResult, RollbackError> {
    let root_canon = std::fs::canonicalize(updates_root).map_err(|err| {
        RollbackError::InvalidTarget(format!(
            "更新根目录不可用 {}：{err}",
            updates_root.display()
        ))
    })?;
    let meta = std::fs::symlink_metadata(version_file).map_err(|err| {
        RollbackError::InvalidTarget(format!("版本清单不可用 {}：{err}", version_file.display()))
    })?;
    if meta.file_type().is_symlink() {
        return Err(RollbackError::InvalidTarget(format!(
            "版本清单不能是符号链接：{}",
            version_file.display()
        )));
    }
    if !meta.is_file() {
        return Err(RollbackError::MissingManifest(
            version_file.display().to_string(),
        ));
    }
    let file_canon = std::fs::canonicalize(version_file).map_err(|err| {
        RollbackError::InvalidTarget(format!(
            "无法解析版本清单 {}：{err}",
            version_file.display()
        ))
    })?;
    let dir = file_canon
        .parent()
        .ok_or_else(|| RollbackError::InvalidTarget("版本清单缺少父目录".to_string()))?;
    if dir == root_canon || !dir.starts_with(&root_canon) {
        return Err(RollbackError::InvalidTarget(format!(
            "版本清单必须位于更新根目录 {} 的渠道子目录内",
            updates_root.display()
        )));
    }
    if dir.parent() != Some(root_canon.as_path()) {
        return Err(RollbackError::InvalidTarget(
            "版本清单必须直接位于渠道目录内".to_string(),
        ));
    }
    let channel = dir
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    if !valid_channel_segment(channel) {
        return Err(RollbackError::InvalidTarget(format!(
            "渠道目录名非法：{channel:?}"
        )));
    }
    // 目录从选中文件推导（而非调用方传入的原始渠道文本）。
    rollback_to_latest(dir, &file_canon)
}

/// 把选中版本副本的清单与签名原样复制为 `latest.json` + `latest.json.sig`（同目录临时文件 + rename）。
/// 验证目标位于合法渠道目录且无符号链接；第二次 rename 失败时恢复原 `latest.json` 字节。
pub fn rollback_to_latest(
    channel_dir: &Path,
    version_file: &Path,
) -> Result<RollbackResult, RollbackError> {
    let dir_name = channel_dir
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    if !valid_channel_segment(dir_name) {
        return Err(RollbackError::InvalidTarget(format!(
            "渠道目录名非法：{}",
            channel_dir.display()
        )));
    }
    let dir_meta = std::fs::symlink_metadata(channel_dir).map_err(|err| {
        RollbackError::InvalidTarget(format!("渠道目录不可用 {}：{err}", channel_dir.display()))
    })?;
    if dir_meta.file_type().is_symlink() || !dir_meta.is_dir() {
        return Err(RollbackError::InvalidTarget(format!(
            "渠道目录必须是普通目录：{}",
            channel_dir.display()
        )));
    }
    let dir_canon = std::fs::canonicalize(channel_dir).map_err(|err| {
        RollbackError::InvalidTarget(format!("渠道目录不可用 {}：{err}", channel_dir.display()))
    })?;
    let name = version_file
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| RollbackError::InvalidTarget("缺少版本清单文件名".to_string()))?;
    if name == "latest.json" {
        return Err(RollbackError::InvalidTarget(
            "不能把 latest.json 回滚到自身".to_string(),
        ));
    }
    if !name.ends_with(".json") || name.len() <= ".json".len() {
        return Err(RollbackError::InvalidTarget(format!(
            "版本清单必须是 <version>.json：{name}"
        )));
    }
    if version_file.parent() != Some(channel_dir) {
        return Err(RollbackError::InvalidTarget(format!(
            "版本清单必须位于渠道目录 {} 内",
            channel_dir.display()
        )));
    }
    let version_meta = match std::fs::symlink_metadata(version_file) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(RollbackError::MissingManifest(
                version_file.display().to_string(),
            ));
        }
        Err(err) => {
            return Err(RollbackError::Read {
                path: version_file.to_path_buf(),
                reason: err.to_string(),
            });
        }
    };
    if version_meta.file_type().is_symlink() {
        return Err(RollbackError::InvalidTarget(format!(
            "版本清单不能是符号链接：{}",
            version_file.display()
        )));
    }
    if !version_meta.is_file() {
        return Err(RollbackError::MissingManifest(
            version_file.display().to_string(),
        ));
    }
    let version_canon = std::fs::canonicalize(version_file).map_err(|err| {
        RollbackError::InvalidTarget(format!(
            "无法解析版本清单 {}：{err}",
            version_file.display()
        ))
    })?;
    if version_canon.parent() != Some(dir_canon.as_path()) {
        return Err(RollbackError::InvalidTarget(format!(
            "版本清单越出渠道目录 {}：{}",
            channel_dir.display(),
            version_file.display()
        )));
    }
    let signature_file = version_sig_path(version_file);
    let sig_meta = match std::fs::symlink_metadata(&signature_file) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(RollbackError::MissingSignature(
                signature_file.display().to_string(),
            ));
        }
        Err(err) => {
            return Err(RollbackError::Read {
                path: signature_file,
                reason: err.to_string(),
            });
        }
    };
    if sig_meta.file_type().is_symlink() {
        return Err(RollbackError::InvalidTarget(format!(
            "版本签名不能是符号链接：{}",
            signature_file.display()
        )));
    }
    if !sig_meta.is_file() {
        return Err(RollbackError::MissingSignature(
            signature_file.display().to_string(),
        ));
    }
    let sig_canon = std::fs::canonicalize(&signature_file).map_err(|err| {
        RollbackError::InvalidTarget(format!(
            "无法解析版本签名 {}：{err}",
            signature_file.display()
        ))
    })?;
    if sig_canon.parent() != Some(dir_canon.as_path()) {
        return Err(RollbackError::InvalidTarget(format!(
            "版本签名越出渠道目录 {}：{}",
            channel_dir.display(),
            signature_file.display()
        )));
    }
    let manifest = std::fs::read(version_file).map_err(|err| RollbackError::Read {
        path: version_file.to_path_buf(),
        reason: err.to_string(),
    })?;
    let signature = std::fs::read(&signature_file).map_err(|err| RollbackError::Read {
        path: signature_file.clone(),
        reason: err.to_string(),
    })?;
    let latest_manifest = channel_dir.join("latest.json");
    let latest_signature = channel_dir.join("latest.json.sig");
    let backup_manifest = regular_file_bytes(&latest_manifest);
    let temp_manifest = crate::fsutil::write_temp(&latest_manifest, &manifest, None)
        .map_err(|err| write_error(&latest_manifest, err))?;
    let temp_signature = match crate::fsutil::write_temp(&latest_signature, &signature, None) {
        Ok(temp) => temp,
        Err(err) => {
            let _ = std::fs::remove_file(&temp_manifest);
            return Err(write_error(&latest_signature, err));
        }
    };
    if let Err(err) = crate::fsutil::commit_temp(&temp_manifest, &latest_manifest) {
        let _ = std::fs::remove_file(&temp_manifest);
        let _ = std::fs::remove_file(&temp_signature);
        return Err(write_error(&latest_manifest, err));
    }
    if let Err(err) = crate::fsutil::commit_temp(&temp_signature, &latest_signature) {
        let _ = std::fs::remove_file(&temp_signature);
        restore_latest_manifest(&latest_manifest, &backup_manifest);
        return Err(write_error(&latest_signature, err));
    }
    Ok(RollbackResult {
        source_manifest: version_file.to_path_buf(),
        source_signature: signature_file,
        latest_manifest,
        latest_signature,
        bytes: manifest.len() as u64,
    })
}
