use super::*;

fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "polypack-settings-persist-{name}-{}-{}",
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
fn window_geometry_defaults_normalize_and_roundtrip() {
    let defaults = Settings::default();
    assert_eq!(defaults.window_width, DEFAULT_WINDOW_WIDTH);
    assert_eq!(defaults.window_height, DEFAULT_WINDOW_HEIGHT);
    assert!(!defaults.window_maximized);
    assert_eq!(defaults.last_task, None);

    let legacy: Settings = serde_json::from_str(r#"{"lang":"en"}"#).unwrap();
    assert_eq!(legacy.window_width, DEFAULT_WINDOW_WIDTH);
    assert_eq!(legacy.window_height, DEFAULT_WINDOW_HEIGHT);
    assert!(!legacy.window_maximized);

    let mut clamped = Settings {
        window_width: 1,
        window_height: 99_999,
        window_maximized: true,
        ..Default::default()
    };
    clamped.normalize();
    assert_eq!(clamped.window_width, MIN_WINDOW_WIDTH);
    assert_eq!(clamped.window_height, MAX_WINDOW_DIM);
    assert!(clamped.window_maximized);

    let dir = scratch_dir("geometry");
    let path = dir.join("settings.json");
    clamped.window_width = 1440;
    clamped.window_height = 900;
    save(&path, &clamped).unwrap();
    let loaded = load(&path);
    assert_eq!(loaded.window_width, 1440);
    assert_eq!(loaded.window_height, 900);
    assert!(loaded.window_maximized);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn last_task_mark_and_finish_only_clear_matching_label() {
    let mut settings = Settings::default();
    begin_last_task(&mut settings, "  构建  ", 1_700_000_000);
    assert_eq!(
        settings.last_task,
        Some(LastTask {
            label: "构建".to_string(),
            started_unix: 1_700_000_000
        })
    );
    finish_last_task(&mut settings, "发布");
    assert!(settings.last_task.is_some(), "不匹配标签不得清除");
    finish_last_task(&mut settings, "构建");
    assert_eq!(settings.last_task, None);

    begin_last_task(&mut settings, "   ", 1);
    assert_eq!(settings.last_task, None);

    settings.last_task = Some(LastTask {
        label: "  ".to_string(),
        started_unix: 0,
    });
    settings.normalize();
    assert_eq!(settings.last_task, None);
}

#[test]
fn update_and_persist_assigns_on_success_and_rolls_back_on_error() {
    let dir = scratch_dir("update");
    let path = dir.join("nested").join("settings.json");
    let mut settings = Settings {
        theme: "light".to_string(),
        ..Default::default()
    };
    update_and_persist(&path, &mut settings, |candidate| {
        candidate.theme = "dark".to_string();
        candidate.window_width = 1300;
    })
    .expect("持久化成功");
    assert_eq!(settings.theme, "dark");
    assert_eq!(settings.window_width, 1300);
    assert_eq!(load(&path).theme, "dark");

    let blocker = dir.join("blocker");
    std::fs::write(&blocker, b"file").unwrap();
    let bad_path = blocker.join("settings.json");
    let before = settings.clone();
    let err = update_and_persist(&bad_path, &mut settings, |candidate| {
        candidate.theme = "light".to_string();
        candidate.lang = "zh".to_string();
    })
    .expect_err("父路径是文件时保存失败");
    assert!(!err.is_empty());
    assert_eq!(settings, before, "保存失败必须回滚内存状态");
    let _ = std::fs::remove_dir_all(dir);
}
