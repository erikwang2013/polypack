//! 截图路径与目录安全操作：拒绝符号链接（含悬空链接）与越界路径，复制不覆盖既有文件。

use std::path::{Component, Path, PathBuf};

use super::metadata::{Platform, platform_dir};

/// 截图路径检查结果：安全文件 / 符号链接或逃逸 / 缺失。
pub enum ScreenshotStatus {
    Safe(PathBuf),
    Symlink,
    Missing,
}

/// 逐段检查平台目录与截图相对路径：任何一段是符号链接（含悬空链接）都返回 `Symlink`，
/// 而非当作缺失或跟随到平台目录之外。
pub fn inspect_screenshot(
    metadata_root: &Path,
    platform: Platform,
    relative: &str,
) -> ScreenshotStatus {
    let Ok(root_canon) = std::fs::canonicalize(metadata_root) else {
        return ScreenshotStatus::Missing;
    };
    let platform_dir = platform_dir(metadata_root, platform);
    let Ok(platform_meta) = std::fs::symlink_metadata(&platform_dir) else {
        return ScreenshotStatus::Missing;
    };
    if platform_meta.file_type().is_symlink() {
        return ScreenshotStatus::Symlink;
    }
    if !platform_meta.is_dir() {
        return ScreenshotStatus::Missing;
    }
    let Ok(platform_canon) = std::fs::canonicalize(&platform_dir) else {
        return ScreenshotStatus::Missing;
    };
    if !platform_canon.starts_with(&root_canon) {
        return ScreenshotStatus::Symlink;
    }
    let parts: Vec<_> = Path::new(relative).components().collect();
    let Some((last, dirs)) = parts.split_last() else {
        return ScreenshotStatus::Missing;
    };
    let mut current = platform_dir;
    for component in dirs {
        let Component::Normal(part) = component else {
            return ScreenshotStatus::Missing;
        };
        current.push(part);
        match std::fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => return ScreenshotStatus::Symlink,
            Ok(meta) if meta.is_dir() => {}
            _ => return ScreenshotStatus::Missing,
        }
    }
    let Component::Normal(file) = last else {
        return ScreenshotStatus::Missing;
    };
    current.push(file);
    match std::fs::symlink_metadata(&current) {
        Ok(meta) if meta.file_type().is_symlink() => return ScreenshotStatus::Symlink,
        Ok(meta) if meta.is_file() => {}
        _ => return ScreenshotStatus::Missing,
    }
    match std::fs::canonicalize(&current) {
        Ok(canon) if canon.starts_with(&platform_canon) && canon.starts_with(&root_canon) => {
            ScreenshotStatus::Safe(current)
        }
        Ok(_) => ScreenshotStatus::Symlink,
        Err(_) => ScreenshotStatus::Missing,
    }
}

/// 创建并校验平台截图目录：拒绝平台目录 / screenshots 目录为符号链接或越出根目录。
pub fn screenshots_dir_checked(
    metadata_root: &Path,
    platform: Platform,
) -> Result<(PathBuf, PathBuf), String> {
    std::fs::create_dir_all(metadata_root).map_err(|err| {
        format!(
            "无法创建 metadata 根目录 {}：{err}",
            metadata_root.display()
        )
    })?;
    let root_canon = std::fs::canonicalize(metadata_root).map_err(|err| {
        format!(
            "无法解析 metadata 根目录 {}：{err}",
            metadata_root.display()
        )
    })?;
    let platform_dir = platform_dir(metadata_root, platform);
    std::fs::create_dir_all(&platform_dir)
        .map_err(|err| format!("无法创建平台目录 {}：{err}", platform_dir.display()))?;
    if std::fs::symlink_metadata(&platform_dir)
        .map(|meta| meta.file_type().is_symlink())
        .unwrap_or(true)
    {
        return Err(format!(
            "平台目录不能是符号链接：{}",
            platform_dir.display()
        ));
    }
    let platform_canon = std::fs::canonicalize(&platform_dir)
        .map_err(|err| format!("无法解析平台目录 {}：{err}", platform_dir.display()))?;
    if !platform_canon.starts_with(&root_canon) {
        return Err(format!(
            "平台目录越出 metadata 根目录：{}",
            platform_dir.display()
        ));
    }
    let shots = platform_dir.join("screenshots");
    std::fs::create_dir_all(&shots)
        .map_err(|err| format!("无法创建截图目录 {}：{err}", shots.display()))?;
    if std::fs::symlink_metadata(&shots)
        .map(|meta| meta.file_type().is_symlink())
        .unwrap_or(true)
    {
        return Err(format!("截图目录不能是符号链接：{}", shots.display()));
    }
    let shots_canon = std::fs::canonicalize(&shots)
        .map_err(|err| format!("无法解析截图目录 {}：{err}", shots.display()))?;
    if !shots_canon.starts_with(&platform_canon) || !shots_canon.starts_with(&root_canon) {
        return Err(format!("截图目录越出平台目录：{}", shots.display()));
    }
    Ok((platform_canon, shots_canon))
}

/// 复制外部截图到平台 `screenshots/`：拒绝源/目录/目标符号链接；目标用 `create_new`，绝不覆盖既有文件。
pub fn copy_screenshot(
    source: &Path,
    metadata_root: &Path,
    platform: Platform,
) -> Result<PathBuf, String> {
    let source_meta = std::fs::symlink_metadata(source)
        .map_err(|err| format!("无法读取截图 {}：{err}", source.display()))?;
    if source_meta.file_type().is_symlink() {
        return Err(format!("截图不能是符号链接：{}", source.display()));
    }
    if !source_meta.is_file() {
        return Err(format!("截图路径不是普通文件：{}", source.display()));
    }
    let file_name = source
        .file_name()
        .ok_or_else(|| "截图路径缺少文件名".to_string())?
        .to_string_lossy()
        .to_string();
    let (_, shots_dir) = screenshots_dir_checked(metadata_root, platform)?;
    let first = shots_dir.join(&file_name);
    let path = Path::new(&file_name);
    let stem = path
        .file_stem()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_else(|| "shot".to_string());
    let ext = path
        .extension()
        .map(|value| value.to_string_lossy().to_string());
    for index in 0..1000 {
        let candidate = if index == 0 {
            first.clone()
        } else {
            let name = match &ext {
                Some(ext) => format!("{stem}-{}.{ext}", index + 1),
                None => format!("{stem}-{}", index + 1),
            };
            shots_dir.join(name)
        };
        match std::fs::symlink_metadata(&candidate) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(format!("截图目标不能是符号链接：{}", candidate.display()));
            }
            Ok(_) => continue,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(format!("无法检查截图目标 {}：{err}", candidate.display())),
        }
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        let mut dest = match options.open(&candidate) {
            Ok(file) => file,
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                if std::fs::symlink_metadata(&candidate)
                    .map(|meta| meta.file_type().is_symlink())
                    .unwrap_or(false)
                {
                    return Err(format!("截图目标不能是符号链接：{}", candidate.display()));
                }
                continue;
            }
            Err(err) => return Err(format!("无法创建截图目标 {}：{err}", candidate.display())),
        };
        let mut src = std::fs::File::open(source)
            .map_err(|err| format!("无法读取截图 {}：{err}", source.display()))?;
        if let Err(err) = std::io::copy(&mut src, &mut dest) {
            let _ = std::fs::remove_file(&candidate);
            return Err(format!("复制截图失败：{err}"));
        }
        return Ok(candidate);
    }
    Err("截图目标文件名重名过多".to_string())
}
