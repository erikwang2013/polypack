//! 回执历史、OTA 版本副本/回滚与 Vault 环境注入测试。
//! 全部使用临时目录与虚构占位值（不含任何真实密钥、token 或签名）。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use polypack_gui_gtk::credentials::keyring::{MemoryKeyring, VAULT_TOKEN_ACCOUNT};
use polypack_gui_gtk::release::{
    RELEASE_RECEIPT_SCHEMA_VERSION, RollbackError, VAULT_TOKEN_ENV, VaultEnvError, channel_dir,
    is_vault_ref, list_versions, load_release_receipt, read_release_receipts, refs_need_vault,
    release_receipt_root, repo_kind_display, rollback_selected, rollback_to_latest,
    valid_channel_segment, vault_env_for_refs, version_sig_path, with_vault_env,
};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "polypack-gtk-release-{tag}-{}-{}",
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

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("父目录可创建");
    }
    std::fs::write(path, text).expect("夹具文件可写入");
}

fn receipt_json(
    target: &str,
    version: &str,
    digest: &str,
    runs: u64,
    first_unix: u64,
    last_unix: u64,
) -> String {
    format!(
        r#"{{"schema_version":{RELEASE_RECEIPT_SCHEMA_VERSION},"target":"{target}","version":"{version}","repo":"/tmp/repo","repo_kind":"deb","manifest_digest":"{digest}","artifacts":[{{"name":"app.deb","bytes":42,"digest":"sha256:abc"}}],"runs":{runs},"first_unix":{first_unix},"last_unix":{last_unix}}}"#
    )
}

#[test]
fn reads_receipt_history_newest_first_and_collects_errors() {
    let tmp = TempDir::new("receipts");
    assert_eq!(
        release_receipt_root(&tmp.path),
        tmp.path.join(".polypack").join("release")
    );
    let root = release_receipt_root(&tmp.path);
    write(
        &root.join("debian").join("1.0.0-aaaa.json"),
        &receipt_json("debian", "1.0.0", "aaaa", 1, 100, 100),
    );
    write(
        &root.join("debian").join("1.2.0-bbbb.json"),
        &receipt_json("debian", "1.2.0", "bbbb", 2, 100, 300),
    );
    write(
        &root.join("rpm").join("1.2.0-bbbb.json"),
        &receipt_json("rpm", "1.2.0", "bbbb", 1, 200, 200),
    );
    write(&root.join("debian").join("broken.json"), "{not json");
    write(
        &root.join("debian").join("future.json"),
        r#"{"schema_version":2,"target":"debian","version":"9.9.9"}"#,
    );
    write(&root.join("debian").join("notes.txt"), "ignored");
    let history = read_release_receipts(&tmp.path);
    let digests: Vec<&str> = history
        .records
        .iter()
        .map(|record| record.receipt.manifest_digest.as_str())
        .collect();
    assert_eq!(digests, vec!["bbbb", "bbbb", "aaaa"]);
    assert_eq!(history.records[0].receipt.version, "1.2.0");
    assert_eq!(history.records[2].receipt.version, "1.0.0");
    assert_eq!(history.errors.len(), 2);
    assert!(history.errors.iter().any(|err| err.contains("broken.json")));
    assert!(history.errors.iter().any(|err| err.contains("schema 2")));
    assert_eq!(
        history.records[0].path,
        root.join("debian").join("1.2.0-bbbb.json")
    );
    assert_eq!(history.records[0].receipt.artifacts[0].name, "app.deb");
    assert_eq!(history.records[0].receipt.runs, 2);
    assert_eq!(history.records[0].receipt.last_unix, 300);
}

#[test]
fn read_receipts_missing_root_and_load_errors() {
    let tmp = TempDir::new("receipt-missing");
    let history = read_release_receipts(&tmp.path);
    assert!(history.records.is_empty());
    assert!(history.errors.is_empty());

    let missing = load_release_receipt(&tmp.path.join("nope.json")).expect_err("不存在");
    assert!(missing.contains("回执不可读"));
    let bad = tmp.path.join("bad.json");
    write(&bad, "nope");
    assert!(
        load_release_receipt(&bad)
            .expect_err("坏 JSON")
            .contains("回执解析失败")
    );
    let future = tmp.path.join("future.json");
    write(&future, r#"{"schema_version":9}"#);
    let err = load_release_receipt(&future).expect_err("schema 不支持");
    assert!(err.contains("schema 9"));
}

#[test]
fn receipt_helpers_and_repo_kind_display() {
    assert_eq!(repo_kind_display("tgz"), "pkgsrc (tgz)");
    assert_eq!(repo_kind_display(" deb "), "deb");
    assert_eq!(repo_kind_display("pkgsrc"), "pkgsrc");
}

#[test]
fn lists_versions_sorted_with_latest_and_signatures() {
    let tmp = TempDir::new("ota-list");
    let updates = tmp.path.join("updates");
    let dir = channel_dir(&updates, "stable");
    write(&dir.join("1.0.0.json"), r#"{"version":"1.0.0"}"#);
    write(&dir.join("1.2.0.json"), r#"{"version":"1.2.0"}"#);
    write(&dir.join("1.2.0.json.sig"), "placeholder-signature");
    write(&dir.join("1.10.0.json"), r#"{"version":"1.10.0"}"#);
    write(&dir.join("2.0.0.json"), "not json at all");
    write(&dir.join("latest.json"), r#"{"version":"1.2.0"}"#);
    write(&dir.join("latest.json.sig"), "placeholder-signature");
    write(&dir.join("notes.txt"), "ignored");
    write(&dir.join(".hidden.json"), r#"{"version":"9.9.9"}"#);

    let listed = list_versions(&updates, "stable");
    assert_eq!(listed.channel, "stable");
    assert_eq!(listed.channel_dir, dir);
    assert!(listed.errors.is_empty());
    assert_eq!(listed.latest_manifest, Some(dir.join("latest.json")));
    assert_eq!(listed.latest_version.as_deref(), Some("1.2.0"));
    let labels: Vec<&str> = listed
        .versions
        .iter()
        .map(|version| version.version.as_str())
        .collect();
    assert_eq!(labels, vec!["2.0.0", "1.10.0", "1.2.0", "1.0.0"]);
    let latest = listed
        .versions
        .iter()
        .find(|version| version.version == "1.2.0")
        .expect("1.2.0");
    assert!(latest.is_latest);
    assert!(latest.has_signature);
    assert_eq!(latest.signature, dir.join("1.2.0.json.sig"));
    assert_eq!(latest.bytes, r#"{"version":"1.2.0"}"#.len() as u64);
    let old = listed
        .versions
        .iter()
        .find(|version| version.version == "1.0.0")
        .expect("1.0.0");
    assert!(!old.is_latest);
    assert!(!old.has_signature);
    let fallback = listed
        .versions
        .iter()
        .find(|version| version.version == "2.0.0")
        .expect("2.0.0 文件名回退");
    assert_eq!(fallback.signature, dir.join("2.0.0.json.sig"));
}

#[test]
fn lists_versions_rejects_bad_channel_and_missing_dir() {
    let tmp = TempDir::new("ota-bad");
    let updates = tmp.path.join("updates");
    let bad = list_versions(&updates, "bad/channel");
    assert!(bad.versions.is_empty());
    assert!(bad.errors.iter().any(|err| err.contains("渠道名非法")));
    let missing = list_versions(&updates, "stable");
    assert!(missing.versions.is_empty());
    assert!(
        missing
            .errors
            .iter()
            .any(|err| err.contains("版本目录不存在"))
    );

    assert!(valid_channel_segment("stable"));
    assert!(valid_channel_segment("beta-1"));
    assert!(!valid_channel_segment(""));
    assert!(!valid_channel_segment("../x"));
    assert!(!valid_channel_segment("a/b"));
    assert!(!valid_channel_segment(".hidden"));
    assert_eq!(
        version_sig_path(Path::new("/x/latest.json")),
        PathBuf::from("/x/latest.json.sig")
    );
    assert_eq!(channel_dir(&updates, " beta "), updates.join("beta"));
}

#[test]
fn rollback_copies_exact_bytes_and_updates_latest() {
    let tmp = TempDir::new("ota-rollback-ok");
    let dir = tmp.path.join("updates").join("stable");
    let old_manifest = r#"{"version":"1.0.0","notes":"old"}"#;
    let old_sig = "old-placeholder-sig";
    let new_manifest = r#"{"version":"1.2.0","notes":"new"}"#;
    let new_sig = "new-placeholder-sig";
    write(&dir.join("1.0.0.json"), old_manifest);
    write(&dir.join("1.0.0.json.sig"), old_sig);
    write(&dir.join("1.2.0.json"), new_manifest);
    write(&dir.join("1.2.0.json.sig"), new_sig);
    write(&dir.join("latest.json"), new_manifest);
    write(&dir.join("latest.json.sig"), new_sig);

    let result = rollback_to_latest(&dir, &dir.join("1.0.0.json")).expect("回滚成功");
    assert_eq!(result.source_manifest, dir.join("1.0.0.json"));
    assert_eq!(result.source_signature, dir.join("1.0.0.json.sig"));
    assert_eq!(result.latest_manifest, dir.join("latest.json"));
    assert_eq!(result.latest_signature, dir.join("latest.json.sig"));
    assert_eq!(result.bytes, old_manifest.len() as u64);
    assert_eq!(
        std::fs::read_to_string(dir.join("latest.json")).expect("latest"),
        old_manifest
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("latest.json.sig")).expect("latest.sig"),
        old_sig
    );
    let names: Vec<String> = std::fs::read_dir(&dir)
        .expect("目录可读")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .collect();
    assert!(!names.iter().any(|name| name.contains(".tmp-")));
    assert!(names.contains(&"1.0.0.json".to_string()));
    assert!(names.contains(&"1.2.0.json".to_string()));

    let listed = list_versions(&tmp.path.join("updates"), "stable");
    let latest = listed
        .versions
        .iter()
        .find(|version| version.version == "1.0.0")
        .expect("1.0.0");
    assert!(latest.is_latest);
    assert_eq!(listed.latest_version.as_deref(), Some("1.0.0"));
}

#[test]
fn rollback_fails_cleanly_without_touching_latest() {
    let tmp = TempDir::new("ota-rollback-fail");
    let dir = tmp.path.join("updates").join("stable");
    let current = r#"{"version":"1.2.0"}"#;
    write(&dir.join("1.2.0.json"), current);
    write(&dir.join("1.2.0.json.sig"), "current-sig");
    write(&dir.join("latest.json"), current);
    write(&dir.join("latest.json.sig"), "current-sig");
    write(&dir.join("1.1.0.json"), r#"{"version":"1.1.0"}"#);

    let missing = rollback_to_latest(&dir, &dir.join("9.9.9.json")).expect_err("缺少清单");
    assert!(matches!(missing, RollbackError::MissingManifest(_)));
    let no_sig = rollback_to_latest(&dir, &dir.join("1.1.0.json")).expect_err("缺少签名");
    assert!(matches!(no_sig, RollbackError::MissingSignature(_)));
    assert!(no_sig.message("zh").contains("版本签名不存在"));
    assert!(no_sig.message("en").contains(".sig"));

    let self_target = rollback_to_latest(&dir, &dir.join("latest.json")).expect_err("不能回滚自身");
    assert!(matches!(self_target, RollbackError::InvalidTarget(_)));
    let wrong_ext = rollback_to_latest(&dir, &dir.join("1.2.0.json.sig")).expect_err("扩展名非法");
    assert!(matches!(wrong_ext, RollbackError::InvalidTarget(_)));
    let other = tmp.path.join("elsewhere");
    write(&other.join("1.1.0.json"), "{}");
    write(&other.join("1.1.0.json.sig"), "sig");
    let outside = rollback_to_latest(&dir, &other.join("1.1.0.json")).expect_err("跨目录");
    assert!(matches!(outside, RollbackError::InvalidTarget(_)));
    assert!(outside.message("en").contains("Invalid rollback target"));

    assert_eq!(
        std::fs::read_to_string(dir.join("latest.json")).expect("latest"),
        current
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("latest.json.sig")).expect("latest.sig"),
        "current-sig"
    );
    let names: Vec<String> = std::fs::read_dir(&dir)
        .expect("目录可读")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .collect();
    assert!(!names.iter().any(|name| name.contains(".tmp-")));
}

#[test]
fn vault_refs_and_env_injection() {
    assert!(is_vault_ref("vault"));
    assert!(is_vault_ref("vault:entry"));
    assert!(is_vault_ref("debian=vault:other"));
    assert!(!is_vault_ref("env:VAULT_TOKEN"));
    assert!(!is_vault_ref("keyring:vault"));
    assert!(!is_vault_ref("debian=env:X"));
    assert!(refs_need_vault(&["env:A".into(), "TARGET=vault".into()]));
    assert!(!refs_need_vault(&["env:A".into(), "keyring:b".into()]));

    let backend = MemoryKeyring::new();
    assert_eq!(vault_env_for_refs(&backend, &["env:A".into()]), Ok(None));
    assert_eq!(
        vault_env_for_refs(&backend, &["vault".into()]),
        Err(VaultEnvError::Missing)
    );
    backend.insert(VAULT_TOKEN_ACCOUNT, "  placeholder-token  ");
    assert_eq!(
        vault_env_for_refs(&backend, &["vault".into(), "env:A".into()]),
        Ok(Some((
            VAULT_TOKEN_ENV.to_string(),
            "placeholder-token".to_string()
        )))
    );
    assert_eq!(
        vault_env_for_refs(&backend, &["debian=vault:entry".into()]),
        Ok(Some((
            VAULT_TOKEN_ENV.to_string(),
            "placeholder-token".to_string()
        )))
    );

    let empty = MemoryKeyring::new();
    empty.insert(VAULT_TOKEN_ACCOUNT, "   ");
    assert_eq!(
        vault_env_for_refs(&empty, &["vault".into()]),
        Err(VaultEnvError::Missing)
    );

    let unavailable = MemoryKeyring::unavailable("no keyring service");
    assert_eq!(
        vault_env_for_refs(&unavailable, &["vault".into()]),
        Err(VaultEnvError::Unavailable("no keyring service".to_string()))
    );
    let failing = MemoryKeyring::new();
    failing.set_error_on_get(Some("locked".to_string()));
    assert_eq!(
        vault_env_for_refs(&failing, &["vault".into()]),
        Err(VaultEnvError::Read("locked".to_string()))
    );

    let mut base = BTreeMap::new();
    base.insert("KEEP".to_string(), "1".to_string());
    base.insert(VAULT_TOKEN_ENV.to_string(), "stale".to_string());
    let injected = with_vault_env(
        base.clone(),
        Some((VAULT_TOKEN_ENV.to_string(), "fresh".to_string())),
    );
    assert_eq!(injected.get("KEEP").map(String::as_str), Some("1"));
    assert_eq!(
        injected.get(VAULT_TOKEN_ENV).map(String::as_str),
        Some("fresh")
    );
    assert_eq!(
        with_vault_env(base, None)
            .get(VAULT_TOKEN_ENV)
            .map(String::as_str),
        Some("stale")
    );

    let missing = VaultEnvError::Missing;
    assert!(missing.raw().contains(VAULT_TOKEN_ACCOUNT));
    assert!(missing.guidance("en").contains("Signing & Credentials"));
    assert!(missing.guidance("zh").contains("签名与凭据"));
    assert!(!missing.guidance("zh").contains("placeholder-token"));
}

#[test]
fn latest_requires_matching_signature_and_rollback_repairs_it() {
    let tmp = TempDir::new("ota-sig-mismatch");
    let updates = tmp.path.join("updates");
    let dir = channel_dir(&updates, "stable");
    write(&dir.join("1.0.0.json"), r#"{"version":"1.0.0"}"#);
    write(&dir.join("1.0.0.json.sig"), "sig-good");
    write(&dir.join("latest.json"), r#"{"version":"1.0.0"}"#);
    write(&dir.join("latest.json.sig"), "sig-wrong");
    let listed = list_versions(&updates, "stable");
    let version = &listed.versions[0];
    assert!(!version.is_latest, "同清单不同签名不得视为当前版本");

    let result = rollback_to_latest(&dir, &version.manifest).expect("可回滚修复签名");
    assert_eq!(result.bytes, r#"{"version":"1.0.0"}"#.len() as u64);
    assert_eq!(
        std::fs::read_to_string(dir.join("latest.json.sig")).unwrap(),
        "sig-good"
    );
    assert!(list_versions(&updates, "stable").versions[0].is_latest);

    std::fs::remove_file(dir.join("latest.json.sig")).unwrap();
    let repaired = list_versions(&updates, "stable");
    assert!(
        !repaired.versions[0].is_latest,
        "缺失 latest.sig 不得视为当前版本"
    );
    rollback_selected(&updates, &repaired.versions[0].manifest).expect("补齐缺失签名");
    assert_eq!(
        std::fs::read_to_string(dir.join("latest.json.sig")).unwrap(),
        "sig-good"
    );
    assert!(list_versions(&updates, "stable").versions[0].is_latest);
}

#[test]
fn rollback_rejects_traversal_bad_channel_and_symlink_targets() {
    let tmp = TempDir::new("ota-traversal");
    let updates = tmp.path.join("updates");
    let dir = channel_dir(&updates, "stable");
    write(&dir.join("1.0.0.json"), r#"{"version":"1.0.0"}"#);
    write(&dir.join("1.0.0.json.sig"), "sig");
    write(&updates.join("escape.json"), "{}");
    write(&updates.join("escape.json.sig"), "sig");

    let escaped = rollback_to_latest(&dir, &updates.join("escape.json")).unwrap_err();
    assert!(matches!(escaped, RollbackError::InvalidTarget(_)));
    let dotdot = dir.join("..").join("escape.json");
    let traversal = rollback_to_latest(&dir, &dotdot).unwrap_err();
    assert!(matches!(traversal, RollbackError::InvalidTarget(_)));
    let outside = rollback_selected(&updates, &updates.join("escape.json")).unwrap_err();
    assert!(matches!(outside, RollbackError::InvalidTarget(_)));

    let hidden = channel_dir(&updates, ".hidden");
    write(&hidden.join("1.0.0.json"), "{}");
    write(&hidden.join("1.0.0.json.sig"), "sig");
    let bad_channel = rollback_to_latest(&hidden, &hidden.join("1.0.0.json")).unwrap_err();
    assert!(matches!(bad_channel, RollbackError::InvalidTarget(_)));

    let link_dir = tmp.path.join("elsewhere");
    write(&link_dir.join("1.0.0.json"), "{}");
    write(&link_dir.join("1.0.0.json.sig"), "sig");
    let link = dir.join("linked.json");
    std::os::unix::fs::symlink(link_dir.join("1.0.0.json"), &link).unwrap();
    let symlinked = rollback_to_latest(&dir, &link).unwrap_err();
    assert!(matches!(symlinked, RollbackError::InvalidTarget(_)));
}

#[test]
fn second_rename_failure_restores_previous_latest_bytes() {
    let tmp = TempDir::new("ota-pair-fail");
    let dir = tmp.path.join("updates").join("stable");
    write(&dir.join("1.0.0.json"), "NEW-MANIFEST");
    write(&dir.join("1.0.0.json.sig"), "NEW-SIG");
    write(&dir.join("latest.json"), "OLD-MANIFEST");
    std::fs::create_dir_all(dir.join("latest.json.sig")).unwrap();

    let err = rollback_to_latest(&dir, &dir.join("1.0.0.json")).unwrap_err();
    assert!(matches!(err, RollbackError::Write { .. }));
    assert_eq!(
        std::fs::read_to_string(dir.join("latest.json")).unwrap(),
        "OLD-MANIFEST",
        "第二次 rename 失败必须恢复原 latest.json"
    );
    assert!(dir.join("latest.json.sig").is_dir());
    let leftovers: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|name| name.contains(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "残留临时文件：{leftovers:?}");
}
