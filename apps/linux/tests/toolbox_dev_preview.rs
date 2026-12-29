//! 工具箱（开发预览 + 设备预览计划）纯逻辑测试：校验、参数、事件 / 计划解析与错误码本地化。

use std::path::Path;

use polypack_gui_gtk::toolbox::dev::{
    DEFAULT_HOST, DEFAULT_PORT, DevConfig, DevEvent, build_dev_args, is_launchable_url,
    parse_dev_event, validate_dev_config,
};
use polypack_gui_gtk::toolbox::preview::{
    DEFAULT_AT, DEFAULT_TIMEOUT, PreviewQuery, build_preview_args, extract_plan, localize_code,
    parse_preview_inputs, validate_device_expr,
};
use serde_json::{Value, json};

fn plan_json(tagged: bool) -> Value {
    let mut value = json!({
        "protocol": "preview/v1",
        "farm_protocol": "farm/v1",
        "job_kind": "preview",
        "dry_run": true,
        "leases": [{
            "lease_id": "lease-0001",
            "provider": "firebase-test-lab",
            "device_id": "pixel-7",
            "os": "android",
            "target": "arm64",
            "acquired_at": 100,
            "expires_at": 1000,
            "timeout_secs": 900,
            "cleanup": {"action": "release"}
        }]
    });
    if tagged {
        value["event"] = json!("preview-plan");
    }
    value
}

#[test]
fn dev_config_validation_and_args() {
    assert_eq!(DEFAULT_HOST, "127.0.0.1");
    assert_eq!(DEFAULT_PORT, 5173);
    assert_eq!(DEFAULT_TIMEOUT, 900);
    assert_eq!(DEFAULT_AT, 0);

    let config = validate_dev_config(" 127.0.0.1 ", " 5173 ").unwrap();
    assert_eq!(
        config,
        DevConfig {
            host: "127.0.0.1".to_string(),
            port: 5173
        }
    );
    assert_eq!(
        validate_dev_config("localhost", "65535").unwrap(),
        DevConfig {
            host: "localhost".to_string(),
            port: 65535
        }
    );
    for host in [
        "", " ", "::1", "[::1]", "a b", "a/b", "http://x", "a?b", "a#b", "u@h",
    ] {
        assert!(
            validate_dev_config(host, "5173").is_err(),
            "host {host:?} 应被拒绝"
        );
    }
    for port in ["", "0", "65536", "abc", "-1", "12a", "+80"] {
        assert!(
            validate_dev_config("127.0.0.1", port).is_err(),
            "port {port:?} 应被拒绝"
        );
    }

    assert!(build_dev_args(Path::new(""), &config).is_err());
    let args = build_dev_args(Path::new("/work/app/polypack.toml"), &config).unwrap();
    assert_eq!(
        args,
        vec![
            "dev",
            "--config",
            "/work/app/polypack.toml",
            "--host",
            "127.0.0.1",
            "--port",
            "5173"
        ]
    );
}

#[test]
fn parse_dev_events_and_validate_urls() {
    assert_eq!(
        parse_dev_event(&json!({
            "event": "dev_started",
            "url": "http://127.0.0.1:5173",
            "ui": "/work/app/ui",
            "core": "/work/app/core"
        })),
        Some(DevEvent::Started {
            url: "http://127.0.0.1:5173".to_string(),
            ui: "/work/app/ui".to_string(),
            core: "/work/app/core".to_string(),
        })
    );
    assert_eq!(
        parse_dev_event(&json!({"event": "dev_rebuilt", "build": 2, "ui": true, "core": false})),
        Some(DevEvent::Rebuilt {
            build: 2,
            ui: true,
            core: false,
        })
    );
    assert_eq!(
        parse_dev_event(&json!({"event": "dev_rebuilt", "build": 3})),
        Some(DevEvent::Rebuilt {
            build: 3,
            ui: false,
            core: false,
        })
    );
    assert_eq!(parse_dev_event(&json!({"event": "dev_started"})), None);
    assert_eq!(parse_dev_event(&json!({"event": "dev_rebuilt"})), None);
    assert_eq!(parse_dev_event(&json!({"event": "other"})), None);
    assert_eq!(parse_dev_event(&json!("not-an-object")), None);

    assert!(is_launchable_url("http://127.0.0.1:5173"));
    assert!(is_launchable_url("https://localhost:8443/app"));
    assert!(!is_launchable_url(""));
    assert!(!is_launchable_url("ftp://host/file"));
    assert!(!is_launchable_url("javascript:alert(1)"));
    assert!(!is_launchable_url("http://"));
    assert!(!is_launchable_url("https://"));
    assert!(!is_launchable_url("http://a b"));
    assert!(!is_launchable_url("http://a\tb"));
}

#[test]
fn device_expression_validation() {
    assert_eq!(
        validate_device_expr(" firebase/pixel-7/android/arm64 ").unwrap(),
        "firebase/pixel-7/android/arm64"
    );
    assert_eq!(
        validate_device_expr("self-hosted/lab-1/linux").unwrap(),
        "self-hosted/lab-1/linux"
    );
    assert!(validate_device_expr("aws/phone-1/ios").is_ok());
    assert!(validate_device_expr("browserstack/ip15/ios/ios-arm64").is_ok());
    assert!(validate_device_expr("firebase-test-lab/p/os").is_ok());
    for expr in [
        "",
        "   ",
        "firebase",
        "firebase/pixel",
        "firebase/pixel/android/arm64/extra",
        "unknown/pixel/android",
        "firebase/../android",
        "firebase/./android",
        "firebase/pixel/.",
        "firebase//android",
        "firebase/pixel/os/tar\\get",
        "firebase/pixel/os/bad\ntarget",
    ] {
        assert!(
            validate_device_expr(expr).is_err(),
            "表达式 {expr:?} 应被拒绝"
        );
    }
}

#[test]
fn preview_inputs_and_args_validate_duplicates_and_overflow() {
    let query = parse_preview_inputs(
        &[
            " firebase/pixel/android ".to_string(),
            "".to_string(),
            "   ".to_string(),
        ],
        " 900 ",
        "  ",
    )
    .unwrap();
    assert_eq!(query.devices, vec!["firebase/pixel/android".to_string()]);
    assert_eq!(query.timeout, 900);
    assert_eq!(query.at, 0);
    let query = parse_preview_inputs(&["self-hosted/lab/linux".to_string()], "60", "12").unwrap();
    assert_eq!((query.timeout, query.at), (60, 12));
    assert!(
        parse_preview_inputs(&[], "900", "0")
            .unwrap()
            .devices
            .is_empty()
    );
    for (timeout, at) in [
        ("", "0"),
        ("0", "0"),
        ("-5", "0"),
        ("abc", "0"),
        ("18446744073709551616", "0"),
    ] {
        assert!(
            parse_preview_inputs(&[], timeout, at).is_err(),
            "timeout={timeout:?} at={at:?}"
        );
    }
    assert!(parse_preview_inputs(&[], "900", "-1").is_err());

    let ok = PreviewQuery {
        devices: vec![
            "firebase/pixel/android/arm64".to_string(),
            "self-hosted/lab/ios".to_string(),
        ],
        timeout: 900,
        at: 0,
    };
    assert_eq!(
        build_preview_args(&ok).unwrap(),
        vec![
            "preview",
            "--dry-run",
            "--device",
            "firebase/pixel/android/arm64",
            "--device",
            "self-hosted/lab/ios",
            "--timeout",
            "900",
            "--at",
            "0"
        ]
    );

    let duplicate = PreviewQuery {
        devices: vec![
            "firebase/pixel/android".to_string(),
            "firebase-test-lab/pixel/ios".to_string(),
        ],
        timeout: 900,
        at: 0,
    };
    let err = build_preview_args(&duplicate).unwrap_err();
    assert!(err.contains("重复"), "应检测跨别名重复设备：{err}");

    let same_id_other_provider = PreviewQuery {
        devices: vec![
            "firebase/pixel/android".to_string(),
            "aws/pixel/android".to_string(),
        ],
        timeout: 900,
        at: 0,
    };
    assert!(build_preview_args(&same_id_other_provider).is_ok());

    let empty = PreviewQuery {
        devices: Vec::new(),
        timeout: 900,
        at: 0,
    };
    assert!(build_preview_args(&empty).is_err());
    let zero = PreviewQuery {
        devices: vec!["firebase/pixel/android".to_string()],
        timeout: 0,
        at: 0,
    };
    assert!(build_preview_args(&zero).is_err());
    let overflow = PreviewQuery {
        devices: vec!["firebase/pixel/android".to_string()],
        timeout: 1,
        at: u64::MAX,
    };
    assert!(build_preview_args(&overflow).is_err());
    let invalid = PreviewQuery {
        devices: vec!["bad/pixel/android".to_string()],
        timeout: 900,
        at: 0,
    };
    assert!(build_preview_args(&invalid).is_err());
}

#[test]
fn extract_plan_accepts_tagged_and_legacy_untagged() {
    let tagged = vec![
        json!({"event": "warning", "message": "planning"}),
        plan_json(true),
    ];
    let view = extract_plan(&tagged).expect("带标签的 preview-plan 应解析");
    assert_eq!(view.protocol, "preview/v1");
    assert_eq!(view.farm_protocol, "farm/v1");
    assert_eq!(view.job_kind, "preview");
    assert!(view.dry_run);
    assert_eq!(view.lease_count, 1);
    assert_eq!(view.leases[0].lease_id, "lease-0001");
    assert_eq!(view.leases[0].provider, "firebase-test-lab");
    assert_eq!(view.leases[0].device_id, "pixel-7");
    assert_eq!(view.leases[0].os, "android");
    assert_eq!(view.leases[0].target, "arm64");
    assert_eq!(
        (
            view.leases[0].acquired_at,
            view.leases[0].expires_at,
            view.leases[0].timeout_secs
        ),
        (100, 1000, 900)
    );
    assert!(view.pretty.contains('\n'), "pretty 应为格式化 JSON");
    assert!(view.pretty.contains("\"lease_id\": \"lease-0001\""));

    // 旧版无 event 标签的计划对象
    let legacy = vec![plan_json(false)];
    let view = extract_plan(&legacy).expect("旧版无标签计划应解析");
    assert_eq!(view.lease_count, 1);
    assert_eq!(view.leases[0].lease_id, "lease-0001");

    assert!(extract_plan(&[]).is_none());
    assert!(extract_plan(&[json!({"event": "preview-plan"})]).is_none());
    assert!(
        extract_plan(&[json!({
            "event": "other",
            "protocol": "preview/v1",
            "leases": []
        })])
        .is_none()
    );
    let mut missing_dry_run = plan_json(false);
    missing_dry_run.as_object_mut().unwrap().remove("dry_run");
    assert!(extract_plan(&[missing_dry_run]).is_none());

    // 多个候选取最后一条有效计划
    let two = vec![
        json!({
            "protocol": "preview/v1",
            "farm_protocol": "farm/v1",
            "job_kind": "preview",
            "dry_run": true,
            "leases": []
        }),
        plan_json(true),
    ];
    assert_eq!(extract_plan(&two).unwrap().lease_count, 1);
}

#[test]
fn preview_codes_are_localized_for_reused_farm_errors() {
    let zh_0002 = localize_code("polypack::E_FARM_0002", "zh").expect("E_FARM_0002 应本地化");
    assert!(zh_0002.contains("设备表达式"));
    assert!(zh_0002.contains("E_FARM_0002"));
    assert_eq!(localize_code("E_FARM_0002", "zh"), Some(zh_0002));
    let en_0002 = localize_code("E_FARM_0002", "en").unwrap();
    assert!(en_0002.contains("Invalid device expression"));
    let zh_0005 = localize_code("E_FARM_0005", "zh").expect("E_FARM_0005 应本地化");
    assert!(zh_0005.contains("dry-run"));
    assert!(
        localize_code("polypack::E_FARM_0005", "en")
            .unwrap()
            .contains("Real device preview")
    );
    assert_eq!(localize_code("E_FARM_0001", "zh"), None);
    assert_eq!(localize_code("E_PLAN_0001", "en"), None);
}
