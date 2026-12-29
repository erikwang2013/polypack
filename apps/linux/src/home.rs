//! 首页服务层：最近项目摘要、工作区历史聚合、最近构建截断与「重新定位」。

use std::path::{Path, PathBuf};

use crate::history::{HistoryRecord, read_history};
use crate::project::{CONFIG_FILE, OpenedProject, open_config};
use crate::settings::{RecentProject, Settings};

/// 最近项目展示摘要。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentInfo {
    pub entry: RecentProject,
    pub exists: bool,
    pub root: PathBuf,
    pub name: String,
    pub latest: Option<HistoryRecord>,
}

/// 最近项目对应的工程根目录：文件夹条目即自身；配置文件条目取父目录。
pub fn root_for(entry: &RecentProject) -> PathBuf {
    if entry.config {
        Path::new(&entry.path)
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    } else {
        PathBuf::from(&entry.path)
    }
}

/// 打开最近项目对应的工程（配置文件优先，其次目录内 `polypack.toml`）。
fn open_entry(entry: &RecentProject) -> Option<OpenedProject> {
    let config_path = if entry.config {
        PathBuf::from(&entry.path)
    } else {
        Path::new(&entry.path).join(CONFIG_FILE)
    };
    open_config(&config_path).ok()
}

/// 展示名：配置里的 package.name（非工作区）优先，否则目录名（配置文件条目取父目录名）。
pub fn display_name(entry: &RecentProject) -> String {
    if let Some(project) = open_entry(entry)
        && !project.summary.package_name.trim().is_empty()
    {
        return project.summary.package_name;
    }
    let dir = root_for(entry);
    dir.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .filter(|name| !name.is_empty())
        .or_else(|| {
            Path::new(&entry.path)
                .file_stem()
                .map(|name| name.to_string_lossy().to_string())
        })
        .unwrap_or_else(|| entry.path.clone())
}

/// 最近构建倒序比较：时间新在前，其次 build_id 倒序，再按耗时倒序。
fn newer_first(a: &HistoryRecord, b: &HistoryRecord) -> std::cmp::Ordering {
    b.ts.cmp(&a.ts)
        .then_with(|| b.build_id.cmp(&a.build_id))
        .then_with(|| b.duration_ms.cmp(&a.duration_ms))
}

/// 工程历史：工作区聚合根与各成员目录的历史；非工作区即根目录历史。最新在前。
pub fn project_records(project: &OpenedProject) -> Vec<HistoryRecord> {
    let mut roots = vec![project.root.clone()];
    if project.summary.is_workspace {
        roots.extend(crate::workspace::member_dirs(
            &project.root,
            &project.summary.workspace_members,
        ));
    }
    let mut records: Vec<HistoryRecord> = roots
        .iter()
        .flat_map(|root| read_history(root).records)
        .collect();
    records.sort_by(newer_first);
    records
}

/// 最近构建：按时间倒序截取 `limit` 条。
pub fn recent_builds(records: &[HistoryRecord], limit: usize) -> Vec<HistoryRecord> {
    let mut sorted = records.to_vec();
    sorted.sort_by(newer_first);
    sorted.truncate(limit);
    sorted
}

/// 最近项目摘要（路径是否存在、展示名与最近一次构建）。
pub fn recent_info(entry: &RecentProject) -> RecentInfo {
    let path = Path::new(&entry.path);
    let exists = path.exists();
    let root = root_for(entry);
    let name = display_name(entry);
    let latest = if exists {
        open_entry(entry)
            .map(|project| project_records(&project))
            .and_then(|records| records.into_iter().next())
            .or_else(|| {
                // 非工程目录（如纯文件夹无配置）也尝试读根下历史。
                if entry.config {
                    None
                } else {
                    let mut records = read_history(&root).records;
                    records.sort_by(newer_first);
                    records.into_iter().next()
                }
            })
    } else {
        None
    };
    RecentInfo {
        entry: entry.clone(),
        exists,
        root,
        name,
        latest,
    }
}

/// 重新定位校验失败原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelocateError {
    NotFound,
    WrongKind,
}

impl RelocateError {
    pub fn message(&self, lang: &str) -> String {
        if lang == "zh" {
            match self {
                Self::NotFound => "新路径不存在".to_string(),
                Self::WrongKind => "选择的路径类型与原条目不一致".to_string(),
            }
        } else {
            match self {
                Self::NotFound => "The new path does not exist".to_string(),
                Self::WrongKind => "The chosen path has the wrong kind for this entry".to_string(),
            }
        }
    }
}

/// 校验重新定位的目标路径：必须存在，且文件夹条目要目录、配置文件条目要文件。
pub fn validate_relocate(old: &RecentProject, new_path: &str) -> Result<(), RelocateError> {
    let new_path = new_path.trim();
    if new_path.is_empty() {
        return Err(RelocateError::NotFound);
    }
    let path = Path::new(new_path);
    if !path.exists() {
        return Err(RelocateError::NotFound);
    }
    let right_kind = if old.config {
        path.is_file()
    } else {
        path.is_dir()
    };
    if right_kind {
        Ok(())
    } else {
        Err(RelocateError::WrongKind)
    }
}

/// 就地更新最近项目条目（保留 kind），并去重。
pub fn relocate_recent(
    settings: &mut Settings,
    old: &RecentProject,
    new_path: &str,
) -> Result<(), RelocateError> {
    let new_path = new_path.trim();
    validate_relocate(old, new_path)?;
    let replacement = RecentProject {
        path: new_path.to_string(),
        config: old.config,
    };
    if let Some(index) = settings
        .recent_projects
        .iter()
        .position(|item| item.path == old.path && item.config == old.config)
    {
        settings.recent_projects[index] = replacement.clone();
    } else {
        settings.recent_projects.insert(0, replacement.clone());
    }
    let mut kept = false;
    settings.recent_projects.retain(|item| {
        if item.path == replacement.path && item.config == replacement.config {
            if kept {
                return false;
            }
            kept = true;
        }
        true
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::history_path;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "polypack-gtk-home-{tag}-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("临时目录可创建");
            Self { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn record(build_id: &str, target: &str, ts: u64, status: &str) -> HistoryRecord {
        HistoryRecord {
            schema_version: 1,
            build_id: build_id.to_string(),
            ts,
            target: target.to_string(),
            event: "build".to_string(),
            status: status.to_string(),
            duration_ms: 100,
            artifact: None,
            artifact_digest: None,
            error_code: None,
        }
    }

    fn write_history(root: &Path, records: &[HistoryRecord]) {
        let text: Vec<String> = records
            .iter()
            .map(|record| serde_json::to_string(record).unwrap())
            .collect();
        let path = history_path(root);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text.join("\n") + "\n").unwrap();
    }

    fn app_toml(name: &str) -> String {
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n[targets.web]\nformat = \"static-site\"\n"
        )
    }

    #[test]
    fn recent_info_reads_package_name_and_latest_build() {
        let dir = TempDir::new("info");
        let project = dir.path.join("my-folder");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("polypack.toml"), app_toml("Pax Notes")).unwrap();
        write_history(
            &project,
            &[
                record("b-1", "web", 1000, "success"),
                record("b-2", "linux", 2000, "failed"),
            ],
        );
        let info = recent_info(&RecentProject {
            path: project.to_string_lossy().to_string(),
            config: false,
        });
        assert!(info.exists);
        assert_eq!(info.name, "Pax Notes");
        assert_eq!(
            info.latest.as_ref().map(|r| r.build_id.as_str()),
            Some("b-2")
        );
        assert_eq!(
            info.latest.as_ref().map(|r| r.status.as_str()),
            Some("failed")
        );

        // 无配置的文件夹退回目录名，无历史 latest 为 None。
        let bare = dir.path.join("plain");
        std::fs::create_dir_all(&bare).unwrap();
        let info = recent_info(&RecentProject {
            path: bare.to_string_lossy().to_string(),
            config: false,
        });
        assert_eq!(info.name, "plain");
        assert!(info.latest.is_none());

        // 缺失路径。
        let info = recent_info(&RecentProject {
            path: dir.path.join("gone").to_string_lossy().to_string(),
            config: false,
        });
        assert!(!info.exists);
    }

    #[test]
    fn config_entry_uses_parent_root_and_config_name() {
        let dir = TempDir::new("config-entry");
        let project = dir.path.join("appdir");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("custom.toml"), app_toml("Custom App")).unwrap();
        write_history(&project, &[record("b-9", "web", 5000, "success")]);
        let entry = RecentProject {
            path: project.join("custom.toml").to_string_lossy().to_string(),
            config: true,
        };
        assert_eq!(root_for(&entry), project);
        let info = recent_info(&entry);
        assert!(info.exists);
        assert_eq!(info.name, "Custom App");
        assert_eq!(
            info.latest.as_ref().map(|r| r.build_id.as_str()),
            Some("b-9")
        );
    }

    #[test]
    fn workspace_aggregates_member_histories() {
        let dir = TempDir::new("workspace");
        let ws = dir.path.join("ws");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(
            ws.join("polypack.toml"),
            "[workspace]\nmembers = [\"apps/a\", \"apps/b\"]\n",
        )
        .unwrap();
        write_history(&ws, &[record("b-root", "web", 1000, "success")]);
        write_history(
            &ws.join("apps/a"),
            &[record("b-a", "linux", 3000, "warning")],
        );
        write_history(&ws.join("apps/b"), &[record("b-b", "web", 2000, "success")]);
        let project = open_config(&ws.join("polypack.toml")).unwrap();
        assert!(project.summary.is_workspace);
        let records = project_records(&project);
        let ids: Vec<&str> = records.iter().map(|r| r.build_id.as_str()).collect();
        assert_eq!(ids, vec!["b-a", "b-b", "b-root"]);
        let top = recent_builds(&records, 2);
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].build_id, "b-a");
        assert_eq!(top[1].build_id, "b-b");
        assert!(recent_builds(&records, 0).is_empty());
        // 近期项目摘要对工作区取聚合最新构建，名称退回目录名。
        let entry = RecentProject {
            path: ws.to_string_lossy().to_string(),
            config: false,
        };
        let info = recent_info(&entry);
        assert_eq!(info.name, "ws");
        assert_eq!(
            info.latest.as_ref().map(|r| r.build_id.as_str()),
            Some("b-a")
        );
    }

    #[test]
    fn workspace_skips_traversal_absolute_and_symlink_members() {
        let dir = TempDir::new("ws-escape");
        let ws = dir.path.join("ws");
        let outside = dir.path.join("outside");
        std::fs::create_dir_all(ws.join("apps/a")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, ws.join("link")).unwrap();
        let absolute = outside.to_string_lossy().to_string();
        std::fs::write(
            ws.join("polypack.toml"),
            format!(
                "[workspace]\nmembers = [\"../outside\", \"{absolute}\", \"link\", \"apps/a\"]\n"
            ),
        )
        .unwrap();
        write_history(&ws, &[record("b-root", "web", 1000, "success")]);
        write_history(
            &ws.join("apps/a"),
            &[record("b-a", "linux", 2000, "success")],
        );
        write_history(&outside, &[record("b-leak", "linux", 9999, "success")]);
        let project = open_config(&ws.join("polypack.toml")).unwrap();
        let records = project_records(&project);
        let ids: Vec<&str> = records.iter().map(|r| r.build_id.as_str()).collect();
        assert_eq!(ids, vec!["b-a", "b-root"], "越界成员历史不得并入");
    }

    #[test]
    fn recent_builds_sorts_by_ts_then_build_id() {
        let records = vec![
            record("b-a", "web", 100, "success"),
            record("b-c", "linux", 300, "success"),
            record("b-b", "web", 300, "failed"),
        ];
        let top = recent_builds(&records, 5);
        let ids: Vec<&str> = top.iter().map(|r| r.build_id.as_str()).collect();
        assert_eq!(ids, vec!["b-c", "b-b", "b-a"]);
    }

    #[test]
    fn relocate_preserves_kind_order_and_dedupes() {
        let dir = TempDir::new("relocate");
        let old_dir = dir.path.join("old");
        std::fs::create_dir_all(&old_dir).unwrap();
        let new_dir = dir.path.join("new");
        std::fs::create_dir_all(&new_dir).unwrap();
        let cfg = dir.path.join("other.toml");
        std::fs::write(&cfg, app_toml("Other")).unwrap();

        let mut settings = Settings {
            recent_projects: vec![
                RecentProject {
                    path: cfg.to_string_lossy().to_string(),
                    config: true,
                },
                RecentProject {
                    path: old_dir.to_string_lossy().to_string(),
                    config: false,
                },
            ],
            ..Default::default()
        };
        // 文件夹条目不能指向文件。
        let old = settings.recent_projects[1].clone();
        assert_eq!(
            relocate_recent(&mut settings, &old, &cfg.to_string_lossy()),
            Err(RelocateError::WrongKind)
        );
        assert_eq!(
            relocate_recent(
                &mut settings,
                &old,
                &dir.path.join("missing").to_string_lossy()
            ),
            Err(RelocateError::NotFound)
        );
        // 就地替换并保持顺序；新路径与已有条目重复时去重。
        relocate_recent(&mut settings, &old, &new_dir.to_string_lossy()).unwrap();
        assert_eq!(settings.recent_projects.len(), 2);
        assert_eq!(settings.recent_projects[1].path, new_dir.to_string_lossy());
        assert!(!settings.recent_projects[1].config);
        let cfg_entry = settings.recent_projects[0].clone();
        relocate_recent(&mut settings, &cfg_entry, &cfg.to_string_lossy()).unwrap();
        assert_eq!(settings.recent_projects.len(), 2);
        assert_eq!(settings.recent_projects[0].path, cfg.to_string_lossy());
        assert!(settings.recent_projects[0].config);
        // 配置文件条目不能指向目录。
        let cfg_entry = settings.recent_projects[0].clone();
        assert_eq!(
            relocate_recent(&mut settings, &cfg_entry, &new_dir.to_string_lossy()),
            Err(RelocateError::WrongKind)
        );
    }
}
