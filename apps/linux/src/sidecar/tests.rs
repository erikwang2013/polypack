//! sidecar 单元测试：定位候选（集成测试见 tests/sidecar_runner.rs）。

use super::*;

#[test]
fn locate_candidates_put_packaged_paths_before_dev_fallback() {
    let candidates = locate_candidates(
        Some(Path::new("/tmp/squashfs-root")),
        Some(Path::new("/usr/bin/polypack")),
    );
    let mut expected = vec![
        PathBuf::from("/tmp/squashfs-root/usr/lib/polypack/polypack"),
        PathBuf::from("/usr/lib/polypack/polypack"),
        PathBuf::from("/usr/bin/../lib/polypack/polypack"),
        PathBuf::from("/opt/polypack/bin/polypack"),
    ];
    if let Some(dev) = dev_fallback_candidate() {
        expected.push(dev);
    }
    assert_eq!(candidates, expected);
    let no_appdir = locate_candidates(None, Some(Path::new("/usr/bin/polypack")));
    assert_eq!(no_appdir.len(), expected.len() - 1);
    assert_eq!(no_appdir[0], PathBuf::from("/usr/lib/polypack/polypack"));
    assert_eq!(
        no_appdir[1],
        PathBuf::from("/usr/bin/../lib/polypack/polypack")
    );
    assert!(no_appdir.contains(&PathBuf::from("/opt/polypack/bin/polypack")));
    assert_eq!(dev_fallback_candidate().is_some(), cfg!(debug_assertions));
}

#[test]
fn locate_candidates_skip_missing_and_pick_first_file() {
    let base = std::env::temp_dir().join(format!(
        "polypack-gtk-locate-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let first = base.join("first");
    let second = base.join("second");
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(&second, b"x").unwrap();
    assert_eq!(
        first_existing(&[first.clone(), second.clone()]).as_deref(),
        Some(second.as_path())
    );
    std::fs::write(&first, b"x").unwrap();
    assert_eq!(
        first_existing(&[first.clone(), second]).as_deref(),
        Some(first.as_path())
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn missing_cwd_is_an_error_instead_of_gui_cwd() {
    let dir = std::env::temp_dir().join(format!("polypack-gtk-missing-cwd-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("fake");
    std::fs::write(&script, "#!/bin/sh\necho '{\"ok\":true}'\n").unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let sidecar = Sidecar::new(&script);
    let missing = dir.join("does-not-exist");
    let err = sidecar
        .run_json(&["targets".into()], Some(&missing), &BTreeMap::new(), &[])
        .unwrap_err();
    assert!(err.contains("工作目录"), "err={err}");
    assert!(
        sidecar
            .spawn_stream(&["build".into()], Some(&missing), &BTreeMap::new(), &[])
            .is_err()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn extra_path_and_tool_env_expand_tilde_using_home() {
    let home = std::env::var("HOME").expect("HOME");
    let dir = std::env::temp_dir().join(format!(
        "polypack-gtk-tilde-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("fake");
    std::fs::write(
        &script,
        r#"#!/bin/sh
printf '{"path":"%s","android":"%s"}\n' "$PATH" "$ANDROID_HOME"
"#,
    )
    .unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let sidecar = Sidecar::new(&script);
    let env = BTreeMap::from([("ANDROID_HOME".to_string(), "~/sdk".to_string())]);
    let out = sidecar
        .run_json(&["targets".into()], None, &env, &["~/bin".to_string()])
        .unwrap();
    assert_eq!(
        out.events[0]["path"].as_str().unwrap().split(':').next(),
        Some(format!("{home}/bin").as_str())
    );
    assert_eq!(out.events[0]["android"], format!("{home}/sdk"));
    let _ = std::fs::remove_dir_all(&dir);
}
