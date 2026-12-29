//! 产物摘要（SHA-256）与耗时展示：文件按内容，目录按相对路径排序的确定性树摘要。

use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// 与 sidecar 同口径的产物摘要：文件 → 内容 SHA-256；目录 → 相对路径（`/` 分隔）排序后逐文件哈希。
/// 路径不存在或读取失败返回 `None`。
pub fn artifact_digest(path: &Path) -> Option<String> {
    if path.is_file() {
        let mut file = std::fs::File::open(path).ok()?;
        let mut hasher = Sha256::new();
        let mut buffer = [0u8; 16 * 1024];
        loop {
            let read = file.read(&mut buffer).ok()?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        return Some(format!("sha256:{:x}", hasher.finalize()));
    }
    if !path.is_dir() {
        return None;
    }
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).ok()?.flatten() {
            let file_type = entry.file_type().ok()?;
            if file_type.is_dir() {
                stack.push(entry.path());
            } else if file_type.is_file() {
                let relative = entry
                    .path()
                    .strip_prefix(path)
                    .ok()?
                    .to_string_lossy()
                    .replace('\\', "/");
                files.push((relative, entry.path()));
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut hasher = Sha256::new();
    for (relative, full) in files {
        hasher.update(relative.as_bytes());
        hasher.update([0]);
        let mut file = std::fs::File::open(&full).ok()?;
        let mut buffer = [0u8; 16 * 1024];
        loop {
            let read = file.read(&mut buffer).ok()?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
    }
    Some(format!("sha256:{:x}", hasher.finalize()))
}

/// 产物相对路径解析：绝对路径原样，否则相对工程根目录。
pub fn resolve_artifact_path(root: &Path, path: &str) -> PathBuf {
    let candidate = Path::new(path);
    if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        root.join(candidate)
    }
}

/// 毫秒耗时展示：`<1s` 用一位小数秒，分钟级 `1m 05s`。
pub fn format_duration_ms(ms: u64) -> String {
    if ms < 60_000 {
        format!("{:.1}s", ms as f64 / 1000.0)
    } else {
        let total_seconds = ms / 1000;
        format!("{}m {:02}s", total_seconds / 60, total_seconds % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("polypack-gtk-digest-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn file_digest_is_stable_sha256_and_changes_with_content() {
        let dir = temp_dir("file");
        let path = dir.join("app.bin");
        std::fs::write(&path, b"hello").unwrap();
        let first = artifact_digest(&path).unwrap();
        assert!(first.starts_with("sha256:"));
        assert_eq!(
            first,
            "sha256:2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
        assert_eq!(artifact_digest(&path).unwrap(), first);
        std::fs::write(&path, b"hello2").unwrap();
        assert_ne!(artifact_digest(&path).unwrap(), first);
        assert!(artifact_digest(&dir.join("missing")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn directory_digest_is_deterministic_and_order_independent() {
        let dir = temp_dir("tree");
        let first = dir.join("a");
        let second = dir.join("b");
        std::fs::create_dir_all(first.join("nested")).unwrap();
        std::fs::create_dir_all(&second).unwrap();
        std::fs::write(first.join("z.txt"), b"z").unwrap();
        std::fs::write(first.join("nested/x.txt"), b"x").unwrap();
        std::fs::write(second.join("a.txt"), b"a").unwrap();
        let digest = artifact_digest(&first).unwrap();
        assert_eq!(artifact_digest(&first).unwrap(), digest);
        assert_ne!(artifact_digest(&second).unwrap(), digest);
        std::fs::write(first.join("nested/x.txt"), b"y").unwrap();
        assert_ne!(artifact_digest(&first).unwrap(), digest);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolves_relative_and_absolute_paths_and_formats_duration() {
        assert_eq!(
            resolve_artifact_path(Path::new("/work/demo"), ".polypack/packages/a"),
            PathBuf::from("/work/demo/.polypack/packages/a")
        );
        assert_eq!(
            resolve_artifact_path(Path::new("/work/demo"), "/tmp/a"),
            PathBuf::from("/tmp/a")
        );
        assert_eq!(format_duration_ms(350), "0.3s");
        assert_eq!(format_duration_ms(12_340), "12.3s");
        assert_eq!(format_duration_ms(65_000), "1m 05s");
    }
}
