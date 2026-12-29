use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "polypack-gtk-history-{tag}-{}-{}",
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

fn record(build_id: &str, target: &str, ts: u64, status: &str) -> HistoryRecord {
    HistoryRecord {
        schema_version: 1,
        build_id: build_id.to_string(),
        ts,
        target: target.to_string(),
        event: "build".to_string(),
        status: status.to_string(),
        duration_ms: 100,
        artifact: None,
        artifact_digest: None,
        error_code: None,
    }
}

fn write_line(root: &Path, line: &str) {
    use std::io::Write;
    let path = history_path(root);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .unwrap();
    writeln!(file, "{line}").unwrap();
}

fn write_record(root: &Path, record: &HistoryRecord) {
    write_line(root, &serde_json::to_string(record).unwrap());
}

#[test]
fn aggregates_latest_and_counts_per_target() {
    let mut a = record("b-1", "linux", 1000, "success");
    a.artifact = Some(".polypack/packages/linux/old.AppImage".into());
    let mut b = record("b-2", "linux", 2000, "failed");
    b.error_code = Some("polypack::E_COMPILE_0001".into());
    b.duration_ms = 350;
    let mut c = record("b-3", "linux", 3000, "warning");
    c.artifact = Some(".polypack/packages/linux/new.AppImage".into());
    c.artifact_digest = Some("sha256:abc".into());
    let d = record("b-4", "web", 2500, "success");
    let records = vec![a, b, c, d];

    let history = aggregate(&records, 2);
    assert_eq!(history.len(), 2);
    // linux 最新 3000 > web 2500
    assert_eq!(history[0].target, "linux");
    assert_eq!(history[1].target, "web");
    let linux = &history[0];
    assert_eq!(linux.latest_status, "warning");
    assert_eq!(linux.latest_ts, 3000);
    assert_eq!(
        linux.artifact.as_deref(),
        Some(".polypack/packages/linux/new.AppImage")
    );
    assert_eq!(linux.artifact_digest.as_deref(), Some("sha256:abc"));
    assert!(linux.error_code.is_none(), "只有最新记录的 error_code 生效");
    assert_eq!(linux.success_count, 1);
    assert_eq!(linux.failure_count, 1);
    assert_eq!(linux.warning_count, 1);
    assert_eq!(linux.recent.len(), 2);
    assert_eq!(linux.recent[0].build_id, "b-3");
    assert_eq!(linux.recent[1].build_id, "b-2");
    assert_eq!(history[1].recent.len(), 1);
    assert_eq!(history[1].latest_duration_ms, 100);
}

#[test]
fn deterministic_tie_break_and_empty_input() {
    assert!(aggregate(&[], 5).is_empty());
    let records = vec![
        record("b-b", "web", 500, "success"),
        record("b-a", "android", 500, "success"),
        record("b-2", "web", 500, "failed"),
    ];
    let first: Vec<String> = aggregate(&records, 5)
        .into_iter()
        .map(|item| {
            format!(
                "{}:{}:{}",
                item.target, item.latest_status, item.recent[0].build_id
            )
        })
        .collect();
    // 同时间戳按目标 id 升序；组内同时间戳按 build_id 倒序取最新。
    assert_eq!(
        first,
        vec![
            "android:success:b-a".to_string(),
            "web:success:b-b".to_string()
        ]
    );
}

#[test]
fn formats_duration_and_timestamp() {
    assert_eq!(format_duration(0), "0 ms");
    assert_eq!(format_duration(999), "999 ms");
    assert_eq!(format_duration(4210), "4.2 s");
    assert_eq!(format_duration(65_000), "1m 5s");
    let ts = format_timestamp(1_780_000_000_000);
    assert_eq!(ts.len(), 19, "YYYY-MM-DD HH:MM:SS: {ts}");
    assert_eq!(&ts[4..5], "-");
    assert_eq!(&ts[10..11], " ");
    // 用本地时区 API 计算 epoch 0 的期望值，负时区偏移下仍是 1969-12-31。
    let seconds: libc::time_t = 0;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { !libc::localtime_r(&seconds, &mut tm).is_null() };
    assert!(ok);
    let expected = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    );
    assert_eq!(format_timestamp(0), expected);
}

#[test]
fn redacts_nonexistent_absolute_artifact_with_parent_dir() {
    let dir = TempDir::new("redact-parent");
    let escaped = format!("{}/missing/../secret.txt", dir.path.display());
    assert_eq!(redact_artifact(&dir.path, &escaped), REDACTED_PATH);
    let inside = format!("{}/sub/../missing.txt", dir.path.display());
    assert_eq!(redact_artifact(&dir.path, &inside), REDACTED_PATH);
}

#[test]
fn history_skips_malformed_lines_and_redacts_paths() {
    let dir = TempDir::new("history");
    let root = dir.path.as_path();
    let outside = TempDir::new("outside");
    let inside_abs = root.join(".polypack/packages/linux/app.AppImage");
    std::fs::create_dir_all(inside_abs.parent().unwrap()).unwrap();
    std::fs::write(&inside_abs, b"x").unwrap();
    let outside_file = outside.path.join("leak.AppImage");
    std::fs::write(&outside_file, b"x").unwrap();
    let lines = [
        r#"{"schema_version":1,"build_id":"b-1","ts":1000,"target":"linux","event":"build","status":"success","duration_ms":42,"artifact":".polypack/packages/linux/app.AppImage","artifact_digest":"sha256:abc"}"#.to_string(),
        "not json at all".to_string(),
        format!(r#"{{"schema_version":1,"build_id":"b-2","ts":2000,"target":"linux","event":"build","status":"failed","duration_ms":7,"artifact":"{}","error_code":"polypack::E_COMPILE_0001"}}"#, inside_abs.display()),
        format!(r#"{{"schema_version":1,"build_id":"b-3","ts":3000,"target":"web","event":"build","status":"warning","duration_ms":9,"artifact":"{}"}}"#, outside_file.display()),
        r#"{"schema_version":1,"build_id":"b-4","ts":4000,"target":"web","event":"build","status":"warning","duration_ms":9,"artifact":"../escape/file"}"#.to_string(),
    ];
    write_line(root, &lines.join("\n"));
    let read = read_history(root);
    assert_eq!(read.skipped, 1);
    assert_eq!(read.records.len(), 4);
    assert_eq!(
        read.records[0].artifact.as_deref(),
        Some(".polypack/packages/linux/app.AppImage")
    );
    assert_eq!(
        read.records[1].artifact.as_deref(),
        Some(".polypack/packages/linux/app.AppImage")
    );
    assert_eq!(read.records[2].artifact.as_deref(), Some(REDACTED_PATH));
    assert_eq!(read.records[3].artifact.as_deref(), Some(REDACTED_PATH));
    assert_eq!(
        read.records[1].error_code.as_deref(),
        Some("polypack::E_COMPILE_0001")
    );
    assert!(read.records[0].artifact_digest.is_some());
}

#[test]
fn missing_history_file_is_empty() {
    let dir = TempDir::new("no-history");
    let read = read_history(&dir.path);
    assert!(read.records.is_empty());
    assert_eq!(read.skipped, 0);
}

#[test]
fn filters_targets_members_and_limits() {
    let mut records = Vec::new();
    for i in 0..60u64 {
        let status = if i % 5 == 0 {
            "failed"
        } else if i % 3 == 0 {
            "warning"
        } else {
            "success"
        };
        records.push(MemberRecord {
            member: Some("a".into()),
            root: PathBuf::from("/wa"),
            record: record(&format!("b-{i:02}"), "linux", 10_000 + i * 10, status),
        });
    }
    records.push(MemberRecord {
        member: Some("a".into()),
        root: PathBuf::from("/wa"),
        record: record("web-a", "web", 5000, "success"),
    });
    records.push(MemberRecord {
        member: Some("b".into()),
        root: PathBuf::from("/wb"),
        record: record("web-b", "web", 6000, "failed"),
    });
    records.push(MemberRecord {
        member: None,
        root: PathBuf::from("/ws"),
        record: record("root-1", "linux", 1, "warning"),
    });

    let all = aggregate_scoped(&records, 5, None, None);
    assert_eq!(all.len(), 2);
    let linux = &all[0];
    assert_eq!(linux.target, "linux");
    assert_eq!(linux.latest_ts, 10_590);
    assert_eq!(linux.latest_member.as_deref(), Some("a"));
    assert_eq!(linux.latest_root, PathBuf::from("/wa"));
    assert_eq!(linux.success_count, 32);
    assert_eq!(linux.warning_count, 17);
    assert_eq!(linux.failure_count, 12);
    assert_eq!(linux.recent.len(), 5);

    for (limit, expected) in [(0usize, 61usize), (5, 5), (10, 10), (20, 20), (50, 50)] {
        let groups = aggregate_scoped(&records, limit, Some("linux"), None);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].recent.len(), expected, "limit={limit}");
    }

    let web_only = aggregate_scoped(&records, 10, Some("web"), None);
    assert_eq!(web_only.len(), 1);
    assert_eq!(web_only[0].latest_ts, 6000);
    assert_eq!(web_only[0].latest_member.as_deref(), Some("b"));
    assert_eq!(web_only[0].recent.len(), 2);
    assert_eq!(web_only[0].recent[0].record.build_id, "web-b");
    assert_eq!(web_only[0].recent[1].record.build_id, "web-a");
    assert_eq!(web_only[0].success_count, 1);
    assert_eq!(web_only[0].failure_count, 1);

    let member_a = aggregate_scoped(&records, 0, None, Some("a"));
    assert_eq!(member_a.len(), 2);
    let linux_a = member_a.iter().find(|g| g.target == "linux").unwrap();
    assert_eq!(linux_a.recent.len(), 60);
    assert_eq!(linux_a.success_count, 32);
    assert_eq!(linux_a.warning_count, 16);
    assert_eq!(linux_a.failure_count, 12);
    let web_a = aggregate_scoped(&records, 10, Some("web"), Some("a"));
    assert_eq!(web_a[0].recent.len(), 1);
    assert_eq!(web_a[0].latest_member.as_deref(), Some("a"));

    let member_b = aggregate_scoped(&records, 10, None, Some("b"));
    assert_eq!(member_b.len(), 1);
    assert_eq!(member_b[0].target, "web");
    assert_eq!(member_b[0].latest_ts, 6000);

    assert!(aggregate_scoped(&records, 10, None, Some("missing")).is_empty());
    assert_eq!(
        available_targets(&records, None),
        vec!["linux".to_string(), "web".to_string()]
    );
    assert_eq!(
        available_targets(&records, Some("a")),
        vec!["linux".to_string(), "web".to_string()]
    );
    assert_eq!(
        available_targets(&records, Some("b")),
        vec!["web".to_string()]
    );
}

#[test]
fn workspace_scoped_loader_aggregates_members() {
    let dir = TempDir::new("workspace");
    let root = dir.path.as_path();
    std::fs::write(
        root.join("polypack.toml"),
        "schema = 1\n[workspace]\nmembers = [\"apps/a\", \"apps/b\"]\n",
    )
    .unwrap();
    let member_a = root.join("apps/a");
    let member_b = root.join("apps/b");
    write_record(root, &record("root-1", "linux", 100, "success"));
    write_record(&member_a, &record("a-1", "linux", 300, "warning"));
    write_record(&member_a, &record("a-2", "web", 250, "success"));
    write_line(&member_a, "broken line");
    write_record(&member_b, &record("b-1", "linux", 400, "success"));

    let members = detect_workspace(root);
    let ids: Vec<&str> = members.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, vec!["a", "b"]);
    assert_eq!(members[0].root, member_a);
    assert_eq!(members[1].root, member_b);

    let scoped = load_history_scoped(root);
    assert!(scoped.workspace);
    assert_eq!(scoped.members.len(), 2);
    assert_eq!(scoped.skipped, 1);
    assert!(scoped.error.is_none());
    assert_eq!(scoped.records.len(), 4);
    assert_eq!(
        scoped
            .records
            .iter()
            .filter(|item| item.member.is_none())
            .count(),
        1
    );
    assert_eq!(
        scoped
            .records
            .iter()
            .filter(|item| item.member.as_deref() == Some("a"))
            .count(),
        2
    );

    let all = aggregate_scoped(&scoped.records, 10, None, None);
    let linux = all.iter().find(|g| g.target == "linux").unwrap();
    assert_eq!(linux.latest_ts, 400);
    assert_eq!(linux.latest_member.as_deref(), Some("b"));
    assert_eq!(linux.latest_root, member_b);
    assert_eq!(linux.recent.len(), 3);
    assert_eq!(linux.recent[0].member.as_deref(), Some("b"));
    assert_eq!(linux.recent[1].member.as_deref(), Some("a"));
    assert_eq!(linux.recent[2].member, None);
    assert_eq!(linux.success_count, 2);
    assert_eq!(linux.warning_count, 1);

    let only_a = aggregate_scoped(&scoped.records, 10, None, Some("a"));
    assert_eq!(only_a.len(), 2);
    let linux_a = only_a.iter().find(|g| g.target == "linux").unwrap();
    assert_eq!(linux_a.latest_ts, 300);
    assert_eq!(linux_a.recent.len(), 1);

    let only_b = aggregate_scoped(&scoped.records, 10, Some("linux"), Some("b"));
    assert_eq!(only_b.len(), 1);
    assert_eq!(only_b[0].latest_ts, 400);

    let plain = TempDir::new("plain");
    write_record(&plain.path, &record("p-1", "web", 10, "success"));
    let plain_scoped = load_history_scoped(&plain.path);
    assert!(!plain_scoped.workspace);
    assert!(plain_scoped.members.is_empty());
    assert_eq!(plain_scoped.records.len(), 1);
}

#[test]
fn scoped_loader_reports_read_errors_and_missing_files() {
    let dir = TempDir::new("error");
    let root = dir.path.as_path();
    let missing = load_history_file(root).unwrap();
    assert!(missing.records.is_empty());
    let scoped = load_history_scoped(root);
    assert!(scoped.error.is_none());
    assert!(scoped.records.is_empty());

    let history = history_path(root);
    std::fs::create_dir_all(history.parent().unwrap()).unwrap();
    std::fs::create_dir_all(&history).unwrap();
    let err = load_history_file(root).unwrap_err();
    assert!(err.contains(&history.display().to_string()), "{err}");
    let scoped = load_history_scoped(root);
    assert!(scoped.error.is_some());
    assert!(scoped.records.is_empty());
}

#[test]
fn formats_fixed_offset_and_utc_hint() {
    assert_eq!(format_timestamp_offset(0, 0), "1970-01-01 00:00");
    assert_eq!(format_timestamp_offset(0, 8 * 3600), "1970-01-01 08:00");
    assert_eq!(format_timestamp_offset(0, -5 * 3600), "1969-12-31 19:00");
    let ts = 1_700_000_000_000;
    assert_eq!(format_timestamp_utc(ts), "2023-11-14 22:13");
    assert_eq!(format_timestamp_offset(ts, 8 * 3600), "2023-11-15 06:13");
    assert_eq!(format_timestamp_offset(ts, -5 * 3600), "2023-11-14 17:13");
    assert_eq!(
        format_timestamp_offset(ts, 5 * 3600 + 30 * 60),
        "2023-11-15 03:43"
    );

    let offset = local_utc_offset_secs(ts);
    assert!((-18 * 3600..=18 * 3600).contains(&offset));
    let local = format_timestamp_local_utc(ts);
    let local_part = format_timestamp_offset(ts, offset);
    let utc = format_timestamp_utc(ts);
    assert!(local.contains(&utc), "{local}");
    assert!(local.contains("(UTC"));
    let expected = if local_part == utc {
        format!("{local_part} (UTC)")
    } else {
        format!("{local_part} (UTC {utc})")
    };
    assert_eq!(local, expected);
}

#[test]
fn resolves_artifacts_inside_root_only() {
    let dir = TempDir::new("resolve");
    let root = dir.path.as_path();
    let outside = TempDir::new("resolve-outside");
    let inside = root.join(".polypack/packages/linux/app.AppImage");
    std::fs::create_dir_all(inside.parent().unwrap()).unwrap();
    std::fs::write(&inside, b"x").unwrap();
    let outside_file = outside.path.join("leak.AppImage");
    std::fs::write(&outside_file, b"x").unwrap();

    assert_eq!(
        resolve_artifact(root, ".polypack/packages/linux/app.AppImage"),
        Some(inside.clone())
    );
    let inside_abs = inside.to_string_lossy().to_string();
    assert_eq!(resolve_artifact(root, &inside_abs), Some(inside.clone()));
    assert_eq!(
        resolve_artifact(root, "dist/missing.zip"),
        Some(root.join("dist/missing.zip"))
    );
    let missing_abs = root.join("dist/missing.zip").to_string_lossy().to_string();
    assert_eq!(
        resolve_artifact(root, &missing_abs),
        Some(root.join("dist/missing.zip"))
    );

    let outside_abs = outside_file.to_string_lossy().to_string();
    assert_eq!(resolve_artifact(root, &outside_abs), None);
    assert_eq!(
        resolve_artifact(root, &format!("{}/missing.bin", outside.path.display())),
        None
    );
    for bad in [
        "",
        "   ",
        ".",
        REDACTED_PATH,
        "../secret",
        "sub/../../secret",
        "/etc/passwd",
    ] {
        assert_eq!(resolve_artifact(root, bad), None, "artifact={bad:?}");
    }

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside.path, root.join("escape")).unwrap();
        assert_eq!(resolve_artifact(root, "escape/leak.AppImage"), None);
        assert_eq!(resolve_artifact(root, "escape/new.bin"), None);
        std::os::unix::fs::symlink(inside.parent().unwrap(), root.join("pkgs")).unwrap();
        assert_eq!(
            resolve_artifact(root, "pkgs/app.AppImage"),
            Some(root.join("pkgs/app.AppImage"))
        );
    }
}

#[test]
fn history_signature_changes_with_file_contents() {
    let dir = TempDir::new("signature");
    let root = dir.path.as_path();
    let empty = history_signature(root);
    write_record(root, &record("b-1", "linux", 1000, "success"));
    let one = history_signature(root);
    assert_ne!(empty, one);
    write_line(root, "broken");
    let two = history_signature(root);
    assert_ne!(one, two);
}
