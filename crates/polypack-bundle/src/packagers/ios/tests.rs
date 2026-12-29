//! 模块单元测试（从原文件拆出）。

use super::*;

fn product() -> ProductInfo {
    ProductInfo {
        name: "Pax Notes".to_string(),
        version: "1.2.3".to_string(),
        identifier: "com.polypack.paxnotes".to_string(),
        manufacturer: "PolyPack".to_string(),
        description: "示例".to_string(),
        homepage: None,
    }
}

/// 共享 scheme 与 pbxproj 的 target id 必须一致（xcodebuild 按 BlueprintIdentifier 解析）。
#[test]
fn scheme_target_id_matches_pbxproj() {
    let product = product();
    let scheme = skeleton_scheme(&product);
    assert!(
        scheme.contains(&format!("BlueprintIdentifier = \"{TARGET_ID}\"")),
        "scheme 未引用 app target：{scheme}"
    );
    assert!(
        scheme.contains("container:Pax Notes.xcodeproj"),
        "scheme 的容器须指向骨架工程：{scheme}"
    );
    let pbxproj = skeleton_pbxproj(
        &product,
        "pax_core",
        Path::new("/out/Pax Notes.xcframework"),
        Path::new("/root/bridge/swift/pax_core.swift"),
        &IOS_PLATFORM,
    );
    assert!(
        pbxproj.contains(&format!("{TARGET_ID} /* Pax Notes */ = {{")),
        "pbxproj 的 target id 与 scheme 不一致"
    );
    // 绑定引用按实参落 → 绝对引用（`bindings_dir` 未必在 `<out>` 下，写死相对路径
    // 会让 xcodebuild archive 找不到构建输入）。
    assert!(
        pbxproj
            .contains("path = \"/root/bridge/swift/pax_core.swift\"; sourceTree = \"<absolute>\""),
        "绑定文件须按实际落点绝对引用：{pbxproj}"
    );
}

/// Swift 标识符派生：非字母数字丢弃、数字开头前置。
#[test]
fn swift_ident_is_a_valid_identifier() {
    assert_eq!(swift_ident(&product()), "PaxNotes");
    let mut numeric = product();
    numeric.name = "2048 Game".to_string();
    assert_eq!(swift_ident(&numeric), "App2048Game");
}

/// T-M4-07：平台描述符服务范围闭合（只认 ios / tvos），两平台差异点不串台。
#[test]
fn apple_platform_descriptors_are_closed_and_distinct() {
    for (id, platform) in [("ios", &IOS_PLATFORM), ("tvos", &TVOS_PLATFORM)] {
        assert_eq!(apple_platform(id).map(|p| p.id), Some(id));
        assert_eq!(platform.id, id, "描述符 id 与查表键一致");
        assert_eq!(
            platform.slices(),
            [platform.device_slice, platform.sim_slice]
        );
    }
    assert!(
        apple_platform("watchos").is_none(),
        "非 Apple TV 域目标不服务"
    );
    assert!(apple_platform("macos").is_none(), "macOS 有独立 dmg 链");

    let (ios, tvos) = (&IOS_PLATFORM, &TVOS_PLATFORM);
    for (field, left, right) in [
        ("sdkroot", ios.sdkroot, tvos.sdkroot),
        ("destination", ios.destination, tvos.destination),
        ("deployment_key", ios.deployment_key, tvos.deployment_key),
        (
            "deployment_target",
            ios.deployment_target,
            tvos.deployment_target,
        ),
        ("device_family", ios.device_family, tvos.device_family),
        ("device_slice", ios.device_slice, tvos.device_slice),
        ("sim_slice", ios.sim_slice, tvos.sim_slice),
        ("device_triple", ios.device_triple, tvos.device_triple),
    ] {
        assert_ne!(left, right, "{field} 两平台不得同值");
    }
    assert_eq!(
        tvos.sim_triples.len(),
        1,
        "tvOS 模拟器单架构：无 lipo 合并步"
    );
    assert_eq!(ios.sim_triples.len(), 2, "iOS 模拟器双架构合一");
}

/// T-M4-07：tvOS 骨架落 tvOS SDK / 部署目标 / 设备族，且 Info.plist 不带 iOS 专属键。
#[test]
fn tvos_skeleton_drops_ios_only_keys_and_switches_sdk() {
    let product = product();
    let pbxproj = skeleton_pbxproj(
        &product,
        "pax_core",
        Path::new("/out/Pax Notes.xcframework"),
        Path::new("/root/bridge/swift/pax_core.swift"),
        &TVOS_PLATFORM,
    );
    assert!(pbxproj.contains("SDKROOT = appletvos;"), "{pbxproj}");
    assert!(
        pbxproj.contains("TVOS_DEPLOYMENT_TARGET = 15.1;"),
        "{pbxproj}"
    );
    assert!(
        pbxproj.contains("TARGETED_DEVICE_FAMILY = \"3\";"),
        "{pbxproj}"
    );
    assert!(
        !pbxproj.contains("IPHONEOS_DEPLOYMENT_TARGET"),
        "tvOS 骨架不得残留 iOS 部署目标键"
    );

    let tvos_plist = skeleton_info_plist(&product, &TVOS_PLATFORM);
    for key in [
        "LSRequiresIPhoneOS",
        "UILaunchScreen",
        "UIInterfaceOrientation",
    ] {
        assert!(!tvos_plist.contains(key), "tvOS Info.plist 不得带 {key}");
    }
    assert!(tvos_plist.contains("<key>CFBundlePackageType</key><string>APPL</string>"));
    let ios_plist = skeleton_info_plist(&product, &IOS_PLATFORM);
    assert!(ios_plist.contains("<key>LSRequiresIPhoneOS</key><true/>"));
}

/// 导出方式白名单：缺省值 + 非法值响亮拒绝。
#[test]
fn export_method_whitelist() {
    assert_eq!(parse_export_method(None).unwrap(), "development");
    assert_eq!(
        parse_export_method(Some("app-store-connect")).unwrap(),
        "app-store-connect"
    );
    let err = parse_export_method(Some("bogus")).expect_err("非法导出方式应报错");
    assert!(matches!(err, BundleError::InvalidInput { .. }));
}
