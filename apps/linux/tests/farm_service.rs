use std::collections::BTreeMap;

use polypack_gui_gtk::farm::{
    CredentialMapping, FarmFailure, S3_ENV_NAMES, SubmitInput, WorkerInput, build_submit_args,
    build_worker_args, credential_arg, credential_env_names, credential_process_env,
    env_values_from, finish_submit_events, finish_worker_events, normalize_cache,
    parse_credential_mapping, parse_registration_message, parse_submit_events, parse_worker_events,
    s3_process_env, validate_credential_env_var, validate_credential_profile,
};
use polypack_gui_gtk::sidecar::StreamOutcome;
use serde_json::json;

fn outcome(success: bool, code: Option<i32>, stderr: &str, cancelled: bool) -> StreamOutcome {
    StreamOutcome {
        success,
        code,
        stderr: stderr.into(),
        cancelled,
    }
}

#[test]
fn worker_args_defaults_and_explicit_flags() {
    assert_eq!(
        build_worker_args(&WorkerInput::default()).unwrap(),
        vec![
            "farm",
            "worker",
            "--dir",
            ".polypack-farm",
            "--jobs",
            "0",
            "--idle",
            "60",
            "--cache",
            "local"
        ]
    );
    let input = WorkerInput {
        dir: " /srv/farm ".into(),
        id: " w1 ".into(),
        targets: vec!["android".into(), "linux".into(), "android".into()],
        jobs: "3".into(),
        idle_secs: "30".into(),
        cache: "s3://bucket/prefix".into(),
        work_dir: " /tmp/work ".into(),
        credentials: vec![
            "dev=env:DEV_KEY".into(),
            "dev=env:DEV_KEY".into(),
            "ci=env:CI_KEY".into(),
        ],
    };
    assert_eq!(
        build_worker_args(&input).unwrap(),
        vec![
            "farm",
            "worker",
            "--dir",
            "/srv/farm",
            "--id",
            "w1",
            "--target",
            "android",
            "--target",
            "linux",
            "--jobs",
            "3",
            "--idle",
            "30",
            "--cache",
            "s3://bucket/prefix",
            "--work-dir",
            "/tmp/work",
            "--credential",
            "dev=env:DEV_KEY",
            "--credential",
            "ci=env:CI_KEY"
        ]
    );
    let mut bad = input.clone();
    bad.id = "bad id".into();
    assert!(build_worker_args(&bad).is_err());
    let mut bad = input.clone();
    bad.id = "..".into();
    assert!(build_worker_args(&bad).is_err());
    let mut bad = input.clone();
    bad.targets = vec!["-x".into()];
    assert!(build_worker_args(&bad).is_err());
    let mut bad = input.clone();
    bad.jobs = "abc".into();
    assert!(build_worker_args(&bad).is_err());
    let mut bad = input.clone();
    bad.idle_secs = "-1".into();
    assert!(build_worker_args(&bad).is_err());
    let mut bad = input.clone();
    bad.work_dir = "https://example.com/work".into();
    assert!(build_worker_args(&bad).is_err());
    let mut bad = input.clone();
    bad.cache = "http://example.com/cache".into();
    assert!(build_worker_args(&bad).is_err());
    let mut bad = input.clone();
    bad.cache = "s3://".into();
    assert!(build_worker_args(&bad).is_err());
    let mut bad = input;
    bad.cache = "s3://bucket?x=1".into();
    assert!(build_worker_args(&bad).is_err());
    for ok in ["local", "", " /shared/cache ", "s3://bucket/prefix/sub"] {
        assert!(normalize_cache(ok).is_ok(), "cache={ok}");
    }
}

#[test]
fn submit_args_defaults_and_explicit_flags() {
    assert_eq!(
        build_submit_args(&SubmitInput::default()).unwrap(),
        vec![
            "farm",
            "submit",
            "--config",
            "polypack.toml",
            "--dir",
            ".polypack-farm",
            "--profile",
            "local",
            "--wait",
            "120",
            "--retries",
            "1",
            "--cache",
            "local"
        ]
    );
    let input = SubmitInput {
        config: " /build/polypack.toml ".into(),
        dir: " /srv/farm ".into(),
        targets: vec!["android".into(), "linux".into()],
        profile: "ci".into(),
        wait_secs: "60".into(),
        retries: "2".into(),
        project_dir: " /build/project ".into(),
        cache: " /shared/cache ".into(),
    };
    assert_eq!(
        build_submit_args(&input).unwrap(),
        vec![
            "farm",
            "submit",
            "--config",
            "/build/polypack.toml",
            "--dir",
            "/srv/farm",
            "--target",
            "android",
            "--target",
            "linux",
            "--profile",
            "ci",
            "--wait",
            "60",
            "--retries",
            "2",
            "--project-dir",
            "/build/project",
            "--cache",
            "/shared/cache"
        ]
    );
    let mut bad = input.clone();
    bad.profile = "prod".into();
    assert!(build_submit_args(&bad).is_err());
    let mut bad = input.clone();
    bad.wait_secs = "abc".into();
    assert!(build_submit_args(&bad).is_err());
    let mut bad = input.clone();
    bad.retries = "-1".into();
    assert!(build_submit_args(&bad).is_err());
    let mut bad = input.clone();
    bad.project_dir = "file:///tmp/p".into();
    assert!(build_submit_args(&bad).is_err());
    let mut bad = input;
    bad.config = "https://example.com/polypack.toml".into();
    assert!(build_submit_args(&bad).is_err());
}

#[test]
fn credential_mapping_validation_only_accepts_names_and_never_echoes_values() {
    let mapping = parse_credential_mapping(" dev=env:DEV_KEY ").unwrap();
    assert_eq!(
        mapping,
        CredentialMapping {
            profile: "dev".into(),
            env_var: "DEV_KEY".into()
        }
    );
    assert_eq!(mapping.arg(), "dev=env:DEV_KEY");
    assert_eq!(credential_arg("ci", "CI_KEY").unwrap(), "ci=env:CI_KEY");
    assert!(credential_arg("ci", "LD_PRELOAD").is_err());

    let malformed = [
        "",
        "dev",
        "dev=plain",
        "dev=env:DEV_KEY=extra",
        "dev=env:",
        "dev env=DEV_KEY",
        "dev=env:1BAD",
        "dev=env:DEV-KEY",
    ];
    for raw in malformed {
        assert!(parse_credential_mapping(raw).is_err(), "应拒绝：{raw:?}");
    }
    // 疑似机密或误填明文：错误信息绝不能回显原始输入
    for raw in [
        "sk_live_example_not_a_key=env:FOO",
        "dev=env:AKIA_test",
        "dev=sk_live_example_not_a_key",
        "sk_test_abcdef=plaintextvalue123",
    ] {
        let err = parse_credential_mapping(raw).unwrap_err();
        for secret in ["sk_live", "AKIA", "plaintextvalue123", "sk_test_abcdef"] {
            assert!(!err.contains(secret), "错误回显了原文片段 {secret}：{err}");
        }
    }
    assert!(validate_credential_profile("sk_live_example_not_a_key").is_err());
    assert!(validate_credential_env_var("AKIA_test").is_err());
    for reserved in [
        "PATH",
        "HOME",
        "LD_PRELOAD",
        "DYLD_INSERT_LIBRARIES",
        "CARGO_HOME",
        "PYTHONPATH",
    ] {
        assert!(
            validate_credential_env_var(reserved).is_err(),
            "保留变量应拒绝：{reserved}"
        );
    }
    for ok in ["DEV_KEY", "_TOKEN", "ci_key_2"] {
        assert!(validate_credential_env_var(ok).is_ok(), "应接受：{ok}");
    }
    assert!(validate_credential_profile("prod.eu-1_a").is_ok());
    assert!(validate_credential_profile("bad name").is_err());
    assert!(validate_credential_profile("a=b").is_err());
}

#[test]
fn s3_and_credential_env_forwarding_returns_names_and_process_values() {
    assert!(S3_ENV_NAMES.contains(&"POLYPACK_S3_ENDPOINT"));
    assert!(S3_ENV_NAMES.contains(&"AWS_SECRET_ACCESS_KEY"));
    assert_eq!(S3_ENV_NAMES.len(), 12);

    let names: Vec<String> = ["A", "B", "C", "D"].iter().map(|s| s.to_string()).collect();
    let env = env_values_from(&names, |name| match name {
        "A" => Some("1".into()),
        "B" => Some(String::new()),
        "D" => Some("4".into()),
        _ => None,
    });
    assert_eq!(
        env,
        BTreeMap::from([
            ("A".to_string(), "1".to_string()),
            ("D".to_string(), "4".to_string())
        ])
    );

    let mappings = vec![
        CredentialMapping {
            profile: "a".into(),
            env_var: "POLYPACK_TEST_CRED_ALPHA".into(),
        },
        CredentialMapping {
            profile: "b".into(),
            env_var: "POLYPACK_TEST_CRED_ALPHA".into(),
        },
    ];
    assert_eq!(
        credential_env_names(&mappings),
        vec!["POLYPACK_TEST_CRED_ALPHA"]
    );
    // SAFETY: 集成测试使用唯一变量名并立即清理。
    unsafe { std::env::set_var("POLYPACK_TEST_CRED_ALPHA", "v1") };
    let forwarded = credential_process_env(&mappings);
    unsafe { std::env::remove_var("POLYPACK_TEST_CRED_ALPHA") };
    assert_eq!(
        forwarded,
        BTreeMap::from([("POLYPACK_TEST_CRED_ALPHA".to_string(), "v1".to_string())])
    );
    let s3 = s3_process_env();
    assert!(s3.keys().all(|name| S3_ENV_NAMES.contains(&name.as_str())));
}

#[test]
fn submit_events_parse_worker_lifecycle_result_and_failures() {
    let events = vec![
        json!({"event": "farm-worker", "action": "registered", "worker_id": "w1", "host": "Linux", "triple": "x86_64-unknown-linux-gnu"}),
        json!({"event": "warning", "stage": "farm", "message": "派发任务"}),
        json!({"event": "farm-worker", "action": "job_done", "worker_id": "w1", "host": "Linux", "triple": "x86_64-unknown-linux-gnu", "job_id": "job-1"}),
        json!({"event": "farm-worker", "action": "exited", "worker_id": "w1", "host": "", "triple": ""}),
        json!({
            "event": "farm-result",
            "job_id": "job-1-42",
            "cache": "local",
            "workers": ["w1"],
            "jobs": [
                {"job_id": "job-1", "target": "linux", "worker_id": "w1", "ok": true},
                {"job_id": "job-2", "target": "android", "worker_id": "w2", "ok": false, "code": "E_BUILD_0001"}
            ],
            "artifacts": [{"name": "app.deb", "bytes": 4096, "digest": "sha256:abcd"}]
        }),
        json!({"event": "unknown-event"}),
    ];
    let parsed = parse_submit_events(&events);
    assert_eq!(parsed.workers.len(), 3);
    assert_eq!(parsed.workers[0].action, "registered");
    assert_eq!(parsed.workers[1].job_id.as_deref(), Some("job-1"));
    assert_eq!(parsed.workers[2].action, "exited");
    assert_eq!(parsed.warnings.len(), 1);
    let result = parsed.result.as_ref().unwrap();
    assert_eq!(result.job_id, "job-1-42");
    assert_eq!(result.workers, vec!["w1"]);
    assert_eq!(result.jobs.len(), 2);
    assert_eq!(result.jobs[1].code.as_deref(), Some("E_BUILD_0001"));
    assert_eq!(result.artifacts[0].digest, "sha256:abcd");
    assert_eq!(parsed.other_events, 1);
    assert!(parsed.failure.is_none());

    // 无 job_id 的 farm-worker 不算有效事件；全局 failed 优先于阶段 failed
    let failed = parse_submit_events(&[
        json!({"event": "farm-worker", "action": "registered", "worker_id": ""}),
        json!({"event": "failed", "stage": "farm/job-1", "code": "E_BUILD_0001", "message": "阶段失败"}),
        json!({"event": "failed", "command": "farm", "code": "E_FARM_0001", "message": "全局失败", "hint": "检查农场"}),
    ]);
    assert_eq!(failed.workers.len(), 0);
    assert_eq!(failed.failure.unwrap().code.as_deref(), Some("E_FARM_0001"));
}

#[test]
fn finish_submit_events_success_cancel_failure_and_stderr_fallback() {
    let ok_events = vec![json!({
        "event": "farm-result",
        "job_id": "job-1-42",
        "cache": "local",
        "workers": ["w1"],
        "jobs": [],
        "artifacts": []
    })];
    let ok = finish_submit_events(outcome(true, Some(0), "", false), &ok_events);
    assert!(ok.ok());
    assert_eq!(ok.events.result.unwrap().job_id, "job-1-42");

    let stage = finish_submit_events(
        outcome(false, Some(1), "", false),
        &[
            json!({"event": "failed", "stage": "farm/job-1", "code": "E_BUILD_0001", "message": "编译失败"}),
        ],
    );
    assert!(!stage.ok());
    assert_eq!(stage.failure.unwrap().code.as_deref(), Some("E_BUILD_0001"));

    let fallback = finish_submit_events(
        outcome(
            false,
            Some(1),
            "[polypack::E_FARM_0001] 无可用 worker\n",
            false,
        ),
        &[],
    );
    assert!(!fallback.ok());
    let failure = fallback.failure.unwrap();
    assert_eq!(failure.code.as_deref(), Some("polypack::E_FARM_0001"));
    assert!(failure.message.contains("无可用 worker"));

    let tail = finish_submit_events(outcome(false, Some(2), "boom\n", false), &[]);
    assert_eq!(tail.failure.unwrap().message, "boom");
    let no_stderr = finish_submit_events(outcome(false, Some(2), "", false), &[]);
    assert!(no_stderr.failure.unwrap().message.contains('2'));

    let cancelled = finish_submit_events(outcome(false, None, "", true), &[]);
    assert!(cancelled.cancelled && !cancelled.ok() && cancelled.failure.is_none());
}

#[test]
fn registration_message_parser_matches_cli_format() {
    let reg = parse_registration_message(
        "worker w1 已注册（x86_64-unknown-linux-gnu，宿主 Linux，可构建 2 个目标，本次最多接 5 个任务）",
    )
    .unwrap();
    assert_eq!(reg.worker_id, "w1");
    assert_eq!(reg.triple, "x86_64-unknown-linux-gnu");
    assert_eq!(reg.host, "Linux");
    assert_eq!(reg.declared_targets, 2);
    assert_eq!(reg.max_jobs, Some(5));

    let unlimited = parse_registration_message(
        "worker w2 已注册（aarch64-apple-darwin，宿主 MacOs，可构建 0 个目标，本次最多接 不限 个任务）",
    )
    .unwrap();
    assert_eq!(unlimited.max_jobs, None);
    assert_eq!(unlimited.declared_targets, 0);

    assert!(parse_registration_message("worker 已注册：w1（linux，宿主 Linux）").is_none());
    assert!(parse_registration_message("任务 job-1 完成：1 个产物（缓存命中 0/1）").is_none());
    assert!(
        parse_registration_message(
            "worker  已注册（x，宿主 Linux，可构建 1 个目标，本次最多接 1 个任务）"
        )
        .is_none()
    );
}

#[test]
fn worker_events_track_registration_jobs_warnings_and_fatal_failure() {
    let events = vec![
        json!({"event": "warning", "stage": "farm", "message": "worker w1 已注册（x86_64-unknown-linux-gnu，宿主 Linux，可构建 2 个目标，本次最多接 不限 个任务）"}),
        json!({"event": "warning", "stage": "farm", "message": "任务 job-1：内存注入 1 条凭据（dev）；一次性工作目录 /tmp/x（任务结束即删除）"}),
        json!({"event": "warning", "stage": "farm", "message": "任务 job-1 完成：2 个产物（缓存命中 0/2）"}),
        json!({"event": "failed", "stage": "farm/job-2", "code": "E_BUILD_0001", "message": "编译失败", "hint": "看日志"}),
        json!({"event": "failed", "stage": "farm/isolation", "code": "E_FARM_0003", "message": "隔离失败"}),
        json!({"event": "warning", "stage": "cache", "message": "缓存写入失败，忽略"}),
    ];
    let status = parse_worker_events(&events);
    assert!(status.registered);
    assert_eq!(status.worker_id.as_deref(), Some("w1"));
    assert_eq!(status.triple.as_deref(), Some("x86_64-unknown-linux-gnu"));
    assert_eq!(status.host.as_deref(), Some("Linux"));
    assert_eq!(status.declared_targets, Some(2));
    assert_eq!(status.max_jobs, None);
    assert_eq!(status.completed_jobs, 1);
    assert_eq!(status.failed_jobs, 1, "只有 farm/<job> 阶段计入任务失败");
    assert_eq!(status.job_failures.len(), 2);
    assert_eq!(status.warnings.len(), 4);
    assert_eq!(status.logs.len(), 6);
    assert!(status.fatal_failure.is_none());
    assert!(
        status
            .logs
            .iter()
            .any(|line| line.contains("[E_BUILD_0001]") && line.contains("提示：看日志"))
    );

    let finish_ok = finish_worker_events(
        outcome(true, Some(0), "", false),
        &[
            json!({"event": "failed", "stage": "farm/job-2", "code": "E_BUILD_0001", "message": "编译失败"}),
        ],
    );
    assert!(finish_ok.ok(), "单任务失败不阻断 worker 正常退出");
    assert_eq!(finish_ok.status.failed_jobs, 1);

    let fatal_events = vec![json!({
        "event": "failed",
        "command": "farm",
        "code": "E_FARM_0001",
        "message": "worker 注册被拒",
        "hint": "核对主端要求"
    })];
    let fatal = finish_worker_events(outcome(false, Some(1), "", false), &fatal_events);
    assert!(!fatal.ok());
    assert_eq!(fatal.failure.unwrap().code.as_deref(), Some("E_FARM_0001"));
    let fatal_status = parse_worker_events(&fatal_events);
    assert_eq!(fatal_status.failed_jobs, 0);
    assert!(fatal_status.fatal_failure.is_some());

    let fallback = finish_worker_events(
        outcome(
            false,
            Some(1),
            "[polypack::E_CACHE_0001] S3 配置无效\n",
            false,
        ),
        &[],
    );
    assert!(!fallback.ok());
    assert_eq!(
        fallback.failure.unwrap().code.as_deref(),
        Some("polypack::E_CACHE_0001")
    );

    let tail = finish_worker_events(outcome(false, Some(5), "boom\n", false), &[]);
    assert_eq!(tail.failure.unwrap().message, "boom");
    let cancelled = finish_worker_events(outcome(false, None, "", true), &[]);
    assert!(cancelled.cancelled && !cancelled.ok() && cancelled.failure.is_none());
    let stopped = finish_worker_events(outcome(true, Some(0), "", false), &[]);
    assert!(stopped.ok());
    assert!(!stopped.status.registered);

    let failure = FarmFailure {
        stage: Some("farm/job-2".into()),
        code: Some("E_BUILD_0001".into()),
        message: "编译失败".into(),
        hint: None,
    };
    assert_eq!(failure.message, "编译失败");
}
