use super::*;

#[test]
fn extra_path_skips_blank_and_comment_lines() {
    let parsed = parse_extra_path("  /opt/bin \n\n# comment\n/usr/local/bin\n");
    assert_eq!(
        parsed,
        vec!["/opt/bin".to_string(), "/usr/local/bin".to_string()]
    );
}

#[test]
fn env_overrides_parses_and_rejects_invalid_lines() {
    let parsed = parse_env_overrides("FOO=bar\n\n# c\nEMPTY=\nA_1=x=y\n").unwrap();
    assert_eq!(parsed.get("FOO").map(String::as_str), Some("bar"));
    assert_eq!(parsed.get("EMPTY").map(String::as_str), Some(""));
    assert_eq!(parsed.get("A_1").map(String::as_str), Some("x=y"));

    assert_eq!(parse_env_overrides("NOEQ\n").unwrap_err().line, 1);
    assert_eq!(parse_env_overrides("1BAD=x\n").unwrap_err().line, 1);
    assert_eq!(
        parse_env_overrides("OK=1\nbad key=2\n").unwrap_err().line,
        2
    );
    assert_eq!(parse_env_overrides("lower=x\n").unwrap_err().line, 1);
}

#[test]
fn env_overrides_rejects_secret_like_keys_case_insensitively() {
    for line in [
        "VAULT_TOKEN=x",
        "AWS_SECRET_ACCESS_KEY=x",
        "POLYPACK_S3_SECRET_ACCESS_KEY=x",
        "my_private_key=x",
        "db_password=x",
        "github_credential=x",
        "google_api_key=x",
        "ssh_passwd=x",
    ] {
        let err = parse_env_overrides(line).unwrap_err();
        assert_eq!(
            err.reason,
            EnvReject::Secret,
            "应标记为机密拒绝：{line} -> {err:?}"
        );
        assert_eq!(err.line, 1);
        assert!(!err.key.contains('='), "错误只带键名不带值：{err:?}");
    }
}

#[test]
fn env_overrides_rejects_credential_and_dangerous_keys_and_hides_values() {
    for line in [
        "POLYPACK_WECHAT_CRED=super-secret-wechat",
        "POLYPACK_ALIPAY_CRED=super-secret-alipay",
        "POLYPACK_DOUYIN_CRED=super-secret-douyin",
        "POLYPACK_QUICKAPP_CRED=super-secret-quickapp",
        "POLYPACK_OEM_CRED=super-secret-oem",
        "AWS_ACCESS_KEY_ID=AKIAEXAMPLEVALUE",
        "AWS_SECRET_ACCESS_KEY=aws-secret-value",
        "MY_AUTH_HEADER=auth-value",
        "COOKIE=session-cookie-value",
        "VAULT_TOKEN=vault-token-value",
    ] {
        let err = parse_env_overrides(line).unwrap_err();
        assert_eq!(err.reason, EnvReject::Secret, "{line} -> {err:?}");
        assert!(!err.key.contains("secret"), "不得回显值：{err:?}");
        assert!(!err.key.contains("value"));
    }
    for key in [
        "PATH",
        "HOME",
        "LD_PRELOAD",
        "LD_LIBRARY_PATH",
        "DYLD_INSERT_LIBRARIES",
        "IFS",
        "SHELL",
        "ENV",
        "BASH_ENV",
    ] {
        let line = format!("{key}=/tmp/evil");
        let err = parse_env_overrides(&line).unwrap_err();
        assert_eq!(err.reason, EnvReject::Dangerous, "{line} -> {err:?}");
        assert_eq!(err.key, key);
        assert!(!err.key.contains("/tmp"));
    }
    let parsed = parse_env_overrides(
        "ANDROID_HOME=/sdk\nHARMONYOS_TOOLS=/harmony\nVAULT_ADDR=https://v\nVAULT_CACERT=/ca.pem\nSOURCE_DATE_EPOCH=1700000000\nPOLYPACK_IOS_IDENTITY=Apple Dev\n",
    )
    .unwrap();
    assert_eq!(parsed.len(), 6);
}

#[test]
fn env_overrides_accepts_non_secret_tool_paths() {
    let parsed = parse_env_overrides(
        "ANDROID_HOME=/sdk\nSOURCE_DATE_EPOCH=1700000000\nVAULT_ADDR=https://v\nVAULT_CACERT=/ca.pem\n",
    )
    .unwrap();
    assert_eq!(parsed.len(), 4);
    assert_eq!(parsed.get("ANDROID_HOME").map(String::as_str), Some("/sdk"));
    assert_eq!(
        parsed.get("SOURCE_DATE_EPOCH").map(String::as_str),
        Some("1700000000")
    );
    assert_eq!(
        parsed.get("VAULT_ADDR").map(String::as_str),
        Some("https://v")
    );
    assert_eq!(
        parsed.get("VAULT_CACERT").map(String::as_str),
        Some("/ca.pem")
    );
}
