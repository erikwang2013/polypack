//! 工具箱（扫描 + 清理）纯逻辑测试：参数构建、事件 / 报告解析、钩子状态与存储总览。

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use polypack_gui_gtk::sidecar::Sidecar;
use polypack_gui_gtk::toolbox::CleanSelection;
use polypack_gui_gtk::toolbox::clean::{
    STORAGE_KINDS, StorageOverview, build_clean_args, dir_size, parse_clean_report, run_clean,
    storage_overview,
};
use polypack_gui_gtk::toolbox::scan::{
    HookState, HookStatus, ScanQuery, build_install_hook_args, build_scan_args, format_report,
    hook_relative_path, hook_state, parse_hook_installed, parse_scan_report,
};
use polypack_gui_gtk::toolbox::{extract_url, failure_from, has_failed_event};
use serde_json::json;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "polypack-gtk-toolbox-sc-{tag}-{}-{}",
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
fn scan_args_and_hook_args_match_cli_flags() {
    let query = ScanQuery {
        dir: "  /work/proj  ".to_string(),
        history: false,
    };
    assert_eq!(
        build_scan_args(&query).unwrap(),
        vec!["scan", "--dir", "/work/proj"]
    );
    let with_history = ScanQuery {
        dir: "/work/proj".to_string(),
        history: true,
    };
    assert_eq!(
        build_scan_args(&with_history).unwrap(),
        vec!["scan", "--dir", "/work/proj", "--history"]
    );
    assert!(build_scan_args(&ScanQuery::default()).is_err());
    assert!(
        build_scan_args(&ScanQuery {
            dir: "   ".to_string(),
            history: false
        })
        .is_err()
    );

    assert_eq!(
        build_install_hook_args(" /work/proj ").unwrap(),
        vec!["scan", "--dir", "/work/proj", "--install-hook"]
    );
    assert!(build_install_hook_args("").is_err());
}

#[test]
fn parse_scan_report_keeps_hits_on_exit_one_and_reads_hook_state() {
    let events = vec![
        json!({
            "event": "scan",
            "dir": "/work/proj",
            "history": true,
            "scanned": 12,
            "hits": [{
                "rule": "github-token",
                "path": "src/a.rs",
                "line": 7,
                "excerpt": "token = <redacted>",
                "hint": "rotate the key"
            }],
            "skipped": ["binary.bin"],
            "hook": {
                "installed": true,
                "managed": false,
                "path": "/work/proj/.git/hooks/pre-commit"
            }
        }),
        json!({
            "event": "failed",
            "command": "scan",
            "code": "polypack::E_SCAN_0001",
            "message": "secret material found",
            "hint": "remove inline keys"
        }),
    ];
    let report = parse_scan_report(&events).expect("命中时仍应解析出 scan 报告");
    assert_eq!(report.dir, "/work/proj");
    assert!(report.history);
    assert_eq!(report.scanned, 12);
    assert_eq!(report.hits.len(), 1);
    assert_eq!(report.hits[0].rule, "github-token");
    assert_eq!(report.hits[0].path, "src/a.rs");
    assert_eq!(report.hits[0].line, 7);
    assert_eq!(report.hits[0].excerpt, "token = <redacted>");
    assert_eq!(report.skipped, vec!["binary.bin"]);
    assert!(report.hook.installed);
    assert!(!report.hook.managed);

    let text = format_report(&report);
    assert!(text.contains("src/a.rs:7 [github-token] token = <redacted>"));
    assert!(text.contains("rotate the key"));
    assert!(text.contains("跳过：binary.bin"));
    assert!(text.contains("外部钩子"));
    assert!(text.contains(".git/hooks/pre-commit"));
    assert!(text.contains("<path>"), "扫描目录的宿主绝对路径应脱敏");
    assert!(!text.contains("/work/proj"));

    assert_eq!(
        hook_relative_path("/work/proj/.git/hooks/pre-commit"),
        ".git/hooks/pre-commit"
    );
    assert_eq!(hook_relative_path(""), ".git/hooks/pre-commit");

    let install_events =
        vec![json!({"event": "scan-hook", "installed": "/work/proj/.git/hooks/pre-commit"})];
    assert_eq!(
        parse_hook_installed(&install_events).as_deref(),
        Some("/work/proj/.git/hooks/pre-commit")
    );
    assert!(parse_hook_installed(&[]).is_none());
    assert!(parse_scan_report(&[]).is_none());
}

#[test]
fn hook_state_distinguishes_no_repo_managed_and_external() {
    let dir = TempDir::new("hook");
    let managed = HookStatus {
        installed: true,
        managed: true,
        path: "/work/proj/.git/hooks/pre-commit".to_string(),
    };
    // 没有 .git/hooks 时即使 hook.installed=true 也判定为非 Git 仓库
    assert_eq!(hook_state(&dir.path, &managed), HookState::NoRepo);

    let hooks = dir.path.join(".git").join("hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    assert_eq!(
        hook_state(&dir.path, &HookStatus::default()),
        HookState::NotInstalled
    );
    assert_eq!(hook_state(&dir.path, &managed), HookState::Managed);
    let external = HookStatus {
        installed: true,
        managed: false,
        path: hooks.join("pre-commit").to_string_lossy().to_string(),
    };
    assert_eq!(hook_state(&dir.path, &external), HookState::External);
}

#[test]
fn failure_from_prefers_failed_event_then_stderr_then_exit_code() {
    let events = vec![json!({
        "event": "failed",
        "command": "scan",
        "code": "polypack::E_SCAN_0002",
        "message": "not a git repository",
        "hint": "run inside a git repository"
    })];
    assert!(has_failed_event(&events));
    let failure = failure_from(&events, "raw stderr", Some(1));
    assert_eq!(failure.code.as_deref(), Some("polypack::E_SCAN_0002"));
    assert_eq!(failure.message, "not a git repository");
    assert_eq!(failure.hint.as_deref(), Some("run inside a git repository"));
    assert_eq!(failure.stderr, "raw stderr");
    assert_eq!(failure.exit_code, Some(1));

    let stderr = "noise\n[polypack::E_SCAN_0002] not a git repo\n";
    let failure = failure_from(&[], stderr, Some(1));
    assert_eq!(failure.code.as_deref(), Some("polypack::E_SCAN_0002"));
    assert_eq!(failure.message, "not a git repo");

    let failure = failure_from(&[], "", Some(2));
    assert_eq!(failure.code, None);
    assert!(failure.message.contains("Some(2)"));

    let failure = failure_from(&[], "first\nlast line\n", Some(1));
    assert_eq!(failure.message, "last line");
    assert!(!has_failed_event(&[json!({"event": "scan"})]));
}

#[test]
fn extract_url_finds_install_hints_only() {
    assert_eq!(
        extract_url("未找到 rustc（安装：https://rustup.rs）").as_deref(),
        Some("https://rustup.rs")
    );
    assert_eq!(
        extract_url("git clone https://github.com/emscripten-core/emsdk 后 ./emsdk install latest")
            .as_deref(),
        Some("https://github.com/emscripten-core/emsdk")
    );
    assert_eq!(
        extract_url("see https://example.com/path.").as_deref(),
        Some("https://example.com/path")
    );
    assert_eq!(extract_url("no link here"), None);
    assert_eq!(extract_url("broken https://"), None);
}

#[test]
fn clean_args_map_to_actual_cli_flags() {
    assert_eq!(
        build_clean_args(&CleanSelection::default_selection(), false).unwrap(),
        vec!["clean", "--cache", "--artifacts"]
    );
    assert_eq!(
        build_clean_args(&CleanSelection::default_selection(), true).unwrap(),
        vec!["clean", "--cache", "--artifacts", "--yes"]
    );
    // 没有独立 --packages：packages 复用 --artifacts（CLI 会同时清 artifacts 与 packages）
    let packages_only = CleanSelection {
        cache: false,
        artifacts: false,
        packages: true,
        all: false,
    };
    assert_eq!(
        build_clean_args(&packages_only, false).unwrap(),
        vec!["clean", "--artifacts"]
    );
    let artifacts_only = CleanSelection {
        cache: false,
        artifacts: true,
        packages: false,
        all: false,
    };
    assert_eq!(
        build_clean_args(&artifacts_only, false).unwrap(),
        vec!["clean", "--artifacts"]
    );
    let cache_only = CleanSelection {
        cache: true,
        artifacts: false,
        packages: false,
        all: false,
    };
    assert_eq!(
        build_clean_args(&cache_only, false).unwrap(),
        vec!["clean", "--cache"]
    );
    let all = CleanSelection {
        cache: false,
        artifacts: false,
        packages: false,
        all: true,
    };
    assert_eq!(
        build_clean_args(&all, true).unwrap(),
        vec!["clean", "--all", "--yes"]
    );
    assert!(build_clean_args(&CleanSelection::default(), false).is_err());
}

#[test]
fn parse_clean_report_reads_dry_run_totals_and_kinds() {
    let events = vec![
        json!({"event": "warning", "message": "dry run"}),
        json!({
            "event": "clean",
            "dry_run": true,
            "entries": 3,
            "bytes": 2048,
            "cache_entries": 1,
            "artifact_snapshots": 1,
            "package_dirs": 1,
            "kinds": [
                {"kind": "cache", "entries": 1, "bytes": 1024, "storage": "/work/proj/.polypack/cache"},
                {"kind": "artifacts", "entries": 1, "bytes": 512, "storage": "/work/proj/.polypack/artifacts"},
                {"kind": "packages", "entries": 1, "bytes": 512, "storage": "/work/proj/.polypack/packages"}
            ]
        }),
    ];
    let report = parse_clean_report(&events).expect("应解析 clean 报告");
    assert!(report.dry_run);
    assert_eq!(report.entries, 3);
    assert_eq!(report.bytes, 2048);
    assert_eq!(report.cache_entries, 1);
    assert_eq!(report.artifact_snapshots, 1);
    assert_eq!(report.package_dirs, 1);
    assert_eq!(report.kinds.len(), 3);
    assert_eq!(report.kinds[1].kind, "artifacts");
    assert_eq!(report.kinds[1].bytes, 512);
    assert!(parse_clean_report(&[json!({"event": "scan"})]).is_none());
}

#[test]
fn storage_overview_measures_categories_and_skips_symlinks() {
    let dir = TempDir::new("storage");
    let root = &dir.path;
    let cache = root.join(".polypack").join("cache");
    std::fs::create_dir_all(cache.join("sub")).unwrap();
    std::fs::write(cache.join("a.txt"), b"12345").unwrap();
    std::fs::write(cache.join("sub").join("b.txt"), b"1234567").unwrap();
    let artifacts = root.join(".polypack").join("artifacts");
    std::fs::create_dir_all(artifacts.join("linux").join("build-1")).unwrap();
    std::fs::write(
        artifacts.join("linux").join("build-1").join("c.bin"),
        vec![0u8; 11],
    )
    .unwrap();
    std::fs::create_dir_all(root.join(".polypack").join("sbom")).unwrap();

    // 符号链接：指向外部目录、指向本目录形成环；都应被跳过
    let outside = root.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("big.bin"), vec![1u8; 100]).unwrap();
    std::os::unix::fs::symlink(&outside, cache.join("link-out")).unwrap();
    std::os::unix::fs::symlink(root, cache.join("loop")).unwrap();
    // 分类目录本身是符号链接时也不跟随
    std::os::unix::fs::symlink(&outside, root.join(".polypack").join("packages")).unwrap();

    let overview: StorageOverview = storage_overview(root);
    assert_eq!(overview.polypack_dir, root.join(".polypack"));
    let kinds: Vec<&str> = overview.categories.iter().map(|cat| cat.kind).collect();
    assert_eq!(kinds, STORAGE_KINDS.to_vec());
    let by_kind = |kind: &str| {
        overview
            .categories
            .iter()
            .find(|cat| cat.kind == kind)
            .unwrap()
    };
    let cache_cat = by_kind("cache");
    assert!(cache_cat.exists);
    assert_eq!(cache_cat.files, 2, "符号链接不应计入文件数");
    assert_eq!(cache_cat.bytes, 12);
    let artifacts_cat = by_kind("artifacts");
    assert!(artifacts_cat.exists);
    assert_eq!((artifacts_cat.files, artifacts_cat.bytes), (1, 11));
    let sbom_cat = by_kind("sbom");
    assert!(sbom_cat.exists);
    assert_eq!((sbom_cat.files, sbom_cat.bytes), (0, 0));
    let packages_cat = by_kind("packages");
    assert!(!packages_cat.exists, "符号链接分类目录不应视为存在");
    assert_eq!((packages_cat.files, packages_cat.bytes), (0, 0));
    assert!(!by_kind("repo").exists);
    assert_eq!(overview.total_files, 3);
    assert_eq!(overview.total_bytes, 23);

    // 直接对符号链接目录调用 dir_size 也不跟随
    assert_eq!(dir_size(&root.join(".polypack").join("packages")), (0, 0));
    assert_eq!(dir_size(&outside), (1, 100));
}

#[test]
fn run_clean_validates_cwd_and_selection_before_spawning() {
    let dir = TempDir::new("cleanrun");
    let sidecar = Sidecar::new(dir.path.join("missing-polypack"));
    let env = BTreeMap::new();
    let err = run_clean(
        &sidecar,
        &CleanSelection::default(),
        false,
        &dir.path,
        &env,
        &[],
    )
    .unwrap_err();
    assert!(
        err.contains("至少选择"),
        "空选择应在启动 sidecar 前被拒绝：{err}"
    );
    let missing = dir.path.join("does-not-exist");
    let err = run_clean(
        &sidecar,
        &CleanSelection::default_selection(),
        false,
        &missing,
        &env,
        &[],
    )
    .unwrap_err();
    assert!(err.contains("工程根目录不存在"));
}
