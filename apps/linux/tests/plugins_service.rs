use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use polypack_gui_gtk::plugins::{
    AddPluginInput, Grants, TrustRootRef, TrustSource, add_plugin, format_credential_ref,
    line_diff, normalize_security, parse_credential_ref, parse_plugin_spec, parse_plugins_text,
    preview_add_snippet, read_plugins, remove_plugin, trust_root_snippet, update_grants,
    update_security, valid_config_plugin_id, valid_index_plugin_id, valid_new_plugin_id,
    validate_add_input, validate_grants, validate_local_path, validate_net_domain,
    validate_profile_name, validate_relative_config_path, validate_trust_root,
};
use polypack_gui_gtk::project_edit::{
    ProjectDoc, SaveError, SaveIssue, ValidationReport, save_validated,
};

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

fn sri() -> String {
    format!("blake3-{}", "a".repeat(64))
}

fn env_root(name: &str, var: &str) -> TrustRootRef {
    TrustRootRef {
        name: name.into(),
        source: TrustSource::Env(var.into()),
    }
}

const SAMPLE: &str = r##"# 顶部注释
schema = 1

# 包信息
[package]
name = "Pax Notes" # 应用名
version = "1.2.3"
extra_unknown = { keep = true }

[unknown_section]
flag = 1

# 插件区注释
[[plugins]]
id = "dev.polypack.audit"
path = "plugins/audit.wasm"
sri = "blake3-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" # 行内注释
fs_read = ["assets"]
custom_key = "keep"
# 条目注释

[[plugins]]
id = "local-tool"
path = "plugins/tool.wasm"
"##;

fn sample_doc() -> ProjectDoc {
    ProjectDoc::from_text(Path::new("/tmp/sample/polypack.toml"), SAMPLE).expect("样例可解析")
}

#[test]
fn parse_entries_and_edits_preserve_comments_and_unknown_keys() {
    let parsed = parse_plugins_text(SAMPLE).expect("可解析");
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].id, "dev.polypack.audit");
    assert_eq!(parsed[0].grants.fs_read, vec!["assets"]);
    assert_eq!(parsed[0].sri.as_deref(), Some(sri().as_str()));
    assert_eq!(parsed[1].id, "local-tool");
    assert!(parsed[1].grants.is_empty());

    let mut doc = sample_doc();
    let input = AddPluginInput {
        id: "dev.polypack.example".into(),
        path: "./plugins/./example.wasm".into(),
        sri: Some(sri()),
        signature: Some("./plugins/example.wasm.sig".into()),
        trust_root: Some(env_root("plugin-trust-root", "TRUST_KEY")),
    };
    add_plugin(&mut doc, &input).unwrap();
    assert!(add_plugin(&mut doc, &input).is_err(), "重复 id 应拒绝");
    let text = doc.to_text();
    for marker in [
        "# 顶部注释",
        "# 包信息",
        "extra_unknown = { keep = true }",
        "[unknown_section]",
        "# 插件区注释",
        "# 行内注释",
        "# 条目注释",
        "custom_key = \"keep\"",
    ] {
        assert!(text.contains(marker), "缺少 {marker}:\n{text}");
    }
    let entries = parse_plugins_text(&text).unwrap();
    assert_eq!(entries.len(), 3);
    let added = &entries[2];
    assert_eq!(added.path, "plugins/example.wasm");
    assert_eq!(added.signature.as_deref(), Some("plugins/example.wasm.sig"));
    let root = added.trust_root.as_ref().unwrap();
    assert_eq!(root.name, "plugin-trust-root");
    assert_eq!(root.source, TrustSource::Env("TRUST_KEY".into()));

    // 仅改目标插件的授权，不动其他条目与未知键
    let grants = Grants {
        fs_read: vec!["assets".into(), "docs".into()],
        fs_write: vec!["data".into()],
        net: vec!["API.Example.com.".into(), "files.example.com:8443".into()],
    };
    update_grants(&mut doc, "dev.polypack.audit", &grants).unwrap();
    let text = doc.to_text();
    assert!(text.contains("custom_key = \"keep\""));
    assert!(text.contains("# 条目注释"));
    assert!(text.contains("# 行内注释"));
    let entries = parse_plugins_text(&text).unwrap();
    assert_eq!(entries[0].grants.fs_read, vec!["assets", "docs"]);
    assert_eq!(entries[0].grants.fs_write, vec!["data"]);
    assert_eq!(
        entries[0].grants.net,
        vec!["api.example.com", "files.example.com:8443"]
    );
    assert!(entries[1].grants.is_empty(), "其他条目不受影响");

    // 清空授权：删除三个键，未知键仍在
    update_grants(&mut doc, "dev.polypack.audit", &Grants::default()).unwrap();
    let text = doc.to_text();
    assert!(!text.contains("fs_read"));
    assert!(!text.contains("net ="));
    assert!(text.contains("custom_key = \"keep\""));

    // 安全字段成对更新/清空
    let new_root = TrustRootRef {
        name: "trust-profile".into(),
        source: TrustSource::Keyring,
    };
    update_security(
        &mut doc,
        "local-tool",
        Some("plugins/tool.sig"),
        Some(&new_root),
    )
    .unwrap();
    let entries = parse_plugins_text(&doc.to_text()).unwrap();
    assert_eq!(entries[1].signature.as_deref(), Some("plugins/tool.sig"));
    assert_eq!(
        entries[1].trust_root.as_ref().unwrap().name,
        "trust-profile"
    );
    let err = update_security(&mut doc, "local-tool", Some("plugins/tool.sig"), None).unwrap_err();
    assert!(err.contains("E_PLUGIN_0008"), "{err}");
    update_security(&mut doc, "local-tool", None, None).unwrap();
    let entries = parse_plugins_text(&doc.to_text()).unwrap();
    assert!(entries[1].signature.is_none() && entries[1].trust_root.is_none());

    // 移除条目：只删目标，注释/其他条目保留；删最后一条时移除空 plugins 键
    remove_plugin(&mut doc, "dev.polypack.audit").unwrap();
    let text = doc.to_text();
    assert!(!text.contains("dev.polypack.audit"));
    assert!(!text.contains("custom_key"));
    assert!(text.contains("local-tool"));
    assert!(text.contains("[unknown_section]"));
    remove_plugin(&mut doc, "local-tool").unwrap();
    let text = doc.to_text();
    assert!(text.contains("dev.polypack.example"), "{text}");
    remove_plugin(&mut doc, "dev.polypack.example").unwrap();
    let text = doc.to_text();
    assert!(!text.contains("[[plugins]]"), "{text}");
    assert!(!text.contains("plugins ="), "{text}");
    assert!(text.contains("# 顶部注释"));
    assert!(text.contains("[unknown_section]"));
    assert!(remove_plugin(&mut doc, "missing").is_err());
}

#[test]
fn non_aot_plugins_and_bad_inputs_are_rejected() {
    let mut doc = ProjectDoc::from_text(
        Path::new("/tmp/p/polypack.toml"),
        "schema = 1\nplugins = []\n",
    )
    .unwrap();
    let input = AddPluginInput {
        id: "local-tool".into(),
        path: "plugins/tool.wasm".into(),
        sri: None,
        signature: None,
        trust_root: None,
    };
    assert!(add_plugin(&mut doc, &input).is_err());
    assert!(update_grants(&mut doc, "local-tool", &Grants::default()).is_err());
    assert!(remove_plugin(&mut doc, "local-tool").is_err());

    for bad in [
        AddPluginInput {
            id: "Bad_Id".into(),
            ..input.clone()
        },
        AddPluginInput {
            id: "".into(),
            ..input.clone()
        },
        AddPluginInput {
            path: "../escape.wasm".into(),
            ..input.clone()
        },
        AddPluginInput {
            path: "/abs/plugin.wasm".into(),
            ..input.clone()
        },
        AddPluginInput {
            sri: Some("blake3-short".into()),
            ..input.clone()
        },
        AddPluginInput {
            signature: Some("plugins/x.sig".into()),
            ..input.clone()
        },
    ] {
        assert!(validate_add_input(&bad).is_err(), "应拒绝: {bad:?}");
    }
    let sri_ok = AddPluginInput {
        sri: Some(sri()),
        ..input
    };
    assert!(validate_add_input(&sri_ok).is_ok());
}

#[test]
fn id_path_domain_and_spec_validation_mirror_cli() {
    assert!(valid_new_plugin_id("my-plugin-2"));
    assert!(!valid_new_plugin_id("-bad"));
    assert!(!valid_new_plugin_id("bad-"));
    assert!(!valid_new_plugin_id("bad--x"));
    assert!(!valid_new_plugin_id("Upper"));
    assert!(!valid_new_plugin_id(""));
    assert!(!valid_new_plugin_id(&"a".repeat(65)));
    assert!(valid_index_plugin_id("dev.polypack.example"));
    assert!(!valid_index_plugin_id("nodot"));
    assert!(!valid_index_plugin_id("dev.-bad"));
    assert!(!valid_index_plugin_id("dev..x"));
    assert!(valid_config_plugin_id("local-tool"));
    assert!(valid_config_plugin_id("dev.polypack.example"));

    assert_eq!(
        parse_plugin_spec(" dev.a.b@1.2.3 ").unwrap(),
        ("dev.a.b".into(), Some("1.2.3".into()))
    );
    assert_eq!(
        parse_plugin_spec("dev.a.b").unwrap(),
        ("dev.a.b".into(), None)
    );
    assert!(parse_plugin_spec("dev.a.b@").is_err());
    assert!(parse_plugin_spec("dev.a.b@1 2").is_err());
    assert!(parse_plugin_spec("local-tool").is_err());
    assert!(parse_plugin_spec("").is_err());

    assert_eq!(
        validate_relative_config_path("./plugins/./x.wasm", "路径").unwrap(),
        "plugins/x.wasm"
    );
    assert_eq!(
        validate_relative_config_path("a/../b", "路径").unwrap(),
        "b"
    );
    for bad in [
        "/abs",
        "../up",
        "a/../../b",
        "http://x/y",
        "file:x",
        ".",
        "",
    ] {
        assert!(
            validate_relative_config_path(bad, "路径").is_err(),
            "应拒绝路径 {bad:?}"
        );
    }
    for url in [
        "http://example.com/i.json",
        "https://x/i.json",
        "file:///tmp/i.json",
    ] {
        assert!(validate_local_path(url, "索引路径").is_err(), "{url}");
    }
    assert_eq!(
        validate_local_path(" /tmp/i.json ", "索引路径").unwrap(),
        "/tmp/i.json"
    );

    assert_eq!(
        validate_net_domain(" API.Example.com. ").unwrap(),
        "api.example.com"
    );
    assert_eq!(
        validate_net_domain("api.example.com:8443").unwrap(),
        "api.example.com:8443"
    );
    for bad in ["", "http://x", "a b", ".bad", "h:abc", "h:70000", "h:0"] {
        assert!(validate_net_domain(bad).is_err(), "应拒绝域名 {bad:?}");
    }
    let grants = validate_grants(&Grants {
        fs_read: vec!["./assets/".into(), "assets".into(), "".into()],
        fs_write: vec!["data".into()],
        net: vec!["API.example.com".into(), "api.example.com".into()],
    })
    .unwrap();
    assert_eq!(grants.fs_read, vec!["assets"]);
    assert_eq!(grants.net, vec!["api.example.com"]);
    assert!(
        validate_grants(&Grants {
            net: vec!["http://x".into()],
            ..Grants::default()
        })
        .is_err()
    );
}

#[test]
fn trust_root_refs_pairing_and_reserved_profiles() {
    assert_eq!(
        parse_credential_ref("keyring", "plugin-trust-root").unwrap(),
        TrustRootRef {
            name: "plugin-trust-root".into(),
            source: TrustSource::Keyring
        }
    );
    let key = parse_credential_ref("keyring:my-profile", "x").unwrap();
    assert_eq!(key.name, "my-profile");
    assert_eq!(format_credential_ref(&key), "keyring:my-profile");
    let vault = parse_credential_ref("vault:team", "x").unwrap();
    assert_eq!(vault.source, TrustSource::Vault);
    assert_eq!(format_credential_ref(&vault), "vault:team");
    let env = parse_credential_ref("env:PLUGIN_KEY_1", "plugin-trust-root").unwrap();
    assert_eq!(env.name, "plugin-trust-root");
    assert_eq!(env.source, TrustSource::Env("PLUGIN_KEY_1".into()));
    assert_eq!(format_credential_ref(&env), "env:PLUGIN_KEY_1");
    for bad in [
        "",
        "env:",
        "env:bad-name",
        "keyring:bad name",
        "bogus",
        "file:x",
    ] {
        assert!(
            parse_credential_ref(bad, "plugin-trust-root").is_err(),
            "{bad:?}"
        );
    }
    assert!(parse_credential_ref("keyring", "vault-token").is_err());
    assert!(validate_profile_name("vault-token").is_err());
    assert!(validate_profile_name("polypack-probe").is_err());
    assert_eq!(validate_profile_name("ok.name-1_2").unwrap(), "ok.name-1_2");
    assert!(validate_trust_root(&env_root("ok", "BAD-NAME")).is_err());

    let pair = normalize_security(None, None).unwrap();
    assert_eq!(pair, (None, None));
    let (sig, root) =
        normalize_security(Some("./plugins/a.sig"), Some(&env_root("p", "TRUST_VAR"))).unwrap();
    assert_eq!(sig.as_deref(), Some("plugins/a.sig"));
    assert_eq!(root, Some(env_root("p", "TRUST_VAR")));
    let err = normalize_security(Some("plugins/a.sig"), None).unwrap_err();
    assert!(err.contains("E_PLUGIN_0008"), "{err}");
    let err = normalize_security(None, Some(&env_root("p", "TRUST_VAR"))).unwrap_err();
    assert!(err.contains("E_PLUGIN_0008"), "{err}");

    let snippet = trust_root_snippet(&env_root("p", "TRUST_VAR"));
    assert!(snippet.contains("source = { env = { variable = \"TRUST_VAR\" } }"));
    let snippet = trust_root_snippet(&TrustRootRef {
        name: "p".into(),
        source: TrustSource::Vault,
    });
    assert!(snippet.contains("source = \"vault\""));
}

#[test]
fn preview_snippet_is_valid_and_matches_added_entry() {
    let input = AddPluginInput {
        id: "dev.polypack.example".into(),
        path: "plugins/example.wasm".into(),
        sri: Some(sri()),
        signature: Some("plugins/example.sig".into()),
        trust_root: Some(env_root("plugin-trust-root", "TRUST_KEY")),
    };
    let snippet = preview_add_snippet(&input).unwrap();
    assert!(snippet.contains("[[plugins]]"), "{snippet}");
    assert!(
        snippet.contains("source = { env = { variable = \"TRUST_KEY\" } }"),
        "{snippet}"
    );
    let parsed = parse_plugins_text(&snippet).unwrap();
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].id, "dev.polypack.example");
    assert_eq!(
        parsed[0].trust_root,
        Some(env_root("plugin-trust-root", "TRUST_KEY"))
    );
    // 预览片段可直接写入空配置并被读回
    let entries = parse_plugins_text(&format!("schema = 1\n\n{snippet}")).unwrap();
    assert_eq!(entries[0].path, "plugins/example.wasm");
}

#[test]
fn line_diff_only_shows_changed_block() {
    let before = sample_doc().to_text();
    assert!(line_diff(&before, &before).is_empty());
    let mut doc = sample_doc();
    let input = AddPluginInput {
        id: "dev.polypack.extra".into(),
        path: "plugins/extra.wasm".into(),
        sri: None,
        signature: None,
        trust_root: None,
    };
    add_plugin(&mut doc, &input).unwrap();
    let diff = line_diff(&before, &doc.to_text());
    assert!(diff.contains("+ [[plugins]]"), "{diff}");
    assert!(diff.contains("+ id = \"dev.polypack.extra\""), "{diff}");
    assert!(!diff.contains("- "), "只有新增不应有删除行:\n{diff}");
    remove_plugin(&mut doc, "dev.polypack.extra").unwrap();
    assert!(line_diff(&before, &doc.to_text()).is_empty());
    assert!(line_diff("a\nb\nc\n", "a\nB\nc\n").contains("  a\n- b\n+ B\n  c"));
}

#[test]
fn save_gate_blocks_invalid_plugin_edit_and_writes_valid_candidate() {
    let dir = TempDir::new("gate");
    let config = dir.path.join("polypack.toml");
    let original = "# 顶部注释\nschema = 1\n\n[package]\nname = \"p\"\n";
    std::fs::write(&config, original).unwrap();
    let mut doc = ProjectDoc::load(&config).unwrap();
    let input = AddPluginInput {
        id: "dev.polypack.audit".into(),
        path: "plugins/audit.wasm".into(),
        sri: Some(sri()),
        signature: None,
        trust_root: None,
    };
    add_plugin(&mut doc, &input).unwrap();
    let candidate = doc.to_text();

    let err = save_validated(&config, &candidate, |temp| {
        assert_eq!(std::fs::read_to_string(temp).unwrap(), candidate);
        Ok(ValidationReport::Invalid(vec![SaveIssue {
            code: "E_PLUGIN_0008".into(),
            message: "signature 与 trust_root 必须成对".into(),
            hint: Some("同时配置 signature 与 trust_root".into()),
        }]))
    })
    .unwrap_err();
    assert!(matches!(err, SaveError::Invalid(_)));
    assert_eq!(std::fs::read_to_string(&config).unwrap(), original);

    save_validated(&config, &candidate, |_| Ok(ValidationReport::Valid)).unwrap();
    let text = std::fs::read_to_string(&config).unwrap();
    assert!(text.contains("# 顶部注释"), "{text}");
    assert!(text.contains("[[plugins]]"), "{text}");
    let entries = read_plugins(&config).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].id, "dev.polypack.audit");
    assert_eq!(entries[0].sri.as_deref(), Some(sri().as_str()));
}
