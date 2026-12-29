//! 发布回执读取测试：倒序扫描、过滤 submit journal、schema 校验与原始响应脱敏。
//! 测试夹具均为虚构占位串，不含任何真实密钥。

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use polypack_gui_gtk::publish::{
    CHANNEL_ALIPAY, CHANNEL_DOUYIN, CHANNEL_WECHAT, find_existing_receipt, load_receipt,
    read_receipts, receipt_root, redact_value,
};

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "polypack-gtk-publish-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or(0)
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

fn write_receipt(root: &Path, channel: &str, name: &str, value: Value) -> PathBuf {
    let dir = root.join(".polypack").join("publish").join(channel);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    path
}

fn receipt_fixture(channel: &str, appid: &str, state: &str, last_unix: u64) -> Value {
    json!({
        "schema_version": 2,
        "channel": channel,
        "appid": appid,
        "version": "1.0.0",
        "digest": "demo-digest",
        "materials_digest": "mat-digest",
        "state": state,
        "runs": 2,
        "first_unix": 100,
        "last_unix": last_unix,
        "submission_id": "sub-42",
        "submitted_unix": 110,
        "decided_unix": 120,
        "upload": {"status": "ok", "access_token": "demo-token-value", "nested": {"secret": "demo-secret-value"}},
        "submit": {"submission": "sub-42", "authorization": "demo-auth-value"},
        "polls": [
            {"at_unix": 115, "state": "in_review", "reason": "waiting", "raw": {"status": "review", "session_key": "demo-session-value"}}
        ]
    })
}

#[test]
fn receipts_read_sort_filter_and_redact() {
    let dir = TempDir::new("receipts");
    let root = dir.path.join("project");
    std::fs::create_dir_all(&root).unwrap();
    assert_eq!(receipt_root(&root), root.join(".polypack").join("publish"));
    let older = write_receipt(
        &root,
        CHANNEL_WECHAT,
        "older.json",
        receipt_fixture(CHANNEL_WECHAT, "app-a", "in_review", 200),
    );
    write_receipt(
        &root,
        CHANNEL_ALIPAY,
        "newer.json",
        receipt_fixture(CHANNEL_ALIPAY, "app-b", "approved", 500),
    );
    write_receipt(
        &root,
        CHANNEL_WECHAT,
        "journal.submit.json",
        json!({"schema_version": 1, "state": "pending"}),
    );
    write_receipt(
        &root,
        CHANNEL_WECHAT,
        "broken.json",
        json!({"schema_version": 1, "channel": CHANNEL_WECHAT, "appid": "x", "version": "1", "digest": "d", "state": "uploaded", "runs": 1, "first_unix": 1, "last_unix": 1}),
    );

    let history = read_receipts(&root);
    assert_eq!(history.records.len(), 2);
    assert_eq!(history.records[0].receipt.channel, CHANNEL_ALIPAY);
    assert_eq!(history.records[1].receipt.channel, CHANNEL_WECHAT);
    assert_eq!(history.errors.len(), 1);
    assert!(history.errors[0].contains("schema 1"));
    assert!(
        history
            .records
            .iter()
            .all(|record| !record.path.ends_with("journal.submit.json"))
    );

    let loaded = load_receipt(&older).expect("回执可读");
    assert_eq!(loaded.state, "in_review");
    assert_eq!(loaded.submission_id.as_deref(), Some("sub-42"));
    let upload = loaded.upload.expect("upload");
    assert_eq!(upload["status"], "ok");
    assert_eq!(upload["access_token"], "<脱敏>");
    assert_eq!(upload["nested"]["secret"], "<脱敏>");
    assert_eq!(loaded.submit.expect("submit")["authorization"], "<脱敏>");
    assert_eq!(loaded.polls[0].state, "in_review");
    assert_eq!(loaded.polls[0].raw["status"], "review");
    assert_eq!(loaded.polls[0].raw["session_key"], "<脱敏>");

    let redacted = redact_value(&json!({"list": [{"token": "x", "keep": 1}]}));
    assert_eq!(redacted["list"][0]["token"], "<脱敏>");
    assert_eq!(redacted["list"][0]["keep"], 1);

    let existing =
        find_existing_receipt(&root, CHANNEL_WECHAT, "app-a", "1.0.0").expect("找到既有回执");
    assert_eq!(existing.receipt.state, "in_review");
    assert!(find_existing_receipt(&root, CHANNEL_WECHAT, "app-a", "2.0.0").is_none());
    assert!(find_existing_receipt(&root, CHANNEL_DOUYIN, "app-a", "1.0.0").is_none());
    assert!(read_receipts(&dir.path.join("nothing")).records.is_empty());
}
