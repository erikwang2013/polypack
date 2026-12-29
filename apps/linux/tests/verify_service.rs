//! 校验服务层测试：参数构造、事件折叠、终态收敛与 SBOM 目录定位。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use polypack_gui_gtk::build_state::TaskStatus;
use polypack_gui_gtk::verify::{
    VerifyOptions, VerifyScope, VerifyUiState, VerifyVerdict, build_args, member_id, sbom_dir,
    sbom_output_dir, sbom_root,
};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "polypack-gtk-verify-{tag}-{}-{}",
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
fn build_args_single_app_with_all_toggles() {
    let options = VerifyOptions {
        reproducible: true,
        allow_skipped: true,
        sbom: true,
    };
    let args = build_args(
        Path::new("/abs/polypack.toml"),
        &VerifyScope::Single,
        &["linux".to_string(), "web".to_string()],
        &options,
    );
    assert_eq!(
        args,
        vec![
            "verify",
            "--config",
            "/abs/polypack.toml",
            "--target",
            "linux",
            "--target",
            "web",
            "--reproducible",
            "--allow-skipped",
            "--sbom",
        ]
    );
}

#[test]
fn build_args_workspace_and_member() {
    let plain = VerifyOptions::default();
    let ws = build_args(
        Path::new("/p/polypack.toml"),
        &VerifyScope::Workspace,
        &["ignored".to_string()],
        &plain,
    );
    assert_eq!(
        ws,
        vec!["verify", "--config", "/p/polypack.toml", "--workspace"]
    );
    let member = build_args(
        Path::new("/p/polypack.toml"),
        &VerifyScope::Member("demo".to_string()),
        &[],
        &plain,
    );
    assert_eq!(
        member,
        vec!["verify", "--config", "/p/polypack.toml", "--app", "demo"]
    );
    assert!(!ws.iter().any(|arg| arg == "--json"), "由 sidecar 自动追加");
}

#[test]
fn member_id_uses_last_path_segment() {
    assert_eq!(member_id("apps/demo"), "demo");
    assert_eq!(member_id(" apps/demo/ "), "demo");
    assert_eq!(member_id("demo"), "demo");
    assert_eq!(member_id(""), "");
}

#[test]
fn event_folding_groups_checks_skips_warnings_and_repro() {
    let mut ui = VerifyUiState::new();
    assert!(
        ui.apply_line(r#"{"event":"verified","target":"linux","checker":"signature","ok":true}"#)
    );
    assert!(
        ui.apply_line(r#"{"event":"verified","target":"linux","checker":"sbom-spdx","ok":true}"#)
    );
    assert!(ui.apply_line(
        r#"{"event":"skipped","target":"web","stage":"verify","reason":"no artifact"}"#
    ));
    assert!(ui.apply_line(
        r#"{"event":"skipped","target":"web","stage":"build","reason":"not verify stage"}"#
    ));
    assert!(ui.apply_line(r#"{"event":"warning","message":"SBOM 缺少许可证信息"}"#));
    assert!(ui.apply_line(r#"{"event":"warning","message":"签名证书临近过期"}"#));
    assert!(ui.apply_line(
        r#"{"event":"verify-reproducible","target":"linux","format":"deb","kind":"archive","digest":"sha256:abc","files":["a.deb"],"mismatches":[],"match":true}"#
    ));
    assert!(ui.apply_line(r#"{"event":"progress","stage":"verify"}"#));
    assert!(!ui.apply_line("not-json"));

    assert_eq!(ui.targets.len(), 2);
    let linux = ui.targets.iter().find(|t| t.id == "linux").unwrap();
    assert_eq!(linux.checks.len(), 2);
    assert!(linux.has_sbom());
    assert_eq!(linux.verdict(), VerifyVerdict::Passed);
    assert_eq!(linux.repro.len(), 1);
    assert!(linux.repro[0].matched);
    assert_eq!(linux.repro[0].digest.as_deref(), Some("sha256:abc"));
    assert_eq!(linux.repro[0].files, vec!["a.deb"]);

    let web = ui.targets.iter().find(|t| t.id == "web").unwrap();
    assert_eq!(web.skipped_reasons, vec!["no artifact"]);
    assert_eq!(web.verdict(), VerifyVerdict::Skipped);

    assert_eq!(ui.sbom_notes, vec!["SBOM 缺少许可证信息"]);
    assert_eq!(ui.warnings, vec!["签名证书临近过期"]);
    assert_eq!(ui.logs.len(), 8);
}

#[test]
fn repro_mismatch_and_failed_check_mark_target_failed() {
    let mut ui = VerifyUiState::new();
    ui.apply_line(
        r#"{"event":"verify-reproducible","target":"linux","format":"tar","kind":"archive","digest":"sha256:a","files":[],"mismatches":["bin/app"],"match":false}"#,
    );
    let linux = &ui.targets[0];
    assert!(!linux.repro[0].matched);
    assert_eq!(linux.repro[0].mismatches, vec!["bin/app"]);
    assert_eq!(linux.verdict(), VerifyVerdict::Failed);

    let mut ui = VerifyUiState::new();
    ui.apply_line(r#"{"event":"verified","target":"web","checker":"manifest","ok":false}"#);
    assert_eq!(ui.targets[0].verdict(), VerifyVerdict::Failed);

    let mut ui = VerifyUiState::new();
    ui.apply_line(r#"{"event":"skipped","target":"roku","stage":"verify"}"#);
    assert_eq!(ui.targets[0].verdict(), VerifyVerdict::Pending);
}

#[test]
fn failed_event_targets_and_stderr_merge() {
    let mut ui = VerifyUiState::new();
    ui.apply_line(
        r#"{"event":"failed","target":"linux","stage":"verify","code":"polypack::E_VERIFY_0003","message":"校验器退出"}"#,
    );
    let target = &ui.targets[0];
    assert_eq!(target.verdict(), VerifyVerdict::Failed);
    assert_eq!(
        target.failure.as_ref().unwrap().code.as_deref(),
        Some("polypack::E_VERIFY_0003")
    );
    assert!(ui.failure.is_some());

    let mut ui = VerifyUiState::new();
    ui.apply_line(r#"{"event":"failed","stage":"verify","hint":"检查产物是否生成"}"#);
    let outcome = ui.finish(
        false,
        Some(1),
        "noise\n[polypack::E_VERIFY_0002] 没有可校验的目标\n",
        false,
    );
    assert_eq!(outcome.status, TaskStatus::Failed);
    let err = outcome.error.expect("应该有错误");
    assert_eq!(err.code.as_deref(), Some("polypack::E_VERIFY_0002"));
    assert_eq!(err.message, "没有可校验的目标");
    assert_eq!(
        outcome.stderr_tail,
        "noise\n[polypack::E_VERIFY_0002] 没有可校验的目标"
    );
}

#[test]
fn finish_handles_cancel_success_warning_and_fallback_failure() {
    let mut ui = VerifyUiState::new();
    ui.apply_line(r#"{"event":"verified","target":"linux","checker":"signature","ok":true}"#);
    let done = ui.finish(true, Some(0), "", false);
    assert_eq!(done.status, TaskStatus::Done);
    assert!(done.error.is_none());

    let mut ui = VerifyUiState::new();
    ui.apply_line(r#"{"event":"skipped","target":"web","stage":"verify","reason":"no artifact"}"#);
    let warning = ui.finish(true, Some(0), "", false);
    assert_eq!(warning.status, TaskStatus::Warning);

    let mut ui = VerifyUiState::new();
    let cancelled = ui.finish(false, Some(143), "terminated", true);
    assert_eq!(cancelled.status, TaskStatus::Cancelled);
    assert!(cancelled.error.is_none());

    let mut ui = VerifyUiState::new();
    let fallback = ui.finish(false, Some(7), "boom-tail\n", false);
    assert_eq!(fallback.status, TaskStatus::Failed);
    let err = fallback.error.unwrap();
    assert!(err.code.is_none());
    assert_eq!(err.message, "boom-tail");
    assert_eq!(fallback.exit_code, Some(7));

    let mut ui = VerifyUiState::new();
    let empty = ui.finish(false, None, "", false);
    assert_eq!(empty.error.unwrap().message, "进程被信号终止");
}

#[test]
fn sbom_paths_and_output_dir_resolution() {
    let dir = TempDir::new("sbom");
    let root = &dir.path;
    assert_eq!(sbom_root(root), root.join(".polypack").join("sbom"));
    assert_eq!(
        sbom_dir(root, "linux"),
        root.join(".polypack").join("sbom").join("linux")
    );
    assert_eq!(sbom_output_dir(root, &[], &[]), None);
    assert_eq!(
        sbom_output_dir(root, &[], &["linux".to_string()]),
        Some(sbom_root(root))
    );

    let member_a = root.join("apps").join("a");
    let member_b = root.join("apps").join("b");
    let dir_a = sbom_dir(&member_a, "linux");
    let dir_b = sbom_dir(&member_b, "linux");
    assert_eq!(
        sbom_output_dir(
            root,
            &["apps/a".to_string(), "apps/b".to_string()],
            &["linux".to_string()]
        ),
        Some(root.to_path_buf())
    );
    std::fs::create_dir_all(&dir_a).unwrap();
    let members = vec!["apps/a".to_string(), "apps/b".to_string()];
    let targets = vec!["linux".to_string()];
    assert_eq!(
        sbom_output_dir(root, &members, &targets),
        Some(dir_a.clone())
    );
    std::fs::create_dir_all(&dir_b).unwrap();
    assert_eq!(
        sbom_output_dir(root, &members, &targets),
        Some(root.join("apps"))
    );
}

#[test]
fn sbom_output_dir_rejects_traversal_absolute_and_symlink_members() {
    let dir = TempDir::new("sbom-escape");
    let root = dir.path.join("ws");
    let outside = dir.path.join("outside");
    let member_a = root.join("apps/a");
    let dir_a = sbom_dir(&member_a, "linux");
    std::fs::create_dir_all(sbom_dir(&outside, "linux")).unwrap();
    std::fs::create_dir_all(&dir_a).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
    let absolute = outside.to_string_lossy().to_string();
    let members = vec![
        "../outside".to_string(),
        absolute.clone(),
        "link".to_string(),
        "apps/a".to_string(),
    ];
    let targets = vec!["linux".to_string()];
    assert_eq!(
        sbom_output_dir(&root, &members, &targets),
        Some(dir_a),
        "只能定位到合法成员目录"
    );
    assert_eq!(
        sbom_output_dir(
            &root,
            &["../outside".to_string(), absolute, "link".to_string()],
            &targets
        ),
        Some(root.clone()),
        "全部成员非法时回退工程根空状态"
    );
}
