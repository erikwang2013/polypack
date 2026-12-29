//! 签名支持矩阵与 Vault 探测测试：矩阵覆盖面、trust_root 引用解析、Vault 地址/健康检查。

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::time::Duration;

use polypack_gui_gtk::credentials::matrix::{ChainState, state_for, support_matrix};
use polypack_gui_gtk::credentials::vault::{
    VaultProbeError, VaultProbeOk, probe_vault, vault_path,
};
use polypack_gui_gtk::credentials::{RefSource, TARGET_SIGNING, parse_trust_root_refs};

#[test]
fn matrix_is_complete_and_honest() {
    let rows = support_matrix();
    assert_eq!(rows.len(), TARGET_SIGNING.len());
    assert_eq!(rows.len(), 43);
    for (target, profile) in TARGET_SIGNING {
        let row = rows
            .iter()
            .find(|row| row.target == target)
            .expect("目标应存在");
        assert_eq!(row.profile, profile);
        assert_eq!(row.state, state_for(target, profile));
        assert!(!row.note("zh").is_empty());
        assert!(!row.note("en").is_empty());
    }
    let find = |target: &str| rows.iter().find(|row| row.target == target).unwrap();
    assert_eq!(find("android").state, ChainState::Integrated);
    assert_eq!(find("ios").state, ChainState::Integrated);
    assert_eq!(find("windows").state, ChainState::NotIntegrated);
    assert_eq!(find("macos").state, ChainState::NotIntegrated);
    assert_eq!(find("linux").state, ChainState::ReleaseGpg);
    assert_eq!(find("openbsd").state, ChainState::PackagingLeg);
    assert_eq!(find("tizen-tv").state, ChainState::PlatformTool);
    assert_eq!(find("web").state, ChainState::NoSigning);
    assert!(find("web").note("zh").contains("SRI"));
    assert!(find("windows").note("zh").contains("未接入"));
    assert!(
        find("openbsd")
            .note("en")
            .contains("POLYPACK_OPENBSD_SIGNIFY_KEY")
    );
    assert!(!ChainState::Integrated.label("zh").is_empty());
    assert!(!ChainState::NotIntegrated.label("en").is_empty());
}

#[test]
fn parse_trust_root_refs_all_source_shapes() {
    let text = r#"
[[plugins]]
name = "p1"
[plugins.trust_root]
name = "trust-a"
source = "keyring"

[[plugins]]
name = "p2"
[plugins.trust_root]
name = "trust-b"
source = "vault"

[[plugins]]
name = "p3"
[plugins.trust_root]
name = "trust-c"
source = { env = { variable = "CORP_PUBKEY" } }

[[plugins]]
name = "p4"
[plugins.trust_root]
name = "bad name"
source = "keyring"

[[plugins]]
name = "p5"
[plugins.trust_root]
name = "trust-d"
source = { env = { variable = "BAD-VAR" } }

[[plugins]]
name = "p6"
[plugins.trust_root]
name = "trust-e"
source = "file:///tmp/key"
"#;
    assert_eq!(
        parse_trust_root_refs(text),
        vec![
            ("trust-a".to_string(), RefSource::Keyring),
            ("trust-b".to_string(), RefSource::Vault),
            (
                "trust-c".to_string(),
                RefSource::Env("CORP_PUBKEY".to_string())
            ),
        ]
    );
    assert!(parse_trust_root_refs("[[plugins]\nbroken").is_empty());
    assert!(parse_trust_root_refs("package = \"x\"").is_empty());
    assert_eq!(RefSource::Vault.label("zh"), "Vault");
    assert!(RefSource::Env("X".into()).label("en").contains("X"));
}

#[test]
fn vault_probe_handles_http_https_and_errors() {
    assert_eq!(vault_path("corp-sign"), "secret/data/corp-sign");
    assert_eq!(VaultProbeOk::Http(200).text("zh"), "连接成功（HTTP 200）");
    assert!(VaultProbeOk::Https.text("en").contains("TLS"));
    assert!(VaultProbeError::InvalidAddr.text("zh").contains("http"));
    assert!(
        VaultProbeError::MissingCacert("/x".into())
            .text("en")
            .contains("/x")
    );

    for bad in [
        "",
        "ftp://vault",
        "http://",
        "http://user@vault",
        "http://host:99999",
        "http://bad host",
        "https://[::1",
    ] {
        assert_eq!(
            probe_vault(bad, None, Duration::from_millis(200)),
            Err(VaultProbeError::InvalidAddr),
            "应拒绝地址 {bad:?}"
        );
    }
    assert_eq!(
        probe_vault(
            "https://127.0.0.1:1",
            Some(Path::new("/definitely/missing/ca.pem")),
            Duration::from_millis(200),
        ),
        Err(VaultProbeError::MissingCacert(
            "/definitely/missing/ca.pem".to_string()
        ))
    );

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buf = [0u8; 256];
        let n = stream.read(&mut buf).unwrap();
        let request = String::from_utf8_lossy(&buf[..n]).to_string();
        stream
            .write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\r\n")
            .unwrap();
        request
    });
    let ok = probe_vault(
        &format!("http://{addr}/prefix"),
        None,
        Duration::from_secs(2),
    )
    .unwrap();
    assert_eq!(ok, VaultProbeOk::Http(503));
    let request = handle.join().unwrap();
    assert!(
        request.starts_with("GET /prefix/v1/sys/health HTTP/1.1\r\n"),
        "{request}"
    );

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buf = [0u8; 64];
        let _ = stream.read(&mut buf);
        stream.write_all(b"garbage\r\n\r\n").unwrap();
    });
    let err = probe_vault(&format!("http://{addr}"), None, Duration::from_secs(2)).unwrap_err();
    assert!(matches!(err, VaultProbeError::Protocol(_)), "{err:?}");
    handle.join().unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = std::thread::spawn(move || {
        let (_stream, _) = listener.accept().unwrap();
    });
    let ok = probe_vault(&format!("https://{addr}"), None, Duration::from_secs(2)).unwrap();
    assert_eq!(ok, VaultProbeOk::Https);
    handle.join().unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let free = listener.local_addr().unwrap();
    drop(listener);
    let err = probe_vault(&format!("http://{free}"), None, Duration::from_millis(500)).unwrap_err();
    assert!(matches!(err, VaultProbeError::Connect(_)), "{err:?}");
}
