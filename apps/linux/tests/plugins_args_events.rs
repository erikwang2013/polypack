use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use polypack_gui_gtk::plugins::{
    AddInstallInput, Grants, IndexInput, PluginConfigEntry, TrustRootRef, TrustSource,
    add_confirmation, build_plugin_add_args, build_plugin_check_args, build_plugin_digest_args,
    build_plugin_new_args, build_plugin_search_args, check_index_files, explain_grants,
    finish_plugin_events, grant_changes, grant_confirmation, grants_summary, missing_grant_dirs,
    parse_plugin_events, parse_plugins_text, resolve_index_paths, security_confirmation,
    security_summary, validate_index_input,
};
use polypack_gui_gtk::sidecar::StreamOutcome;
use serde_json::json;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "polypack-gtk-plugins-{tag}-{}-{}",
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

fn default_index_input(root: &str) -> IndexInput {
    IndexInput {
        index: "idx".into(),
        index_signature: String::new(),
        revocations: String::new(),
        revocations_signature: String::new(),
        trust_root: format!("keyring:{root}-trust"),
        revocations_trust_root: format!("keyring:{root}-rev"),
        state: String::new(),
    }
}

#[test]
fn arg_builders_match_cli_flags_and_reject_urls() {
    assert_eq!(
        build_plugin_new_args("my-plugin", None, false).unwrap(),
        vec!["plugin", "new", "my-plugin"]
    );
    assert_eq!(
        build_plugin_new_args(" my-plugin ", Some("/tmp/out"), true).unwrap(),
        vec!["plugin", "new", "my-plugin", "--dir", "/tmp/out", "--force"]
    );
    assert!(build_plugin_new_args("Bad", None, false).is_err());
    assert!(build_plugin_new_args("ok", Some("https://x/y"), false).is_err());
    assert_eq!(
        build_plugin_check_args("/tmp/proj").unwrap(),
        vec!["plugin", "check", "/tmp/proj"]
    );
    assert_eq!(
        build_plugin_digest_args("dist/plugin.wasm").unwrap(),
        vec!["plugin", "digest", "dist/plugin.wasm"]
    );
    assert!(build_plugin_check_args("file:///tmp/proj").is_err());
    assert!(build_plugin_digest_args("http://x/plugin.wasm").is_err());

    let mut bad = default_index_input("keyring");
    bad.index = "https://example.com/index.json".into();
    assert!(validate_index_input(&bad).is_err());
    let mut bad = default_index_input("keyring");
    bad.revocations = "file:///tmp/rev.json".into();
    assert!(validate_index_input(&bad).is_err());
    let mut bad = default_index_input("keyring");
    bad.state = "env:STATE".into();
    assert!(validate_index_input(&bad).is_err());
    let mut bad = default_index_input("keyring");
    bad.trust_root = "".into();
    assert!(validate_index_input(&bad).is_err());

    // 独立密钥：同 keyring 档案 / 同 env 变量拒绝；CLI 缺省档案名不同则允许
    let mut bad = default_index_input("keyring");
    bad.trust_root = "keyring:shared".into();
    bad.revocations_trust_root = "keyring:shared".into();
    let err = validate_index_input(&bad).unwrap_err();
    assert!(err.contains("E_PLUGIN_0011"), "{err}");
    let mut bad = default_index_input("keyring");
    bad.trust_root = "env:SAME_VAR".into();
    bad.revocations_trust_root = "env:SAME_VAR".into();
    assert!(validate_index_input(&bad).is_err());
    let mut ok = default_index_input("keyring");
    ok.trust_root = "keyring".into();
    ok.revocations_trust_root = "keyring".into();
    assert!(validate_index_input(&ok).is_ok());
    let mut ok = default_index_input("keyring");
    ok.trust_root = "keyring:same".into();
    ok.revocations_trust_root = "vault:same".into();
    assert!(validate_index_input(&ok).is_ok());

    let index = IndexInput {
        index: "idx.json".into(),
        index_signature: "idx.json.asc".into(),
        revocations: "rev.json".into(),
        revocations_signature: "rev.json.asc".into(),
        trust_root: "keyring:idx".into(),
        revocations_trust_root: "keyring:rev".into(),
        state: ".state".into(),
    };
    let add = build_plugin_add_args(&AddInstallInput {
        spec: " dev.polypack.example@0.1.0 ".into(),
        index: index.clone(),
        publisher_key: "keyring:pub".into(),
    })
    .unwrap();
    assert_eq!(
        add,
        vec![
            "plugin",
            "add",
            "dev.polypack.example@0.1.0",
            "--index",
            "idx.json",
            "--index-signature",
            "idx.json.asc",
            "--revocations",
            "rev.json",
            "--revocations-signature",
            "rev.json.asc",
            "--trust-root",
            "keyring:idx",
            "--revocations-trust-root",
            "keyring:rev",
            "--state",
            ".state",
            "--publisher-key",
            "keyring:pub",
        ]
    );
    let search = build_plugin_search_args(
        "",
        &IndexInput {
            index: "idx.json".into(),
            index_signature: String::new(),
            revocations: String::new(),
            revocations_signature: String::new(),
            trust_root: "env:IDX_KEY".into(),
            revocations_trust_root: "env:REV_KEY".into(),
            state: String::new(),
        },
    )
    .unwrap();
    assert_eq!(
        search,
        vec![
            "plugin",
            "search",
            "",
            "--index",
            "idx.json",
            "--trust-root",
            "env:IDX_KEY",
            "--revocations-trust-root",
            "env:REV_KEY",
        ]
    );
    assert!(build_plugin_search_args("q", &index_with_url()).is_err());
    let mut bad = IndexInput {
        index: "idx.json".into(),
        ..index.clone()
    };
    bad.index = "http://x/idx.json".into();
    assert!(
        build_plugin_add_args(&AddInstallInput {
            spec: "dev.a.b".into(),
            index: bad,
            publisher_key: "keyring:pub".into(),
        })
        .is_err()
    );
}

fn index_with_url() -> IndexInput {
    IndexInput {
        index: "http://example.com/index.json".into(),
        ..default_index_input("keyring")
    }
}

#[test]
fn index_path_resolution_and_missing_file_errors() {
    let dir = TempDir::new("index");
    let state = default_index_input("keyring");
    let input = IndexInput {
        index: dir.path.to_string_lossy().to_string(),
        trust_root: "keyring:idx".into(),
        revocations_trust_root: "keyring:rev".into(),
        ..state.clone()
    };
    let paths = resolve_index_paths(&input, Path::new("/unused"));
    assert_eq!(paths.index, dir.path.join("index.json"));
    assert_eq!(paths.index_signature, dir.path.join("index.json.asc"));
    assert_eq!(paths.revocations, dir.path.join("revocations.json"));
    assert_eq!(
        paths.revocations_signature,
        dir.path.join("revocations.json.asc")
    );
    let err = check_index_files(&input, Path::new("/unused")).unwrap_err();
    assert!(err.contains("缺少索引文件"), "{err}");

    std::fs::write(paths.index.as_path(), "{}").unwrap();
    let err = check_index_files(&input, Path::new("/unused")).unwrap_err();
    assert!(err.contains("缺少索引签名文件"), "{err}");
    std::fs::write(&paths.index_signature, "sig").unwrap();
    let err = check_index_files(&input, Path::new("/unused")).unwrap_err();
    assert!(err.contains("缺少吊销快照文件"), "{err}");
    std::fs::write(&paths.revocations, "{}").unwrap();
    let err = check_index_files(&input, Path::new("/unused")).unwrap_err();
    assert!(err.contains("缺少吊销快照签名文件"), "{err}");
    std::fs::write(&paths.revocations_signature, "sig").unwrap();
    assert_eq!(
        check_index_files(&input, Path::new("/unused")).unwrap(),
        paths
    );

    // 相对索引路径基于给定 base 解析
    let rel = IndexInput {
        index: "idx/index.json".into(),
        revocations: "revs.json".into(),
        ..default_index_input("keyring")
    };
    let resolved = resolve_index_paths(&rel, &dir.path);
    assert_eq!(resolved.index, dir.path.join("idx/index.json"));
    assert_eq!(resolved.revocations, dir.path.join("revs.json"));
}

#[test]
fn event_parsers_cover_all_plugin_events_and_fallback_failures() {
    let events = vec![
        json!({"event":"plugin-new","id":"my-plugin","dir":"/tmp/my-plugin","files":["Cargo.toml","src/lib.rs"]}),
        json!({"event":"plugin-check","dir":"/tmp/p","files_ok":true,"wit_synced":false,"artifact":false}),
        json!({"event":"plugin-digest","path":"/tmp/a.wasm","digest":"blake3-abc"}),
        json!({"event":"plugin_add","id":"dev.a.b","version":"1.0.0","path":"/s/plugins/dev.a.b/1.0.0/plugin.wasm","entry":"/s/plugins/dev.a.b/1.0.0/entry.json","sri":"blake3-abc","publisher":"ed25519:key","index_sequence":7}),
        json!({"event":"plugin_search","query":"","index_sequence":7,"results":[{"id":"dev.a.b","name":"AB","summary":"S","version":"1.0.0","sri":"blake3-abc","publisher":"ed25519:key","publisher_name":"Acme"}]}),
        json!({"event":"warning","message":"dist/plugin.wasm 不存在"}),
        json!({"event":"future-event","x":1}),
    ];
    let parsed = parse_plugin_events(&events);
    assert_eq!(parsed.new.as_ref().unwrap().files.len(), 2);
    let check = parsed.check.as_ref().unwrap();
    assert!(check.files_ok && !check.wit_synced && !check.artifact && check.digest.is_none());
    assert_eq!(parsed.digest.as_ref().unwrap().digest, "blake3-abc");
    let add = parsed.add.as_ref().unwrap();
    assert_eq!(add.index_sequence, 7);
    assert_eq!(add.publisher, "ed25519:key");
    let search = parsed.search.as_ref().unwrap();
    assert_eq!(search.index_sequence, 7);
    assert_eq!(search.results[0].publisher_name, "Acme");
    assert_eq!(parsed.warnings, vec!["dist/plugin.wasm 不存在"]);
    assert_eq!(parsed.other, 1);
    assert!(parsed.failure.is_none());

    let failed = parse_plugin_events(&[json!({
        "event":"failed","command":"plugin add","code":"E_PLUGIN_0011","message":"revocation 签名密钥与索引相同","hint":"用独立密钥重签吊销快照"
    })]);
    let failure = failed.failure.unwrap();
    assert_eq!(failure.code.as_deref(), Some("E_PLUGIN_0011"));
    assert_eq!(failure.hint.as_deref(), Some("用独立密钥重签吊销快照"));

    let outcome = |success, code, stderr: &str, cancelled| StreamOutcome {
        success,
        code,
        stderr: stderr.into(),
        cancelled,
    };
    let ok = finish_plugin_events(outcome(true, Some(0), "", false), &events[3..4]);
    assert!(ok.ok() && ok.failure.is_none());
    assert_eq!(ok.events.add.as_ref().unwrap().id, "dev.a.b");

    let bad_event = finish_plugin_events(
        outcome(true, Some(0), "", false),
        &[
            json!({"event":"failed","command":"plugin check","code":"E_INIT_0001","message":"WIT 不同步"}),
        ],
    );
    assert!(!bad_event.ok());
    assert_eq!(
        bad_event.failure.as_ref().unwrap().code.as_deref(),
        Some("E_INIT_0001")
    );

    let fallback = finish_plugin_events(
        outcome(
            false,
            Some(1),
            "[polypack::E_PLUGIN_0004] 索引签名无效\n",
            false,
        ),
        &[],
    );
    assert!(!fallback.ok());
    let failure = fallback.failure.unwrap();
    assert_eq!(failure.code.as_deref(), Some("polypack::E_PLUGIN_0004"));
    assert!(failure.message.contains("索引签名无效"));

    let no_stderr = finish_plugin_events(outcome(false, Some(2), "  ", false), &[]);
    let failure = no_stderr.failure.unwrap();
    assert!(failure.code.is_none());
    assert!(failure.message.contains('2'), "{}", failure.message);

    let cancelled = finish_plugin_events(outcome(false, None, "", true), &[]);
    assert!(cancelled.cancelled && !cancelled.ok() && cancelled.failure.is_none());
}

#[test]
fn grant_and_security_explanations_and_confirmations() {
    let default = Grants::default();
    let zh = explain_grants(&default, "zh");
    assert!(zh.contains("默认无文件、无网络"), "{zh}");
    assert!(zh.contains("只读目录：未授权"), "{zh}");
    let en = explain_grants(&default, "en");
    assert!(
        en.contains("No filesystem or network access by default"),
        "{en}"
    );
    assert!(grants_summary(&default, "zh").contains("无授权"));

    let after = Grants {
        fs_read: vec!["assets".into()],
        fs_write: vec!["data".into()],
        net: vec!["api.example.com".into(), "files.example.com:8443".into()],
    };
    let explain = explain_grants(&after, "zh");
    assert!(
        explain.contains("api.example.com（仅默认端口 http 80 / https 443）"),
        "{explain}"
    );
    assert!(
        explain.contains("files.example.com:8443（仅该端口）"),
        "{explain}"
    );
    assert_eq!(grants_summary(&after, "zh"), "只读 1 · 可写 1 · 出网 2");
    assert_eq!(grants_summary(&after, "en"), "read 1 · write 1 · net 2");

    assert_eq!(
        grant_changes(&default, &after),
        vec![
            "+ fs_read: assets".to_string(),
            "+ fs_write: data".to_string(),
            "+ net: api.example.com".to_string(),
            "+ net: files.example.com:8443".to_string(),
        ]
    );
    assert_eq!(
        grant_changes(&after, &default),
        vec![
            "- fs_read: assets".to_string(),
            "- fs_write: data".to_string(),
            "- net: api.example.com".to_string(),
            "- net: files.example.com:8443".to_string(),
        ]
    );
    let confirm = grant_confirmation("zh", &default, &after);
    assert!(confirm.contains("授权变更"), "{confirm}");
    assert!(confirm.contains("+ fs_read: assets"), "{confirm}");
    assert!(confirm.contains("默认无文件、无网络"), "{confirm}");
    let none = grant_confirmation("en", &after, &after);
    assert!(none.contains("No grant changes."), "{none}");

    let dir = TempDir::new("grants");
    std::fs::create_dir_all(dir.path.join("assets")).unwrap();
    let missing = missing_grant_dirs(&dir.path, &after);
    assert_eq!(missing, vec!["data".to_string()]);
    std::fs::create_dir_all(dir.path.join("data")).unwrap();
    assert!(missing_grant_dirs(&dir.path, &after).is_empty());

    let snippet = "[[plugins]]\nid = \"dev.a.b\"\n";
    let add = add_confirmation("zh", snippet, &default);
    assert!(add.contains(snippet), "{add}");
    assert!(add.contains("默认无文件、无网络"), "{add}");

    let sec = security_confirmation("zh", "old.sig", "new.sig", "keyring:a", "");
    assert!(sec.contains("old.sig → new.sig"), "{sec}");
    assert!(sec.contains("keyring:a → 未配置"), "{sec}");
    assert!(sec.contains("E_PLUGIN_0008"), "{sec}");

    let entry = |sig: Option<&str>, root: Option<TrustRootRef>| PluginConfigEntry {
        id: "dev.a.b".into(),
        path: "plugins/a.wasm".into(),
        sri: None,
        signature: sig.map(str::to_string),
        trust_root: root,
        grants: Grants::default(),
    };
    let paired = entry(
        Some("plugins/a.sig"),
        Some(TrustRootRef {
            name: "plugin-trust-root".into(),
            source: TrustSource::Keyring,
        }),
    );
    let summary = security_summary(&paired, "zh");
    assert!(summary.contains("plugins/a.sig"), "{summary}");
    assert!(summary.contains("keyring:plugin-trust-root"), "{summary}");
    assert!(security_summary(&entry(None, None), "zh").contains("未配置"));
    assert!(security_summary(&entry(Some("plugins/a.sig"), None), "zh").contains("E_PLUGIN_0008"));
}

#[test]
fn parse_plugins_text_reports_shape_errors() {
    assert!(parse_plugins_text("schema = 1\n").unwrap().is_empty());
    assert!(parse_plugins_text("plugins = [1]\n").is_err());
    let coerced = parse_plugins_text("[[plugins]]\nid = 3\n").unwrap();
    assert_eq!(coerced[0].id, "");
    assert!(parse_plugins_text("[[plugins]]\nid = \"a\"\nfs_read = 1\n").is_err());
    assert!(
        parse_plugins_text("[[plugins]]\nid = \"a\"\ntrust_root = { name = \"p\" }\n").is_err()
    );
    assert!(
        parse_plugins_text(
            "[[plugins]]\nid = \"a\"\ntrust_root = { name = \"p\", source = \"bogus\" }\n"
        )
        .is_err()
    );
    let parsed = parse_plugins_text(
        "[[plugins]]\nid = \"a\"\ntrust_root = { name = \"p\", source = \"vault\" }\n",
    )
    .unwrap();
    assert_eq!(
        parsed[0].trust_root,
        Some(TrustRootRef {
            name: "p".into(),
            source: TrustSource::Vault
        })
    );
}
