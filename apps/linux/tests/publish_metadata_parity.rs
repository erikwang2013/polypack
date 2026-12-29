//! 商店 metadata 目录级校验与写入安全测试：default.toml 必填、全 locale 校验、类型错误与不可解析文件保护。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use polypack_gui_gtk::publish::metadata::MetadataSaveError;
use polypack_gui_gtk::publish::{
    DEFAULT_LOCALE, MetadataDoc, Platform, fallback_warning, load_locale_doc, save_validated,
    validate_doc, validate_metadata_dir,
};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "polypack-gtk-metadata-parity-{tag}-{}-{}",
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

fn wechat_doc() -> MetadataDoc {
    MetadataDoc {
        schema: Some(1),
        title: "示例小程序".to_string(),
        short_description: "这是一个用于测试的示例小程序简介".to_string(),
        full_description: "这是一个用于测试的示例小程序完整描述，内容长度满足微信规则。"
            .to_string(),
        keywords: vec!["示例".to_string(), "测试".to_string()],
        screenshots: vec![],
        privacy_url: "https://example.test/privacy".to_string(),
        support_url: "https://example.test/support".to_string(),
    }
}

fn alipay_doc() -> MetadataDoc {
    MetadataDoc {
        schema: Some(1),
        title: "示例支付宝小程序".to_string(),
        short_description: "支付宝小程序示例简介".to_string(),
        full_description:
            "这是一个满足支付宝长度要求的示例小程序完整描述文本，包含足够多的字符用于通过校验。"
                .to_string(),
        keywords: vec!["示例".to_string()],
        screenshots: vec![
            "screenshots/home.png".to_string(),
            "screenshots/detail.png".to_string(),
        ],
        privacy_url: "https://example.test/privacy".to_string(),
        support_url: "https://example.test/support".to_string(),
    }
}

fn write_png(platform_dir: &Path, relative: &str) {
    let path = platform_dir.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"png").unwrap();
}

#[test]
fn validation_covers_all_locales_types_and_unparsable_files() {
    let dir = TempDir::new("parity");
    let root = dir.path.join("store").join("metadata");
    let platform_dir = root.join("wechat");
    std::fs::create_dir_all(&platform_dir).unwrap();
    assert!(
        validate_metadata_dir(&root, Platform::Wechat)
            .iter()
            .any(|violation| violation.code == "metadata.default_missing")
    );

    save_validated(&root, Platform::Wechat, "default", &wechat_doc()).expect("default 保存");
    // 第二个 locale 违规必须被整组校验发现，即使目标 locale 自身有效。
    std::fs::write(
        platform_dir.join("zh-cn.toml"),
        "schema = 1\ntitle = \"短\"\nshort_description = \"这是一个用于测试的示例小程序简介\"\nfull_description = \"这是一个用于测试的示例小程序完整描述，内容长度满足微信规则。\"\nkeywords = [\"示例\"]\nscreenshots = []\nprivacy_url = \"https://example.test/privacy\"\nsupport_url = \"https://example.test/support\"\n",
    )
    .unwrap();
    let err = save_validated(&root, Platform::Wechat, "default", &wechat_doc())
        .expect_err("其他 locale 过短须阻止保存");
    match err {
        MetadataSaveError::Invalid(violations) => assert!(
            violations
                .iter()
                .any(|v| v.locale == "zh-cn" && v.field == "title"),
            "{violations:?}"
        ),
        other => panic!("应返回校验违规：{other:?}"),
    }

    // 类型错误必须显式报错，不得静默当作空串。
    std::fs::write(platform_dir.join("zh-cn.toml"), "schema = 1\ntitle = 123\n").unwrap();
    let err = load_locale_doc(&root, Platform::Wechat, "zh-cn").expect_err("类型错误须报错");
    assert!(err.contains("类型"), "{err}");
    assert!(MetadataDoc::from_toml_text("schema = 1\nkeywords = [1]\n").is_err());
    assert!(MetadataDoc::from_toml_text("schema = \"1\"\n").is_err());
    let err = save_validated(&root, Platform::Wechat, "default", &wechat_doc())
        .expect_err("其他 locale 类型错误须阻止保存");
    match err {
        MetadataSaveError::Invalid(violations) => assert!(
            violations
                .iter()
                .any(|v| v.locale == "zh-cn" && v.code == "metadata.parse"),
            "{violations:?}"
        ),
        other => panic!("应返回校验违规：{other:?}"),
    }

    // 缺字段与重复 locale 按 CLI 稳定码报告。
    std::fs::write(
        platform_dir.join("zh-cn.toml"),
        "schema = 1\nkeywords = [\"示例\"]\n",
    )
    .unwrap();
    std::fs::write(
        platform_dir.join("zh_CN.toml"),
        "schema = 1\ntitle = \"标题\"\n",
    )
    .unwrap();
    let found = validate_metadata_dir(&root, Platform::Wechat);
    assert!(
        found.iter().any(|v| v.code == "metadata.locale_duplicate"),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|v| v.locale == "zh-cn" && v.code == "metadata.field_missing"),
        "{found:?}"
    );

    // 无法解析的既有文件：拒绝保存且保留原文件字节。
    std::fs::remove_file(platform_dir.join("zh-cn.toml")).unwrap();
    std::fs::remove_file(platform_dir.join("zh_CN.toml")).unwrap();
    let broken = platform_dir.join("default.toml");
    let original = b"# broken\nschema = 1\ntitle = [\n";
    std::fs::write(&broken, original).unwrap();
    assert!(load_locale_doc(&root, Platform::Wechat, "default").is_err());
    let err = save_validated(&root, Platform::Wechat, "default", &wechat_doc())
        .expect_err("解析失败必须阻止保存");
    assert!(matches!(err, MetadataSaveError::Invalid(_)));
    assert!(polypack_gui_gtk::publish::metadata::save_doc(&broken, &wechat_doc()).is_err());
    assert_eq!(std::fs::read(&broken).unwrap(), original, "原文件必须保留");
}

#[test]
fn fallback_warning_matches_cli_wording() {
    let available = vec![DEFAULT_LOCALE.to_string(), "en-us".to_string()];
    let warning = fallback_warning("zh-CN", &available).expect("应回退告警");
    assert!(warning.contains("zh-CN"));
    assert!(warning.contains("default"));
    assert!(fallback_warning("en-US", &available).is_none());
    assert!(fallback_warning("zh-CN", &["en-us".to_string()]).is_none());
    assert!(
        load_locale_doc(Path::new("/nonexistent"), Platform::Wechat, "default")
            .unwrap()
            .is_none()
    );
}

#[test]
fn screenshot_symlinks_are_rejected_not_treated_as_missing() {
    use polypack_gui_gtk::publish::metadata_validate::{
        ScreenshotStatus, copy_screenshot, inspect_screenshot, screenshots_dir_checked,
    };
    let dir = TempDir::new("symlink");
    let root = dir.path.join("store").join("metadata");
    let platform = root.join("alipay");
    write_png(&platform, "screenshots/home.png");
    write_png(&platform, "screenshots/detail.png");
    let outside = dir.path.join("outside.png");
    std::fs::write(&outside, b"secret").unwrap();

    std::fs::remove_file(platform.join("screenshots/detail.png")).unwrap();
    std::os::unix::fs::symlink(&outside, platform.join("screenshots/detail.png")).unwrap();
    let doc = alipay_doc();
    let violations = validate_doc(Platform::Alipay, &root, "default", &doc);
    assert!(
        violations
            .iter()
            .any(|v| v.field == "screenshots[1]" && v.code == "metadata.screenshot_path_invalid"),
        "{violations:?}"
    );
    assert!(
        !violations
            .iter()
            .any(|v| v.field == "screenshots[1]" && v.code == "metadata.screenshot_path_missing"),
        "符号链接不得被当作缺失：{violations:?}"
    );
    assert!(matches!(
        inspect_screenshot(&root, Platform::Alipay, "screenshots/detail.png"),
        ScreenshotStatus::Symlink
    ));

    // 悬空符号链接同样视为违规，而不是缺失。
    std::fs::remove_file(platform.join("screenshots/detail.png")).unwrap();
    std::os::unix::fs::symlink(
        dir.path.join("gone.png"),
        platform.join("screenshots/detail.png"),
    )
    .unwrap();
    let dangling = validate_doc(Platform::Alipay, &root, "default", &doc);
    assert!(
        dangling.iter().any(|v| {
            v.field == "screenshots[1]" && v.code == "metadata.screenshot_path_invalid"
        })
    );
    assert!(
        !dangling.iter().any(|v| {
            v.field == "screenshots[1]" && v.code == "metadata.screenshot_path_missing"
        })
    );

    // 外部目标符号链接：copy_screenshot 拒绝，不写穿链接。
    let source = dir.path.join("shot.png");
    std::fs::write(&source, b"new-shot").unwrap();
    let dest_link = platform.join("screenshots/shot.png");
    let clobber = dir.path.join("clobber.txt");
    std::os::unix::fs::symlink(&clobber, &dest_link).unwrap();
    let err = copy_screenshot(&source, &root, Platform::Alipay).unwrap_err();
    assert!(err.contains("符号链接"), "{err}");
    assert!(!clobber.exists(), "不得跟随目标符号链接写入");

    // 源符号链接被拒绝。
    let source_link = dir.path.join("source-link.png");
    std::os::unix::fs::symlink(&outside, &source_link).unwrap();
    assert!(copy_screenshot(&source_link, &root, Platform::Alipay).is_err());

    // 正常复制使用 create_new：不覆盖，自动改名。
    std::fs::remove_file(&dest_link).unwrap();
    let first = copy_screenshot(&source, &root, Platform::Alipay).unwrap();
    assert_eq!(first.file_name().unwrap(), "shot.png");
    assert_eq!(std::fs::read(&first).unwrap(), b"new-shot");
    let second = copy_screenshot(&source, &root, Platform::Alipay).unwrap();
    assert_eq!(second.file_name().unwrap(), "shot-2.png");
    assert_eq!(std::fs::read(&first).unwrap(), b"new-shot");

    // 平台截图目录本身是符号链接时拒绝。
    let other_root = dir.path.join("other");
    let other_platform = other_root.join("alipay");
    std::fs::create_dir_all(&other_platform).unwrap();
    std::os::unix::fs::symlink(
        platform.join("screenshots"),
        other_platform.join("screenshots"),
    )
    .unwrap();
    assert!(screenshots_dir_checked(&other_root, Platform::Alipay).is_err());
}
