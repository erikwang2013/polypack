//! 新建项目服务层测试：模板预览 / 文件清单、校验、冲突检测、init 参数与事件解析。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use polypack_gui_gtk::new_project::{
    self, InitReport, NameError, TargetDirError, Template, VersionError,
};
use serde_json::json;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "polypack-gtk-newproject-{tag}-{}-{}",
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

#[test]
fn templates_expose_files_and_preview_summary() {
    assert_eq!(Template::App.as_str(), "app");
    assert_eq!(Template::Watchos.as_str(), "watchos");
    assert_eq!(Template::App.default_version(), "0.1.0");
    assert!(Template::App.files().contains(&"polypack.toml"));
    assert!(Template::App.files().contains(&"ui/index.html"));
    assert!(
        Template::Watchos
            .files()
            .contains(&"WatchApp/ContentView.swift")
    );
    assert!(!Template::Watchos.files().contains(&"ui/index.html"));

    let fallback = new_project::preview(Template::App, "  ", "");
    assert_eq!(fallback.package_name, "polypack-app");
    assert_eq!(fallback.package_version, "0.1.0");
    assert_eq!(fallback.ui_framework, "react");
    assert!(
        fallback
            .targets
            .iter()
            .any(|(id, fmt)| id == "linux" && fmt == "appimage")
    );

    let watch = new_project::preview(Template::Watchos, " Pax Watch ", "0.2.0");
    assert_eq!(watch.package_name, "Pax Watch");
    assert_eq!(watch.package_version, "0.2.0");
    assert_eq!(watch.ui_framework, "swiftui");
    assert_eq!(
        watch.targets,
        vec![("watchos".to_string(), "watch".to_string())]
    );
    assert_eq!(watch.retention_cache_days, 30);
    assert_eq!(watch.retention_cache_gib, 20);
    assert_eq!(watch.retention_artifact_builds, 10);
}

#[test]
fn identifier_and_input_validation_follow_rules() {
    assert_eq!(new_project::kebab_case("Pax Notes"), "pax-notes");
    assert_eq!(new_project::kebab_case("  My__App!! "), "my-app");
    assert_eq!(
        new_project::identifier_for("Pax Notes"),
        "com.polypack.pax-notes"
    );
    assert_eq!(new_project::identifier_for("!!!"), "com.polypack.app");

    assert!(new_project::validate_name("Pax Notes").is_ok());
    assert_eq!(new_project::validate_name(""), Err(NameError::Empty));
    assert_eq!(
        new_project::validate_name(" pax"),
        Err(NameError::SurroundingWhitespace)
    );
    assert_eq!(
        new_project::validate_name("-pax"),
        Err(NameError::EdgePunctuation)
    );
    assert_eq!(
        new_project::validate_name("a/b"),
        Err(NameError::BadChar('/'))
    );
    assert!(!NameError::BadChar('/').message("zh").is_empty());
    assert!(!NameError::BadChar('/').message("en").is_empty());

    assert!(new_project::version_is_valid("1.2.3-beta.1+build5"));
    assert!(!new_project::version_is_valid("1.2"));
    assert_eq!(new_project::validate_version(""), Err(VersionError::Empty));
    assert_eq!(
        new_project::validate_version("1.x.0"),
        Err(VersionError::Invalid)
    );
    assert!(new_project::version_is_valid("0.1.0"));
}

#[test]
fn target_dir_check_and_template_conflicts() {
    let dir = TempDir::new("conflicts");
    assert_eq!(
        new_project::check_target_dir(Path::new("")),
        Err(TargetDirError::NotSet)
    );
    let file = dir.path.join("not-a-dir");
    std::fs::write(&file, "x").unwrap();
    assert_eq!(
        new_project::check_target_dir(&file),
        Err(TargetDirError::NotDirectory)
    );
    let missing = dir.path.join("fresh");
    assert!(new_project::check_target_dir(&missing).is_ok());
    assert!(new_project::conflicts(&missing, Template::App).is_empty());

    // 非模板文件不算冲突；仅模板路径中的已有文件报告。
    std::fs::create_dir_all(&missing).unwrap();
    std::fs::write(missing.join("other.txt"), "x").unwrap();
    assert!(new_project::conflicts(&missing, Template::App).is_empty());
    std::fs::create_dir_all(missing.join("ui")).unwrap();
    std::fs::write(missing.join("README.md"), "x").unwrap();
    std::fs::write(missing.join("ui/index.html"), "x").unwrap();
    let mut found = new_project::conflicts(&missing, Template::App);
    found.sort();
    assert_eq!(found, vec!["README.md", "ui/index.html"]);
    // watchOS 模板只检查自身文件清单。
    assert_eq!(
        new_project::conflicts(&missing, Template::Watchos),
        vec!["README.md"]
    );
}

#[test]
fn init_args_and_event_report() {
    let dir = Path::new("/tmp/demo");
    let args = new_project::init_args(Template::App, "Pax Notes", "0.2.0", dir, false);
    assert_eq!(
        args,
        vec![
            "init",
            "--target",
            "app",
            "--name",
            "Pax Notes",
            "--version",
            "0.2.0",
            "/tmp/demo"
        ]
    );
    let force = new_project::init_args(Template::Watchos, "Watch", "0.1.0", dir, true);
    assert_eq!(force[2], "watchos");
    assert!(force.contains(&"--force".to_string()));
    assert!(!force.iter().any(|arg| arg == "--json"));

    let events = vec![
        json!({"event":"probe","id":"rust"}),
        json!({
            "event":"init",
            "target":"app",
            "root":"/tmp/demo",
            "package":{"name":"Pax Notes","version":"0.2.0"},
            "files":["README.md","polypack.toml"]
        }),
    ];
    let report = InitReport::from_events(&events).expect("解析 init 事件");
    assert_eq!(report.target, "app");
    assert_eq!(report.root, "/tmp/demo");
    assert_eq!(report.package_name, "Pax Notes");
    assert_eq!(report.package_version, "0.2.0");
    assert_eq!(report.files, vec!["README.md", "polypack.toml"]);
    assert!(InitReport::from_events(&[json!({"event":"other"})]).is_none());
}
