//! 凭据服务层测试：钥匙串状态、档案目录/来源状态、Vault token 保存。

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use base64::Engine as _;
use serde_json::json;

use polypack_gui_gtk::publish::{CredentialError, credential_env_for, load_credential_env};

use polypack_gui_gtk::credentials::fields::CredentialKind;
use polypack_gui_gtk::credentials::keyring::{
    KeyringAvailability, KeyringBackend, KeyringError, MemoryKeyring, SystemKeyring,
    VAULT_TOKEN_ACCOUNT,
};
use polypack_gui_gtk::credentials::payload::{FieldValue, build_payload};
use polypack_gui_gtk::credentials::vault::{ENV_VAULT_ADDR, ENV_VAULT_CACERT};
use polypack_gui_gtk::credentials::{
    BUILTIN_SIGNING_PROFILES, ConfigRef, EnvState, PLUGIN_TRUST_PROFILE, PUBLISH_PROFILES,
    ProfileRow, ProfileStatus, RefSource, collect_profiles, inspect_keyring_with,
    keyring_error_text, row_status, save_vault_token, test_read, test_read_ok_text,
    vault_token_present,
};
use polypack_gui_gtk::project::open_config;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "polypack-gtk-cred-{tag}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("临时目录可创建");
        Self { path }
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.path.join(name);
        std::fs::write(&path, text).expect("写测试文件");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn env_map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
        .collect()
}

fn valid_android_payload() -> String {
    let values = BTreeMap::from([
        (
            "keystore".to_string(),
            FieldValue::FileBytes(b"fake-keystore-bytes".to_vec()),
        ),
        (
            "store_password".to_string(),
            FieldValue::Text("fake-store-pw".to_string()),
        ),
    ]);
    build_payload(CredentialKind::AndroidKeystore, &values).unwrap()
}

#[test]
fn keyring_status_mapping_with_memory_backend() {
    let backend = MemoryKeyring::new();
    let unavailable = KeyringAvailability::Unavailable("no secret service".to_string());
    assert_eq!(
        inspect_keyring_with(&unavailable, &backend, "android-keystore", "zh"),
        ProfileStatus::Unreadable("no secret service".to_string())
    );
    assert_eq!(
        inspect_keyring_with(
            &KeyringAvailability::Available,
            &backend,
            "android-keystore",
            "zh"
        ),
        ProfileStatus::Unconfigured
    );
    backend.insert("android-keystore", "garbage-payload");
    let bad = inspect_keyring_with(
        &KeyringAvailability::Available,
        &backend,
        "android-keystore",
        "zh",
    );
    assert!(
        matches!(bad, ProfileStatus::Unreadable(_)),
        "坏载荷应为无法读取"
    );
    backend.insert("android-keystore", &valid_android_payload());
    assert_eq!(
        inspect_keyring_with(
            &KeyringAvailability::Available,
            &backend,
            "android-keystore",
            "zh"
        ),
        ProfileStatus::Available
    );
    backend.set_error_on_get(Some("dbus down".to_string()));
    assert_eq!(
        inspect_keyring_with(
            &KeyringAvailability::Available,
            &backend,
            "android-keystore",
            "zh"
        ),
        ProfileStatus::Unreadable("dbus down".to_string())
    );
    assert_eq!(test_read_ok_text("zh"), "可用于签名");
    assert_eq!(test_read_ok_text("en"), "Usable for signing");
    assert_eq!(ProfileStatus::Available.key(), "signing.status_available");
    assert_eq!(ProfileStatus::Unconfigured.label("en"), "Not configured");
    assert_eq!(ProfileStatus::Unreadable("x".into()).reason(), Some("x"));
}

#[test]
fn test_read_and_vault_token_with_memory_backend() {
    let backend = MemoryKeyring::new();
    assert_eq!(
        test_read(&backend, "android-keystore"),
        Err(polypack_gui_gtk::credentials::TestReadError::NotFound)
    );
    backend.insert("android-keystore", &valid_android_payload());
    assert_eq!(
        test_read(&backend, "android-keystore").unwrap(),
        CredentialKind::AndroidKeystore
    );
    backend.insert("wechat-x", "bad");
    let err = test_read(&backend, "wechat-x").unwrap_err();
    assert!(err.text("zh").contains("base64(JSON)"));
    let unavailable = MemoryKeyring::unavailable("service down");
    let err = test_read(&unavailable, "android-keystore").unwrap_err();
    assert!(err.text("zh").contains("service down"));
    assert!(keyring_error_text(&KeyringError::NotFound, "zh").contains("没有"));
    assert!(
        keyring_error_text(&KeyringError::Unavailable("x".into()), "en").contains("unavailable")
    );

    assert!(matches!(
        save_vault_token(&backend, "   "),
        Err(KeyringError::Other(_))
    ));
    assert!(!vault_token_present(&backend));
    save_vault_token(&backend, " fake-vault-token ").unwrap();
    assert_eq!(
        backend.value(VAULT_TOKEN_ACCOUNT).as_deref(),
        Some("fake-vault-token")
    );
    assert!(vault_token_present(&backend));
    backend.delete(VAULT_TOKEN_ACCOUNT).unwrap();
    assert!(!vault_token_present(&backend));
}

#[test]
fn live_system_keyring_test_skips_when_unavailable() {
    let backend = SystemKeyring;
    if let KeyringAvailability::Unavailable(reason) = backend.probe() {
        eprintln!("跳过 live keyring 测试：{reason}");
        return;
    }
    let account = format!("polypack-gui-test-missing-{}", std::process::id());
    assert!(backend.delete(&account).is_ok());
}

#[test]
fn collect_profiles_merges_builtins_publish_saved_and_config_refs() {
    let rows = collect_profiles(None, &[]);
    assert_eq!(
        rows.len(),
        BUILTIN_SIGNING_PROFILES.len() + 1 + PUBLISH_PROFILES.len()
    );
    for name in BUILTIN_SIGNING_PROFILES {
        let row = rows.iter().find(|row| row.name == name).unwrap();
        assert!(row.builtin);
        if name != "apple-codesign" {
            assert!(row.keyring_actions(), "{name} 应提供钥匙串操作");
            assert!(row.default_kind.is_some());
        }
    }
    let apple = rows
        .iter()
        .find(|row| row.name == "apple-codesign")
        .unwrap();
    assert!(apple.guidance_only());
    assert!(!apple.keyring_actions(), "Apple 仅引导，不提供钥匙串操作");
    let plugin = rows
        .iter()
        .find(|row| row.name == PLUGIN_TRUST_PROFILE)
        .unwrap();
    assert_eq!(plugin.default_kind, Some(CredentialKind::TrustRoot));
    assert!(plugin.build_targets.is_empty());
    for (profile, env_name) in PUBLISH_PROFILES {
        let row = rows.iter().find(|row| row.name == profile).unwrap();
        assert!(row.is_publish());
        assert_eq!(row.publish_env.as_deref(), Some(env_name));
    }
    let android = rows
        .iter()
        .find(|row| row.name == "android-keystore")
        .unwrap();
    assert!(android.build_targets.contains(&"android".to_string()));
    assert!(android.build_requires_keychain(&ProfileStatus::Unconfigured));
    assert!(!android.build_requires_keychain(&ProfileStatus::Available));
    assert!(!plugin.build_requires_keychain(&ProfileStatus::Unconfigured));

    let saved = vec![
        "custom-one".to_string(),
        "bad name".to_string(),
        "vault-token".to_string(),
        "custom-one".to_string(),
    ];
    let rows = collect_profiles(None, &saved);
    let custom: Vec<_> = rows.iter().filter(|row| row.name == "custom-one").collect();
    assert_eq!(custom.len(), 1);
    assert!(!custom[0].builtin && custom[0].saved);
    assert!(
        rows.iter()
            .all(|row| row.name != "bad name" && row.name != "vault-token")
    );
}

#[test]
fn collect_profiles_reads_project_refs_and_filters_declared_targets() {
    let dir = TempDir::new("project");
    let config = dir.write(
        "polypack.toml",
        r#"[package]
name = "demo"

[targets]
linux = {}
android = {}

[[plugins]]
name = "corp"
[plugins.trust_root]
name = "corp-vault"
source = "vault"
"#,
    );
    let opened = open_config(&config).expect("打开配置");
    let rows = collect_profiles(Some(&opened), &[]);
    let linux = rows
        .iter()
        .find(|row| row.name == "linux-repo-gpg")
        .unwrap();
    assert_eq!(linux.build_targets, vec!["linux"]);
    let android = rows
        .iter()
        .find(|row| row.name == "android-keystore")
        .unwrap();
    assert_eq!(android.build_targets, vec!["android"]);
    let apple = rows
        .iter()
        .find(|row| row.name == "apple-codesign")
        .unwrap();
    assert!(apple.build_targets.is_empty(), "未声明目标不应列出");
    let trust = rows.iter().find(|row| row.name == "corp-vault").unwrap();
    assert!(!trust.builtin);
    assert_eq!(
        trust.config_refs,
        vec![ConfigRef {
            source: RefSource::Vault
        }]
    );
    assert!(!trust.keyring_actions(), "仅配置引用的档案不给钥匙串操作");
    assert!(!trust.saved);

    let ws_dir = TempDir::new("workspace");
    let ws_config = ws_dir.write("polypack.toml", "[workspace]\nmembers = [\"apps/a\"]\n");
    let workspace = open_config(&ws_config).expect("打开工作区配置");
    let ws_rows = collect_profiles(Some(&workspace), &[]);
    let gpg = ws_rows
        .iter()
        .find(|row| row.name == "linux-repo-gpg")
        .unwrap();
    assert!(gpg.build_targets.contains(&"linux".to_string()));
    assert!(gpg.build_targets.contains(&"ubuntu".to_string()));
}

#[test]
fn row_status_honors_effective_sources() {
    let rows = collect_profiles(None, &[]);
    let find = |name: &str| rows.iter().find(|row| row.name == name).unwrap().clone();
    let android = find("android-keystore");
    let wechat = find("publish-wechat");
    let apple = find("apple-codesign");

    let env = EnvState::new(
        env_map(&[
            (ENV_VAULT_ADDR, "http://127.0.0.1:8200"),
            ("POLYPACK_WECHAT_CRED", "x"),
        ]),
        false,
    );
    assert_eq!(
        row_status(&android, &ProfileStatus::Unconfigured, &env),
        ProfileStatus::Unconfigured,
        "构建签名只认钥匙串，env 不参与"
    );
    assert_eq!(
        row_status(&android, &ProfileStatus::Available, &env),
        ProfileStatus::Available
    );
    assert_eq!(
        row_status(&wechat, &ProfileStatus::Unconfigured, &env),
        ProfileStatus::Unconfigured,
        "发布凭据由 App 从钥匙串注入 env"
    );
    assert_eq!(
        row_status(&wechat, &ProfileStatus::Available, &env),
        ProfileStatus::Available
    );
    assert_eq!(
        row_status(&apple, &ProfileStatus::Available, &env),
        ProfileStatus::Unconfigured,
        "Apple 公证不走 base64(JSON) 钥匙串档案"
    );

    let env_ref = ProfileRow {
        name: "corp-key".to_string(),
        builtin: false,
        saved: false,
        build_targets: Vec::new(),
        config_refs: vec![ConfigRef {
            source: RefSource::Env("CORP_KEY".to_string()),
        }],
        publish_env: None,
        default_kind: None,
    };
    let empty_env = EnvState::new(BTreeMap::new(), false);
    assert_eq!(
        row_status(&env_ref, &ProfileStatus::Unconfigured, &empty_env),
        ProfileStatus::Unconfigured
    );
    let with_key = EnvState::new(env_map(&[("CORP_KEY", "v")]), false);
    assert_eq!(
        row_status(&env_ref, &ProfileStatus::Unconfigured, &with_key),
        ProfileStatus::Available,
        "trust_root 等可走 env 来源，不依赖钥匙串"
    );

    let vault_ref = ProfileRow {
        name: "corp-vault".to_string(),
        builtin: false,
        saved: false,
        build_targets: Vec::new(),
        config_refs: vec![ConfigRef {
            source: RefSource::Vault,
        }],
        publish_env: None,
        default_kind: None,
    };
    let addr_only = EnvState::new(env_map(&[(ENV_VAULT_ADDR, "http://127.0.0.1:8200")]), false);
    assert_eq!(
        row_status(&vault_ref, &ProfileStatus::Unconfigured, &addr_only),
        ProfileStatus::Unconfigured,
        "缺 Vault token 不算可用"
    );
    let vault_ready = EnvState::new(env_map(&[(ENV_VAULT_ADDR, "http://127.0.0.1:8200")]), true);
    assert!(vault_ready.vault_configured());
    assert_eq!(
        row_status(&vault_ref, &ProfileStatus::Unconfigured, &vault_ready),
        ProfileStatus::Available
    );

    let mixed = ProfileRow {
        name: "mixed".to_string(),
        builtin: false,
        saved: false,
        build_targets: vec!["android".to_string()],
        config_refs: vec![ConfigRef {
            source: RefSource::Env("CORP_KEY".to_string()),
        }],
        publish_env: None,
        default_kind: None,
    };
    assert_eq!(
        row_status(&mixed, &ProfileStatus::Unconfigured, &with_key),
        ProfileStatus::Unconfigured,
        "构建目标仍要求钥匙串可用"
    );
    assert_eq!(
        row_status(&mixed, &ProfileStatus::Available, &empty_env),
        ProfileStatus::Unconfigured
    );
    assert_eq!(
        row_status(&mixed, &ProfileStatus::Available, &with_key),
        ProfileStatus::Available
    );
    assert!(matches!(
        row_status(&mixed, &ProfileStatus::Unreadable("x".into()), &with_key),
        ProfileStatus::Unreadable(_)
    ));
}

#[test]
fn env_state_filters_secret_keys_and_reports_vault_fields() {
    let env = EnvState::new(
        env_map(&[
            ("VAULT_TOKEN", "leak"),
            ("POLYPACK_WECHAT_CRED", "credential-secret"),
            ("HTTP_PROXY", "allowed-name"),
            (ENV_VAULT_ADDR, " http://127.0.0.1:8200 "),
            (ENV_VAULT_CACERT, "/tmp/ca.pem"),
            ("EMPTY_VAR", "   "),
        ]),
        true,
    );
    assert!(!env.env_overrides.contains_key("VAULT_TOKEN"));
    assert_eq!(env.env_value("POLYPACK_WECHAT_CRED"), None);
    assert_eq!(env.env_value("HTTP_PROXY"), Some("allowed-name"));
    assert_eq!(env.vault_addr(), Some("http://127.0.0.1:8200"));
    assert_eq!(env.vault_cacert(), Some("/tmp/ca.pem"));
    assert_eq!(env.env_value("EMPTY_VAR"), None);
    assert!(env.vault_configured());
    let no_token = EnvState::new(env_map(&[(ENV_VAULT_ADDR, "http://x")]), false);
    assert!(!no_token.vault_configured());
}

#[test]
fn publish_credential_preflight_rejects_invalid_payload_without_echo() {
    let payload = |value: serde_json::Value| {
        base64::engine::general_purpose::STANDARD.encode(value.to_string().as_bytes())
    };
    let missing_key = payload(json!({
        "appid": "demo-app-value-11",
        "secret": "demo-secret-value-22"
    }));
    let err = credential_env_for("publish-wechat", &missing_key).expect_err("缺必填字段");
    assert!(matches!(err, CredentialError::InvalidPayload { .. }));
    assert!(err.raw().contains("private_key"), "{}", err.raw());
    let debug = format!("{err:?}");
    for text in [err.raw(), err.guidance("zh"), err.guidance("en"), debug] {
        assert!(!text.contains("demo-secret-value-22"), "{text}");
        assert!(!text.contains("demo-app-value-11"), "{text}");
    }
    let blank_secret = payload(json!({
        "appid": "demo-app",
        "secret": "   ",
        "private_key": "demo-key"
    }));
    let err = credential_env_for("publish-wechat", &blank_secret).expect_err("空 secret");
    assert!(err.raw().contains("secret"), "{}", err.raw());
    assert!(!format!("{err:?}").contains("demo-key"));

    let keyring = MemoryKeyring::new();
    keyring.insert("publish-wechat", &missing_key);
    let err = load_credential_env(&keyring, "publish-wechat").expect_err("钥匙串预检拒绝");
    assert!(matches!(err, CredentialError::InvalidPayload { .. }));
    assert!(!err.guidance("zh").contains("demo-secret-value-22"));
}

#[test]
fn memory_keyring_debug_redacts_stored_payloads() {
    let backend = MemoryKeyring::new();
    backend.insert("publish-wechat", "memory-secret-payload-77");
    let debug = format!("{backend:?}");
    assert!(
        !debug.contains("memory-secret-payload-77"),
        "Debug 不得含载荷：{debug}"
    );
    assert!(
        debug.contains("publish-wechat"),
        "Debug 保留档案名便于排查：{debug}"
    );
}
