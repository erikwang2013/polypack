//! CLI 侧的项目装载与目录约定（`.polypack/` 下的缓存与产物快照）。

use std::path::{Path, PathBuf};

use polypack_core::{Diagnostic, JsonSink, PolypackConfig, Project, codes};

/// 从 `polypack.toml` 装载项目上下文；根目录 = 配置文件所在目录。
pub fn load(config: &Path) -> Result<Project, Diagnostic> {
    let config_model = PolypackConfig::load(config).map_err(|err| {
        let mut diagnostic = err.diagnostic();
        if let Some(hint) = &mut diagnostic.hint {
            *hint = format!("{hint}（当前配置路径: {}）", config.display());
        }
        diagnostic
    })?;
    // 根目录必须绝对：阶段会以「根目录下的子目录」为 cwd 起子进程（cargo），
    // 相对路径在子进程里会相对子进程 cwd 解析，导致产物落到 core/core/target。
    let absolute = std::fs::canonicalize(config).unwrap_or_else(|_| match config.is_absolute() {
        true => config.to_path_buf(),
        false => std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(config),
    });
    let root = absolute
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .to_path_buf();
    Ok(Project::new(root, config_model))
}

/// 构建缓存根目录：`<root>/.polypack/cache`。
pub fn cache_root(root: &Path) -> PathBuf {
    root.join(".polypack").join("cache")
}

/// 产物快照根目录：`<root>/.polypack/artifacts`。
pub fn artifacts_root(root: &Path) -> PathBuf {
    root.join(".polypack").join("artifacts")
}

/// 打包暂存根目录：`<root>/.polypack/packages`（每次构建重写，构建后被快照收走）。
pub fn packages_root(root: &Path) -> PathBuf {
    root.join(".polypack").join("packages")
}

/// 本次构建的缓存根：单应用 = `<root>/.polypack/cache`；
/// 工作区成员 = `<workspace>/.polypack/cache`（所有成员共享，compile 键不含 app id）。
pub fn app_cache_root(project: &polypack_core::Project) -> PathBuf {
    cache_root(state_root(project))
}

/// 本次构建的产物快照根：工作区成员隔离到 `<workspace>/.polypack/artifacts/<app>`。
pub fn app_artifacts_root(project: &polypack_core::Project) -> PathBuf {
    scoped_by_app(artifacts_root(state_root(project)), project)
}

/// 本次构建的打包暂存根：工作区成员隔离到 `<workspace>/.polypack/packages/<app>`。
pub fn app_packages_root(project: &polypack_core::Project) -> PathBuf {
    scoped_by_app(packages_root(state_root(project)), project)
}

/// `.polypack/` 状态根：工作区成员用工作区根，单应用用项目根。
fn state_root(project: &polypack_core::Project) -> &Path {
    project.workspace_root.as_deref().unwrap_or(&project.root)
}

/// 单应用不加层级（布局与 M9 之前逐字节一致）；工作区成员追加 app id。
fn scoped_by_app(base: PathBuf, project: &polypack_core::Project) -> PathBuf {
    match &project.app_id {
        Some(id) => base.join(id),
        None => base,
    }
}

/// 事件接收端：`--json` 走 JSON Lines，否则人读输出（均写 stdout）；
/// 人读通道额外累计告警数（T-M1-14 结束表情的「待确认」判据）。
pub fn sink(json: bool) -> Box<dyn polypack_core::EventSink> {
    if json {
        Box::new(JsonSink {
            out: std::io::stdout(),
        })
    } else {
        Box::new(crate::mood::MoodSink::new(std::io::stdout()))
    }
}

/// 命令报告输出：`--json` 打一行 JSON（stdout 保持纯 JSON Lines），否则逐字段人读。
///
/// `value` 须带 `event` 字段（对象其余字段按插入序打印）；字符串值按原样打印，
/// 人读通道不背 JSON 引号（多行证据也照原样落屏）。
pub fn report(command: &str, json: bool, value: serde_json::Value) {
    if json {
        println!("{}", serde_json::to_string(&value).expect("报告可序列化"));
        return;
    }
    let event = value["event"].as_str().unwrap_or(command);
    println!("polypack {command} · {event}");
    for (key, item) in value.as_object().into_iter().flatten() {
        if key == "event" {
            continue;
        }
        match item {
            serde_json::Value::String(text) => println!("  {key}: {text}"),
            other => println!("  {key}: {other}"),
        }
    }
}

/// IO 失败 → 稳定诊断。
pub fn io_error(action: &str, path: &Path, err: std::io::Error) -> Diagnostic {
    Diagnostic::error(
        codes::E_IO_0001,
        format!("{action} 失败（{}）: {err}", path.display()),
    )
    .with_hint("检查路径是否存在、权限是否足够")
}

/// 递归统计目录字节数与文件数（不存在按 0 计）。
pub fn dir_size(dir: &Path) -> std::io::Result<(u64, u64)> {
    let mut bytes = 0;
    let mut files = 0;
    if !dir.exists() {
        return Ok((0, 0));
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        for entry in std::fs::read_dir(&current)? {
            let entry = entry?;
            // file_type 不跟随符号链接：链接指回父目录也不会形成无限循环
            if entry.file_type()?.is_dir() {
                stack.push(entry.path());
            } else {
                bytes += entry.metadata()?.len();
                files += 1;
            }
        }
    }
    Ok((bytes, files))
}

/// 人类可读的字节数。
pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn dir_size_does_not_follow_symlink_loops() {
        let root = std::env::temp_dir().join(format!("polypack-dir-size-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let sub = root.join("sub");
        std::fs::create_dir_all(&sub).expect("建目录");
        std::fs::write(sub.join("file.txt"), b"hello").expect("写夹具");
        std::os::unix::fs::symlink(&root, sub.join("loop")).expect("建符号链接环");
        let (bytes, files) = dir_size(&root).expect("统计不应卡死");
        assert!(bytes >= 5, "{bytes}");
        assert!(files >= 2, "{files}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
