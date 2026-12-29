use super::*;
use std::collections::BTreeMap;

fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "polypack-settings-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn defaults_and_new_fields_are_backward_compatible() {
    let defaults = Settings::default();
    assert!(matches!(defaults.lang.as_str(), "zh" | "en"));
    assert_eq!(defaults.theme, "system");
    assert_eq!(defaults.mode, "simple");
    assert!(defaults.notifications);
    assert_eq!(defaults.default_profile, "local");
    assert_eq!(defaults.startup, "home");
    assert_eq!(defaults.update_channel, "stable");
    assert_eq!(defaults.last_project, None);
    assert!(defaults.recent_projects.is_empty());
    assert!(defaults.env_overrides.is_empty());

    let dir = scratch_dir("missing");
    let path = dir.join("nested").join("settings.json");
    let loaded = load(&path);
    assert_eq!(loaded.default_profile, "local");
    assert_eq!(loaded.startup, "home");
    assert_eq!(loaded.update_channel, "stable");
    assert_eq!(loaded.last_project, None);

    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "{not json").unwrap();
    let corrupt = load(&path);
    assert_eq!(corrupt.theme, "system");
    assert_eq!(corrupt.mode, "simple");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn legacy_json_keeps_old_fields_and_string_recent_format() {
    let dir = scratch_dir("legacy");
    let path = dir.join("settings.json");
    std::fs::write(
        &path,
        r#"{
            "lang": "zh",
            "theme": "dark",
            "recent_projects": ["/work/app", "/work/other"],
            "mode": "advanced",
            "notifications": false,
            "extra_path": ["/opt/bin"],
            "env_overrides": {"ANDROID_HOME": "/sdk", "VAULT_TOKEN": "drop-me"}
        }"#,
    )
    .unwrap();
    let settings = load(&path);
    assert_eq!(settings.lang, "zh");
    assert_eq!(settings.theme, "dark");
    assert_eq!(settings.mode, "advanced");
    assert!(!settings.notifications);
    assert_eq!(settings.recent_projects.len(), 2);
    assert_eq!(settings.recent_projects[0].path, "/work/app");
    assert!(!settings.recent_projects[0].config);
    assert_eq!(settings.extra_path, vec!["/opt/bin".to_string()]);
    assert_eq!(
        settings
            .env_overrides
            .get("ANDROID_HOME")
            .map(String::as_str),
        Some("/sdk")
    );
    assert!(!settings.env_overrides.contains_key("VAULT_TOKEN"));
    assert_eq!(settings.default_profile, "local");
    assert_eq!(settings.startup, "home");
    assert_eq!(settings.update_channel, "stable");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn roundtrip_preserves_fields_and_private_permissions() {
    let dir = scratch_dir("roundtrip");
    let path = dir.join("settings.json");
    let settings = Settings {
        lang: "system".to_string(),
        theme: "light".to_string(),
        mode: "advanced".to_string(),
        notifications: false,
        default_profile: "ci".to_string(),
        startup: "restore".to_string(),
        update_channel: "beta".to_string(),
        last_project: Some(RecentProject {
            path: "/work/app".to_string(),
            config: false,
        }),
        extra_path: vec!["/opt/tools".to_string()],
        env_overrides: BTreeMap::from([("EMSDK".to_string(), "/opt/emsdk".to_string())]),
        credential_profiles: vec!["signing".to_string()],
        ..Default::default()
    };
    save(&path, &settings).unwrap();

    let loaded = load(&path);
    assert_eq!(loaded.lang, "system");
    assert_eq!(loaded.theme, "light");
    assert_eq!(loaded.mode, "advanced");
    assert!(!loaded.notifications);
    assert_eq!(loaded.default_profile, "ci");
    assert_eq!(loaded.startup, "restore");
    assert_eq!(loaded.update_channel, "beta");
    assert_eq!(loaded.last_project, settings.last_project);
    assert_eq!(loaded.extra_path, settings.extra_path);
    assert_eq!(loaded.env_overrides, settings.env_overrides);
    assert_eq!(loaded.credential_profiles, settings.credential_profiles);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn save_drops_secret_and_invalid_env_overrides() {
    let dir = scratch_dir("secrets");
    let path = dir.join("settings.json");
    let mut settings = Settings::default();
    settings
        .env_overrides
        .insert("CUSTOM_FLAG".to_string(), "1".to_string());
    settings
        .env_overrides
        .insert("VAULT_TOKEN".to_string(), "secret-value".to_string());
    settings
        .env_overrides
        .insert("bad-key".to_string(), "x".to_string());
    settings
        .env_overrides
        .insert("POLYPACK_WECHAT_CRED".to_string(), "cred-value".to_string());
    settings
        .env_overrides
        .insert("LD_PRELOAD".to_string(), "/tmp/evil.so".to_string());
    settings
        .env_overrides
        .insert("PATH".to_string(), "/tmp/evil".to_string());
    save(&path, &settings).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("CUSTOM_FLAG"));
    assert!(!text.contains("VAULT_TOKEN"));
    assert!(!text.contains("secret-value"));
    assert!(!text.contains("bad-key"));
    assert!(!text.contains("POLYPACK_WECHAT_CRED"));
    assert!(!text.contains("cred-value"));
    assert!(!text.contains("LD_PRELOAD"));
    assert!(!text.contains("/tmp/evil"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn normalize_constrains_values_and_profile_fields() {
    let mut settings = Settings {
        lang: "fr".to_string(),
        theme: "neon".to_string(),
        mode: "weird".to_string(),
        default_profile: "nightly".to_string(),
        startup: "last".to_string(),
        update_channel: "nightly".to_string(),
        last_project: Some(RecentProject {
            path: "  /work/a  ".to_string(),
            config: true,
        }),
        credential_profiles: vec![
            " a ".to_string(),
            "".to_string(),
            "a".to_string(),
            "b".to_string(),
        ],
        ..Default::default()
    };
    settings.normalize();
    assert_eq!(settings.lang, "en");
    assert_eq!(settings.theme, "system");
    assert_eq!(settings.mode, "simple");
    assert_eq!(settings.default_profile, "local");
    assert_eq!(settings.startup, "home");
    assert_eq!(settings.update_channel, "stable");
    assert_eq!(
        settings.last_project,
        Some(RecentProject {
            path: "/work/a".to_string(),
            config: true
        })
    );
    assert_eq!(settings.credential_profiles, vec!["a", "b"]);

    let mut keep_system = Settings {
        lang: "system".to_string(),
        default_profile: "ci".to_string(),
        startup: "restore".to_string(),
        update_channel: "beta".to_string(),
        last_project: Some(RecentProject {
            path: "   ".to_string(),
            config: false,
        }),
        ..Default::default()
    };
    keep_system.normalize();
    assert_eq!(keep_system.lang, "system");
    assert_eq!(keep_system.default_profile, "ci");
    assert_eq!(keep_system.startup, "restore");
    assert_eq!(keep_system.update_channel, "beta");
    assert_eq!(keep_system.last_project, None);
}

#[test]
fn system_language_resolution_is_pure_and_locale_ordered() {
    assert_eq!(detect_lang_from_env(None, None, None), "en");
    assert_eq!(detect_lang_from_env(Some("zh_CN.UTF-8"), None, None), "zh");
    assert_eq!(
        detect_lang_from_env(None, Some("zh_TW.UTF-8"), Some("en_US")),
        "zh"
    );
    assert_eq!(
        detect_lang_from_env(Some("C"), Some("zh_CN.UTF-8"), None),
        "en"
    );
    assert_eq!(
        detect_lang_from_env(Some("  "), Some("ZH_CN.UTF-8"), None),
        "zh"
    );
    assert_eq!(
        detect_lang_from_env(None, Some(""), Some("de_DE.UTF-8")),
        "en"
    );

    assert_eq!(effective_lang("zh"), "zh");
    assert_eq!(effective_lang("en"), "en");
    assert_eq!(effective_lang("unknown"), "en");
    let mut settings = Settings {
        lang: "en".to_string(),
        ..Default::default()
    };
    assert_eq!(settings.effective_lang(), "en");
    settings.lang = "zh".to_string();
    assert_eq!(settings.effective_lang(), "zh");
}

#[test]
fn startup_selection_requires_restore_and_non_empty_project() {
    let some = Some(RecentProject {
        path: "/work/last".to_string(),
        config: false,
    });
    let mut settings = Settings {
        startup: "home".to_string(),
        last_project: some.clone(),
        recent_projects: vec![RecentProject {
            path: "/work/recent".to_string(),
            config: false,
        }],
        ..Default::default()
    };
    assert_eq!(startup_selection(&settings), None);

    settings.startup = "restore".to_string();
    assert_eq!(startup_selection(&settings), some);

    settings.last_project = None;
    assert_eq!(startup_selection(&settings), None);

    settings.last_project = Some(RecentProject {
        path: "   ".to_string(),
        config: false,
    });
    assert_eq!(startup_selection(&settings), None);
}

#[test]
fn recent_projects_dedupe_cap_and_remove() {
    let mut settings = Settings::default();
    for i in 0..(RECENT_LIMIT + 3) {
        record_recent(&mut settings, &format!("/p/{i}"), false);
    }
    assert_eq!(settings.recent_projects.len(), RECENT_LIMIT);
    assert_eq!(settings.recent_projects[0].path, "/p/12");
    record_recent(&mut settings, "/p/5", false);
    assert_eq!(settings.recent_projects.len(), RECENT_LIMIT);
    assert_eq!(settings.recent_projects[0].path, "/p/5");
    record_recent(&mut settings, "/p/5", true);
    assert_eq!(settings.recent_projects.len(), RECENT_LIMIT);
    assert!(settings.recent_projects[0].config);
    remove_recent(&mut settings, "/p/5", false);
    assert_eq!(settings.recent_projects.len(), RECENT_LIMIT - 1);
    remove_recent(&mut settings, "/p/5", true);
    assert_eq!(settings.recent_projects.len(), RECENT_LIMIT - 2);
    assert!(
        settings
            .recent_projects
            .iter()
            .all(|item| item.path != "/p/5")
    );
}

#[test]
fn tool_env_metadata_covers_required_keys_and_rejects_secrets() {
    for key in [
        "ANDROID_HOME",
        "ANDROID_SDK_ROOT",
        "ANDROID_NDK_HOME",
        "HARMONYOS_TOOLS",
        "EMSDK",
        "QNX_SDP_ROOT",
        "QNX_HOST",
        "QNX_TARGET",
        "POLYPACK_APKSIGNER",
        "POLYPACK_HAP_SIGN_TOOL",
        "POLYPACK_BUNDLETOOL",
        "POLYPACK_WGT_LINT",
        "POLYPACK_ARES_PACKAGE",
        "WR_CC",
        "ZEPHYR_BASE",
        "ZEPHYR_SDK_INSTALL_DIR",
        "POLYPACK_FREERTOS_KERNEL_DIR",
        "CIQ_MONKEYC",
        "CIQ_DEVKEY",
        "SOURCE_DATE_EPOCH",
        "POLYPACK_IOS_IDENTITY",
        "POLYPACK_IOS_TEAM_ID",
        "POLYPACK_IOS_EXPORT_METHOD",
        "VAULT_ADDR",
        "VAULT_CACERT",
        "POLYPACK_OPENBSD_SIGNIFY_KEY",
    ] {
        let meta = tool_env_meta(key).unwrap_or_else(|| panic!("missing metadata for {key}"));
        assert!(is_known_tool_key(key));
        assert!(!is_secret_env_key(key));
        assert!(is_allowed_env_key(key));
        assert!(!meta.zh.is_empty() && !meta.en.is_empty());
    }
    assert!(tool_env_meta("NOT_A_TOOL_KEY").is_none());
    assert!(!is_known_tool_key("NOT_A_TOOL_KEY"));

    for key in [
        "POLYPACK_WECHAT_CRED",
        "POLYPACK_ALIPAY_CRED",
        "POLYPACK_DOUYIN_CRED",
        "POLYPACK_QUICKAPP_CRED",
        "POLYPACK_OEM_CRED",
        "AWS_CREDENTIAL",
        "AWS_ACCESS_KEY_ID",
        "AWS_SECRET_ACCESS_KEY",
        "VAULT_TOKEN",
        "MY_API_KEY",
        "GITHUB_AUTH",
        "SESSION_COOKIE",
        "BEARER_VALUE",
        "SIGNATURE_KEY",
        "SSH_PASSPHRASE",
        "DB_PASSWORD",
        "PRIVATE_KEY_PEM",
    ] {
        assert!(is_secret_env_key(key), "{key} 应识别为机密");
        assert!(!is_allowed_env_key(key), "{key} 不应允许写入设置");
    }
    for key in [
        "PATH",
        "HOME",
        "LD_PRELOAD",
        "LD_LIBRARY_PATH",
        "DYLD_INSERT_LIBRARIES",
        "DYLD_LIBRARY_PATH",
        "IFS",
        "SHELL",
        "ENV",
        "BASH_ENV",
        "BASH_FUNC_ECHO%%",
        "XDG_CONFIG_HOME",
    ] {
        assert!(is_dangerous_env_key(key), "{key} 应识别为危险进程变量");
        assert!(!is_allowed_env_key(key), "{key} 不应允许写入设置");
    }
    assert!(is_allowed_env_key("HTTP_PROXY"));
    assert!(is_allowed_env_key("CUSTOM_FLAG"));

    assert_eq!(
        validate_tool_value("VAULT_TOKEN", "/x"),
        Err(EnvValueError::SecretKey)
    );
    assert!(
        validate_tool_value("VAULT_TOKEN", "abc")
            .unwrap_err()
            .message("zh", "VAULT_TOKEN")
            .contains("机密")
    );
    assert_eq!(
        validate_tool_value("lowercase", "/x"),
        Err(EnvValueError::InvalidKey)
    );
    assert_eq!(
        validate_tool_value("ANDROID_HOME", "  "),
        Err(EnvValueError::Empty)
    );
    assert_eq!(
        validate_tool_value("ANDROID_HOME", "relative/path"),
        Err(EnvValueError::NotAbsolutePath)
    );
    assert_eq!(
        validate_tool_value("ANDROID_HOME", "/opt/sdk\nX"),
        Err(EnvValueError::InvalidChars)
    );
    assert!(validate_tool_value("ANDROID_HOME", "/opt/sdk").is_ok());
    assert!(validate_tool_value("POLYPACK_APKSIGNER", "~/bin/apksigner").is_ok());
    assert!(validate_tool_value("POLYPACK_WGT_LINT", "bin/wgt-lint").is_err());
    assert_eq!(
        validate_tool_value("SOURCE_DATE_EPOCH", "-1"),
        Err(EnvValueError::InvalidEpoch)
    );
    assert_eq!(
        validate_tool_value("SOURCE_DATE_EPOCH", "abc"),
        Err(EnvValueError::InvalidEpoch)
    );
    assert!(validate_tool_value("SOURCE_DATE_EPOCH", "1700000000").is_ok());
    assert!(validate_tool_value("VAULT_ADDR", "https://vault.example").is_ok());
    assert!(validate_tool_value("CUSTOM_FLAG", "on").is_ok());
}

#[test]
fn effective_path_order_sources_and_string() {
    let extra = vec!["/opt/tools".to_string(), " ".to_string()];
    let baseline = "/usr/local/bin:/usr/bin:/bin";
    let dirs = effective_path_dirs(baseline, &extra);
    assert_eq!(
        dirs,
        vec![
            "/opt/tools".to_string(),
            "/usr/local/bin".to_string(),
            "/usr/bin".to_string(),
            "/bin".to_string()
        ]
    );
    assert_eq!(
        effective_path_string(baseline, &extra),
        "/opt/tools:/usr/local/bin:/usr/bin:/bin"
    );
    let zh = format_path_sources(baseline, &extra, "zh");
    assert_eq!(
        zh,
        "[补全] /opt/tools\n[继承] /usr/local/bin\n[继承] /usr/bin\n[继承] /bin"
    );
    let en = format_path_sources(baseline, &extra, "en");
    assert_eq!(
        en,
        "[prepended] /opt/tools\n[inherited] /usr/local/bin\n[inherited] /usr/bin\n[inherited] /bin"
    );
    assert!(format_path_sources("", &[], "zh").contains("[继承]"));
    assert!(format_path_sources("", &[], "en").contains("[inherited]"));
}

#[test]
fn update_guidance_maps_install_form_honestly() {
    assert_eq!(detect_install_form(None), InstallForm::PackageManager);
    assert_eq!(detect_install_form(Some("  ")), InstallForm::PackageManager);
    assert_eq!(
        detect_install_form(Some("/tmp/PolyPack.AppImage")),
        InstallForm::AppImage
    );
    let appimage = update_guidance(Some("/tmp/PolyPack.AppImage"));
    assert_eq!(appimage.form, InstallForm::AppImage);
    assert!(appimage.commands.is_empty());
    assert!(appimage.zh_detail.contains("AppImage"));
    assert!(appimage.en_detail.contains("AppImage"));
    let packaged = update_guidance(None);
    assert_eq!(packaged.form, InstallForm::PackageManager);
    assert!(packaged.zh_title.contains("APT") && packaged.zh_title.contains("DNF"));
    assert!(packaged.commands.iter().any(|cmd| cmd.contains("apt")));
    assert!(packaged.commands.iter().any(|cmd| cmd.contains("dnf")));
    assert!(!OTA_DISTINCTION_ZH.is_empty() && !OTA_DISTINCTION_EN.is_empty());
    assert!(RELEASES_URL.starts_with(REPO_URL));
    assert!(DOCS_LINKS.len() >= 4);
    for link in DOCS_LINKS {
        assert!(link.url.starts_with(REPO_URL));
        assert!(!link.zh.is_empty() && !link.en.is_empty());
    }
}
