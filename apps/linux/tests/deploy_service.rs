//! 部署（LINE LIFF）服务测试：配置校验、保注释保存、参数构造与 deploy 事件解析。
//! 夹具均为虚构占位配置，不含任何真实凭据或密钥。

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::json;

use polypack_gui_gtk::deploy::{
    DEFAULT_CONFIG_NAME, DEFAULT_STATIC_DIR, DeploySaveError, KNOWN_FIELDS, LIFF_EXAMPLE_TEMPLATE,
    LiffConfig, apply_form, build_deploy_args, config_issues, default_config_path, example_config,
    extract_fields, finish_deploy, format_scopes, load_text, parse_config, parse_deploy_events,
    parse_scopes, resolve_project_path, save_form, save_raw, validate_config,
};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "polypack-gtk-deploy-{tag}-{}-{}",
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

fn config_text(liff_id: &str, endpoint: &str, channel_id: &str, scopes: &str) -> String {
    format!(
        "schema = 1\nliff_id = \"{liff_id}\"\nendpoint = \"{endpoint}\"\nchannel_id = \"{channel_id}\"\nscopes = {scopes}\n"
    )
}

#[test]
fn example_template_parses_and_matches_example_config() {
    assert_eq!(DEFAULT_CONFIG_NAME, "line-liff.toml");
    assert_eq!(DEFAULT_STATIC_DIR, "dist");
    assert_eq!(KNOWN_FIELDS.len(), 5);
    let parsed = parse_config(LIFF_EXAMPLE_TEMPLATE).expect("模板可解析");
    assert_eq!(parsed, example_config());
    assert!(validate_config(&parsed).is_ok());
    assert!(config_issues(&parsed).is_empty());
    assert_eq!(parsed.schema, 1);
}

#[test]
fn parse_config_rejects_invalid_fields_like_cli() {
    let cases = [
        (
            config_text("id", "https://example.test/", "123", "[]"),
            "scopes 不能为空",
        ),
        (
            config_text("id", "https://example.test/", "123", "[\"profile\", \" \"]"),
            "每项必须非空",
        ),
        (
            config_text("has space", "https://example.test/", "123", "[\"profile\"]"),
            "不能包含空白或控制字符",
        ),
        (
            config_text("id", "http://example.test/", "123", "[\"profile\"]"),
            "HTTPS",
        ),
        (
            config_text("id", "https://example.test/liff/#frag", "123", "[\"profile\"]"),
            "fragment",
        ),
        (
            config_text("id", "https:///liff", "123", "[\"profile\"]"),
            "缺少主机名",
        ),
        (
            config_text("id", "https://example.test/", "12ab", "[\"profile\"]"),
            "必须是数字",
        ),
        (
            config_text("", "https://example.test/", "123", "[\"profile\"]"),
            "缺少必填字段：liff_id",
        ),
        (
            "schema = 2\nliff_id = \"id\"\nendpoint = \"https://example.test/\"\nchannel_id = \"1\"\nscopes = [\"profile\"]\n".to_string(),
            "schema 2",
        ),
    ];
    for (text, expected) in cases {
        let err = parse_config(&text).expect_err("应校验失败");
        assert!(
            err.message("zh").contains(expected),
            "期望包含 {expected:?}，实际：{}",
            err.message("zh")
        );
        assert!(!err.message("en").is_empty());
        assert!(!err.raw().is_empty());
    }

    let unknown = format!(
        "{}extra = 1\n",
        config_text("id", "https://example.test/", "123", "[\"profile\"]")
    );
    let err = parse_config(&unknown).expect_err("未知字段拒绝");
    assert!(err.message("zh").contains("未知字段：extra"));
    assert!(err.message("en").contains("unknown field"));
    assert_eq!(err.field.as_deref(), Some("extra"));

    let missing = "schema = 1\nliff_id = \"id\"\n".to_string();
    let err = parse_config(&missing).expect_err("缺必填");
    assert!(err.message("en").contains("missing required field"));

    let syntax = parse_config("schema = = 1").expect_err("语法错误");
    assert!(syntax.message("en").contains("Failed to parse"));
}

#[test]
fn extract_fields_is_lenient_and_scopes_helpers_roundtrip() {
    let partial =
        "schema = 3\nliff_id = \"id\"\nunknown = true\nscopes = [\"profile\", 7, \"openid\"]";
    let fields = extract_fields(partial);
    assert_eq!(fields.schema, 3);
    assert_eq!(fields.liff_id, "id");
    assert_eq!(fields.endpoint, "");
    assert_eq!(fields.channel_id, "");
    assert_eq!(
        fields.scopes,
        vec!["profile".to_string(), "openid".to_string()]
    );
    let broken = extract_fields("not = [valid");
    assert_eq!(broken.schema, 1);
    assert!(broken.liff_id.is_empty());

    assert!(parse_scopes("").is_empty());
    assert!(parse_scopes("   ").is_empty());
    assert_eq!(
        parse_scopes("profile, openid"),
        vec!["profile".to_string(), "openid".to_string()]
    );
    assert_eq!(
        parse_scopes(" profile , "),
        vec!["profile".to_string(), "".to_string()]
    );
    assert_eq!(
        format_scopes(&["profile".to_string(), "openid".to_string()]),
        "profile, openid"
    );
    assert_eq!(format_scopes(&[]), "");
}

#[test]
fn apply_form_preserves_comments_and_unknown_keys() {
    let existing = "# top comment\nschema = 1\n# keep this\nliff_id = \"old-id\"\nendpoint = \"https://old.example.test/\"\nchannel_id = \"123\"\nscopes = [\"profile\"]\nextra = \"keep\"\n";
    let updated = LiffConfig {
        schema: 1,
        liff_id: "new-id".into(),
        endpoint: "https://new.example.test/liff/".into(),
        channel_id: "456".into(),
        scopes: vec!["profile".into(), "openid".into()],
    };
    let text = apply_form(existing, &updated).expect("应用表单成功");
    assert!(text.contains("# top comment"));
    assert!(text.contains("# keep this"));
    assert!(text.contains("extra = \"keep\""));
    assert!(text.contains("liff_id = \"new-id\""));
    assert!(text.contains("endpoint = \"https://new.example.test/liff/\""));
    assert!(text.contains("channel_id = \"456\""));
    assert!(text.contains("\"openid\""));
    let table: toml::Table = text.parse().expect("仍是合法 TOML");
    assert_eq!(
        table.get("extra").and_then(|value| value.as_str()),
        Some("keep")
    );

    let from_empty = apply_form("", &updated).expect("空文档可建");
    assert_eq!(parse_config(&from_empty).expect("新文档合法"), updated);

    let bad = apply_form("schema = [", &updated).expect_err("坏 TOML");
    assert!(bad.message("en").contains("Failed to parse"));
}

#[test]
fn save_form_validates_writes_atomically_and_preserves_content() {
    let tmp = TempDir::new("save-form");
    let path = tmp.path.join("nested").join("line-liff.toml");
    let original = "# comment\nschema = 1\nliff_id = \"old-id\"\nendpoint = \"https://old.example.test/\"\nchannel_id = \"123\"\nscopes = [\"profile\"]\nextra = \"keep\"\n";
    let candidate = save_form(
        &path,
        original,
        &LiffConfig {
            schema: 1,
            liff_id: "new-id".into(),
            endpoint: "https://new.example.test/".into(),
            channel_id: "789".into(),
            scopes: vec!["profile".into(), "openid".into()],
        },
    )
    .expect("保存成功");
    let on_disk = std::fs::read_to_string(&path).expect("文件已写入");
    assert_eq!(on_disk, candidate);
    assert!(on_disk.contains("# comment"));
    assert!(on_disk.contains("extra = \"keep\""));
    assert!(on_disk.contains("liff_id = \"new-id\""));
    let leftovers: Vec<String> = std::fs::read_dir(path.parent().expect("父目录"))
        .expect("可读")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .filter(|name| name.contains(".tmp-"))
        .collect();
    assert!(leftovers.is_empty());

    let before = std::fs::read_to_string(&path).expect("读取");
    let err = save_form(
        &path,
        &before,
        &LiffConfig {
            schema: 1,
            liff_id: " ".into(),
            endpoint: "https://new.example.test/".into(),
            channel_id: "789".into(),
            scopes: vec!["profile".into()],
        },
    )
    .expect_err("校验失败");
    assert!(matches!(err, DeploySaveError::Validation(_)));
    assert!(err.message("en").contains("missing required field"));
    assert!(err.message("zh").contains("缺少必填字段"));
    assert_eq!(std::fs::read_to_string(&path).expect("读取"), before);

    let err = save_form(&path, "broken = [", &example_config()).expect_err("坏 TOML 不写");
    assert!(matches!(err, DeploySaveError::Validation(_)));
    assert_eq!(std::fs::read_to_string(&path).expect("读取"), before);

    let io_err = save_form(&tmp.path, "", &example_config()).expect_err("目标是目录写入失败");
    assert!(matches!(io_err, DeploySaveError::Io(_)));
    assert!(io_err.message("en").contains("Failed to write"));
    assert!(io_err.message("zh").contains("写入配置失败"));
}

#[test]
fn save_raw_rejects_invalid_without_overwriting() {
    let tmp = TempDir::new("save-raw");
    let path = tmp.path.join("line-liff.toml");
    let good = config_text("good-id", "https://example.test/", "123", "[\"profile\"]");
    let parsed = save_raw(&path, &good).expect("保存成功");
    assert_eq!(parsed.liff_id, "good-id");
    assert_eq!(std::fs::read_to_string(&path).expect("读取"), good);

    let unknown = format!("{good}extra = 1\n");
    let err = save_raw(&path, &unknown).expect_err("未知字段拒绝");
    assert!(matches!(err, DeploySaveError::Validation(_)));
    assert!(err.raw().contains("extra"));
    let invalid = config_text("bad id", "https://example.test/", "123", "[\"profile\"]");
    assert!(save_raw(&path, &invalid).is_err());
    assert_eq!(std::fs::read_to_string(&path).expect("读取"), good);

    let new_path = tmp.path.join("fresh.toml");
    save_raw(&new_path, &good).expect("新文件可建");
    assert_eq!(std::fs::read_to_string(&new_path).expect("读取"), good);
}

#[test]
fn path_and_argv_helpers() {
    let root = PathBuf::from("/tmp/project");
    assert_eq!(default_config_path(&root), root.join(DEFAULT_CONFIG_NAME));
    assert_eq!(
        resolve_project_path(&root, "custom/liff.toml"),
        root.join("custom/liff.toml")
    );
    assert_eq!(
        resolve_project_path(&root, "/abs/liff.toml"),
        PathBuf::from("/abs/liff.toml")
    );
    assert_eq!(resolve_project_path(&root, "  dist  "), root.join("dist"));
    let args = build_deploy_args(&root.join("dist"), &root.join("line-liff.toml"));
    assert_eq!(
        args,
        vec![
            "deploy",
            "line-liff",
            "--dir",
            "/tmp/project/dist",
            "--config",
            "/tmp/project/line-liff.toml",
        ]
    );

    let tmp = TempDir::new("load-text");
    assert_eq!(
        load_text(&tmp.path.join("missing.toml")).expect("缺文件"),
        None
    );
    let file = tmp.path.join("line-liff.toml");
    std::fs::write(&file, "hello").expect("写入");
    assert_eq!(load_text(&file).expect("读取"), Some("hello".to_string()));
    assert!(
        load_text(&tmp.path)
            .expect_err("目录不可读")
            .contains("无法读取")
    );
}

#[test]
fn parse_deploy_events_extracts_report_steps_and_failures() {
    let events = vec![
        json!({
            "event": "deploy_dry_run",
            "mode": "line-liff",
            "config": "/tmp/project/line-liff.toml",
            "dir": "/tmp/project/dist",
            "liff_id": "placeholder-id",
            "channel_id": "123456",
            "endpoint": "https://example.test/liff/",
            "scopes": ["profile", "openid"],
            "dry_run": true,
            "network": false,
            "target_spec": false,
            "steps": ["Open LINE Developers Console", "Upload dist/"]
        }),
        json!({"event": "warning", "message": "  note  "}),
        json!({"event": "other", "x": 1}),
    ];
    let parsed = parse_deploy_events(&events);
    let report = parsed.report.expect("report");
    assert_eq!(report.mode, "line-liff");
    assert_eq!(report.config, "/tmp/project/line-liff.toml");
    assert_eq!(report.dir, "/tmp/project/dist");
    assert_eq!(report.liff_id, "placeholder-id");
    assert_eq!(report.channel_id, "123456");
    assert_eq!(report.endpoint, "https://example.test/liff/");
    assert_eq!(
        report.scopes,
        vec!["profile".to_string(), "openid".to_string()]
    );
    assert!(report.dry_run);
    assert!(!report.network);
    assert!(!report.target_spec);
    assert_eq!(report.steps.len(), 2);
    assert_eq!(report.steps[0], "Open LINE Developers Console");
    assert_eq!(parsed.event_warnings, vec!["note".to_string()]);
    assert_eq!(parsed.other_events, 1);
    assert!(parsed.stage_failure.is_none());
    assert!(parsed.global_failure.is_none());

    let minimal = parse_deploy_events(&[json!({"event": "deploy_dry_run"})]);
    let report = minimal.report.expect("默认字段");
    assert!(report.steps.is_empty());
    assert!(!report.dry_run);

    let failed = parse_deploy_events(&[
        json!({"event": "failed", "command": "deploy line-liff", "code": "polypack::E_DEPLOY_0001", "message": "global bad", "hint": "fix config"}),
        json!({"event": "failed", "stage": "validate", "code": "polypack::E_DEPLOY_0001", "message": "stage bad"}),
    ]);
    let global = failed.global_failure.expect("全局失败");
    assert_eq!(global.code.as_deref(), Some("polypack::E_DEPLOY_0001"));
    assert_eq!(global.message, "global bad");
    assert_eq!(global.hint.as_deref(), Some("fix config"));
    assert_eq!(failed.stage_failure.expect("阶段失败").message, "stage bad");
}

#[test]
fn finish_deploy_handles_success_failure_stderr_and_cancel() {
    let ok = finish_deploy(
        &[json!({"event": "deploy_dry_run", "mode": "line-liff", "dry_run": true})],
        true,
        false,
        Some(0),
        "",
    );
    assert!(ok.success);
    assert!(ok.failure.is_none());
    assert!(ok.events.report.is_some());

    let merged = finish_deploy(
        &[
            json!({"event": "failed", "command": "deploy", "code": "polypack::E_DEPLOY_0001", "message": "global bad"}),
            json!({"event": "failed", "stage": "validate", "message": "stage bad", "hint": "fix it"}),
        ],
        true,
        false,
        Some(0),
        "",
    );
    assert!(!merged.success);
    let failure = merged.failure.expect("合并失败");
    assert_eq!(failure.code.as_deref(), Some("polypack::E_DEPLOY_0001"));
    assert_eq!(failure.message, "global bad");
    assert_eq!(failure.hint.as_deref(), Some("fix it"));

    let stderr_diag = finish_deploy(
        &[],
        false,
        false,
        Some(2),
        "[polypack::E_DEPLOY_0001] invalid config\n",
    );
    assert!(!stderr_diag.success);
    let failure = stderr_diag.failure.expect("stderr 诊断");
    assert_eq!(failure.code.as_deref(), Some("polypack::E_DEPLOY_0001"));
    assert_eq!(failure.message, "invalid config");

    let plain = finish_deploy(&[], false, false, Some(1), "boom\n");
    assert_eq!(plain.failure.expect("原文").message, "boom");
    let empty = finish_deploy(&[], false, false, Some(7), "");
    assert!(empty.failure.expect("退出码").message.contains("7"));

    let cancelled = finish_deploy(&[], false, true, None, "bye");
    assert!(!cancelled.success);
    assert!(cancelled.cancelled);
    assert!(cancelled.failure.is_none());
}
