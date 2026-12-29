use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "polypack-gtk-project-{tag}-{}-{}",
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

const APP_TOML: &str = r#"schema = 1

[package]
name = "Pax Notes"
version = "1.2.3"

[ui]
framework = "react"
entry = "ui/index.html"

[core]
crate = "core"

[targets.linux]
format = "appimage"

[targets.web]
format = "static-site"
"#;

#[test]
fn open_folder_reads_app_summary() {
    let dir = TempDir::new("app");
    std::fs::write(dir.path.join("polypack.toml"), APP_TOML).unwrap();
    let opened = open_folder(&dir.path).expect("可打开");
    assert!(!opened.summary.is_workspace);
    assert_eq!(opened.summary.package_name, "Pax Notes");
    assert_eq!(opened.summary.package_version, "1.2.3");
    assert_eq!(opened.summary.ui_framework, "react");
    assert_eq!(opened.summary.ui_entry, "ui/index.html");
    assert_eq!(opened.summary.core_crate, "core");
    assert_eq!(
        opened.summary.declared_targets,
        vec!["linux".to_string(), "web".to_string()]
    );
    assert!(opened.summary.workspace_members.is_empty());
    assert_eq!(opened.summary.root, opened.root);
}

#[test]
fn open_config_accepts_explicit_file_name() {
    let dir = TempDir::new("explicit");
    let custom = dir.path.join("custom-name.toml");
    std::fs::write(&custom, APP_TOML).unwrap();
    let opened = open_config(&custom).expect("可打开任意文件名");
    assert_eq!(opened.config_path, custom);
    assert_eq!(opened.root, dir.path);
    assert_eq!(opened.summary.package_name, "Pax Notes");
}

#[test]
fn workspace_root_is_detected_with_ordered_members() {
    let dir = TempDir::new("workspace");
    std::fs::write(
        dir.path.join("polypack.toml"),
        "schema = 1\n\n[workspace]\nmembers = [\"apps/zeta\", \"apps/alpha\"]\n",
    )
    .unwrap();
    let opened = open_folder(&dir.path).unwrap();
    assert!(opened.summary.is_workspace);
    assert_eq!(
        opened.summary.workspace_members,
        vec!["apps/zeta".to_string(), "apps/alpha".to_string()]
    );
    assert!(opened.summary.declared_targets.is_empty());
    assert!(opened.summary.package_name.is_empty());
}

#[test]
fn missing_or_broken_config_returns_error() {
    let dir = TempDir::new("broken");
    let err = open_folder(&dir.path).unwrap_err();
    assert!(err.contains("polypack.toml"), "{err}");
    std::fs::write(dir.path.join("polypack.toml"), "schema = [").unwrap();
    assert!(open_folder(&dir.path).is_err());
}

#[test]
fn config_validation_parses_event_shape() {
    let value: Value = serde_json::from_str(
        r#"{"event":"config_validate","valid":false,"config":"/work/demo/polypack.toml","package":{"name":"polypack-app","version":"0.1.0"},"targets":[{"id":"linux","reachable":true},{"id":"android","reachable":false,"reason":"宿主不可达：目标声明宿主 [Macos]"}],"errors":[{"code":"polypack::E_CFG_0002","message":"解析失败","hint":"修正 TOML 语法"}]}"#,
    )
    .unwrap();
    let validation = ConfigValidation::from_events(&[value]).unwrap();
    assert!(!validation.valid);
    assert_eq!(validation.package_name, "polypack-app");
    assert!(validation.workspace_members.is_empty());
    assert_eq!(validation.targets.len(), 2);
    assert!(!validation.targets[1].reachable);
    assert_eq!(
        validation.targets[1].reason.as_deref(),
        Some("宿主不可达：目标声明宿主 [Macos]")
    );
    assert_eq!(validation.errors[0].code, "polypack::E_CFG_0002");
    assert_eq!(validation.errors[0].hint.as_deref(), Some("修正 TOML 语法"));
}

#[test]
fn config_validation_keeps_workspace_members() {
    let value: Value = serde_json::from_str(
        r#"{"event":"config_validate","valid":true,"config":"/work/ws/polypack.toml","workspace":{"members":["apps/a","apps/b"]},"targets":[],"errors":[]}"#,
    )
    .unwrap();
    let validation = ConfigValidation::from_events(&[value]).unwrap();
    assert!(validation.valid);
    assert_eq!(
        validation.workspace_members,
        vec!["apps/a".to_string(), "apps/b".to_string()]
    );
    assert!(validation.errors.is_empty());
}

#[test]
fn config_validation_accepts_workspace_member_objects() {
    let value: Value = serde_json::from_str(
        r#"{"event":"config_validate","valid":true,"config":"/work/ws/polypack.toml","workspace":{"members":[{"id":"a","path":"apps/a"},{"id":"b","path":"apps/b"}]},"targets":[],"errors":[]}"#,
    )
    .unwrap();
    let validation = ConfigValidation::from_events(&[value]).unwrap();
    assert_eq!(
        validation.workspace_members,
        vec!["apps/a".to_string(), "apps/b".to_string()]
    );
}

#[test]
fn recent_config_entry_reopens_custom_config_file() {
    use crate::settings::{RecentProject, Settings, record_recent};
    let dir = TempDir::new("recent-config");
    let custom = dir.path.join("custom-name.toml");
    std::fs::write(&custom, APP_TOML).unwrap();
    assert!(
        open_folder(&dir.path).is_err(),
        "目录中无默认 polypack.toml"
    );

    let mut settings = Settings::default();
    record_recent(&mut settings, &custom.to_string_lossy(), true);
    let entry: &RecentProject = &settings.recent_projects[0];
    assert!(entry.config);
    let reopened = if entry.config {
        open_config(Path::new(&entry.path))
    } else {
        open_folder(Path::new(&entry.path))
    }
    .expect("最近配置条目应按配置文件重新打开");
    assert_eq!(reopened.summary.package_name, "Pax Notes");
    assert_eq!(reopened.config_path, absolute_path(&custom));

    record_recent(&mut settings, &dir.path.to_string_lossy(), false);
    assert!(!settings.recent_projects[0].config);
    assert_eq!(settings.recent_projects[0].path, dir.path.to_string_lossy());
}

#[test]
fn live_validate_config_if_sidecar_present() {
    // 仓库内开发构建优先，避免测试机上旧版打包 CLI 抢先被 locate() 选中。
    let dev = PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../target/debug/polypack"
    ));
    let sidecar = if dev.is_file() {
        Sidecar::new(dev)
    } else {
        let Ok(sidecar) = Sidecar::locate() else {
            return;
        };
        sidecar
    };
    let dir = TempDir::new("live-validate");
    let args = vec![
        "init".to_string(),
        "--name".to_string(),
        "Demo".to_string(),
        "--version".to_string(),
        "0.1.0".to_string(),
        dir.path.display().to_string(),
    ];
    let init = sidecar
        .run_json(&args, Some(&dir.path), &BTreeMap::new(), &[])
        .expect("init 可运行");
    assert!(init.success, "init 失败：{}", init.stderr);
    let validation = validate_config(
        &sidecar,
        &dir.path.join("polypack.toml"),
        &BTreeMap::new(),
        &[],
    )
    .expect("validate 可运行");
    assert!(validation.valid, "校验失败：{:?}", validation.errors);
    assert_eq!(validation.package_name, "Demo");
    assert!(
        validation
            .targets
            .iter()
            .any(|row| row.id == "linux" && row.reachable)
    );
}

#[test]
fn workspace_classification_matches_cli_rule() {
    let dir = TempDir::new("classify");
    let cases = [
        (
            "workspace_ui.toml",
            "schema = 1\n[workspace]\nmembers = [\"apps/a\"]\n[ui]\nframework = \"react\"\n",
            true,
            1,
        ),
        ("memberless.toml", "schema = 1\n[workspace]\n", true, 0),
        (
            "package_workspace.toml",
            "schema = 1\n[package]\nname = \"App\"\n[workspace]\nmembers = []\n",
            false,
            0,
        ),
        (
            "scalar_workspace.toml",
            "schema = 1\nworkspace = \"nope\"\n",
            false,
            0,
        ),
    ];
    for (name, text, is_workspace, members) in cases {
        let path = dir.path.join(name);
        std::fs::write(&path, text).unwrap();
        let opened = open_config(&path).expect("可打开");
        assert_eq!(opened.summary.is_workspace, is_workspace, "{name}");
        if is_workspace {
            assert_eq!(opened.summary.workspace_members.len(), members, "{name}");
            assert!(opened.summary.package_name.is_empty());
        } else {
            assert!(opened.summary.workspace_members.is_empty(), "{name}");
        }
    }
}
