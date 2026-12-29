//! 工作区成员目录安全解析：拒绝绝对路径、`..` 越界与符号链接逃逸（与 CLI workspace 规则一致）。

use std::path::{Component, Path, PathBuf};

/// 成员路径词法规范化：只接受根内相对路径（`.` 忽略、`..` 不得越顶）。
pub fn member_relative(member: &str) -> Result<PathBuf, String> {
    let trimmed = member.trim();
    let raw = Path::new(trimmed);
    let bytes = trimmed.as_bytes();
    let looks_absolute = raw.is_absolute()
        || trimmed.starts_with('\\')
        || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':');
    if looks_absolute {
        return Err(format!("工作区成员路径必须是相对路径：{trimmed}"));
    }
    let mut relative = PathBuf::new();
    for component in raw.components() {
        match component {
            Component::Normal(part) => relative.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                if !relative.pop() {
                    return Err(format!("工作区成员路径越出工作区根：{trimmed}"));
                }
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(format!("工作区成员路径必须是相对路径：{trimmed}"));
            }
        }
    }
    if relative.as_os_str().is_empty() {
        return Err("工作区成员路径不能为空".to_string());
    }
    Ok(relative)
}

/// 解析单个成员目录：规范根 + 规范成员必须仍在根内且为目录。
pub fn resolve_member(root: &Path, member: &str) -> Result<PathBuf, String> {
    let relative = member_relative(member)?;
    let root_canon = std::fs::canonicalize(root)
        .map_err(|err| format!("无法解析工作区根 {}：{err}", root.display()))?;
    let joined = root_canon.join(&relative);
    let canonical = std::fs::canonicalize(&joined)
        .map_err(|err| format!("工作区成员目录不可用 {member}：{err}"))?;
    if !canonical.starts_with(&root_canon) {
        return Err(format!("工作区成员越出工作区根：{member}"));
    }
    if !canonical.is_dir() {
        return Err(format!("工作区成员不是目录：{member}"));
    }
    Ok(canonical)
}

/// 解析全部成员为安全目录（跳过非法成员，保持声明顺序）。
pub fn member_dirs(root: &Path, members: &[String]) -> Vec<PathBuf> {
    members
        .iter()
        .filter_map(|member| resolve_member(root, member).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!(
            "polypack-ws-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&base).unwrap();
        base
    }

    #[test]
    fn rejects_traversal_absolute_and_symlink_escape() {
        let base = temp_root("escape");
        let root = base.join("root");
        let outside = base.join("outside");
        std::fs::create_dir_all(root.join("apps/a")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();

        assert!(resolve_member(&root, "apps/a").unwrap().ends_with("apps/a"));
        assert!(
            resolve_member(&root, "apps/../apps/a")
                .unwrap()
                .ends_with("apps/a")
        );
        assert!(resolve_member(&root, "../outside").is_err());
        assert!(resolve_member(&root, "/etc").is_err());
        assert!(resolve_member(&root, &outside.to_string_lossy()).is_err());
        assert!(resolve_member(&root, "link").is_err());
        assert!(resolve_member(&root, "apps/missing").is_err());
        assert_eq!(
            member_dirs(
                &root,
                &["apps/a".into(), "../outside".into(), "link".into()]
            )
            .len(),
            1
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn member_relative_normalizes_inner_dotdot() {
        assert_eq!(
            member_relative("./apps/../apps/a").unwrap(),
            PathBuf::from("apps/a")
        );
        assert!(member_relative("").is_err());
        assert!(member_relative("../x").is_err());
        assert!(member_relative("C:\\x").is_err());
    }
}
