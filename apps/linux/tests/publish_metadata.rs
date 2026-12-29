//! 商店 metadata 服务测试：平台规则、CJK 宽度、校验违规码、保注释往返与 locale 回退告警。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use polypack_gui_gtk::publish::metadata::MetadataSaveError;
use polypack_gui_gtk::publish::{
    MetadataDoc, Platform, length_units, load_locale_doc, locale_choices, locale_files,
    normalize_locale, save_validated, valid_locale_input, validate_doc,
};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "polypack-gtk-metadata-{tag}-{}-{}",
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

fn codes(doc: &MetadataDoc, platform: Platform, root: &Path) -> Vec<String> {
    validate_doc(platform, root, "default", doc)
        .into_iter()
        .map(|violation| violation.code)
        .collect()
}

#[test]
fn length_units_counts_cjk_and_fullwidth_as_two() {
    assert_eq!(length_units("abc"), 3);
    assert_eq!(length_units("中文"), 4);
    assert_eq!(length_units("ＡＢ"), 4);
    assert_eq!(length_units("a中b"), 4);
    assert_eq!(length_units(""), 0);
    assert_eq!(normalize_locale("  zh_CN \n"), "zh-cn");
    assert!(valid_locale_input("zh-CN"));
    assert!(valid_locale_input("default"));
    assert!(valid_locale_input("pt_BR"));
    assert!(!valid_locale_input(""));
    assert!(!valid_locale_input("../x"));
    assert!(!valid_locale_input("zh CN"));
}

#[test]
fn valid_docs_pass_for_both_platforms() {
    let dir = TempDir::new("valid");
    assert!(validate_doc(Platform::Wechat, &dir.path, "default", &wechat_doc()).is_empty());

    let root = dir.path.join("store").join("metadata");
    write_png(&root.join("alipay"), "screenshots/home.png");
    write_png(&root.join("alipay"), "screenshots/detail.png");
    let doc = alipay_doc();
    assert!(validate_doc(Platform::Alipay, &root, "default", &doc).is_empty());
    assert_eq!(
        Platform::from_channel("wechat-open-platform"),
        Some(Platform::Wechat)
    );
    assert_eq!(
        Platform::from_channel("alipay-open-platform"),
        Some(Platform::Alipay)
    );
    assert_eq!(Platform::from_channel("douyin-open-platform"), None);
}

#[test]
fn validation_reports_stable_codes_for_field_rules() {
    let dir = TempDir::new("violations");
    let root = dir.path.join("store").join("metadata");
    let mut doc = wechat_doc();
    doc.title = "短".to_string();
    doc.short_description = String::new();
    doc.full_description = "长".repeat(2001);
    doc.keywords.clear();
    doc.privacy_url = "ftp://example.test/privacy".to_string();
    doc.support_url = "https://example.test/support".to_string();
    let found = codes(&doc, Platform::Wechat, &root);
    for expected in [
        "metadata.field_too_short",
        "metadata.field_empty",
        "metadata.field_too_long",
        "metadata.keywords_too_few",
        "metadata.url_invalid",
    ] {
        assert!(
            found.contains(&expected.to_string()),
            "缺少违规码 {expected}: {found:?}"
        );
    }
    let violations = validate_doc(Platform::Wechat, &root, "zh-CN", &doc);
    assert!(violations.iter().all(|v| v.locale == "zh-cn"));
    let sorted = violations.windows(2).all(|pair| {
        (
            &pair[0].locale,
            &pair[0].field,
            &pair[0].code,
            &pair[0].message,
        ) <= (
            &pair[1].locale,
            &pair[1].field,
            &pair[1].code,
            &pair[1].message,
        )
    });
    assert!(sorted, "违规应按 locale/field/code/message 排序");

    let mut schema_bad = wechat_doc();
    schema_bad.schema = Some(2);
    assert_eq!(
        codes(&schema_bad, Platform::Wechat, &root),
        vec!["metadata.schema_unsupported"]
    );
    schema_bad.schema = None;
    assert_eq!(
        codes(&schema_bad, Platform::Wechat, &root),
        vec!["metadata.schema_missing"]
    );

    let mut keyword_bad = wechat_doc();
    keyword_bad.keywords = vec![String::new(), "很长".repeat(11)];
    let found = codes(&keyword_bad, Platform::Wechat, &root);
    assert!(found.contains(&"metadata.keyword_empty".to_string()));
    assert!(found.contains(&"metadata.keyword_too_long".to_string()));
    keyword_bad.keywords = (0..11).map(|i| format!("k{i}")).collect();
    assert!(
        codes(&keyword_bad, Platform::Wechat, &root)
            .contains(&"metadata.keywords_too_many".to_string())
    );
}

#[test]
fn screenshot_rules_check_count_extension_and_files() {
    let dir = TempDir::new("shots");
    let root = dir.path.join("store").join("metadata");
    let alipay_dir = root.join("alipay");
    let mut doc = alipay_doc();
    let found = codes(&doc, Platform::Alipay, &root);
    assert!(found.contains(&"metadata.screenshot_path_missing".to_string()));

    write_png(&alipay_dir, "screenshots/home.gif");
    doc.screenshots = vec!["screenshots/home.gif".to_string()];
    let found = codes(&doc, Platform::Alipay, &root);
    assert!(found.contains(&"metadata.screenshot_extension".to_string()));
    assert!(found.contains(&"metadata.screenshots_too_few".to_string()));

    doc.screenshots = vec!["../escape.png".to_string(), "C:\\abs.png".to_string()];
    let found = codes(&doc, Platform::Alipay, &root);
    assert!(found.contains(&"metadata.screenshot_path_invalid".to_string()));

    doc.screenshots = (0..6).map(|i| format!("screenshots/{i}.png")).collect();
    assert!(
        codes(&doc, Platform::Alipay, &root).contains(&"metadata.screenshots_too_many".to_string())
    );

    write_png(&alipay_dir, "screenshots/home.png");
    write_png(&alipay_dir, "screenshots/detail.png");
    assert!(validate_doc(Platform::Alipay, &root, "default", &alipay_doc()).is_empty());

    let mut wechat = wechat_doc();
    wechat.screenshots = vec!["screenshots/home.gif".to_string()];
    write_png(&root.join("wechat"), "screenshots/home.gif");
    assert!(validate_doc(Platform::Wechat, &root, "default", &wechat).is_empty());
}

#[test]
fn save_preserves_comments_and_roundtrips() {
    let dir = TempDir::new("save");
    let root = dir.path.join("store").join("metadata");
    let platform_dir = root.join("wechat");
    std::fs::create_dir_all(&platform_dir).unwrap();
    let path = platform_dir.join("default.toml");
    std::fs::write(
        &path,
        "# 顶部注释\nschema = 1\n# 标题注释\ntitle = \"旧标题\"\nshort_description = \"旧简介\"\nfull_description = \"旧长描述\"\nkeywords = [\"旧词\"]\nscreenshots = []\nprivacy_url = \"https://example.test/privacy\"\nsupport_url = \"https://example.test/support\"\ncustom_field = \"keep\"\n",
    )
    .unwrap();
    let mut doc = load_locale_doc(&root, Platform::Wechat, "default")
        .unwrap()
        .expect("可读");
    assert_eq!(doc.title, "旧标题");
    assert_eq!(doc.schema, Some(1));
    doc.title = "新标题内容".to_string();
    doc.keywords = vec!["新词".to_string(), "第二个".to_string()];
    let saved = save_validated(&root, Platform::Wechat, "default", &doc).expect("保存成功");
    assert_eq!(saved, path);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("# 顶部注释"));
    assert!(text.contains("# 标题注释"));
    assert!(text.contains("新标题内容"));
    assert!(
        text.contains("custom_field = \"keep\""),
        "未知键须保留：{text}"
    );
    let loaded = load_locale_doc(&root, Platform::Wechat, "default")
        .unwrap()
        .unwrap();
    assert_eq!(loaded, doc);

    // 原子写：同目录不应残留临时文件。
    let leftovers: Vec<String> = std::fs::read_dir(&platform_dir)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .filter(|name| name.contains(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "残留临时文件: {leftovers:?}");
}

#[test]
fn save_validated_rejects_invalid_docs_and_locales() {
    let dir = TempDir::new("reject");
    let root = dir.path.join("store").join("metadata");
    let mut doc = wechat_doc();
    doc.title = "a".to_string();
    let err = save_validated(&root, Platform::Wechat, "default", &doc).expect_err("违规不写盘");
    assert!(matches!(err, MetadataSaveError::Invalid(_)));
    assert!(!root.join("wechat").join("default.toml").exists());
    assert!(err.text("zh").contains("材料校验失败"));

    let valid = wechat_doc();
    let err = save_validated(&root, Platform::Wechat, "../bad", &valid).expect_err("非法 locale");
    assert!(matches!(err, MetadataSaveError::InvalidLocale(_)));

    // 缺少 default.toml 时必须拒绝（与 CLI metadata::load 同口径）。
    let err = save_validated(&root, Platform::Wechat, "zh-CN", &valid)
        .expect_err("缺少 default.toml 不得写盘");
    match err {
        MetadataSaveError::Invalid(violations) => assert!(
            violations
                .iter()
                .any(|violation| violation.code == "metadata.default_missing"),
            "{violations:?}"
        ),
        other => panic!("应返回校验违规：{other:?}"),
    }
    assert!(!root.join("wechat").join("zh-cn.toml").exists());

    let saved = save_validated(&root, Platform::Wechat, "default", &valid).expect("default 写盘");
    assert_eq!(saved, root.join("wechat").join("default.toml"));
    let saved = save_validated(&root, Platform::Wechat, "zh-CN", &valid).expect("新 locale 写盘");
    assert_eq!(saved, root.join("wechat").join("zh-cn.toml"));
    assert_eq!(
        locale_files(&root, Platform::Wechat),
        vec!["default".to_string(), "zh-cn".to_string()]
    );
    let choices = locale_choices(&root, Platform::Wechat);
    assert_eq!(choices[..3], ["default", "zh-CN", "en-US"]);
    assert!(!choices.iter().any(|choice| choice == "zh-cn"));

    // 已有大小写文件名按归一 locale 命中既有文件，而非另写一份。
    let alipay = alipay_doc();
    write_png(&root.join("alipay"), "screenshots/home.png");
    write_png(&root.join("alipay"), "screenshots/detail.png");
    save_validated(&root, Platform::Alipay, "default", &alipay).expect("alipay default 写盘");
    let mixed = root.join("alipay").join("zh-CN.toml");
    std::fs::write(&mixed, "# keep\nschema = 1\n").unwrap();
    // 其他 locale 不完整时不能保存（整组校验），且原文件必须保持不变。
    let other = root.join("alipay").join("en-us.toml");
    std::fs::write(&other, "schema = 1\n").unwrap();
    let err = save_validated(&root, Platform::Alipay, "zh_cn", &alipay)
        .expect_err("其他 locale 违规须阻止保存");
    match err {
        MetadataSaveError::Invalid(violations) => assert!(
            violations
                .iter()
                .any(|violation| violation.locale == "en-us"),
            "{violations:?}"
        ),
        other => panic!("应返回校验违规：{other:?}"),
    }
    assert!(std::fs::read_to_string(&mixed).unwrap().contains("# keep"));
    std::fs::remove_file(&other).unwrap();
    // 目标 locale 既有文件可解析但字段不全时，允许用合法文档修复并保留注释/未知键。
    let saved = save_validated(&root, Platform::Alipay, "zh_cn", &alipay).expect("命中既有文件");
    assert_eq!(saved, mixed);
    let text = std::fs::read_to_string(&mixed).unwrap();
    assert!(text.contains("# keep"), "{text}");
    assert_eq!(
        load_locale_doc(&root, Platform::Alipay, "zh-cn")
            .unwrap()
            .unwrap(),
        alipay
    );
}
