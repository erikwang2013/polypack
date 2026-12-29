//! 暂存产物定位与外部 lint 输出解析的共用小工具。
use super::*;

/// 打包暂存目录顶层的单件产物定位（`<staged>/*.<ext>`，排序取最新一份）；返回 `(路径, 份数)`。
///
/// 只扫暂存根：打包器的工作子目录（`wgt/`、`ipk/`、`webapp/`）不是产物落点。
pub(crate) fn staged_file(staged: &Path, ext: &str) -> Option<(PathBuf, usize)> {
    let mut candidates: Vec<PathBuf> = std::fs::read_dir(staged)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|e| e == ext))
        .collect();
    candidates.sort();
    let count = candidates.len();
    candidates.pop().map(|path| (path, count))
}

/// 暂存目录下的 ports 骨架（`<staged>/ports/<DISTNAME>/`；多个取字典序最后一份）。
pub(crate) fn staged_ports_dir(staged: &Path) -> Option<(PathBuf, usize)> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(staged.join("ports"))
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && path.join("Makefile").is_file())
        .collect();
    dirs.sort();
    let count = dirs.len();
    dirs.pop().map(|path| (path, count))
}

/// 暂存目录下的 pkg 暂存树（`<staged>/*.pkgstage/`，须有同名 `.manifest`；多个取字典序最后一份）。
pub(crate) fn staged_pkg(staged: &Path) -> Option<(PathBuf, PathBuf, usize)> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(staged)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_dir()
                && path.extension().is_some_and(|ext| ext == "pkgstage")
                && path.with_extension("manifest").is_file()
        })
        .collect();
    dirs.sort();
    let count = dirs.len();
    dirs.pop().map(|stage| {
        let manifest = stage.with_extension("manifest");
        (stage, manifest, count)
    })
}

/// 暂存目录下的 pkgsrc 骨架（`<staged>/pkgsrc/<DISTNAME>/`，须有 Makefile + PLIST；
/// 多个取字典序最后一份）。
pub(crate) fn staged_pkgsrc_dir(staged: &Path) -> Option<(PathBuf, usize)> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(staged.join("pkgsrc"))
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_dir() && path.join("Makefile").is_file() && path.join("PLIST").is_file()
        })
        .collect();
    dirs.sort();
    let count = dirs.len();
    dirs.pop().map(|path| (path, count))
}

/// 打包暂存目录里的目录产物定位（`<staged>/*<suffix>`，排序取最新一份）；返回 `(路径, 份数)`。
pub(crate) fn staged_dir(staged: &Path, suffix: &str) -> Option<(PathBuf, usize)> {
    let mut candidates: Vec<PathBuf> = std::fs::read_dir(staged)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_dir()
                && path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().ends_with(suffix))
        })
        .collect();
    candidates.sort();
    let count = candidates.len();
    candidates.pop().map(|path| (path, count))
}

/// 官方 lint 工具输出里的 error 行（`E:` 前缀 / ` E: ` 中缀；warning 不计）。
pub(crate) fn lint_error_lines(stdout: &[u8], stderr: &[u8]) -> Vec<String> {
    let mut text = String::from_utf8_lossy(stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(stderr));
    text.lines()
        .map(str::trim)
        .filter(|line| line.starts_with("E:") || line.contains(" E: "))
        .take(5)
        .map(str::to_string)
        .collect()
}
