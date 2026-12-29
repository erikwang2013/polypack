use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use polypack_gui_gtk::project_edit::app::{format_budget_mb, parse_budget_size_input};
use polypack_gui_gtk::project_edit::{
    BudgetInputError, DocKind, FieldId, MemberError, MemberStatus, ProjectDoc, RawParseError,
    SaveError, SaveIssue, ValidationReport, add_target_options, field_for_error, member_status,
    normalize_hex_color, normalize_member, parse_toml, save_validated, supported_formats,
    validate_workspace_members,
};
use polypack_gui_gtk::targets::{TargetInfo, TargetsCatalog};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "polypack-gtk-edit-{tag}-{}-{}",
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

const SAMPLE: &str = r##"# 顶部注释
schema = 1

# 包信息
[package]
name = "Pax Notes" # 应用名
version = "1.2.3"
extra_unknown = { keep = true }

[ui]
framework = "react"
entry = "ui/index.html"
theme_color = "#ea580c"

[core]
crate = "core"

[targets.linux]
# 保留发行版
format = "appimage"
sign = true

[targets.web]
format = "static-site"

[publish]
stores = ["web", "apt"]

[budget]
size = 52428800
policy = "warn"

[retention]
cache_days = 30
cache_gib = 20
artifact_builds = 10

[unknown_section]
flag = 1
"##;

fn sample_doc() -> ProjectDoc {
    ProjectDoc::from_text(Path::new("/tmp/sample/polypack.toml"), SAMPLE).expect("样例可解析")
}

#[test]
fn roundtrip_preserves_comments_unknown_keys_and_order() {
    let doc = sample_doc();
    assert_eq!(doc.to_text(), SAMPLE);
    assert_eq!(doc.kind(), DocKind::App);
    assert_eq!(doc.root(), Path::new("/tmp/sample"));
    let reparsed = parse_toml(&doc.to_text()).unwrap();
    let text = reparsed.to_string();
    assert!(text.contains("# 顶部注释"));
    assert!(text.contains("extra_unknown = { keep = true }"));
    assert!(text.contains("[unknown_section]"));
}

#[test]
fn edits_patch_values_and_keep_everything_else() {
    let mut doc = sample_doc();
    doc.set_package_name("Pax Two").unwrap();
    doc.set_package_version("2.0.0").unwrap();
    doc.set_ui_framework("vanilla").unwrap();
    doc.set_ui_entry("ui/app.js").unwrap();
    doc.set_ui_theme_color("#112233").unwrap();
    doc.set_core_crate("engine").unwrap();
    doc.set_target_format("linux", "deb").unwrap();
    doc.set_publish_stores(&["web".into(), " snap ".into(), "".into()])
        .unwrap();
    doc.set_budget_size(Some(10 * 1024 * 1024)).unwrap();
    doc.set_budget_policy("fail").unwrap();
    doc.set_retention_cache_days(7).unwrap();
    doc.set_retention_cache_gib(5).unwrap();
    doc.set_retention_artifact_builds(3).unwrap();

    let text = doc.to_text();
    assert!(text.contains("# 顶部注释"), "{text}");
    assert!(text.contains("# 包信息"));
    assert!(text.contains("extra_unknown = { keep = true }"));
    assert!(text.contains("[unknown_section]"));
    assert!(text.contains("# 保留发行版"));
    assert!(text.contains("sign = true"), "目标段其他键保留");

    let mut check = ProjectDoc::from_text(Path::new("/tmp/p/polypack.toml"), &text).unwrap();
    assert_eq!(check.package_name(), "Pax Two");
    assert_eq!(check.package_version(), "2.0.0");
    assert_eq!(check.ui_framework(), "vanilla");
    assert_eq!(check.ui_entry(), "ui/app.js");
    assert_eq!(check.ui_theme_color().as_deref(), Some("#112233"));
    assert_eq!(check.core_crate(), "engine");
    assert_eq!(check.target_format("linux").as_deref(), Some("deb"));
    assert_eq!(check.publish_stores(), vec!["web", "snap"]);
    assert_eq!(check.budget_size(), Some(10 * 1024 * 1024));
    assert_eq!(check.budget_policy(), "fail");
    assert_eq!(check.retention_cache_days(), 7);
    assert_eq!(check.retention_cache_gib(), 5);
    assert_eq!(check.retention_artifact_builds(), 3);
    // 行内注释也保留
    assert!(text.contains("name = \"Pax Two\" # 应用名"), "{text}");

    // 清空 theme_color 删除键，未知键不变
    check.set_ui_theme_color("  ").unwrap();
    assert_eq!(check.ui_theme_color(), None);
    // 清空预算删除 size
    check.set_budget_size(None).unwrap();
    assert_eq!(check.budget_size(), None);
    assert!(check.to_text().contains("[unknown_section]"));
}

#[test]
fn target_add_remove_and_extra_keys_roundtrip() {
    let mut doc = sample_doc();
    assert_eq!(doc.declared_targets(), vec!["linux", "web"]);
    assert_eq!(doc.target_extra_keys("linux"), vec!["sign"]);
    assert!(doc.target_extra_keys("web").is_empty());

    doc.add_target("windows", "msi").unwrap();
    assert_eq!(doc.declared_targets(), vec!["linux", "web", "windows"]);
    assert!(doc.add_target("windows", "msi").is_err());
    doc.set_target_format("windows", "nsis").unwrap();
    assert_eq!(doc.target_format("windows").as_deref(), Some("nsis"));

    let text = doc.to_text();
    let reparsed = ProjectDoc::from_text(Path::new("/tmp/p/polypack.toml"), &text).unwrap();
    assert_eq!(reparsed.target_format("windows").as_deref(), Some("nsis"));
    assert!(text.contains("# 保留发行版"), "{text}");
    assert!(text.contains("sign = true"));

    doc.remove_target("linux").unwrap();
    assert_eq!(doc.declared_targets(), vec!["web", "windows"]);
    let after = doc.to_text();
    assert!(!after.contains("[targets.linux]"));
    assert!(
        !after.contains("sign = true"),
        "整段删除时附带键随之移除（UI 会先确认）"
    );
    assert!(after.contains("[targets.web]"));
    assert!(after.contains("[targets.windows]"));
    assert!(after.contains("[unknown_section]"));
    assert!(after.contains("# 顶部注释"));
}

#[test]
fn reset_to_defaults_keeps_unknown_keys() {
    let mut doc = sample_doc();
    doc.set_package_name("Changed").unwrap();
    doc.set_package_name("polypack-app").unwrap();
    doc.set_retention_cache_days(30).unwrap();
    let text = doc.to_text();
    assert!(text.contains("extra_unknown = { keep = true }"));
    assert!(text.contains("# 顶部注释"));
    assert!(text.contains("name = \"polypack-app\""));
}

#[test]
fn workspace_member_validation_rejects_bad_paths() {
    assert_eq!(normalize_member("apps/a").unwrap(), "apps/a");
    assert_eq!(normalize_member("./apps/./b").unwrap(), "apps/b");
    assert_eq!(normalize_member("apps/x/../a").unwrap(), "apps/a");
    assert_eq!(normalize_member("").unwrap_err(), MemberError::Empty);
    assert_eq!(normalize_member(".").unwrap_err(), MemberError::Empty);
    assert_eq!(
        normalize_member("/etc/app").unwrap_err(),
        MemberError::Absolute("/etc/app".into())
    );
    assert_eq!(
        normalize_member("../outside").unwrap_err(),
        MemberError::Escape("../outside".into())
    );
    assert_eq!(
        validate_workspace_members(&["apps/a".into(), "apps/a".into()]).unwrap_err(),
        MemberError::Duplicate("apps/a".into())
    );
    assert_eq!(
        validate_workspace_members(&["apps/a/".into(), "apps/a".into()]).unwrap_err(),
        MemberError::Duplicate("apps/a".into())
    );
    assert!(matches!(
        validate_workspace_members(&["one/app".into(), "two/app".into()]).unwrap_err(),
        MemberError::DuplicateId { id, .. } if id == "app"
    ));
    assert_eq!(
        validate_workspace_members(&["apps/a".into(), "apps/b".into()]).unwrap(),
        vec!["apps/a", "apps/b"]
    );
}

#[test]
fn workspace_root_edits_members_preserving_comments() {
    let original =
        "# 工作区\nschema = 1\n\n[workspace]\n# 成员列表\nmembers = [\"apps/a\"]\n# 尾部注释\n";
    let mut doc = ProjectDoc::from_text(Path::new("/ws/polypack.toml"), original).unwrap();
    assert_eq!(doc.kind(), DocKind::Workspace);
    doc.ensure_workspace_only().unwrap();
    doc.add_workspace_member("apps/b").unwrap();
    doc.add_workspace_member("./apps/c").unwrap();
    assert!(doc.add_workspace_member("/abs").is_err());
    assert!(doc.add_workspace_member("../up").is_err());
    assert!(doc.add_workspace_member("apps/a").is_err());
    assert!(doc.add_workspace_member("other/a").is_err(), "id 重复");
    assert_eq!(doc.workspace_members(), vec!["apps/a", "apps/b", "apps/c"]);
    doc.remove_workspace_member(1).unwrap();
    assert_eq!(doc.workspace_members(), vec!["apps/a", "apps/c"]);
    let text = doc.to_text();
    assert!(text.contains("# 工作区"), "{text}");
    assert!(text.contains("# 成员列表"), "{text}");
    assert!(text.contains("# 尾部注释"), "{text}");
    assert!(!text.contains("[package]"));
}

#[test]
fn workspace_member_status_checks_directory_and_config() {
    let dir = TempDir::new("members");
    std::fs::create_dir_all(dir.path.join("apps/a")).unwrap();
    std::fs::write(dir.path.join("apps/a/polypack.toml"), "schema = 1").unwrap();
    std::fs::create_dir_all(dir.path.join("apps/b")).unwrap();
    assert_eq!(member_status(&dir.path, "apps/a"), MemberStatus::Ready);
    assert_eq!(
        member_status(&dir.path, "apps/b"),
        MemberStatus::MissingConfig
    );
    assert_eq!(
        member_status(&dir.path, "apps/missing"),
        MemberStatus::MissingDir
    );
    assert_eq!(member_status(&dir.path, "/abs"), MemberStatus::InvalidPath);
}

#[test]
fn raw_toml_parse_error_reports_line_and_column() {
    let err = ProjectDoc::from_text(
        Path::new("/tmp/x.toml"),
        "schema = 1\n[package]\nname = @\n",
    )
    .unwrap_err();
    assert_eq!(err.line, 3, "{err:?}");
    assert!(err.column >= 1);
    let parsed: RawParseError = parse_toml("a = 1\nb = 'unterminated\n").unwrap_err();
    assert_eq!(parsed.line, 2);
    assert!(parsed.to_string().contains("第 2 行"));
}

#[test]
fn save_gate_blocks_invalid_and_replaces_atomically() {
    let dir = TempDir::new("save");
    let config = dir.path.join("polypack.toml");
    std::fs::write(&config, "schema = 1\n[package]\nname = \"Old\"\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o640)).unwrap();
    }

    // 校验器看到临时文件位于配置同目录
    let seen = std::cell::RefCell::new(Vec::<PathBuf>::new());
    let candidate = "schema = 1\n[package]\nname = \"New\"\n";
    let err = save_validated(&config, candidate, |temp| {
        seen.borrow_mut().push(temp.to_path_buf());
        assert_eq!(temp.parent(), Some(dir.path.as_path()));
        let temp_name = temp.file_name().unwrap().to_string_lossy().to_string();
        assert!(
            temp_name.starts_with(".polypack.toml.") && temp_name.ends_with(".tmp"),
            "临时文件名：{temp_name}"
        );
        Ok(ValidationReport::Invalid(vec![SaveIssue {
            code: "E_CFG_0002".into(),
            message: "bad".into(),
            hint: None,
        }]))
    })
    .unwrap_err();
    assert!(matches!(err, SaveError::Invalid(_)));
    assert_eq!(
        std::fs::read_to_string(&config).unwrap(),
        "schema = 1\n[package]\nname = \"Old\"\n",
        "无效候选不改原文件"
    );
    // 临时文件已清理
    let leftovers: Vec<_> = std::fs::read_dir(&dir.path)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "临时文件必须清理: {leftovers:?}");

    // 校验器报错同样不动原文件
    let err = save_validated(&config, candidate, |_| Err("sidecar 挂了".into())).unwrap_err();
    assert!(matches!(err, SaveError::Validation(_)));
    assert_eq!(
        std::fs::read_to_string(&config).unwrap(),
        "schema = 1\n[package]\nname = \"Old\"\n"
    );

    // 语法错误不写临时文件也不动原文件
    let err = save_validated(&config, "name = [", |_| panic!("语法错误不应调校验器")).unwrap_err();
    assert!(matches!(err, SaveError::Parse(_)));
    assert_eq!(
        std::fs::read_to_string(&config).unwrap(),
        "schema = 1\n[package]\nname = \"Old\"\n"
    );

    // 校验通过：原子替换并保留权限
    save_validated(&config, candidate, |temp| {
        assert_eq!(std::fs::read_to_string(temp).unwrap(), candidate);
        Ok(ValidationReport::Valid)
    })
    .expect("有效候选应保存");
    assert_eq!(std::fs::read_to_string(&config).unwrap(), candidate);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&config).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640, "权限应保留");
    }
    let leftovers: Vec<_> = std::fs::read_dir(&dir.path)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty());
}

#[test]
fn budget_helpers_parse_and_format_mb() {
    assert_eq!(format_budget_mb(50 * 1024 * 1024), "50");
    assert_eq!(format_budget_mb(1536 * 1024), "1.5");
    assert_eq!(parse_budget_size_input("50"), Ok(Some(50 * 1024 * 1024)));
    assert_eq!(parse_budget_size_input("1.5"), Ok(Some(1536 * 1024)));
    assert_eq!(parse_budget_size_input("4096B"), Ok(Some(4096)));
    assert_eq!(parse_budget_size_input(""), Ok(None));
    assert_eq!(
        parse_budget_size_input("-1"),
        Err(BudgetInputError::NotPositive)
    );
    assert_eq!(
        parse_budget_size_input("abc"),
        Err(BudgetInputError::Invalid)
    );
}

#[test]
fn field_mapping_and_format_catalog_helpers() {
    assert_eq!(normalize_hex_color("#ABC"), Some("#aabbcc".into()));
    assert_eq!(normalize_hex_color(" #ea580c "), Some("#ea580c".into()));
    assert_eq!(normalize_hex_color("ea580c"), None);
    assert_eq!(normalize_hex_color("#12345"), None);
    assert_eq!(normalize_hex_color("#zzzzzz"), None);
    assert_eq!(
        field_for_error("目标 windows 不支持格式 xyz"),
        Some(FieldId::TargetFormat("windows".into()))
    );
    let linux = TargetInfo {
        id: "linux".into(),
        tier: 1,
        format: "appimage".into(),
        runtime: String::new(),
        hosts: vec![],
        verify: vec![],
        publish: vec![],
        required_probes: vec![],
        bridge: None,
        builder: None,
        experimental: false,
        ui: vec![],
    };
    let formats = supported_formats(&linux);
    assert!(formats.contains(&"deb".to_string()));
    let mut catalog = TargetsCatalog::default();
    let mut windows = linux.clone();
    windows.id = "windows".into();
    windows.format = "msi".into();
    catalog.targets = vec![linux, windows];
    let options = add_target_options(&catalog, &[]);
    assert!(options.contains(&("windows".to_string(), "msi".to_string())));
}

#[test]
fn doc_kind_matches_cli_workspace_root_rule() {
    let ws_with_ui = ProjectDoc::from_text(
        Path::new("/w/polypack.toml"),
        "schema = 1\n[workspace]\nmembers = [\"apps/a\"]\n[ui]\nframework = \"react\"\n",
    )
    .unwrap();
    assert_eq!(ws_with_ui.kind(), DocKind::Workspace);
    assert!(
        ws_with_ui.ensure_workspace_only().is_err(),
        "应用段仍被拒绝"
    );

    let memberless =
        ProjectDoc::from_text(Path::new("/w/polypack.toml"), "schema = 1\n[workspace]\n").unwrap();
    assert_eq!(memberless.kind(), DocKind::Workspace);
    assert!(memberless.ensure_workspace_only().is_ok());
    assert!(memberless.workspace_members().is_empty());

    let app_with_ws = ProjectDoc::from_text(
        Path::new("/a/polypack.toml"),
        "schema = 1\n[package]\nname = \"App\"\n[workspace]\nmembers = []\n",
    )
    .unwrap();
    assert_eq!(app_with_ws.kind(), DocKind::App);

    let inline = ProjectDoc::from_text(
        Path::new("/i/polypack.toml"),
        "schema = 1\nworkspace = {}\n",
    )
    .unwrap();
    assert_eq!(inline.kind(), DocKind::Workspace);
}
