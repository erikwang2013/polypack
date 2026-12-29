//! 凭据载荷契约测试：base64(JSON) 字段形状、校验、更新合并与档案名规则。
//! 测试夹具均为虚构占位串，不含任何真实密钥或 PEM 头。

use std::collections::BTreeMap;

use base64::Engine as _;
use serde_json::{Value, json};

use polypack_gui_gtk::credentials::fields::CredentialKind;
use polypack_gui_gtk::credentials::payload::{
    FieldValue, PayloadError, build_payload, decode_payload, kind_for_profile,
    normalize_profile_name, payload_kind, test_read_payload, update_payload, validate_map,
};

fn map(pairs: &[(&str, FieldValue)]) -> BTreeMap<String, FieldValue> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_string(), value.clone()))
        .collect()
}

fn decode_base64_json(payload: &str) -> Value {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload)
        .expect("载荷应为 base64");
    serde_json::from_slice(&bytes).expect("载荷应为 JSON")
}

fn assert_keys(value: &Value, expected: &[&str]) {
    let object = value.as_object().expect("JSON 对象");
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut expected = expected.to_vec();
    expected.sort_unstable();
    assert_eq!(keys, expected);
}

#[test]
fn android_keystore_payload_shape() {
    let payload = build_payload(
        CredentialKind::AndroidKeystore,
        &map(&[
            (
                "keystore",
                FieldValue::FileBytes(b"fake-keystore-bytes".to_vec()),
            ),
            (
                "store_password",
                FieldValue::Text("fake-store-pw".to_string()),
            ),
            ("key_alias", FieldValue::Text("release".to_string())),
            ("key_password", FieldValue::Text("fake-key-pw".to_string())),
        ]),
    )
    .expect("构造成功");
    let value = decode_base64_json(&payload);
    assert_keys(
        &value,
        &["keystore", "store_password", "key_alias", "key_password"],
    );
    assert_eq!(
        value["keystore"],
        base64::engine::general_purpose::STANDARD.encode(b"fake-keystore-bytes")
    );
    assert_eq!(value["store_password"], "fake-store-pw");
    assert_eq!(value["key_alias"], "release");
    assert_eq!(value["key_password"], "fake-key-pw");
    assert_eq!(
        test_read_payload("android-keystore", &payload).unwrap(),
        CredentialKind::AndroidKeystore
    );
}

#[test]
fn harmonyos_payload_requires_cert_and_profile() {
    let full = build_payload(
        CredentialKind::HarmonyOs,
        &map(&[
            (
                "keystore",
                FieldValue::FileBytes(b"fake-keystore-bytes".to_vec()),
            ),
            (
                "store_password",
                FieldValue::Text("fake-store-pw".to_string()),
            ),
            (
                "app_cert",
                FieldValue::FileBytes(b"fake-cert-chain-bytes".to_vec()),
            ),
            (
                "profile",
                FieldValue::FileBytes(b"fake-profile-bytes".to_vec()),
            ),
        ]),
    )
    .expect("构造成功");
    let value = decode_base64_json(&full);
    assert_keys(
        &value,
        &["keystore", "store_password", "app_cert", "profile"],
    );
    assert_eq!(
        value["app_cert"],
        base64::engine::general_purpose::STANDARD.encode(b"fake-cert-chain-bytes")
    );
    assert_eq!(
        value["profile"],
        base64::engine::general_purpose::STANDARD.encode(b"fake-profile-bytes")
    );

    let missing = build_payload(
        CredentialKind::HarmonyOs,
        &map(&[
            (
                "keystore",
                FieldValue::FileBytes(b"fake-keystore-bytes".to_vec()),
            ),
            (
                "store_password",
                FieldValue::Text("fake-store-pw".to_string()),
            ),
            (
                "profile",
                FieldValue::FileBytes(b"fake-profile-bytes".to_vec()),
            ),
        ]),
    );
    assert_eq!(missing, Err(PayloadError::Missing("app_cert".to_string())));
}

#[test]
fn gpg_trust_and_publish_payload_shapes() {
    let gpg = build_payload(
        CredentialKind::GpgSigning,
        &map(&[
            (
                "keystore",
                FieldValue::FileBytes(b"fake-secret-key-export".to_vec()),
            ),
            (
                "store_password",
                FieldValue::Text("fake-passphrase".to_string()),
            ),
            (
                "key_alias",
                FieldValue::Text("0123456789ABCDEF".to_string()),
            ),
        ]),
    )
    .unwrap();
    let value = decode_base64_json(&gpg);
    assert_keys(&value, &["keystore", "store_password", "key_alias"]);
    assert_eq!(
        value["keystore"],
        base64::engine::general_purpose::STANDARD.encode(b"fake-secret-key-export")
    );

    let trust = build_payload(
        CredentialKind::TrustRoot,
        &map(&[(
            "public_key",
            FieldValue::FileBytes(b"fake-public-key-material".to_vec()),
        )]),
    )
    .unwrap();
    let value = decode_base64_json(&trust);
    assert_keys(&value, &["public_key"]);
    assert_eq!(
        value["public_key"],
        base64::engine::general_purpose::STANDARD.encode(b"fake-public-key-material")
    );

    let wechat = build_payload(
        CredentialKind::Wechat,
        &map(&[
            ("appid", FieldValue::Text("wx-fake-app".to_string())),
            ("secret", FieldValue::Text("fake-app-secret".to_string())),
            (
                "private_key",
                FieldValue::FileText("fake-upload-key-material".to_string()),
            ),
        ]),
    )
    .unwrap();
    let value = decode_base64_json(&wechat);
    assert_keys(&value, &["appid", "secret", "private_key"]);
    assert_eq!(value["private_key"], "fake-upload-key-material");

    let alipay = build_payload(
        CredentialKind::Alipay,
        &map(&[
            ("app_id", FieldValue::Text("ali-fake-app".to_string())),
            (
                "private_key",
                FieldValue::FileText("fake-rsa-key-material".to_string()),
            ),
        ]),
    )
    .unwrap();
    let value = decode_base64_json(&alipay);
    assert_keys(&value, &["app_id", "private_key"]);

    let douyin = build_payload(
        CredentialKind::Douyin,
        &map(&[(
            "access_token",
            FieldValue::Text("fake-access-token".to_string()),
        )]),
    )
    .unwrap();
    let value = decode_base64_json(&douyin);
    assert_keys(&value, &["access_token"]);
    assert_eq!(value["access_token"], "fake-access-token");
}

#[test]
fn build_payload_rejects_missing_and_blank_required_fields() {
    assert_eq!(
        build_payload(CredentialKind::Douyin, &BTreeMap::new()),
        Err(PayloadError::Missing("access_token".to_string()))
    );
    assert_eq!(
        build_payload(
            CredentialKind::Douyin,
            &map(&[("access_token", FieldValue::Text("  ".to_string()))])
        ),
        Err(PayloadError::Empty("access_token".to_string()))
    );
    assert_eq!(
        build_payload(
            CredentialKind::TrustRoot,
            &map(&[("public_key", FieldValue::FileBytes(Vec::new()))])
        ),
        Err(PayloadError::Empty("public_key".to_string()))
    );
}

#[test]
fn validate_map_rejects_bad_types_base64_and_json_without_echoing_values() {
    let android_with_bad_keystore = json!({
        "keystore": "not-base64-secret-value",
        "store_password": "fake-store-pw"
    });
    let obj = android_with_bad_keystore.as_object().unwrap();
    let err = validate_map(CredentialKind::AndroidKeystore, obj).unwrap_err();
    assert_eq!(err, PayloadError::InvalidBase64("keystore".to_string()));
    assert!(!err.text("zh").contains("not-base64-secret-value"));
    assert!(!err.text("en").contains("not-base64-secret-value"));

    let wrong_type = json!({
        "keystore": base64::engine::general_purpose::STANDARD.encode(b"fake"),
        "store_password": 42
    });
    assert_eq!(
        validate_map(
            CredentialKind::AndroidKeystore,
            wrong_type.as_object().unwrap()
        ),
        Err(PayloadError::InvalidType("store_password".to_string()))
    );

    let empty_optional = json!({
        "keystore": base64::engine::general_purpose::STANDARD.encode(b"fake"),
        "store_password": "pw",
        "app_cert": ""
    });
    assert_eq!(
        validate_map(
            CredentialKind::AndroidKeystore,
            empty_optional.as_object().unwrap()
        ),
        Err(PayloadError::Empty("app_cert".to_string()))
    );

    assert_eq!(decode_payload("!!!"), Err(PayloadError::InvalidJson));
    let not_json = base64::engine::general_purpose::STANDARD.encode(b"not-json");
    assert_eq!(decode_payload(&not_json), Err(PayloadError::InvalidJson));
    let array = base64::engine::general_purpose::STANDARD.encode(b"[1,2]");
    assert_eq!(decode_payload(&array), Err(PayloadError::InvalidJson));
    let object =
        decode_payload(&base64::engine::general_purpose::STANDARD.encode(b"{\"a\":1}")).unwrap();
    assert_eq!(object["a"], 1);
}

#[test]
fn update_payload_keeps_blank_fields_and_ignores_unknown_keys() {
    let existing = build_payload(
        CredentialKind::AndroidKeystore,
        &map(&[
            (
                "keystore",
                FieldValue::FileBytes(b"fake-keystore-bytes".to_vec()),
            ),
            (
                "store_password",
                FieldValue::Text("old-store-pw".to_string()),
            ),
            ("key_alias", FieldValue::Text("old-alias".to_string())),
        ]),
    )
    .unwrap();
    let updated = update_payload(
        "android-keystore",
        &existing,
        &map(&[
            ("store_password", FieldValue::Text("  ".to_string())),
            ("key_alias", FieldValue::Text("new-alias".to_string())),
            ("key_password", FieldValue::Text("new-key-pw".to_string())),
            ("not_a_field", FieldValue::Text("ignored".to_string())),
        ]),
    )
    .unwrap();
    let value = decode_base64_json(&updated);
    assert_keys(
        &value,
        &["keystore", "store_password", "key_alias", "key_password"],
    );
    assert_eq!(value["store_password"], "old-store-pw");
    assert_eq!(value["key_alias"], "new-alias");
    assert_eq!(value["key_password"], "new-key-pw");
    assert!(!value.as_object().unwrap().contains_key("not_a_field"));

    let errored = update_payload("android-keystore", "garbage", &BTreeMap::new());
    assert_eq!(errored, Err(PayloadError::InvalidJson));
}

#[test]
fn profile_name_rules_and_kind_detection() {
    assert_eq!(
        normalize_profile_name("  my-profile_1.0 ").unwrap(),
        "my-profile_1.0"
    );
    for bad in [
        "",
        "  ",
        "bad name",
        "bad/name",
        "vault-token",
        "polypack-probe",
    ] {
        assert_eq!(
            normalize_profile_name(bad),
            Err(PayloadError::InvalidProfile),
            "应拒绝 {bad:?}"
        );
    }
    let too_long = "a".repeat(65);
    assert_eq!(
        normalize_profile_name(&too_long),
        Err(PayloadError::InvalidProfile)
    );

    assert_eq!(
        kind_for_profile("linux-repo-gpg"),
        Some(CredentialKind::GpgSigning)
    );
    assert_eq!(
        kind_for_profile("publish-wechat"),
        Some(CredentialKind::Wechat)
    );
    assert_eq!(
        kind_for_profile("plugin-trust-root"),
        Some(CredentialKind::TrustRoot)
    );
    assert_eq!(
        kind_for_profile("android-keystore"),
        Some(CredentialKind::AndroidKeystore)
    );
    assert_eq!(
        kind_for_profile("corp-harmony"),
        Some(CredentialKind::HarmonyOs)
    );
    assert_eq!(
        kind_for_profile("corp-douyin"),
        Some(CredentialKind::Douyin)
    );
    assert_eq!(kind_for_profile("plain-custom"), None);

    let wechat = build_payload(
        CredentialKind::Wechat,
        &map(&[
            ("appid", FieldValue::Text("wx".to_string())),
            ("secret", FieldValue::Text("s".to_string())),
            ("private_key", FieldValue::FileText("fake-key".to_string())),
        ]),
    )
    .unwrap();
    assert_eq!(
        payload_kind("plain-custom", &wechat).unwrap(),
        CredentialKind::Wechat
    );
    let harmony = build_payload(
        CredentialKind::HarmonyOs,
        &map(&[
            ("keystore", FieldValue::FileBytes(b"fake-keystore".to_vec())),
            ("store_password", FieldValue::Text("pw".to_string())),
            ("app_cert", FieldValue::FileBytes(b"fake-cert".to_vec())),
            ("profile", FieldValue::FileBytes(b"fake-profile".to_vec())),
        ]),
    )
    .unwrap();
    assert_eq!(
        payload_kind("plain-custom", &harmony).unwrap(),
        CredentialKind::HarmonyOs
    );
    assert_eq!(
        payload_kind("android-keystore", &wechat),
        Err(PayloadError::Missing("keystore".to_string())),
        "已知档案名优先按该类型校验"
    );
    assert_eq!(
        payload_kind("plain-custom", "bad-payload"),
        Err(PayloadError::InvalidJson)
    );
}

#[test]
fn field_value_debug_redacts_secret_contents() {
    let text = FieldValue::Text("plaintext-secret-value-91".to_string());
    let bytes = FieldValue::FileBytes(b"raw-secret-bytes-92".to_vec());
    let file_text = FieldValue::FileText("file-secret-value-93".to_string());
    for (value, secret) in [
        (text, "plaintext-secret-value-91"),
        (bytes, "raw-secret-bytes-92"),
        (file_text, "file-secret-value-93"),
    ] {
        let debug = format!("{value:?}");
        assert!(!debug.contains(secret), "Debug 不得含明文：{debug}");
        assert!(debug.contains("<redacted>"), "Debug 标明脱敏：{debug}");
    }
}
