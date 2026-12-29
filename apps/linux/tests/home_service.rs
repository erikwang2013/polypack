//! 首页服务层测试：最近项目摘要、工作区历史聚合、最近构建与重新定位。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use polypack_gui_gtk::history::{HistoryRecord, history_path, load_history_scoped};
use polypack_gui_gtk::home::{self, RecentInfo, RelocateError};
use polypack_gui_gtk::project::open_config;
use polypack_gui_gtk::settings::{RecentProject, Settings};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "polypack-gtk-home-it-{tag}-{}-{}",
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
fn recent_info_reads_name_status_and_missing_path() {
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
    let info: RecentInfo = home::recent_info(&RecentProject {
        path: project.to_string_lossy().to_string(),
        config: false,
    });
    assert!(info.exists);
    assert_eq!(info.name, "Pax Notes");
    assert_eq!(info.root, project);
    assert_eq!(
        info.latest.as_ref().map(|r| r.build_id.as_str()),
        Some("b-2")
    );
    assert_eq!(
        info.latest.as_ref().map(|r| r.status.as_str()),
        Some("failed")
    );

    let bare = dir.path.join("plain");
    std::fs::create_dir_all(&bare).unwrap();
    let info = home::recent_info(&RecentProject {
        path: bare.to_string_lossy().to_string(),
        config: false,
    });
    assert_eq!(info.name, "plain");
    assert!(info.latest.is_none());

    let missing = home::recent_info(&RecentProject {
        path: dir.path.join("gone").to_string_lossy().to_string(),
        config: false,
    });
    assert!(!missing.exists);
    assert!(missing.latest.is_none());
}

#[test]
fn config_entry_and_workspace_aggregate_histories() {
    let dir = TempDir::new("ws");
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
    let records = home::project_records(&project);
    let ids: Vec<&str> = records.iter().map(|r| r.build_id.as_str()).collect();
    assert_eq!(ids, vec!["b-a", "b-b", "b-root"]);

    let entry = RecentProject {
        path: ws.to_string_lossy().to_string(),
        config: false,
    };
    let info = home::recent_info(&entry);
    assert_eq!(info.name, "ws");
    assert_eq!(
        info.latest.as_ref().map(|r| r.build_id.as_str()),
        Some("b-a")
    );

    let custom = dir.path.join("appdir");
    std::fs::create_dir_all(&custom).unwrap();
    std::fs::write(custom.join("custom.toml"), app_toml("Custom App")).unwrap();
    write_history(&custom, &[record("b-9", "web", 5000, "success")]);
    let cfg_entry = RecentProject {
        path: custom.join("custom.toml").to_string_lossy().to_string(),
        config: true,
    };
    assert_eq!(home::root_for(&cfg_entry), custom);
    let info = home::recent_info(&cfg_entry);
    assert_eq!(info.name, "Custom App");
    assert_eq!(
        info.latest.as_ref().map(|r| r.build_id.as_str()),
        Some("b-9")
    );
}

#[test]
fn recent_builds_sorts_and_truncates() {
    let records = vec![
        record("b-a", "web", 100, "success"),
        record("b-c", "linux", 300, "success"),
        record("b-b", "web", 300, "failed"),
        record("b-0", "web", 50, "success"),
    ];
    let top = home::recent_builds(&records, 2);
    assert_eq!(top.len(), 2);
    assert_eq!(top[0].build_id, "b-c");
    assert_eq!(top[1].build_id, "b-b");
    assert!(home::recent_builds(&records, 0).is_empty());
    assert_eq!(home::recent_builds(&records, 10).len(), 4);
}

#[test]
fn relocate_validates_kind_and_dedupes() {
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
    let old = settings.recent_projects[1].clone();
    assert_eq!(
        home::relocate_recent(&mut settings, &old, &cfg.to_string_lossy()),
        Err(RelocateError::WrongKind)
    );
    assert!(!RelocateError::WrongKind.message("zh").is_empty());
    assert!(!RelocateError::NotFound.message("en").is_empty());
    assert_eq!(
        home::relocate_recent(
            &mut settings,
            &old,
            &dir.path.join("missing").to_string_lossy()
        ),
        Err(RelocateError::NotFound)
    );
    home::relocate_recent(&mut settings, &old, &new_dir.to_string_lossy()).unwrap();
    assert_eq!(settings.recent_projects.len(), 2);
    assert_eq!(settings.recent_projects[1].path, new_dir.to_string_lossy());
    assert!(!settings.recent_projects[1].config);
    // 指向已有条目时保留顺序并去重。
    let cfg_entry = settings.recent_projects[0].clone();
    home::relocate_recent(&mut settings, &cfg_entry, &cfg.to_string_lossy()).unwrap();
    assert_eq!(settings.recent_projects.len(), 2);
    assert!(settings.recent_projects[0].config);
    assert_eq!(
        home::relocate_recent(&mut settings, &cfg_entry, &new_dir.to_string_lossy()),
        Err(RelocateError::WrongKind)
    );
    // display_name 对不存在路径退回目录名 / 文件名。
    assert_eq!(
        home::display_name(&RecentProject {
            path: dir.path.join("ghost").to_string_lossy().to_string(),
            config: false,
        }),
        "ghost"
    );
}

#[test]
fn workspace_scoped_history_rejects_escaping_members_with_error() {
    let dir = TempDir::new("member-escape");
    let root = dir.path.join("ws");
    let outside = dir.path.join("outside");
    std::fs::create_dir_all(root.join("apps/a")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    write_history(&outside, &[record("leak-1", "linux", 9999, "success")]);
    write_history(
        &root.join("apps/a"),
        &[record("ok-a", "linux", 100, "success")],
    );
    std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
    let absolute = outside.to_string_lossy().to_string();
    std::fs::write(
        root.join("polypack.toml"),
        format!(
            "schema = 1\n[workspace]\nmembers = [\"../outside\", \"{absolute}\", \"link\", \"apps/a\"]\n"
        ),
    )
    .unwrap();

    let scoped = load_history_scoped(&root);
    assert!(scoped.workspace);
    assert_eq!(scoped.members.len(), 1);
    assert_eq!(scoped.members[0].id, "a");
    let ids: Vec<&str> = scoped
        .records
        .iter()
        .map(|item| item.record.build_id.as_str())
        .collect();
    assert_eq!(ids, vec!["ok-a"], "只包含合法成员与根的历史");
    let error = scoped.error.expect("非法成员应给出可见错误");
    assert!(error.contains("越出工作区根"), "{error}");
    assert!(error.contains("必须是相对路径"), "{error}");
    assert!(error.contains("link"), "{error}");
}
