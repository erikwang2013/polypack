//! 仓库发布服务测试：argv 构造、目标候选、release/update 事件解析与收尾。
//! 夹具均为虚构占位串，不含任何真实密钥或凭据值。

use std::path::PathBuf;

use serde_json::{Value, json};

use polypack_gui_gtk::release::{
    DEFAULT_REPO_DIR, E_PLAN_0002, ReleaseArgsInput, ReleaseKind, UpdateCheckInput,
    UpdateManifestInput, build_release_args, build_update_check_args, build_update_manifest_args,
    finish_release, finish_update, is_repo_format, parse_release_events, parse_update_events,
    repo_kind_display, repo_target_choices,
};
use polypack_gui_gtk::targets::{TargetInfo, TargetsCatalog};

fn catalog(items: Vec<TargetInfo>) -> TargetsCatalog {
    TargetsCatalog {
        count: items.len(),
        headless: false,
        tier: None,
        targets: items,
    }
}

fn target(id: &str, format: &str, hosts: &[&str]) -> TargetInfo {
    serde_json::from_value(json!({
        "id": id,
        "format": format,
        "hosts": hosts,
        "tier": 2,
    }))
    .expect("目标夹具可解析")
}

#[test]
fn release_args_cover_all_supported_flags() {
    let input = ReleaseArgsInput {
        config: PathBuf::from("polypack.toml"),
        targets: vec!["debian".into(), "rpm-x86".into()],
        repo: DEFAULT_REPO_DIR.into(),
        global_credential: "keyring:repo-gpg".into(),
        target_credentials: vec![("debian".into(), "env:REPO_TOKEN".into())],
        dry_run: true,
        changed: true,
    };
    let args = build_release_args(&input);
    assert_eq!(
        args,
        vec![
            "release",
            "--config",
            "polypack.toml",
            "--target",
            "debian",
            "--target",
            "rpm-x86",
            "--repo",
            ".polypack/repo",
            "--credential",
            "keyring:repo-gpg",
            "--credential",
            "debian=env:REPO_TOKEN",
            "--dry-run",
            "--changed",
        ]
    );
    assert!(!args.iter().any(|arg| arg == "--since"));
    assert_eq!(E_PLAN_0002, "polypack::E_PLAN_0002");
}

#[test]
fn release_args_skip_empty_optionals_and_never_emit_since() {
    let input = ReleaseArgsInput {
        config: PathBuf::from("p.toml"),
        targets: vec![" ".into(), "deb".into()],
        repo: "  ".into(),
        global_credential: " ".into(),
        target_credentials: vec![
            ("deb".into(), " ".into()),
            ("".into(), "env:X".into()),
            ("deb".into(), "vault".into()),
        ],
        dry_run: false,
        changed: false,
    };
    let args = build_release_args(&input);
    assert_eq!(
        args,
        vec![
            "release",
            "--config",
            "p.toml",
            "--target",
            "deb",
            "--credential",
            "deb=vault",
        ]
    );
}

#[test]
fn repo_format_and_target_choices_filter_catalog() {
    assert!(is_repo_format("deb"));
    assert!(is_repo_format(" RPM "));
    assert!(is_repo_format("pkgsrc"));
    assert!(!is_repo_format("appimage"));
    assert!(!is_repo_format(""));

    let catalog = catalog(vec![
        target("debian", "deb", &["linux"]),
        target("linux", "appimage", &["linux"]),
        target("rpm", "rpm", &[]),
        target("macos", "pkg", &["macos"]),
    ]);
    let choices = repo_target_choices(
        Some(&catalog),
        &[
            "linux".into(),
            "debian".into(),
            "custom-declared".into(),
            "debian".into(),
        ],
    );
    let ids: Vec<&str> = choices.iter().map(|choice| choice.id.as_str()).collect();
    assert_eq!(ids, vec!["debian", "custom-declared", "rpm", "macos"]);
    assert!(choices[0].declared);
    assert_eq!(choices[0].hint(), "deb · linux");
    assert!(choices[1].declared);
    assert_eq!(choices[1].hint(), "");
    assert_eq!(choices[2].hint(), "rpm");
    assert_eq!(choices[3].hint(), "pkg · macos");
    assert!(!choices.iter().any(|choice| choice.id == "linux"));
    assert!(!choices[3].declared);
}

#[test]
fn repo_target_choices_without_catalog_keeps_declared_ids() {
    let choices = repo_target_choices(None, &["debian".into(), " ".into()]);
    assert_eq!(choices.len(), 1);
    assert_eq!(choices[0].id, "debian");
    assert_eq!(choices[0].format, "");
    assert!(choices[0].declared);
}

#[test]
fn parses_release_dry_run_published_skipped_warning_and_failures() {
    let events = vec![
        json!({
            "event": "release-dry-run",
            "target": "debian",
            "version": "1.2.3",
            "repo": "/tmp/repo",
            "repo_kind": "deb",
            "manifest_digest": "digest-a",
            "receipt": "/tmp/repo/receipt.json",
            "artifact_count": 2,
            "artifacts": [
                {"name": "a.deb", "bytes": 123, "digest": "sha256:a"},
                {"name": "b.deb", "bytes": 456, "digest": "sha256:b"}
            ],
            "cache_hit": false,
            "credential_given": true,
            "note": "dry run note"
        }),
        json!({
            "event": "published",
            "kind": "release",
            "target": "rpm",
            "version": "1.2.3",
            "repo": "/tmp/repo",
            "repo_kind": "tgz",
            "artifact_count": 1,
            "runs": 3,
            "cache_hit": true
        }),
        json!({"event": "published", "kind": "store", "target": "ignored"}),
        json!({
            "event": "release-skipped",
            "target": "macos",
            "version": "1.2.3",
            "runs": 1,
            "artifact_count": 1,
            "cache_key": "key-1",
            "key_source": "manifest",
            "reason": "unchanged"
        }),
        json!({"event": "warning", "message": "  heads up  "}),
        json!({"event": "warning", "message": "   "}),
        json!({"event": "failed", "command": "release", "code": "polypack::E_RELEASE_0001", "message": "global bad", "hint": "fix it"}),
        json!({"event": "failed", "stage": "debian", "code": "polypack::E_RELEASE_0003", "message": "stage bad"}),
        json!({"event": "unknown-kind", "x": 1}),
    ];
    let parsed = parse_release_events(&events);
    assert_eq!(parsed.reports.len(), 3);
    assert_eq!(parsed.other_events, 2);
    assert_eq!(parsed.event_warnings, vec!["heads up".to_string()]);
    let dry = &parsed.reports[0];
    assert_eq!(dry.kind, ReleaseKind::DryRun);
    assert_eq!(dry.target, "debian");
    assert_eq!(dry.receipt, "/tmp/repo/receipt.json");
    assert!(dry.credential_given);
    assert_eq!(dry.artifacts.len(), 2);
    assert_eq!(dry.artifacts[1].name, "b.deb");
    assert_eq!(dry.artifacts[1].bytes, 456);
    let published = &parsed.reports[1];
    assert_eq!(published.kind, ReleaseKind::Published);
    assert_eq!(published.runs, 3);
    assert!(published.cache_hit);
    assert_eq!(repo_kind_display(&published.repo_kind), "pkgsrc (tgz)");
    let skipped = &parsed.reports[2];
    assert_eq!(skipped.kind, ReleaseKind::Skipped);
    assert_eq!(skipped.cache_key, "key-1");
    assert_eq!(skipped.key_source, "manifest");
    assert_eq!(skipped.reason, "unchanged");
    let global = parsed.global_failure.expect("全局失败");
    assert_eq!(global.code.as_deref(), Some("polypack::E_RELEASE_0001"));
    assert_eq!(global.message, "global bad");
    assert_eq!(global.hint.as_deref(), Some("fix it"));
    let stage = parsed.stage_failure.expect("阶段失败");
    assert_eq!(stage.stage.as_deref(), Some("debian"));
    assert_eq!(stage.message, "stage bad");
}

#[test]
fn finish_release_folds_success_failure_stderr_and_cancel() {
    let ok = finish_release(
        &[json!({"event": "release-dry-run", "target": "debian", "version": "1.0.0"})],
        true,
        false,
        Some(0),
        "",
    );
    assert!(ok.success);
    assert!(ok.failure.is_none());

    let failed_event = finish_release(
        &[
            json!({"event": "failed", "command": "release", "code": "polypack::E_RELEASE_0001", "message": "global bad"}),
            json!({"event": "failed", "stage": "debian", "message": "stage bad", "hint": "retry later"}),
        ],
        true,
        false,
        Some(0),
        "",
    );
    assert!(!failed_event.success);
    let merged = failed_event.failure.expect("合并失败");
    assert_eq!(merged.code.as_deref(), Some("polypack::E_RELEASE_0001"));
    assert_eq!(merged.stage.as_deref(), Some("debian"));
    assert_eq!(merged.message, "global bad");
    assert_eq!(merged.hint.as_deref(), Some("retry later"));

    let stderr_diag = finish_release(
        &[],
        false,
        false,
        Some(2),
        "[polypack::E_UPDATE_0005] bad manifest\nmore detail\n",
    );
    assert!(!stderr_diag.success);
    let failure = stderr_diag.failure.expect("stderr 诊断");
    assert_eq!(failure.code.as_deref(), Some("polypack::E_UPDATE_0005"));
    assert_eq!(failure.message, "bad manifest");

    let plain = finish_release(&[], false, false, Some(1), "plain failure\n");
    let failure = plain.failure.expect("原文失败");
    assert_eq!(failure.code, None);
    assert_eq!(failure.message, "plain failure");

    let empty = finish_release(&[], false, false, None, "");
    assert_eq!(
        empty.failure.expect("退出码兜底").message,
        "polypack 退出码 None"
    );

    let cancelled = finish_release(&[], false, true, None, "interrupted");
    assert!(!cancelled.success);
    assert!(cancelled.cancelled);
    assert!(cancelled.failure.is_none());
}

#[test]
fn update_manifest_args_include_required_and_optional_fields() {
    let input = UpdateManifestInput {
        channel: "stable".into(),
        version: "1.2.3".into(),
        notes: "notes".into(),
        base_url: "https://updates.example.test/".into(),
        platform: "linux".into(),
        arch: "x86_64".into(),
        package_dir: PathBuf::from("/tmp/pkg"),
        artifact: "app.tar.gz".into(),
        artifact_signature: "/tmp/pkg/app.tar.gz.sig".into(),
        output: "/tmp/pkg/out".into(),
        credential: "env:SIGN_KEY".into(),
        pub_date: "2026-01-01T00:00:00Z".into(),
    };
    assert_eq!(
        build_update_manifest_args(&input),
        vec![
            "update",
            "manifest",
            "--channel",
            "stable",
            "--version",
            "1.2.3",
            "--notes",
            "notes",
            "--base-url",
            "https://updates.example.test/",
            "--platform",
            "linux",
            "--arch",
            "x86_64",
            "--package-dir",
            "/tmp/pkg",
            "--artifact",
            "app.tar.gz",
            "--artifact-signature",
            "/tmp/pkg/app.tar.gz.sig",
            "--output",
            "/tmp/pkg/out",
            "--credential",
            "env:SIGN_KEY",
            "--pub-date",
            "2026-01-01T00:00:00Z",
        ]
    );
    let minimal = UpdateManifestInput {
        channel: "beta".into(),
        version: "2.0.0".into(),
        base_url: "https://updates.example.test/".into(),
        platform: "linux".into(),
        arch: "x86_64".into(),
        package_dir: PathBuf::from("/tmp/pkg"),
        ..UpdateManifestInput::default()
    };
    let args = build_update_manifest_args(&minimal);
    assert_eq!(args.len(), 14);
    assert!(
        !args
            .iter()
            .any(|arg| arg == "--notes" || arg == "--credential")
    );
}

#[test]
fn update_check_args_and_events_parse_honestly() {
    let check = UpdateCheckInput {
        manifest: PathBuf::from("/tmp/latest.json"),
        signature: "/tmp/latest.json.sig".into(),
        trust_root: "keyring:trust".into(),
    };
    assert_eq!(
        build_update_check_args(&check),
        vec![
            "update",
            "check",
            "--manifest",
            "/tmp/latest.json",
            "--signature",
            "/tmp/latest.json.sig",
            "--trust-root",
            "keyring:trust",
        ]
    );
    let bare = UpdateCheckInput {
        manifest: PathBuf::from("/tmp/latest.json"),
        ..UpdateCheckInput::default()
    };
    assert_eq!(
        build_update_check_args(&bare),
        vec!["update", "check", "--manifest", "/tmp/latest.json"]
    );

    let manifest_event: Value = json!({
        "event": "update_manifest",
        "channel": "stable",
        "version": "1.2.3",
        "platform": "linux",
        "manifest": "/tmp/updates/stable/latest.json",
        "signature": "/tmp/updates/stable/latest.json.sig",
        "versioned": "/tmp/updates/stable/1.2.3.json",
        "versioned_signature": "/tmp/updates/stable/1.2.3.json.sig"
    });
    let parsed = parse_update_events(&[
        manifest_event,
        json!({"event": "update_check", "manifest": "/tmp/latest.json", "version": "1.2.3", "signature_verified": false}),
        json!({"event": "warning", "message": "ok"}),
        json!({"event": "other"}),
    ]);
    let manifest = parsed.manifest.expect("manifest 事件");
    assert_eq!(manifest.channel, "stable");
    assert_eq!(manifest.version, "1.2.3");
    assert_eq!(
        manifest.versioned_signature,
        "/tmp/updates/stable/1.2.3.json.sig"
    );
    let check = parsed.check.expect("check 事件");
    assert!(!check.signature_verified);
    assert_eq!(check.manifest, "/tmp/latest.json");
    assert_eq!(parsed.event_warnings, vec!["ok".to_string()]);
    assert_eq!(parsed.other_events, 1);

    let verified = parse_update_events(&[json!({
        "event": "update_check",
        "manifest": "/tmp/latest.json",
        "version": "1.2.3",
        "signature_verified": true
    })]);
    assert!(verified.check.expect("check").signature_verified);

    let failed = finish_update(
        &[
            json!({"event": "failed", "command": "update", "code": "polypack::E_UPDATE_0002", "message": "signing unavailable"}),
        ],
        false,
        false,
        Some(1),
        "",
    );
    assert!(!failed.success);
    assert_eq!(
        failed.failure.expect("失败").code.as_deref(),
        Some("polypack::E_UPDATE_0002")
    );
    let ok = finish_update(&[], true, false, Some(0), "");
    assert!(ok.success);
}
