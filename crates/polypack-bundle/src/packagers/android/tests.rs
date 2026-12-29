//! 模块单元测试（从原文件拆出）。

use super::*;

#[test]
fn old_jdk_failures_get_a_fix_hint_not_a_stack() {
    // 样本取自真实 `java -version` 输出（stderr）：老式 1.x 命名与 JEP 223 都要解析出来。
    let java8 =
        "java version \"1.8.0_402\"\nJava(TM) SE Runtime Environment (build 1.8.0_402-b06)\n";
    let hint = old_jdk_hint(java8).expect("JDK 8 需要提示");
    assert!(hint.contains("JDK 8") && hint.contains("JDK 17+"), "{hint}");
    assert!(
        old_jdk_hint("openjdk version \"11.0.22\" 2024-01-16\n")
            .expect("JDK 11 需要提示")
            .contains("JDK 11")
    );
    // ≥ 17 与不可解析的输出：不给提示（不遮蔽 d8 自己的错误）。
    assert!(old_jdk_hint("openjdk version \"17.0.10\" 2024-01-16\n").is_none());
    assert!(old_jdk_hint("openjdk version \"18.0.2.1\" 2022-08-18\n").is_none());
    assert!(old_jdk_hint("no version here").is_none());
}

#[test]
fn version_code_is_derived_from_semver() {
    assert_eq!(derive_version_code("1.2.3", None), 10203);
    assert_eq!(derive_version_code("2.0.0", None), 20000);
    assert_eq!(derive_version_code("1.2.3-beta.1", None), 10203);
    assert_eq!(derive_version_code("1.2.3", Some(7)), 7);
    assert!(derive_version_code("999999.0.0", None) <= 2_100_000_000);
}

#[test]
fn app_id_maps_to_a_java_package() {
    // 连字符（polypack-cli 的 `com.polypack.<kebab>` 约定）折叠为 `_`，其余原样。
    assert_eq!(
        android_package("com.polypack.pax-notes").expect("可映射"),
        "com.polypack.pax_notes"
    );
    assert_eq!(
        android_package("com.polypack.paxnotes").expect("可映射"),
        "com.polypack.paxnotes"
    );
    assert_eq!(
        android_package("com.1pax.app").expect("数字段可补 `_`"),
        "com._1pax.app"
    );
    // 单段 / 空段无法成为 Java 包名：如实报错，不猜。
    assert!(android_package("paxnotes").is_err());
    assert!(android_package("com..app").is_err());
}

#[test]
fn density_buckets_follow_the_spec() {
    assert_eq!(density_bucket(Some(256)), Some("xxxhdpi"));
    assert_eq!(density_bucket(Some(128)), Some("xhdpi"));
    assert_eq!(density_bucket(Some(48)), Some("mdpi"));
    assert_eq!(density_bucket(Some(16)), None);
    assert_eq!(density_bucket(None), None);
}

#[test]
fn abi_order_is_fixed_when_filters_are_empty() {
    let android = AndroidInputs {
        native_libs: vec![
            crate::inputs::NativeLib {
                abi: "x86_64".to_string(),
                path: PathBuf::from("x86_64/libpax.so"),
            },
            crate::inputs::NativeLib {
                abi: "arm64-v8a".to_string(),
                path: PathBuf::from("arm64-v8a/libpax.so"),
            },
        ],
        ..AndroidInputs::default()
    };
    assert_eq!(selected_abis(&android), ["arm64-v8a", "x86_64"]);
    let filtered = AndroidInputs {
        abi_filters: vec!["x86_64".to_string()],
        ..android
    };
    assert_eq!(selected_abis(&filtered), ["x86_64"]);
}

/// TV 清单断言用的 Stage（纯路径推导，不触碰文件系统）。
fn tv_stage() -> Stage {
    let root = PathBuf::from("stage");
    Stage {
        manifest: root.join("AndroidManifest.xml"),
        compiled: Vec::new(),
        generated_res: root.join("generated-res"),
        linked: root.join("linked.apk"),
        proto: root.join("proto.apk"),
        dex_dir: root.join("dex"),
        assembled: root.join("assembled.apk"),
        module: root.join("base.zip"),
        config: root.join("BundleConfig.json"),
        apk: root.join("out-unsigned.apk"),
        aab: root.join("out.aab"),
        apks: root.join("out.apks"),
        version_code: 10203,
        version_name: "1.2.3".to_string(),
        target_sdk: 36,
        root,
    }
}

fn tv_product() -> ProductInfo {
    ProductInfo {
        name: "Pax Notes".to_string(),
        version: "1.2.3".to_string(),
        identifier: "com.polypack.paxnotes".to_string(),
        manufacturer: "PolyPack".to_string(),
        description: "Pax 示例笔记应用".to_string(),
        homepage: None,
    }
}

#[test]
fn tv_manifest_carries_leanback_lines_and_optional_banner() {
    let stage = tv_stage();
    let product = tv_product();
    let package = android_package(&product.identifier).expect("可映射");

    // 无 res 输入（生成 res）：Leanback 两行在、banner 不写（不伪造资源）；AAB 口径不受影响。
    let android = AndroidInputs::default();
    let tv = generated_manifest(
        &product,
        &package,
        &android,
        &stage,
        false,
        tv_flavor("android-tv"),
    );
    assert!(
        tv.contains(
            "<uses-feature android:name=\"android.software.leanback\" android:required=\"true\" />"
        ),
        "{tv}"
    );
    assert!(
            tv.contains(
                "<uses-feature android:name=\"android.hardware.touchscreen\" android:required=\"false\" />"
            ),
            "{tv}"
        );
    assert!(!tv.contains("android:banner"), "{tv}");
    let aab = generated_manifest(&product, &package, &android, &stage, false, AAB_FLAVOR);
    assert!(
        !aab.contains("leanback") && !aab.contains("touchscreen"),
        "{aab}"
    );

    // 输入 res 里画了 drawable*/tv_banner.*：banner 引用出现；无 tv_banner 的 res 仍不写。
    let base = std::env::temp_dir().join(format!("polypack-tv-banner-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let drawable = base.join("res/drawable-xhdpi");
    std::fs::create_dir_all(&drawable).expect("建 drawable");
    std::fs::write(drawable.join("tv_banner.png"), b"png").expect("写 banner");
    let with_banner = AndroidInputs {
        res: vec![base.join("res")],
        ..AndroidInputs::default()
    };
    assert!(has_tv_banner(&with_banner));
    let manifest = generated_manifest(
        &product,
        &package,
        &with_banner,
        &stage,
        false,
        tv_flavor("fire-tv"),
    );
    assert!(
        manifest.contains("android:banner=\"@drawable/tv_banner\""),
        "{manifest}"
    );

    let elsewhere = base.join("res2/drawable");
    std::fs::create_dir_all(&elsewhere).expect("建 drawable");
    std::fs::write(elsewhere.join("ic_launcher.png"), b"png").expect("写图标");
    let no_banner = AndroidInputs {
        res: vec![base.join("res2")],
        ..AndroidInputs::default()
    };
    assert!(!has_tv_banner(&no_banner));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn automotive_manifest_carries_the_automotive_feature_only() {
    // 结构断言不依赖 SDK：AAOS 清单变体由同一 `generated_manifest` 生成（T-M6-11）。
    let stage = tv_stage();
    let product = tv_product();
    let package = android_package(&product.identifier).expect("可映射");
    let manifest = generated_manifest(
        &product,
        &package,
        &AndroidInputs::default(),
        &stage,
        false,
        AUTOMOTIVE_FLAVOR,
    );
    assert!(
            manifest.contains(
                "<uses-feature android:name=\"android.hardware.type.automotive\" android:required=\"true\" />"
            ),
            "{manifest}"
        );
    assert!(
        !manifest.contains("leanback") && !manifest.contains("android:banner"),
        "AAOS 不叠加 TV 清单行：{manifest}"
    );
    // AAB / TV 口径不受影响。
    let aab = generated_manifest(
        &product,
        &package,
        &AndroidInputs::default(),
        &stage,
        false,
        AAB_FLAVOR,
    );
    assert!(!aab.contains("automotive"), "{aab}");
}

#[test]
fn wear_manifest_carries_the_watch_feature_only() {
    // 结构断言不依赖 SDK：Wear 清单变体由同一 `generated_manifest` 生成（T-M7-02）。
    let stage = tv_stage();
    let product = tv_product();
    let package = android_package(&product.identifier).expect("可映射");
    let android = AndroidInputs {
        min_sdk: WEAR_MIN_API,
        ..AndroidInputs::default()
    };
    let manifest = generated_manifest(&product, &package, &android, &stage, false, WEAR_FLAVOR);
    assert!(
            manifest.contains(
                "<uses-feature android:name=\"android.hardware.type.watch\" android:required=\"true\" />"
            ),
            "{manifest}"
        );
    assert!(
        !manifest.contains("leanback") && !manifest.contains("android.hardware.type.automotive"),
        "Wear 不叠加 TV / 车机清单行：{manifest}"
    );
    assert_eq!(validate_wear_manifest(&manifest), Ok(()), "{manifest}");
    // 默认 minSdk（24）低于 Wear 下限：校验器拒绝，打包侧由 `android_for` 抬到 26。
    let low = generated_manifest(
        &product,
        &package,
        &AndroidInputs::default(),
        &stage,
        false,
        WEAR_FLAVOR,
    );
    assert!(validate_wear_manifest(&low).is_err());
    let aab = generated_manifest(&product, &package, &android, &stage, false, AAB_FLAVOR);
    assert!(!aab.contains("type.watch"), "{aab}");
}

#[test]
fn grapheneos_uses_the_vanilla_apk_flavor() {
    // 无设备专属清单注入：GrapheneOS 是普通 APK，不是 TV / 车机 / Wear 变体。
    let stage = tv_stage();
    let product = tv_product();
    let package = android_package(&product.identifier).expect("可映射");
    let manifest = generated_manifest(
        &product,
        &package,
        &AndroidInputs::default(),
        &stage,
        false,
        GRAPHENEOS_FLAVOR,
    );
    assert!(
        !manifest.contains("leanback")
            && !manifest.contains("type.automotive")
            && !manifest.contains("type.watch"),
        "{manifest}"
    );
    assert!(!manifest.contains("android:banner"), "{manifest}");
    assert!(GrapheneOs.serves("grapheneos"));
    assert!(!GrapheneOs.serves("android"));
    assert_eq!(GrapheneOs.format(), APK);
}
