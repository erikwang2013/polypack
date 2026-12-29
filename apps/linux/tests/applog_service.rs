//! 应用日志测试：环形缓冲上限、路径 / 机密清洗、磁盘日志、导出与诊断包脱敏。

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use polypack_gui_gtk::applog::{
    DiagnosticsInput, DiagnosticsSettings, LOG_MAX_BYTES, LogEntry, RingBuffer, append_disk,
    build_diagnostics, entries, read_disk_tail, record_gui, record_sidecar, scrub_secrets,
    scrub_text, write_export,
};
use polypack_gui_gtk::doctor::{DoctorReport, DoctorSummary, ProbeFound, ProbeItem, TargetGap};
use polypack_gui_gtk::settings::Settings;
use serde_json::{Value, json};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "polypack-gtk-applog-{tag}-{}-{}",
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

#[cfg(unix)]
fn mode(path: &std::path::Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .expect("元数据")
        .permissions()
        .mode()
        & 0o777
}

fn entry(message: &str) -> LogEntry {
    LogEntry {
        ts: 1_700_000_000_000,
        source: "sidecar".to_string(),
        command: Some("build".to_string()),
        exit_code: Some(0),
        stderr_tail: None,
        message: message.to_string(),
    }
}

#[test]
fn ring_buffer_caps_and_keeps_newest() {
    let mut ring = RingBuffer::new(3);
    assert!(ring.is_empty());
    for index in 0..5 {
        ring.push(entry(&format!("m{index}")));
    }
    let entries = ring.entries();
    assert_eq!(ring.len(), 3);
    let messages: Vec<&str> = entries.iter().map(|item| item.message.as_str()).collect();
    assert_eq!(messages, vec!["m2", "m3", "m4"]);
}

#[test]
fn scrub_text_redacts_root_home_and_host_paths() {
    let dir = TempDir::new("redact");
    let root = dir.path.display();
    let text = format!("config {root}/polypack.toml failed");
    assert_eq!(
        scrub_text(&text, Some(&dir.path)),
        "config polypack.toml failed"
    );
    // 同名前缀但后续是路径字符时不应误当作工程根剥成相对路径
    let sibling = format!("{root}-other/polypack.toml");
    let sanitized = scrub_text(&sibling, Some(&dir.path));
    assert!(!sanitized.starts_with("-other"));

    assert_eq!(
        scrub_text("/home/zz-test-user/project/app.toml", None),
        "~/project/app.toml"
    );
    assert_eq!(
        scrub_text("/Users/zz-test-user/Library/Key", None),
        "~/Library/Key"
    );
    assert_eq!(scrub_text("/opt/secret/bin/tool", None), "<path>");
    assert_eq!(scrub_text(r"C:\Users\bob\app.toml", None), "<path>");
    assert_eq!(
        scrub_text("https://example.com/a/b", None),
        "https://example.com/a/b"
    );
}

#[test]
fn scrub_secrets_covers_common_forms_without_literals() {
    // key=value 未加引号
    let inline = format!("{}={}", "token", "abc123");
    assert_eq!(scrub_secrets(&inline), "token=<redacted>");
    // 带引号
    let quoted = format!("{}=\"{}\"", "password", "hunter2");
    assert_eq!(scrub_secrets(&quoted), "password=\"<redacted>\"");
    // 命令行 --flag value
    let flag = format!("tool --{} {} --dir .", "token", "hunter2");
    assert_eq!(scrub_secrets(&flag), "tool --token <redacted> --dir .");
    // Bearer
    let bearer = format!("{} abc.def", "Bearer");
    assert_eq!(scrub_secrets(&bearer), "Bearer <redacted>");
    assert_eq!(scrub_secrets("bearerValue"), "bearerValue");
    // URL userinfo
    let url = format!("https://{}:{}@example.com/repo.git", "user", "s3cr3t");
    assert_eq!(
        scrub_secrets(&url),
        "https://<redacted>@example.com/repo.git"
    );
    assert_eq!(
        scrub_secrets("https://example.com/repo.git"),
        "https://example.com/repo.git"
    );
    // 平台令牌前缀（前缀与随机串在源码里分段构造，避免测试文件被 scan 命中）
    let long_token = format!("{}{}", "ghp_", "A1b2C3d4E5f6G7h8I9j0K1l2");
    let input = format!("use {long_token} here");
    assert_eq!(scrub_secrets(&input), "use <redacted> here");
    let short_token = format!("{}short", "ghp_");
    assert_eq!(scrub_secrets(&short_token), short_token);
    // PEM 私钥块（分段构造）
    let begin = format!("{}{}{}", "-----BEGIN ", "RSA PRIVATE KEY", "-----");
    let end = format!("{}{}{}", "-----END ", "RSA PRIVATE KEY", "-----");
    let pem = format!("before\n{begin}\nMIIEow\n{end}\nafter");
    assert_eq!(scrub_secrets(&pem), "before\n<redacted-pem>\nafter");
    // 普通文本保持不变
    assert_eq!(
        scrub_secrets("hello world token count 5"),
        "hello world token count 5"
    );
}

#[test]
fn record_sidecar_logs_scrubbed_argv_and_stderr_without_env() {
    let dir = TempDir::new("sidecar");
    let marker = "applog-sidecar-marker-7f3a";
    let args = vec![
        "build".to_string(),
        format!("{}/polypack.toml", dir.path.display()),
        format!("--{}", "token"),
        "hunter2".to_string(),
    ];
    let stderr = format!("{}={} tail", "password", "s3cr3t");
    record_sidecar(&args, Some(&dir.path), Some(1), &stderr, marker);
    let all = entries();
    let found = all
        .iter()
        .rev()
        .find(|item| item.message == marker)
        .expect("应记录 sidecar 调用");
    assert_eq!(found.source, "sidecar");
    assert_eq!(found.exit_code, Some(1));
    assert_eq!(
        found.command.as_deref(),
        Some("build polypack.toml --token <redacted>")
    );
    assert_eq!(
        found.stderr_tail.as_deref(),
        Some("password=<redacted> tail")
    );
    let serialized = serde_json::to_string(found).unwrap();
    assert!(!serialized.contains("hunter2"));
    assert!(!serialized.contains("s3cr3t"));
    assert!(!serialized.contains(&dir.path.display().to_string()));
}

#[test]
fn record_gui_scrubs_home_paths() {
    let marker = "applog-gui-marker-a1b2";
    record_gui(&format!("open /home/zz-test-user/secret {marker}"));
    let all = entries();
    let found = all
        .iter()
        .rev()
        .find(|item| item.source == "gui" && item.message.contains(marker))
        .expect("应记录 GUI 动作");
    assert!(found.message.contains("~/secret"));
    assert!(!found.message.contains("zz-test-user"));
}

#[test]
fn disk_log_is_private_tails_and_rotates() {
    let dir = TempDir::new("disk");
    let path = dir.path.join("state").join("logs").join("app.log");
    append_disk(&path, &entry("marker-disk-1")).expect("追加日志");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("marker-disk-1"));
    assert!(text.contains("cmd=build"));
    assert!(text.contains("exit=0"));
    #[cfg(unix)]
    assert_eq!(mode(&path), 0o600);

    append_disk(&path, &entry("marker-disk-2")).unwrap();
    append_disk(&path, &entry("marker-disk-3")).unwrap();
    let tail = read_disk_tail(&path, 2);
    assert_eq!(tail.len(), 2);
    assert!(tail[0].contains("marker-disk-2"));
    assert!(tail[1].contains("marker-disk-3"));

    std::fs::write(&path, vec![b'x'; LOG_MAX_BYTES as usize + 16]).unwrap();
    let rotated = path.with_extension("log.1");
    append_disk(&path, &entry("marker-after-rotate")).unwrap();
    assert!(rotated.is_file(), "超限后应轮转到 .1");
    assert!(std::fs::metadata(&rotated).unwrap().len() > LOG_MAX_BYTES);
    let fresh = std::fs::read_to_string(&path).unwrap();
    assert!(fresh.contains("marker-after-rotate"));
    assert!(fresh.len() < 512);
    #[cfg(unix)]
    assert_eq!(mode(&path), 0o600);
}

#[test]
fn write_export_creates_private_file() {
    let dir = TempDir::new("export");
    let path = dir.path.join("nested").join("polypack-diagnostics.json");
    write_export(&path, "{\"schema\":\"x\"}").expect("写导出文件");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "{\"schema\":\"x\"}"
    );
    #[cfg(unix)]
    assert_eq!(mode(&path), 0o600);
}

#[test]
fn build_diagnostics_excludes_secret_env_values_keyring_and_absolute_paths() {
    let dir = TempDir::new("diag");
    let root = dir.path.clone();
    let root_text = root.display().to_string();

    // 设置里放一个普通覆盖值和一个机密覆盖值；normalize 应丢弃机密键，诊断只导键名。
    let mut overrides = BTreeMap::new();
    overrides.insert("HTTP_PROXY".to_string(), "proxy-val".to_string());
    overrides.insert(
        "MY_API_KEY".to_string(),
        "diag-super-secret-value-9x".to_string(),
    );
    let settings = Settings {
        lang: "zh".to_string(),
        theme: "dark".to_string(),
        extra_path: vec![
            format!("{root_text}/tools/bin"),
            "/home/zz-test-user/bin".to_string(),
        ],
        env_overrides: overrides,
        credential_profiles: vec!["my-profile".to_string()],
        ..Default::default()
    };
    let settings_path = dir.path.join("settings.json");
    polypack_gui_gtk::settings::save(&settings_path, &settings).unwrap();
    let loaded = polypack_gui_gtk::settings::load(&settings_path);
    let env_keys: Vec<String> = loaded.env_overrides.keys().cloned().collect();
    assert_eq!(env_keys, vec!["HTTP_PROXY".to_string()]);

    let doctor = DoctorReport {
        summary: DoctorSummary {
            found: 1,
            missing: 1,
            probes: 2,
            targets_ready: 0,
        },
        probes: vec![
            ProbeItem {
                id: "rustc".to_string(),
                found: Some(ProbeFound {
                    id: "rustc".to_string(),
                    path: format!("{root_text}/bin/rustc"),
                    version: "1.80.0".to_string(),
                }),
                required_for: vec!["web".to_string()],
                note: None,
            },
            ProbeItem {
                id: "emsdk".to_string(),
                found: None,
                required_for: vec!["web".to_string()],
                note: Some(
                    "未找到 emsdk（安装：https://github.com/emscripten-core/emsdk）".to_string(),
                ),
            },
        ],
        targets: vec![TargetGap {
            id: "web".to_string(),
            missing: vec!["emsdk".to_string()],
            ready: false,
            source: None,
        }],
    };
    let log_entries = vec![LogEntry {
        ts: 1_700_000_000_000,
        source: "sidecar".to_string(),
        command: Some(format!("dev --config {root_text}/polypack.toml")),
        exit_code: Some(0),
        stderr_tail: Some(format!("{}={}", "password", "abc123")),
        message: "ok".to_string(),
    }];
    let disk_lines = vec![
        format!("see {root_text}/a.log"),
        "/home/zz-test-user/secret/file".to_string(),
    ];
    let input = DiagnosticsInput {
        app_version: "0.1.0-test",
        cli_version: Some("1.2.3"),
        os: "linux",
        arch: "x86_64",
        settings: DiagnosticsSettings {
            lang: &loaded.lang,
            effective_lang: "zh",
            theme: &loaded.theme,
            mode: &loaded.mode,
            notifications: loaded.notifications,
            default_profile: &loaded.default_profile,
            startup: &loaded.startup,
            update_channel: &loaded.update_channel,
            extra_path: &loaded.extra_path,
            env_override_keys: &env_keys,
            path_sources: &format!("[补全] {root_text}/tools/bin\n[继承] /usr/bin"),
        },
        doctor: Some(&doctor),
        entries: &log_entries,
        disk_lines: &disk_lines,
        root: Some(&root),
    };
    let bundle = build_diagnostics(&input);
    for forbidden in [
        root_text.as_str(),
        "diag-super-secret-value-9x",
        "proxy-val",
        "MY_API_KEY",
        "zz-test-user",
        "abc123",
        "credential_profiles",
        "keyring",
    ] {
        assert!(!bundle.contains(forbidden), "诊断包不应包含 {forbidden}");
    }
    let value: Value = serde_json::from_str(&bundle).expect("诊断包应为合法 JSON");
    assert_eq!(value["schema"], "polypack-diagnostics/v1");
    assert!(value["generated_at"].as_u64().unwrap() > 0);
    assert_eq!(value["app"]["version"], "0.1.0-test");
    assert_eq!(value["cli"]["version"], "1.2.3");
    assert_eq!(value["settings"]["lang"], "zh");
    assert_eq!(value["settings"]["effective_lang"], "zh");
    assert_eq!(value["settings"]["theme"], "dark");
    assert_eq!(value["settings"]["mode"], "simple");
    assert_eq!(value["settings"]["notifications"], true);
    assert_eq!(value["settings"]["default_profile"], "local");
    assert_eq!(value["settings"]["startup"], "home");
    assert_eq!(value["settings"]["update_channel"], "stable");
    assert_eq!(
        value["settings"]["path_sources"],
        "[补全] tools/bin\n[继承] <path>"
    );
    assert_eq!(
        value["settings"]["extra_path"],
        json!(["tools/bin", "~/bin"])
    );
    assert_eq!(
        value["settings"]["env_override_keys"],
        json!(["HTTP_PROXY"])
    );
    assert_eq!(value["doctor"]["summary"]["probes"], 2);
    assert_eq!(value["doctor"]["probes"][0]["found"], true);
    assert_eq!(value["doctor"]["probes"][0]["path"], "bin/rustc");
    assert_eq!(value["doctor"]["probes"][1]["found"], false);
    assert_eq!(
        value["doctor"]["probes"][1]["note"],
        "未找到 emsdk（安装：https://github.com/emscripten-core/emsdk）"
    );
    assert_eq!(value["doctor"]["targets"][0]["ready"], false);
    assert_eq!(value["doctor"]["targets"][0]["missing"], json!(["emsdk"]));
    assert_eq!(
        value["log_entries"][0]["command"],
        "dev --config polypack.toml"
    );
    assert_eq!(
        value["log_entries"][0]["stderr_tail"],
        "password=<redacted>"
    );
    assert_eq!(
        value["recent_log_lines"],
        json!(["see a.log", "~/secret/file"])
    );
}

#[test]
fn concurrent_appends_are_serialized_and_keep_per_thread_order() {
    let dir = TempDir::new("concurrent");
    let path = dir.path.join("logs").join("app.log");
    let mut handles = Vec::new();
    for thread_id in 0..4 {
        let path = path.clone();
        handles.push(std::thread::spawn(move || {
            for index in 0..25 {
                let message = format!("t{thread_id}-{index:02}");
                append_disk(&path, &entry(&message)).expect("并发追加");
            }
        }));
    }
    for handle in handles {
        handle.join().expect("线程正常结束");
    }
    let lines = read_disk_tail(&path, 1000);
    assert_eq!(lines.len(), 100, "串行化后每行一条日志");
    for thread_id in 0..4 {
        let marker = format!("t{thread_id}-");
        let mut next = 0;
        for line in &lines {
            if let Some(pos) = line.find(&marker) {
                let number: usize = line[pos + marker.len()..pos + marker.len() + 2]
                    .parse()
                    .expect("序号可解析");
                assert_eq!(number, next, "同线程追加顺序保持：{line}");
                next += 1;
            }
        }
        assert_eq!(next, 25, "每个线程的日志都完整");
    }
}

#[cfg(unix)]
#[test]
fn symlink_log_path_is_not_followed_or_clobbered() {
    use std::os::unix::fs::symlink;
    let dir = TempDir::new("symlink");
    let victim = dir.path.join("victim.txt");
    std::fs::write(&victim, "keep").expect("受害者文件可写");
    let link = dir.path.join("app.log");
    symlink(&victim, &link).expect("符号链接可建");
    assert!(
        append_disk(&link, &entry("evil")).is_err(),
        "拒绝符号链接日志路径"
    );
    assert_eq!(
        std::fs::read_to_string(&victim).expect("受害者仍存在"),
        "keep"
    );
    assert!(read_disk_tail(&link, 10).is_empty());

    let dangling = dir.path.join("dangling.log");
    let missing_target = dir.path.join("missing-target.txt");
    symlink(&missing_target, &dangling).expect("悬空符号链接可建");
    assert!(append_disk(&dangling, &entry("evil2")).is_err());
    assert!(!missing_target.exists(), "不得顺带创建目标文件");
}
