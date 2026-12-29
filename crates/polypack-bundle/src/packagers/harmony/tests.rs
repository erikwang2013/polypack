//! 模块单元测试（从原文件拆出）。

use super::*;

/// 内建 harmonyos 目标声明（测试经注册表取真声明，避免手抄字段漂移）。
fn harmony_spec() -> TargetSpec {
    polypack_targets::Registry::builtin()
        .get("harmonyos")
        .expect("内建 harmonyos 目标")
        .clone()
}

fn product() -> ProductInfo {
    ProductInfo {
        name: "Pax Notes".to_string(),
        version: "1.2.3".to_string(),
        identifier: "com.polypack.paxnotes".to_string(),
        manufacturer: "PolyPack".to_string(),
        description: "Pax 示例笔记应用".to_string(),
        homepage: None,
    }
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("polypack-hap-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建临时目录");
    dir
}

#[test]
fn serves_harmonyos_tv_through_the_same_chain() {
    assert!(HarmonyHap.serves("harmonyos"));
    assert!(HarmonyHap.serves("harmonyos-tv"));
    assert!(!HarmonyHap.serves("android"));
}

#[test]
fn format_mismatch_is_rejected() {
    let mut spec = harmony_spec();
    spec.package.format = "aab".to_string();
    let inputs = BundleInputs::new(product(), scratch("fmt").join("out"));
    let err = HarmonyHap
        .plan(&inputs, &spec)
        .expect_err("格式不符必须报错");
    assert!(matches!(err, BundleError::InvalidInput { .. }));
    assert_eq!(err.code(), crate::error::codes::E_BND_0003);
}

#[test]
fn bundle_name_folds_hyphens_for_harmonyos() {
    assert_eq!(
        bundle_name("com.polypack.pax-notes"),
        "com.polypack.pax_notes"
    );
    assert_eq!(
        bundle_name("com.polypack.paxnotes"),
        "com.polypack.paxnotes"
    );
    assert_eq!(bundle_name("com.1pax.app"), "com._1pax.app");
}

#[test]
fn project_source_prefers_template_then_skeleton() {
    // 宿主根下有 harmony/ 实例 → 复用。
    let host = scratch("reuse");
    let project = host.join("harmony");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join(PROJECT_MARKER), "{}").unwrap();
    let inputs = BundleInputs::new(product(), host.join("out"));
    let harmony = HarmonyInputs {
        host_project: Some(host.clone()),
        hvigorw: Some(PathBuf::from("/polypack-no-hvigorw")),
        ..HarmonyInputs::default()
    };
    let staged = stage(&inputs, &harmony, &fake_tools());
    assert!(!staged.skeleton);
    assert_eq!(staged.project, project);

    // 宿主根自身是工程（host 直接指到工程）→ 复用。
    let direct = scratch("direct");
    std::fs::write(direct.join(PROJECT_MARKER), "{}").unwrap();
    let harmony = HarmonyInputs {
        host_project: Some(direct.clone()),
        ..HarmonyInputs::default()
    };
    let staged = stage(&inputs, &harmony, &fake_tools());
    assert!(!staged.skeleton);
    assert_eq!(staged.project, direct);

    // 都没有 → 骨架落到 <宿主根>/harmony/。
    let empty = scratch("skeleton");
    let harmony = HarmonyInputs {
        host_project: Some(empty.clone()),
        ..HarmonyInputs::default()
    };
    let staged = stage(&inputs, &harmony, &fake_tools());
    assert!(staged.skeleton);
    assert_eq!(staged.project, empty.join("harmony"));
}

fn fake_tools() -> HarmonyTools {
    HarmonyTools {
        hvigorw: PathBuf::from("/polypack-no-hvigorw"),
        ohpm: None,
    }
}

#[test]
fn skeleton_plan_carries_configs_and_hvigor_command() {
    // 假 hvigorw（is_file 即可）让 plan 走完整纯函数路径；骨架不碰 ohpm。
    let base = scratch("plan");
    let fake = base.join("hvigorw");
    std::fs::write(&fake, "#!/bin/sh\n").unwrap();
    let host = base.join("project");
    std::fs::create_dir_all(&host).unwrap();
    let inputs = BundleInputs::new(product(), base.join("out"));
    let spec = harmony_spec();
    let mut bounds = inputs.clone();
    bounds.harmony = Some(HarmonyInputs {
        host_project: Some(host.clone()),
        hvigorw: Some(fake.clone()),
        ..HarmonyInputs::default()
    });

    let plan = HarmonyHap.plan(&bounds, &spec).expect("骨架计划");
    let paths: Vec<String> = plan
        .scripts
        .iter()
        .map(|script| script.path.display().to_string())
        .collect();
    for required in [
        "build-profile.json5",
        "hvigorfile.ts",
        "oh-package.json5",
        "hvigor/hvigor-config.json5",
        "AppScope/app.json5",
        "entry/build-profile.json5",
        "entry/hvigorfile.ts",
        "entry/oh-package.json5",
        "entry/src/main/module.json5",
        "entry/src/main/ets/entryability/EntryAbility.ets",
        "entry/src/main/ets/pages/Index.ets",
        "entry/src/main/resources/base/profile/main_pages.json",
    ] {
        let want = host.join("harmony").join(required);
        assert!(
            paths.contains(&want.display().to_string()),
            "骨架应含 {required}：{paths:?}"
        );
    }
    // 计划是纯函数：不落盘（目录不得出现标志文件）。
    assert!(!host.join("harmony/build-profile.json5").exists());
    assert_eq!(plan.commands.len(), 1, "骨架无 ohpm 步：{plan:?}");
    let line = plan.commands[0].line();
    assert!(
        line.contains("assembleHap") && line.contains("--no-daemon"),
        "{line}"
    );
    assert_eq!(
        plan.commands[0].cwd.as_deref(),
        Some(host.join("harmony").as_path())
    );
    // 应用元数据来自 polypack.toml（versionCode 由语义化版本派生）。
    let app = plan
        .scripts
        .iter()
        .find(|script| script.path.ends_with("AppScope/app.json5"))
        .expect("app.json5");
    assert!(
        app.contents.contains("com.polypack.paxnotes"),
        "{}",
        app.contents
    );
    assert!(app.contents.contains("10203"), "{}", app.contents);
    // 手机形态：骨架清单 deviceTypes = default + tablet。
    let phone_module = plan
        .scripts
        .iter()
        .find(|script| script.path.ends_with("entry/src/main/module.json5"))
        .expect("module.json5");
    assert!(
        phone_module
            .contents
            .contains("\"deviceTypes\": [\"default\", \"tablet\"]"),
        "{}",
        phone_module.contents
    );

    // TV 形态（T-M4-14）：同一骨架只把 deviceTypes 换为 default + tv。
    let tv_spec = polypack_targets::Registry::builtin()
        .get("harmonyos-tv")
        .expect("内建 harmonyos-tv 目标")
        .clone();
    let tv_plan = HarmonyHap.plan(&bounds, &tv_spec).expect("TV 骨架计划");
    let tv_module = tv_plan
        .scripts
        .iter()
        .find(|script| script.path.ends_with("entry/src/main/module.json5"))
        .expect("module.json5");
    assert!(
        tv_module
            .contents
            .contains("\"deviceTypes\": [\"default\", \"tv\"]"),
        "{}",
        tv_module.contents
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn reuse_project_requires_ohpm_install() {
    let base = scratch("reuse-plan");
    let fake = base.join("hvigorw");
    std::fs::write(&fake, "#!/bin/sh\n").unwrap();
    std::fs::write(base.join("ohpm"), "#!/bin/sh\n").unwrap();
    let project = base.join("sample/harmony");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join(PROJECT_MARKER), "{}").unwrap();
    let inputs = BundleInputs::new(product(), base.join("out"));
    let mut bounds = inputs.clone();
    bounds.harmony = Some(HarmonyInputs {
        host_project: Some(base.join("sample")),
        hvigorw: Some(fake),
        ohpm: Some(base.join("ohpm")),
        ..HarmonyInputs::default()
    });
    let plan = HarmonyHap.plan(&bounds, &harmony_spec()).expect("复用计划");
    assert_eq!(
        plan.commands.len(),
        2,
        "复用工程应先 ohpm install：{plan:?}"
    );
    assert!(plan.commands[0].line().contains("install"));
    assert_eq!(plan.commands[0].cwd.as_deref(), Some(project.as_path()));
    // oh_modules 在场（已装过）→ 不再 install。
    std::fs::create_dir_all(project.join("oh_modules")).unwrap();
    let plan = HarmonyHap
        .plan(&bounds, &harmony_spec())
        .expect("复用计划（已装依赖）");
    assert_eq!(plan.commands.len(), 1, "{plan:?}");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn sdk_versions_reads_pkg_json_with_fallback() {
    let base = scratch("sdk");
    let bin = base.join("bin");
    std::fs::create_dir_all(base.join("sdk/default")).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    let hvigorw = bin.join("hvigorw");
    std::fs::write(&hvigorw, "").unwrap();
    // 无 sdk-pkg.json → 缺省。
    assert_eq!(
        sdk_versions(&hvigorw),
        (
            DEFAULT_SDK_PLATFORM.to_string(),
            DEFAULT_SDK_API.to_string()
        )
    );
    // 有 → 读真实值。
    std::fs::write(
        base.join("sdk/default/sdk-pkg.json"),
        "{\"data\":{\"apiVersion\":\"20\",\"platformVersion\":\"6.0.0\"}}",
    )
    .unwrap();
    assert_eq!(
        sdk_versions(&hvigorw),
        ("6.0.0".to_string(), "20".to_string())
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// 合成一个 HAP（zip）夹具：`module.json` + 其余必需条目的可选项。
fn synthetic_hap(base: &Path, tag: &str, with_resources_index: bool) -> PathBuf {
    let src = base.join(format!("src-{tag}"));
    std::fs::create_dir_all(&src).unwrap();
    let module_json = src.join("module.json");
    std::fs::write(
        &module_json,
        "{\"app\":{\"bundleName\":\"com.polypack.paxnotes\",\"versionCode\":10203,\
             \"versionName\":\"1.2.3\"},\"module\":{\"name\":\"entry\",\"type\":\"entry\"}}",
    )
    .unwrap();
    let pack_info = src.join("pack.info");
    std::fs::write(&pack_info, "pack-info").unwrap();
    let index = src.join("resources.index");
    std::fs::write(&index, "index").unwrap();
    let mut entries = vec![
        ("module.json".to_string(), module_json),
        ("pack.info".to_string(), pack_info),
    ];
    if with_resources_index {
        entries.push(("resources.index".to_string(), index));
    }
    let hap = base.join(format!("{tag}.hap"));
    zipwrite::write_zip(&entries, &hap).unwrap();
    hap
}

#[test]
fn structure_check_accepts_minimal_hap_and_flags_missing_entries() {
    let base = scratch("structure");
    let good = synthetic_hap(&base, "good", true);
    let structure = check_hap_structure(&good).expect("结构检查应通过");
    assert_eq!(structure.bundle_name, "com.polypack.paxnotes");
    assert_eq!(structure.version_code, 10203);
    assert_eq!(structure.version_name, "1.2.3");
    assert_eq!(structure.module_name, "entry");
    assert!(structure.entries.contains(&"resources.index".to_string()));

    let bad = synthetic_hap(&base, "bad", false);
    let err = check_hap_structure(&bad).expect_err("缺条目必须报错");
    assert_eq!(err.code(), crate::error::codes::E_BND_0006);
    assert!(err.to_string().contains("resources.index"), "{err}");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn locate_hap_prefers_unsigned_and_falls_back_to_signed() {
    let base = scratch("locate");
    let standard = base.join(HVIGOR_OUTPUT);
    std::fs::create_dir_all(standard.parent().unwrap()).unwrap();
    std::fs::write(&standard, "hap").unwrap();
    let (found, signed) = locate_hap(&base).expect("标准落点");
    assert_eq!(found, standard);
    assert!(!signed);

    // 非 entry 模块名：扫描 outputs/default。
    let alt = scratch("locate-alt");
    let other = alt.join("main/build/default/outputs/default/main-default-unsigned.hap");
    std::fs::create_dir_all(other.parent().unwrap()).unwrap();
    std::fs::write(&other, "hap").unwrap();
    let (found, signed) = locate_hap(&alt).expect("扫描落点");
    assert_eq!(found, other);
    assert!(!signed);

    // 只有已签名件（工程自带 signingConfigs）→ 照收并标记。
    let signed_only = scratch("locate-signed");
    let file = signed_only.join("entry/build/default/outputs/default/entry-default-signed.hap");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "hap").unwrap();
    let (found, signed) = locate_hap(&signed_only).expect("已签名件");
    assert_eq!(found, file);
    assert!(signed);

    for dir in [base, alt, signed_only] {
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn hvigor_notes_extract_summary_cache_and_warns() {
    let text = "\
            > hvigor UP-TO-DATE: entry:default@PreBuild\n\
            > hvigor Finished :entry:default@CompileArkTS... after 12 ms\n\
            WARN: Will skip sign 'hos_hap'. No signingConfigs profile is configured.\n\
            > hvigor UP-TO-DATE: entry:default@PackageHap\n\
            BUILD SUCCESSFUL in 14 s 402 ms\n";
    let notes = hvigor_notes(text);
    assert!(
        notes.contains(&"hvigor：BUILD SUCCESSFUL".to_string()),
        "{notes:?}"
    );
    assert!(
        notes.contains(&"hvigor：2 处 UP-TO-DATE（增量缓存命中）".to_string()),
        "{notes:?}"
    );
    assert!(
        notes.iter().any(|note| note.contains("skip sign")),
        "{notes:?}"
    );
}

#[test]
fn native_lib_injection_targets_entry_libs() {
    let base = scratch("libs");
    let project = base.join("harmony");
    std::fs::create_dir_all(&project).unwrap();
    let lib = base.join("bridge/harmonyos/arm64-v8a/libpax.so");
    std::fs::create_dir_all(lib.parent().unwrap()).unwrap();
    std::fs::write(&lib, "so").unwrap();
    let inputs = BundleInputs::new(product(), base.join("out"));
    let harmony = HarmonyInputs {
        host_project: Some(base.clone()),
        native_libs: vec![crate::inputs::NativeLib {
            abi: "arm64-v8a".to_string(),
            path: lib,
        }],
        ..HarmonyInputs::default()
    };
    let staged = stage(&inputs, &harmony, &fake_tools());
    let notes = inject_native_libs(&harmony, &staged).expect("注入");
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("arm64-v8a"), "{notes:?}");
    assert!(project.join("entry/libs/arm64-v8a/libpax.so").is_file());

    // 非法 ABI 目录名：拒（防路径穿越进 HAP）。
    let bad = HarmonyInputs {
        native_libs: vec![crate::inputs::NativeLib {
            abi: "../evil".to_string(),
            path: base.join("x.so"),
        }],
        ..HarmonyInputs::default()
    };
    assert!(matches!(
        inject_native_libs(&bad, &staged),
        Err(BundleError::InvalidInput { .. })
    ));
    let _ = std::fs::remove_dir_all(&base);
}
