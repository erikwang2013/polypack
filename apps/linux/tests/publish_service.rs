//! 发布服务层测试：参数构造、渠道矩阵、代码包定位、凭据环境注入、事件折叠与回执读取。
//! 测试夹具均为虚构占位串，不含任何真实密钥。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use base64::Engine as _;
use serde_json::{Value, json};

use polypack_gui_gtk::credentials::PUBLISH_PROFILES;
use polypack_gui_gtk::credentials::keyring::MemoryKeyring;
use polypack_gui_gtk::publish::args::MaterialsMode;
use polypack_gui_gtk::publish::{
    CHANNEL_ALIPAY, CHANNEL_DOUYIN, CHANNEL_OEM, CHANNEL_QUICKAPP, CHANNEL_WECHAT, ChannelKind,
    CredentialError, PublishArgsInput, build_check_metadata_args, build_publish_args,
    channel_state, channels_for_target, credential_env_for, credential_spec, declared_channels,
    default_target, dist_dir, extract_stderr_warnings, finish_publish, inspect_package,
    load_credential_env, locate_package, locate_warning, parse_publish_events, publish_stores,
    target_choices, with_credential_env,
};
use polypack_gui_gtk::targets::TargetsCatalog;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "polypack-gtk-publish-{tag}-{}-{}",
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

fn fixture_payload(json: Value) -> String {
    base64::engine::general_purpose::STANDARD.encode(json.to_string().as_bytes())
}

fn catalog_fixture() -> TargetsCatalog {
    let events: Vec<Value> = vec![
        json!({"event": "targets", "count": 3, "headless": false}),
        json!({"event": "target", "id": "quickapp", "publish": [CHANNEL_QUICKAPP]}),
        json!({"event": "target", "id": "wechat", "publish": [CHANNEL_WECHAT]}),
        json!({"event": "target", "id": "android", "publish": []}),
    ];
    TargetsCatalog::from_events(&events).expect("目录夹具可解析")
}

fn sample_input(dry_run: bool) -> PublishArgsInput {
    PublishArgsInput {
        config: PathBuf::from("/tmp/demo/polypack.toml"),
        target: "wechat".to_string(),
        channel: CHANNEL_WECHAT.to_string(),
        appid: "demo-app".to_string(),
        version: "1.2.3".to_string(),
        description: "demo release".to_string(),
        package: Some(PathBuf::from(
            "/tmp/demo/.polypack/packages/wechat/miniapp/dist",
        )),
        credential_env: Some("POLYPACK_WECHAT_CRED".to_string()),
        materials: MaterialsMode::MetadataDir {
            root: PathBuf::from("/tmp/demo/store/metadata"),
            locale: "zh-CN".to_string(),
        },
        api_base: Some("https://api.example.test".to_string()),
        dry_run,
    }
}

#[test]
fn publish_args_use_env_reference_and_exact_flags() {
    let mut input = sample_input(true);
    let args = build_publish_args(&input);
    assert_eq!(args[0], "publish");
    let has_pair = |flag: &str, value: &str| {
        args.windows(2)
            .any(|pair| pair[0] == flag && pair[1] == value)
    };
    assert!(has_pair("--config", "/tmp/demo/polypack.toml"));
    assert!(has_pair("--target", "wechat"));
    assert!(has_pair("--channel", CHANNEL_WECHAT));
    assert!(has_pair("--appid", "demo-app"));
    assert!(has_pair("--version", "1.2.3"));
    assert!(has_pair("--description", "demo release"));
    assert!(has_pair(
        "--package",
        "/tmp/demo/.polypack/packages/wechat/miniapp/dist"
    ));
    assert!(has_pair("--credential", "env:POLYPACK_WECHAT_CRED"));
    assert!(has_pair("--metadata-dir", "/tmp/demo/store/metadata"));
    assert!(has_pair("--metadata-locale", "zh-CN"));
    assert!(has_pair("--api-base", "https://api.example.test"));
    assert!(args.iter().any(|arg| arg == "--dry-run"));
    assert!(!args.iter().any(|arg| arg.contains("--metadata-locale=")));

    input.dry_run = false;
    input.materials = MaterialsMode::MaterialsFile {
        path: PathBuf::from("/tmp/demo/materials.json"),
    };
    input.channel = CHANNEL_ALIPAY.to_string();
    input.description = "  ".to_string();
    let args = build_publish_args(&input);
    assert!(!args.iter().any(|arg| arg == "--dry-run"));
    assert!(
        args.windows(2)
            .any(|p| p == ["--materials", "/tmp/demo/materials.json"])
    );
    assert!(!args.iter().any(|arg| arg == "--metadata-dir"));
    assert!(!args.iter().any(|arg| arg == "--description"));
}

#[test]
fn check_metadata_args_skip_credentials_and_dry_run() {
    let args = build_check_metadata_args(
        Path::new("/tmp/demo/polypack.toml"),
        CHANNEL_WECHAT,
        Path::new("/tmp/demo/store/metadata"),
    );
    assert_eq!(args[0], "publish");
    assert!(args.iter().any(|arg| arg == "--check-metadata"));
    assert!(args.windows(2).any(|p| p == ["--channel", CHANNEL_WECHAT]));
    assert!(
        args.windows(2)
            .any(|p| p == ["--metadata-dir", "/tmp/demo/store/metadata"])
    );
    assert!(!args.iter().any(|arg| arg == "--credential"));
    assert!(!args.iter().any(|arg| arg == "--appid"));
    assert!(!args.iter().any(|arg| arg == "--dry-run"));
}

#[test]
fn channel_matrix_is_honest_for_every_channel() {
    for channel in [CHANNEL_WECHAT, CHANNEL_ALIPAY, CHANNEL_DOUYIN] {
        let state = channel_state("wechat", channel);
        assert_eq!(state.kind, ChannelKind::Submittable);
        assert!(state.submit_enabled && state.dry_run_enabled);
        assert_eq!(state.reason_code, None);
        assert!(!state.requires_api_base);
        assert!(!state.console_guidance);
        assert!(state.credential.is_some());
    }
    assert!(
        channel_state("wechat", CHANNEL_WECHAT)
            .metadata_platform
            .is_some()
    );
    assert!(
        channel_state("alipay", CHANNEL_ALIPAY)
            .metadata_platform
            .is_some()
    );
    assert!(
        channel_state("douyin", CHANNEL_DOUYIN)
            .metadata_platform
            .is_none()
    );

    let quickapp = channel_state("quickapp", CHANNEL_QUICKAPP);
    assert_eq!(quickapp.kind, ChannelKind::QuickAppConsole);
    assert!(!quickapp.submit_enabled && quickapp.dry_run_enabled);
    assert_eq!(quickapp.reason_code, Some("polypack::E_PUBLISH_0002"));
    assert!(quickapp.requires_api_base && quickapp.console_guidance);
    assert_eq!(
        quickapp.credential.unwrap().env_var,
        "POLYPACK_QUICKAPP_CRED"
    );

    let oem = channel_state("auto", CHANNEL_OEM);
    assert_eq!(oem.kind, ChannelKind::OemPlaceholder);
    assert!(!oem.submit_enabled && oem.dry_run_enabled);
    assert_eq!(oem.reason_code, Some("polypack::E_PUB_0006"));
    assert!(!oem.console_guidance);
    assert_eq!(oem.credential.unwrap().env_var, "POLYPACK_OEM_CRED");

    let unknown = channel_state("tiktok-minis", "tiktok-mini-program");
    assert_eq!(unknown.kind, ChannelKind::Unsupported);
    assert!(!unknown.submit_enabled && !unknown.dry_run_enabled);
    assert_eq!(unknown.reason_code, Some("polypack::E_PUBLISH_0002"));
    assert!(unknown.console_guidance && unknown.credential.is_none());

    let empty = channel_state("wechat", "");
    assert_eq!(empty.reason_code, Some("polypack::E_PUBLISH_0001"));
    assert!(!empty.submit_enabled && !empty.dry_run_enabled);
}

#[test]
fn builtin_credential_specs_match_signing_page_profiles() {
    for (profile, env_var) in PUBLISH_PROFILES {
        let channel = match profile {
            "publish-wechat" => CHANNEL_WECHAT,
            "publish-alipay" => CHANNEL_ALIPAY,
            "publish-douyin" => CHANNEL_DOUYIN,
            other => panic!("未知内置发布档案 {other}"),
        };
        let spec = credential_spec(channel).expect("内置渠道有凭据档案");
        assert_eq!(spec.profile, profile);
        assert_eq!(spec.env_var, env_var);
    }
    assert!(credential_spec("unknown-channel").is_none());
}

#[test]
fn declared_channels_merge_catalog_and_publish_stores() {
    let dir = TempDir::new("stores");
    let config = dir.path.join("polypack.toml");
    std::fs::write(
        &config,
        "[package]\nname = \"demo\"\n\n[publish]\nstores = [\"oem-channel\", \"wechat-open-platform\", \" \"]\n",
    )
    .unwrap();
    let stores = publish_stores(&config);
    assert_eq!(stores, vec!["oem-channel", "wechat-open-platform"]);
    assert!(publish_stores(&dir.path.join("missing.toml")).is_empty());

    let catalog = catalog_fixture();
    assert_eq!(
        channels_for_target(Some(&catalog), "wechat", &stores),
        vec![CHANNEL_WECHAT, CHANNEL_OEM]
    );
    assert_eq!(
        channels_for_target(Some(&catalog), "unknown", &["x".to_string()]),
        vec!["x"]
    );
    assert_eq!(
        declared_channels(&["a".into(), "b".into()], &["b".into(), "c".into()]),
        vec!["a", "b", "c"]
    );

    assert_eq!(
        target_choices(Some(&catalog), &["android".into(), "wechat".into()]),
        vec!["android", "wechat"]
    );
    assert_eq!(
        target_choices(Some(&catalog), &[]),
        vec!["quickapp", "wechat"]
    );
    assert_eq!(target_choices(None, &["custom".into()]), vec!["custom"]);
    assert_eq!(
        default_target(&target_choices(Some(&catalog), &[])),
        Some("quickapp".into())
    );
}

#[test]
fn locate_package_prefers_rpk_for_quickapp_and_dir_for_miniapps() {
    let dir = TempDir::new("package");
    let dist = dist_dir(&dir.path, "quickapp");
    std::fs::create_dir_all(&dist).unwrap();
    std::fs::write(dist.join("b.rpk"), b"bb").unwrap();
    std::fs::write(dist.join("a.rpk"), b"a").unwrap();
    std::fs::write(dist.join("notes.txt"), b"x").unwrap();
    let found = locate_package(&dir.path, "quickapp").expect("定位到 rpk");
    assert_eq!(found.path, dist.join("b.rpk"));
    assert_eq!(found.bytes, Some(2));
    assert!(!found.is_dir);
    assert_eq!(found.others, vec![dist.join("a.rpk")]);
    let warning = locate_warning(&found).expect("多 rpk 告警");
    assert!(warning.contains("2 个 .rpk") && warning.contains("b.rpk"));

    let wechat_dist = dist_dir(&dir.path, "wechat");
    std::fs::create_dir_all(&wechat_dist).unwrap();
    std::fs::write(wechat_dist.join("app.json"), b"{}").unwrap();
    std::fs::write(wechat_dist.join("only.rpk"), b"rpk").unwrap();
    let found = locate_package(&dir.path, "wechat").expect("定位到目录载体");
    assert_eq!(found.path, wechat_dist);
    assert!(found.is_dir);
    assert_eq!(found.bytes, None);
    assert!(locate_warning(&found).is_none());

    let quick_dist = dist_dir(&dir.path, "quickapp");
    std::fs::remove_file(quick_dist.join("a.rpk")).unwrap();
    std::fs::remove_file(quick_dist.join("b.rpk")).unwrap();
    std::fs::write(quick_dist.join("app.json"), b"{}").unwrap();
    assert!(locate_package(&dir.path, "quickapp").is_some_and(|c| c.is_dir));
    assert!(locate_package(&dir.path, "android").is_none());

    let inspected = inspect_package(&dist.join("app.json")).expect("手动选择文件");
    assert_eq!(inspected.bytes, Some(2));
    assert!(inspect_package(&dist.join("missing")).is_none());
}

#[test]
fn credential_env_for_validates_payload_without_leaking_values() {
    let payload = fixture_payload(
        json!({"appid": "demo-app", "secret": "demo-secret", "private_key": "demo-key"}),
    );
    let env = credential_env_for("publish-wechat", &format!("  {payload}\n")).expect("合法载荷");
    assert_eq!(env.0, "POLYPACK_WECHAT_CRED");
    assert!(env.1 == payload, "载荷应原样（trim 后）注入环境变量");
    let args = build_publish_args(&PublishArgsInput {
        credential_env: Some(env.0.clone()),
        ..sample_input(true)
    });
    assert!(
        args.iter().all(|arg| !arg.contains(&payload)),
        "凭据值不得进入 argv"
    );

    let bad = credential_env_for("publish-wechat", "not-base64!!").expect_err("非法载荷");
    assert_eq!(bad.code(), "polypack::E_PUB_0001");
    assert!(matches!(bad, CredentialError::InvalidPayload { .. }));
    assert!(bad.guidance("zh").contains("签名与凭据"));
    assert!(bad.guidance("zh").contains("publish-wechat"));
    assert!(!bad.raw().contains("not-base64!!"));
    assert!(credential_env_for("publish-wechat", "  ").is_err());
    assert!(matches!(
        credential_env_for("publish-other", &payload),
        Err(CredentialError::UnknownProfile { .. })
    ));
    let wrong_json = base64::engine::general_purpose::STANDARD.encode(b"[1,2,3]");
    assert!(matches!(
        credential_env_for("publish-wechat", &wrong_json),
        Err(CredentialError::InvalidPayload { .. })
    ));
}

#[test]
fn load_credential_env_maps_keyring_failures_to_signing_guidance() {
    let payload = fixture_payload(
        json!({"appid": "demo-app", "secret": "demo-secret", "private_key": "demo-key"}),
    );
    let keyring = MemoryKeyring::new();
    assert!(matches!(
        load_credential_env(&keyring, "publish-wechat"),
        Err(CredentialError::NotFound { .. })
    ));
    keyring.insert("publish-wechat", &payload);
    let loaded = load_credential_env(&keyring, "publish-wechat").expect("可用");
    assert_eq!(loaded.0, "POLYPACK_WECHAT_CRED");

    keyring.insert("publish-alipay", "broken");
    let invalid = load_credential_env(&keyring, "publish-alipay").expect_err("不可解码");
    assert!(invalid.guidance("en").contains("publish-alipay"));
    assert!(invalid.guidance("en").contains("Signing & Credentials"));

    let unavailable = MemoryKeyring::unavailable("no secret service");
    let err = load_credential_env(&unavailable, "publish-douyin").expect_err("不可用");
    assert!(matches!(err, CredentialError::Keyring { .. }));
    assert!(err.guidance("zh").contains("签名与凭据"));

    let merged = with_credential_env(
        BTreeMap::from([("LANG".to_string(), "C".to_string())]),
        loaded,
    );
    assert_eq!(merged.get("LANG").map(String::as_str), Some("C"));
    assert!(merged.contains_key("POLYPACK_WECHAT_CRED"));
}

#[test]
fn events_parse_warnings_summary_and_failure_merge() {
    let events: Vec<Value> = vec![
        json!({"event": "publish-dry-run", "channel": CHANNEL_WECHAT, "target": "wechat",
            "appid": "demo-app", "version": "1.2.3", "package": "/tmp/pkg/dist",
            "package_bytes": null, "package_carrier": "dir", "package_digest": "digest-demo",
            "receipt_key": "demo-key", "credential_reference": "env:POLYPACK_WECHAT_CRED",
            "credential_provider": "env", "credential_fields": ["appid", "private_key", "secret"],
            "api_base": null, "materials": true, "materials_locale": "default",
            "materials_digest": "mat-digest", "metadata_warnings": ["locale fallback"],
            "note": "dry-run"}),
    ];
    let parsed = parse_publish_events(&events);
    let dry = parsed.dry_run.expect("dry-run 事件");
    assert_eq!(dry.channel, CHANNEL_WECHAT);
    assert_eq!(dry.package_carrier, "dir");
    assert_eq!(dry.package_bytes, None);
    assert_eq!(
        dry.credential_fields,
        vec!["appid", "private_key", "secret"]
    );
    assert_eq!(dry.materials_locale.as_deref(), Some("default"));

    let stderr = "some noise\npublish 告警：metadata locale zh-CN 缺失，已回退 default（显式告警，不静默）\n";
    let finished = finish_publish(&events, true, false, Some(0), stderr);
    assert!(finished.success);
    assert_eq!(
        finished.warnings,
        vec![
            "locale fallback",
            "metadata locale zh-CN 缺失，已回退 default（显式告警，不静默）"
        ]
    );
    assert!(finished.failure.is_none());
    assert_eq!(
        extract_stderr_warnings(stderr),
        vec!["metadata locale zh-CN 缺失，已回退 default（显式告警，不静默）"]
    );

    let submit_events: Vec<Value> = vec![
        json!({"event": "warning", "stage": "publish", "message": "slow polling"}),
        json!({"event": "published", "channel": CHANNEL_WECHAT, "submission": "sub-1"}),
        json!({"event": "publish", "channel": CHANNEL_WECHAT, "appid": "demo-app",
            "version": "1.2.3", "digest": "digest-demo", "materials_digest": "mat-digest",
            "state": "approved", "runs": 2, "resumed_from": "submitted",
            "receipt": "/tmp/.polypack/publish/wechat-open-platform/k.json",
            "submission": "sub-1", "warnings": ["locale fallback"], "note": "done"}),
    ];
    let finished = finish_publish(
        &submit_events,
        true,
        false,
        Some(0),
        "publish 告警：locale fallback\n",
    );
    assert!(finished.success);
    let summary = finished.events.summary.expect("summary");
    assert_eq!(summary.state, "approved");
    assert_eq!(summary.resumed_from, "submitted");
    assert_eq!(summary.runs, 2);
    assert_eq!(
        finished.events.published.expect("published").submission,
        "sub-1"
    );
    assert_eq!(finished.warnings, vec!["locale fallback", "slow polling"]);
}

#[test]
fn metadata_check_and_failed_events_fold_with_fallback() {
    let events: Vec<Value> = vec![
        json!({"event": "publish-metadata-check", "platform": "wechat", "channel": CHANNEL_WECHAT,
            "metadata_dir": "/tmp/store/metadata/wechat", "locales": ["default"], "ok": false,
            "violations": [{"code": "metadata.field_too_short", "locale": "default",
                "field": "title", "message": "字段 title 过短：2 < 4"}],
            "note": "check only"}),
        json!({"event": "failed", "stage": "metadata", "code": "polypack::E_PUBLISH_0001",
            "hint": "fix metadata", "message": "发布失败：metadata"}),
        json!({"event": "failed", "command": "publish", "code": "polypack::E_PUBLISH_0001",
            "hint": "fix metadata", "message": "metadata 校验失败（1 项）"}),
    ];
    let parsed = parse_publish_events(&events);
    let report = parsed.metadata_check.expect("metadata-check 事件");
    assert!(!report.ok);
    assert_eq!(report.violations.len(), 1);
    assert_eq!(report.violations[0].code, "metadata.field_too_short");
    let finished = finish_publish(&events, false, false, Some(1), "");
    assert!(!finished.success);
    let failure = finished.failure.expect("失败折叠");
    assert_eq!(failure.code.as_deref(), Some("polypack::E_PUBLISH_0001"));
    assert_eq!(failure.stage.as_deref(), Some("metadata"));
    assert_eq!(failure.message, "metadata 校验失败（1 项）");
    assert_eq!(failure.hint.as_deref(), Some("fix metadata"));

    let stderr_only = finish_publish(
        &[],
        false,
        false,
        Some(1),
        "[polypack::E_PUB_0006] OEM 渠道需要车厂凭据引用",
    );
    assert_eq!(
        stderr_only.failure.expect("stderr 兜底").code.as_deref(),
        Some("polypack::E_PUB_0006")
    );
    let generic = finish_publish(&[], false, false, Some(2), "");
    assert!(
        generic
            .failure
            .expect("退出码兜底")
            .message
            .contains("退出码")
    );
    let cancelled = finish_publish(&[], false, true, None, "");
    assert!(!cancelled.success && cancelled.cancelled && cancelled.failure.is_none());
}
