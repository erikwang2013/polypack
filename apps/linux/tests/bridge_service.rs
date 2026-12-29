use polypack_gui_gtk::bridge::{
    AarInput, BridgeFailure, BridgePlan, ToolProbe, WasmInput, build_aar_args, build_generate_args,
    build_ohos_args, build_wasm_args, doctor_probe, finish_bridge_events, parse_bridge_events,
};
use polypack_gui_gtk::doctor::{DoctorReport, ProbeFound, ProbeItem};
use polypack_gui_gtk::sidecar::StreamOutcome;
use serde_json::json;

const CONFIG: &str = "/work/app/polypack.toml";

fn outcome(success: bool, code: Option<i32>, stderr: &str, cancelled: bool) -> StreamOutcome {
    StreamOutcome {
        success,
        code,
        stderr: stderr.into(),
        cancelled,
    }
}

#[test]
fn generate_args_match_cli_flags_and_validate_languages() {
    let langs = vec![
        "kotlin".to_string(),
        "swift".to_string(),
        "napi".to_string(),
    ];
    assert_eq!(
        build_generate_args(CONFIG, &langs, false, false).unwrap(),
        vec![
            "bridge", "generate", "--config", CONFIG, "--lang", "kotlin", "--lang", "swift",
            "--lang", "napi"
        ]
    );
    assert_eq!(
        build_generate_args(CONFIG, &["swift".into(), "swift".into()], true, true).unwrap(),
        vec![
            "bridge",
            "generate",
            "--config",
            CONFIG,
            "--lang",
            "swift",
            "--cache",
            "--dry-run"
        ]
    );
    assert!(build_generate_args(CONFIG, &[], false, false).is_err());
    assert!(build_generate_args(CONFIG, &["web".into()], false, false).is_err());
    assert!(
        build_generate_args("https://example.com/polypack.toml", &langs, false, false).is_err()
    );
    assert!(build_generate_args("", &langs, false, false).is_err());
}

#[test]
fn aar_args_match_cli_flags_and_validate_abi_sdk_profile_out() {
    let input = AarInput {
        config: CONFIG.into(),
        abis: vec!["arm64-v8a".into(), "x86_64".into()],
        min_sdk: "24".into(),
        out: String::new(),
        kotlin: true,
        profile: "ci".into(),
        no_cache: true,
    };
    assert_eq!(
        build_aar_args(&input).unwrap(),
        vec![
            "bridge",
            "aar",
            "--config",
            CONFIG,
            "--abi",
            "arm64-v8a",
            "--abi",
            "x86_64",
            "--min-sdk",
            "24",
            "--kotlin",
            "--profile",
            "ci",
            "--no-cache"
        ]
    );
    // 空 ABI / 空 minSdk / 空 profile 走 CLI 缺省；triple 归一为 ABI 目录名；重复去重
    let defaults = AarInput {
        config: CONFIG.into(),
        abis: Vec::new(),
        min_sdk: String::new(),
        out: " out/app.aar ".into(),
        kotlin: false,
        profile: String::new(),
        no_cache: false,
    };
    assert_eq!(
        build_aar_args(&defaults).unwrap(),
        vec![
            "bridge",
            "aar",
            "--config",
            CONFIG,
            "--abi",
            "arm64-v8a",
            "--abi",
            "x86_64",
            "--min-sdk",
            "24",
            "--out",
            "out/app.aar",
            "--profile",
            "local"
        ]
    );
    let triple = AarInput {
        abis: vec!["armv7-linux-androideabi".into(), "arm64-v8a".into()],
        ..defaults.clone()
    };
    let args = build_aar_args(&triple).unwrap();
    assert!(args.windows(2).any(|pair| pair == ["--abi", "armeabi-v7a"]));
    assert!(args.windows(2).any(|pair| pair == ["--abi", "arm64-v8a"]));

    let mut bad = input.clone();
    bad.abis = vec!["mips".into()];
    assert!(build_aar_args(&bad).is_err());
    let mut bad = input.clone();
    bad.min_sdk = "abc".into();
    assert!(build_aar_args(&bad).is_err());
    let mut bad = input.clone();
    bad.min_sdk = "0".into();
    assert!(build_aar_args(&bad).is_err());
    let mut bad = input.clone();
    bad.profile = "release".into();
    assert!(build_aar_args(&bad).is_err());
    let mut bad = input.clone();
    bad.out = "file:///tmp/x.aar".into();
    assert!(build_aar_args(&bad).is_err());
}

#[test]
fn ohos_and_wasm_args_match_cli_flags() {
    assert_eq!(
        build_ohos_args(CONFIG, &[]).unwrap(),
        vec!["bridge", "ohos", "--config", CONFIG, "--abi", "arm64-v8a"]
    );
    assert_eq!(
        build_ohos_args(
            CONFIG,
            &[
                "aarch64-unknown-linux-ohos".into(),
                "x86_64".into(),
                "arm64-v8a".into()
            ]
        )
        .unwrap(),
        vec![
            "bridge",
            "ohos",
            "--config",
            CONFIG,
            "--abi",
            "arm64-v8a",
            "--abi",
            "x86_64"
        ]
    );
    assert!(build_ohos_args(CONFIG, &["x86".into()]).is_err());
    assert!(build_ohos_args("polypack.toml:bad", &[]).is_err());

    let wasm = WasmInput {
        config: CONFIG.into(),
        out: "bridge/wasm-bindgen/".into(),
        profile: "ci".into(),
        no_cache: true,
    };
    assert_eq!(
        build_wasm_args(&wasm).unwrap(),
        vec![
            "bridge",
            "wasm",
            "--config",
            CONFIG,
            "--out",
            "bridge/wasm-bindgen/",
            "--profile",
            "ci",
            "--no-cache"
        ]
    );
    assert_eq!(
        build_wasm_args(&WasmInput {
            config: CONFIG.into(),
            ..Default::default()
        })
        .unwrap(),
        vec!["bridge", "wasm", "--config", CONFIG, "--profile", "local"]
    );
    assert!(
        build_wasm_args(&WasmInput {
            config: CONFIG.into(),
            out: "https://example.com/out".into(),
            ..Default::default()
        })
        .is_err()
    );
}

#[test]
fn parse_bridge_events_covers_all_events_and_failures() {
    let events = vec![
        json!({
            "event": "bridge-plan",
            "schema": "bridge/v1",
            "udl": ["/p/src/core.udl"],
            "interface": "abc123",
            "langs": ["kotlin", "swift"]
        }),
        json!({"event": "warning", "stage": "bridge", "message": "交叉编译 arm64-v8a…"}),
        json!({
            "event": "bridge-generated",
            "schema": "bridge/v1",
            "outputs": [{"lang": "kotlin", "dir": "/p/bridge/kotlin", "files": ["a.kt", "sub/b.kt"]}]
        }),
        json!({
            "event": "bridge-aar",
            "schema": "bridge/v1",
            "cached": false,
            "key": "k1",
            "aar": "/p/bridge/android/libcore.aar",
            "bytes": 2048,
            "classes_jar": "/p/bridge/android/libcore.classes.jar",
            "abi": ["arm64-v8a"]
        }),
        json!({
            "event": "bridge-ohos",
            "schema": "bridge/v1",
            "sdk": "ohos-sdk@/sdk",
            "glue": "/p/bridge/napi/core.c",
            "modules": ["/p/bridge/harmonyos/arm64-v8a/libcore.so"],
            "abi": ["arm64-v8a"]
        }),
        json!({
            "event": "bridge-wasm",
            "schema": "bridge/v1",
            "sandbox": "wasm-sandbox/v1",
            "cached": false,
            "key": "wasm-key",
            "dir": "/p/bridge/wasm-bindgen",
            "files": ["core.js", "core_bg.wasm"],
            "functions": 3,
            "size": {
                "wasm_bytes": 900,
                "wasm_opt": {
                    "applied": true,
                    "tool": "wasm-opt@133",
                    "args": "-Oz",
                    "before": 1200,
                    "after": 900
                }
            }
        }),
        json!({"event": "future-event", "x": 1}),
    ];
    let parsed = parse_bridge_events(&events);
    let plan = parsed.plan.as_ref().unwrap();
    assert_eq!(plan.interface, "abc123");
    assert_eq!(plan.udl, vec!["/p/src/core.udl"]);
    assert_eq!(plan.langs, vec!["kotlin", "swift"]);
    assert_eq!(parsed.warnings, vec!["交叉编译 arm64-v8a…"]);
    let generated = parsed.generated.as_ref().unwrap();
    assert_eq!(generated.outputs[0].lang, "kotlin");
    assert_eq!(generated.outputs[0].files.len(), 2);
    let aar = parsed.aar.as_ref().unwrap();
    assert!(!aar.cached);
    assert_eq!(aar.bytes, Some(2048));
    assert_eq!(aar.key.as_deref(), Some("k1"));
    assert_eq!(
        aar.classes_jar.as_deref(),
        Some("/p/bridge/android/libcore.classes.jar")
    );
    let ohos = parsed.ohos.as_ref().unwrap();
    assert_eq!(ohos.sdk, "ohos-sdk@/sdk");
    assert_eq!(ohos.modules.len(), 1);
    let wasm = parsed.wasm.as_ref().unwrap();
    assert_eq!(wasm.functions, Some(3));
    assert_eq!(wasm.dir, "/p/bridge/wasm-bindgen");
    let size = wasm.size.as_ref().unwrap();
    assert_eq!(size.wasm_bytes, 900);
    assert!(size.wasm_opt.applied);
    assert_eq!(size.wasm_opt.before, 1200);
    assert_eq!(parsed.other_events, 1);
    assert!(parsed.failure.is_none());

    let paths = parsed.artifact_paths();
    assert!(paths.contains(&"/p/bridge/kotlin/a.kt".to_string()));
    assert!(paths.contains(&"/p/bridge/kotlin/sub/b.kt".to_string()));
    assert!(paths.contains(&"/p/bridge/android/libcore.aar".to_string()));
    assert!(paths.contains(&"/p/bridge/android/libcore.classes.jar".to_string()));
    assert!(paths.contains(&"/p/bridge/harmonyos/arm64-v8a/libcore.so".to_string()));
    assert!(paths.contains(&"/p/bridge/wasm-bindgen/core_bg.wasm".to_string()));

    let failed = parse_bridge_events(&[json!({
        "event": "failed",
        "command": "bridge",
        "code": "E_BRIDGE_0003",
        "message": "未找到 Android NDK",
        "hint": "安装 NDK 或设置 ANDROID_NDK_HOME"
    })]);
    assert_eq!(
        failed.failure,
        Some(BridgeFailure {
            code: Some("E_BRIDGE_0003".into()),
            message: "未找到 Android NDK".into(),
            hint: Some("安装 NDK 或设置 ANDROID_NDK_HOME".into()),
        })
    );
    // 阶段 failed 也能兜底；未知事件不误判
    let stage = parse_bridge_events(&[json!({
        "event": "failed",
        "stage": "bridge",
        "code": "E_BRIDGE_0001",
        "message": "生成失败"
    })]);
    assert_eq!(
        stage.failure.unwrap().code.as_deref(),
        Some("E_BRIDGE_0001")
    );
    assert_eq!(stage.other_events, 0);
}

#[test]
fn bridge_wasm_cache_hit_and_plan_shapes_are_accepted() {
    let cached = parse_bridge_events(&[json!({
        "event": "bridge-wasm",
        "schema": "bridge/v1",
        "sandbox": "wasm-sandbox/v1",
        "cached": true,
        "key": "k",
        "dir": "/p/out",
        "files": ["a.js"]
    })]);
    let wasm = cached.wasm.unwrap();
    assert!(wasm.cached);
    assert_eq!(wasm.key.as_deref(), Some("k"));
    assert!(wasm.functions.is_none());
    assert!(wasm.size.is_none());

    let hit = parse_bridge_events(&[json!({
        "event": "bridge-aar",
        "schema": "bridge/v1",
        "cached": true,
        "key": "k",
        "aar": "/p/app.aar",
        "abi": ["arm64-v8a"]
    })]);
    let aar = hit.aar.unwrap();
    assert!(aar.cached);
    assert!(aar.bytes.is_none());
    assert!(aar.classes_jar.is_none());

    let plan = BridgePlan::default();
    assert!(plan.udl.is_empty());
}

#[test]
fn finish_bridge_events_handles_success_cancel_failure_and_stderr_fallback() {
    let ok_events = vec![json!({
        "event": "bridge-generated",
        "schema": "bridge/v1",
        "outputs": []
    })];
    let ok = finish_bridge_events(outcome(true, Some(0), "", false), &ok_events);
    assert!(ok.ok());
    assert_eq!(ok.events.artifact_paths(), Vec::<String>::new());

    let warned = finish_bridge_events(
        outcome(true, Some(0), "", false),
        &[json!({"event": "warning", "stage": "bridge", "message": "kotlinc 缺失"})],
    );
    assert!(warned.ok());
    assert_eq!(warned.events.warnings, vec!["kotlinc 缺失"]);

    let failed_event = finish_bridge_events(
        outcome(true, Some(0), "", false),
        &[
            json!({"event": "failed", "command": "bridge", "code": "E_BRIDGE_0001", "message": "缺 wasm-bindgen"}),
        ],
    );
    assert!(!failed_event.ok());
    assert_eq!(
        failed_event.failure.unwrap().code.as_deref(),
        Some("E_BRIDGE_0001")
    );

    let fallback = finish_bridge_events(
        outcome(
            false,
            Some(1),
            "[polypack::E_BRIDGE_0003] 未找到 NDK\n",
            false,
        ),
        &[],
    );
    assert!(!fallback.ok());
    let failure = fallback.failure.unwrap();
    assert_eq!(failure.code.as_deref(), Some("polypack::E_BRIDGE_0003"));
    assert!(failure.message.contains("未找到 NDK"));

    let tail = finish_bridge_events(outcome(false, Some(7), "boom\n", false), &[]);
    assert_eq!(tail.failure.unwrap().message, "boom");
    let no_stderr = finish_bridge_events(outcome(false, Some(9), "  ", false), &[]);
    assert!(no_stderr.failure.unwrap().message.contains('9'));

    let cancelled = finish_bridge_events(outcome(false, None, "", true), &[]);
    assert!(cancelled.cancelled && !cancelled.ok() && cancelled.failure.is_none());
}

#[test]
fn doctor_probe_reports_ready_missing_and_unprobed_honestly() {
    assert_eq!(doctor_probe(None, "android-ndk"), ToolProbe::Unprobed);
    let report = DoctorReport {
        probes: vec![
            ProbeItem {
                id: "android-ndk".into(),
                found: Some(ProbeFound {
                    id: "android-ndk".into(),
                    path: "/opt/ndk".into(),
                    version: "27".into(),
                }),
                required_for: vec!["android".into()],
                note: None,
            },
            ProbeItem {
                id: "harmonyos-sdk".into(),
                found: None,
                required_for: vec!["harmonyos".into()],
                note: Some("未设置 HARMONYOS_TOOLS".into()),
            },
        ],
        ..Default::default()
    };
    assert_eq!(
        doctor_probe(Some(&report), "android-ndk"),
        ToolProbe::Ready {
            path: "/opt/ndk".into(),
            version: "27".into()
        }
    );
    assert_eq!(
        doctor_probe(Some(&report), "harmonyos-sdk"),
        ToolProbe::Missing {
            note: Some("未设置 HARMONYOS_TOOLS".into())
        }
    );
    assert_eq!(doctor_probe(Some(&report), "kotlinc"), ToolProbe::Unprobed);
}

#[test]
fn nav_items_include_bridge_and_farm_in_order_and_strings_exist() {
    use polypack_gui_gtk::i18n::Strings;
    use polypack_gui_gtk::ui::NAV_ITEMS;
    let ids: Vec<&str> = NAV_ITEMS.iter().map(|(id, _)| *id).collect();
    assert_eq!(
        ids,
        vec![
            "home", "project", "build", "verify", "bridge", "signing", "publish", "release",
            "deploy", "plugins", "targets", "farm", "toolbox", "history", "settings"
        ]
    );
    assert_eq!(NAV_ITEMS[4].1, "nav.bridge");
    assert_eq!(NAV_ITEMS[11].1, "nav.farm");
    assert_eq!(NAV_ITEMS[12].1, "nav.toolbox");
    let strings = Strings::load();
    assert!(strings.has("nav.bridge"));
    assert!(strings.has("nav.farm"));
    assert!(strings.has("nav.toolbox"));
    assert_eq!(polypack_gui_gtk::bridge::DEFAULT_MIN_SDK, 24);
    assert_eq!(polypack_gui_gtk::farm::DEFAULT_FARM_DIR, ".polypack-farm");
}
