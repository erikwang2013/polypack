//! verify 单元测试（从 verify.rs 拆出）。

use super::*;
use polypack_targets::Registry;

/// 建最小工程骨架（含 `polypack.toml` 的 package 段：`.app` 名由它派生）。
fn fixture(tag: &str) -> (std::path::PathBuf, Project) {
    fixture_with(
        tag,
        "[package]\nname = \"fixture-app\"\nversion = \"0.0.1\"\n[ui]\nframework = \"react\"\nentry = \"index.html\"\n[core]\ncrate = \"core\"\n",
    )
}

/// 同 [`fixture`]，但用给定 `polypack.toml`（如带 `[budget]` 的夹具）。
fn fixture_with(tag: &str, toml: &str) -> (std::path::PathBuf, Project) {
    let root =
        std::env::temp_dir().join(format!("polypack-verify-reg-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("core")).expect("工程目录可建");
    let config = polypack_core::config::PolypackConfig::parse(toml).expect("fixture 配置应合法");
    let project = Project::new(root.clone(), config);
    (root, project)
}

/// 内建注册表的每个 `verify` id 都必须「已接入」或「有归属」：新目标 / 新校验器漏接线即红。
#[test]
fn every_declared_verifier_is_served_or_owned() {
    for spec in Registry::builtin().all() {
        for id in &spec.verify {
            assert!(
                verifier_for(id).is_some() || verifier_owner(id).is_some(),
                "目标 {} 声明的校验器 {id} 既未接入也没有归属登记",
                spec.id
            );
        }
    }
    assert!(verifier_for("no-such-verifier").is_none());
    assert!(verifier_owner("no-such-verifier").is_none());
}

/// roku 的 `sideload-structure-check` 已由 owner 占位转为真实现（T-M4-15）。
#[test]
fn roku_sideload_structure_check_is_served() {
    let roku = Registry::builtin()
        .get("roku")
        .expect("内建 roku 目标")
        .clone();
    assert_eq!(roku.verify, vec!["sideload-structure-check"]);
    assert_eq!(
        verifier_for("sideload-structure-check"),
        Some(Verifier::RokuSideload)
    );
    assert!(
        verifier_owner("sideload-structure-check").is_none(),
        "已接入的校验器不得再留 owner 占位"
    );
}

/// Garmin 的 `iq-structure-check` 已由 owner 占位转为真实现（T-M7-09 Rust 打包器接线）。
#[test]
fn garmin_iq_structure_check_is_served_and_verifies_staged_iq() {
    let garmin = Registry::builtin()
        .get("garmin")
        .expect("内建 garmin 目标")
        .clone();
    assert_eq!(garmin.verify, vec!["iq-structure-check"]);
    assert_eq!(
        verifier_for("iq-structure-check"),
        Some(Verifier::GarminIqStructure)
    );
    assert!(
        verifier_owner("iq-structure-check").is_none(),
        "已接入的校验器不得再留 owner 占位"
    );

    let (root, project) = fixture("garmin");
    let staged = root.join(".polypack").join("packages").join("garmin");
    std::fs::create_dir_all(&staged).expect("staged 目录可建");
    let src = root.join("iq-src");
    std::fs::create_dir_all(&src).expect("合成输入目录可建");
    let manifest = src.join("manifest.xml");
    std::fs::write(
        &manifest,
        "<iq:manifest version=\"3\"><iq:application/></iq:manifest>",
    )
    .expect("写 manifest");
    let prg = src.join("venu2.prg");
    std::fs::write(&prg, b"PRG\0").expect("写 .prg");
    let package = staged.join("fixture-app-0.0.1.iq");
    polypack_bundle::zipwrite::write_zip(
        &[
            ("manifest.xml".to_string(), manifest),
            ("venu2.prg".to_string(), prg),
        ],
        &package,
    )
    .expect("合成 .iq");

    let mut sink = polypack_core::events::HumanSink {
        out: Vec::<u8>::new(),
    };
    assert!(
        verify_target(&project, &garmin, &mut sink).expect("staged .iq 应通过结构自检"),
        "garmin 的 iq-structure-check 应真跑"
    );
    let text = String::from_utf8_lossy(&sink.out).into_owned();
    assert!(text.contains("结构自检"), "{text}");
    assert!(text.contains("SKIP-with-print"), "{text}");
    let _ = std::fs::remove_dir_all(&root);
}

/// KaiOS 的 `kaios-structure-check` 已接入，与打包器共用结构检查。
#[test]
fn kaios_structure_check_is_served() {
    let kaios = Registry::builtin()
        .get("kaios")
        .expect("内建 kaios 目标")
        .clone();
    assert_eq!(kaios.verify, vec!["kaios-structure-check"]);
    assert_eq!(
        verifier_for("kaios-structure-check"),
        Some(Verifier::KaiosStructure)
    );
    assert!(
        verifier_owner("kaios-structure-check").is_none(),
        "已接入的校验器不得再留 owner 占位"
    );
}

/// HTML5 L2 平台（TikTok Minis / Facebook Instant Games）的结构自检已接入，
/// 与打包器共用结构检查。
#[test]
fn html5_structure_checks_are_served() {
    let registry = Registry::builtin();
    for (target, id, verifier) in [
        (
            "tiktok-minis",
            "tiktok-minis-structure-check",
            Verifier::TiktokMinisStructure,
        ),
        (
            "facebook-instant-games",
            "facebook-instant-games-structure-check",
            Verifier::FacebookInstantGamesStructure,
        ),
    ] {
        let spec = registry
            .get(target)
            .unwrap_or_else(|| panic!("内建 {target} 目标"))
            .clone();
        assert_eq!(spec.verify, vec![id]);
        assert_eq!(verifier_for(id), Some(verifier));
        assert!(
            verifier_owner(id).is_none(),
            "已接入的校验器不得再留 owner 占位"
        );
    }
}

/// ChromeOS PWA 轨的 `pwa-audit` 已接入（T-M5-10）；browser 模式下不可安装的
/// display 与离线能力缺失都由 `polypack_bundle::audit_pwa` 硬失败（见 polypack-bundle 测试）。
#[test]
fn pwa_audit_is_served_for_chromeos_pwa() {
    let pwa = Registry::builtin()
        .get("chromeos-pwa")
        .expect("内建 chromeos-pwa 目标")
        .clone();
    assert_eq!(pwa.verify, vec!["pwa-audit"]);
    assert_eq!(verifier_for("pwa-audit"), Some(Verifier::PwaAudit));
    assert!(
        verifier_owner("pwa-audit").is_none(),
        "已接入的校验器不得再留 owner 占位"
    );
}

/// ios 声明的两个 id（`codesign-verify` / `spctl`）都落在 polypack-sign 的同一份校验计划上。
#[test]
fn ios_verifiers_share_the_polypack_sign_plan() {
    let ios = Registry::builtin()
        .get("ios")
        .expect("内建 ios 目标")
        .clone();
    assert_eq!(ios.verify, vec!["codesign-verify", "spctl"]);
    for id in &ios.verify {
        assert_eq!(
            verifier_for(id),
            Some(Verifier::IosCodesign),
            "{id} 应由 polypack_sign::ios::plan_verify 覆盖"
        );
    }
    // 计划本体：`.app` 形态 → codesign --verify --deep --strict + spctl --assess
    let root = std::env::temp_dir().join(format!("polypack-verify-plan-{}", std::process::id()));
    let app = root.join("Payload").join("fixture-app.app");
    std::fs::create_dir_all(&app).expect("伪造 .app 目录");
    let lines = polypack_sign::ios::plan_verify(&app).lines();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(
        lines[0].starts_with("codesign --verify --deep --strict"),
        "{lines:?}"
    );
    assert!(
        lines[1].starts_with("spctl --assess --type execute"),
        "{lines:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// 未接入的校验器（android 的两个）如实点名归属并跳过，不静默也不硬失败。
#[test]
fn unserved_verifiers_are_named_with_their_owner() {
    let (root, project) = fixture("unserved");
    let android = Registry::builtin()
        .get("android")
        .expect("内建 android 目标")
        .clone();
    let mut sink = polypack_core::events::HumanSink {
        out: Vec::<u8>::new(),
    };
    assert!(
        !verify_target(&project, &android, &mut sink).expect("未接入不该失败"),
        "android 的校验器都未接入 → 未校验"
    );
    let text = String::from_utf8_lossy(&sink.out).into_owned();
    assert!(text.contains("apksigner-verify"), "{text}");
    assert!(text.contains("bundletool-validate"), "{text}");
    assert!(text.contains("T-M2-09"), "归属要具体到任务：{text}");
    let _ = std::fs::remove_dir_all(&root);
}

/// harmonyos 声明的两个 id 都落在已接入实现上（签名校验 + 结构检查）。
#[test]
fn harmonyos_verifiers_are_served() {
    let harmonyos = Registry::builtin()
        .get("harmonyos")
        .expect("内建 harmonyos 目标")
        .clone();
    assert_eq!(
        harmonyos.verify,
        vec!["hap-sign-verify", "hap-structure-check"]
    );
    assert_eq!(verifier_for("hap-sign-verify"), Some(Verifier::HapSign));
    assert_eq!(
        verifier_for("hap-structure-check"),
        Some(Verifier::HapStructure)
    );
}

/// 校验对象 HAP：约定名已签件优先，只有未签件时退化（结构检查对未签件成立）。
#[test]
fn hap_for_verify_prefers_the_signed_convention() {
    let (root, project) = fixture("hap-pick");
    let spec = Registry::builtin()
        .get("harmonyos")
        .expect("内建 harmonyos 目标")
        .clone();
    let staged = root.join(".polypack/packages/harmonyos");
    std::fs::create_dir_all(&staged).expect("暂存目录可建");
    assert_eq!(
        hap_for_verify(&project, &spec),
        None,
        "空目录没有可校验的输入"
    );

    let unsigned = staged.join("fixture-app-0.0.1-unsigned.hap");
    std::fs::write(&unsigned, b"u").expect("写未签件");
    assert_eq!(
        hap_for_verify(&project, &spec),
        Some((unsigned.clone(), false)),
        "只有未签件时退化"
    );

    let signed = staged.join("fixture-app-0.0.1-unsigned-signed.hap");
    std::fs::write(&signed, b"s").expect("写已签件");
    assert_eq!(
        hap_for_verify(&project, &spec),
        Some((signed, true)),
        "约定名已签件优先"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// 结构腿：合成 HAP 过检并给 `Verified` 判决；缺必需条目如实硬失败（不是跳过）。
#[test]
fn hap_structure_leg_verifies_synthetic_hap_and_fails_hard_on_defects() {
    let (root, project) = fixture("hap-struct");
    let spec = Registry::builtin()
        .get("harmonyos")
        .expect("内建 harmonyos 目标")
        .clone();
    let staged = root.join(".polypack/packages/harmonyos");
    let src = staged.join("src");
    std::fs::create_dir_all(&src).expect("暂存目录可建");
    let module_json = src.join("module.json");
    std::fs::write(
        &module_json,
        "{\"app\":{\"bundleName\":\"com.polypack.fixture\",\"versionCode\":100,\
             \"versionName\":\"0.0.1\"},\"module\":{\"name\":\"entry\",\"type\":\"entry\"}}",
    )
    .expect("写清单");
    let pack_info = src.join("pack.info");
    std::fs::write(&pack_info, "pack-info").expect("写 pack.info");
    let index = src.join("resources.index");
    std::fs::write(&index, "index").expect("写索引");
    let good = staged.join("fixture-app-0.0.1-unsigned.hap");
    polypack_bundle::zipwrite::write_zip(
        &[
            ("module.json".to_string(), module_json.clone()),
            ("pack.info".to_string(), pack_info.clone()),
            ("resources.index".to_string(), index),
        ],
        &good,
    )
    .expect("合成 HAP");

    let ids = vec!["hap-structure-check".to_string()];
    let mut sink = polypack_core::events::HumanSink {
        out: Vec::<u8>::new(),
    };
    assert!(
        verify_hap_structure(&project, &spec, &ids, &mut sink).expect("结构检查应通过"),
        "合成 HAP 应过检"
    );
    let text = String::from_utf8_lossy(&sink.out).into_owned();
    assert!(text.contains("com.polypack.fixture"), "{text}");
    assert!(text.contains("hap-structure-check"), "{text}");
    assert!(text.contains("→ true"), "{text}");

    // 缺 resources.index → E_BND_0006 硬失败（产物缺陷不得降级成跳过）
    std::fs::remove_file(&good).expect("清掉合格件");
    let bad = staged.join("other-unsigned.hap");
    polypack_bundle::zipwrite::write_zip(
        &[
            ("module.json".to_string(), module_json),
            ("pack.info".to_string(), pack_info),
        ],
        &bad,
    )
    .expect("合成缺条目 HAP");
    let err =
        verify_hap_structure(&project, &spec, &ids, &mut sink).expect_err("缺必需条目必须硬失败");
    assert_eq!(err.diagnostic.code.to_string(), "polypack::E_BND_0006");
    let _ = std::fs::remove_dir_all(&root);
}

/// `.app` 缺位 / 未签名时跳过并说明原因（校验器对未签名产物无从谈起）。
#[test]
fn missing_or_unsigned_app_is_skipped_with_a_reason() {
    let (root, project) = fixture("unsigned");
    let ios = Registry::builtin()
        .get("ios")
        .expect("内建 ios 目标")
        .clone();
    let mut sink = polypack_core::events::HumanSink {
        out: Vec::<u8>::new(),
    };
    assert!(!verify_target(&project, &ios, &mut sink).expect("缺 .app 不该失败"));
    let text = String::from_utf8_lossy(&sink.out).into_owned();
    // 路径按宿主分隔符打印（Windows 为 `\`）；断言先归一，跨宿主同判。
    let text_unix = text.replace('\\', "/");
    assert!(text.contains("fixture-app.app"), "{text}");
    assert!(text_unix.contains("packages/ios"), "{text}");

    let app = crate::sign::ios_app(&project, &ios);
    std::fs::create_dir_all(&app).expect("伪造 .app 目录");
    sink.out.clear();
    assert!(!verify_target(&project, &ios, &mut sink).expect("未签名不该失败"));
    let text = String::from_utf8_lossy(&sink.out).into_owned();
    assert!(text.contains("未签名"), "{text}");
    assert!(
        text.replace('\\', "/")
            .contains("_CodeSignature/CodeResources"),
        "{text}"
    );

    // 已签名（布局就位）→ 走到计划校验；执行在非 macOS 宿主按 E_SIG_0001 跳过
    std::fs::create_dir_all(app.join("_CodeSignature")).expect("伪造签名目录");
    std::fs::write(app.join("_CodeSignature/CodeResources"), b"<xml/>").expect("写签名件");
    sink.out.clear();
    // 非 macOS 宿主：E_SIG_0001（缺 codesign）归入跳过；macOS 上会真跑 codesign，
    // 对伪造的 .app 必然以 E_SIG_0003 硬失败（该签没签成 ≠ 校验通过）
    let macos = current_host() == Some(Host::Macos);
    match verify_target(&project, &ios, &mut sink) {
        Ok(checked) => {
            assert!(
                !checked,
                "非 macOS 宿主应把 E_SIG_0001 归入跳过：{}",
                String::from_utf8_lossy(&sink.out)
            );
            assert!(!macos, "macOS 上伪造 .app 不该校验通过");
        }
        Err(err) => assert!(macos, "只有 macOS 宿主才可能真的执行 codesign：{err}"),
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// 目录产物比对的三类不一致都要点名（缺失 / 摘要不符 / 清单外新增），一致时给汇总摘要。
#[test]
fn directory_comparison_names_every_kind_of_difference() {
    let root = std::env::temp_dir().join(format!("polypack-verify-cmp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (dir_a, dir_b) = (root.join("a"), root.join("b"));
    for dir in [&dir_a, &dir_b] {
        std::fs::create_dir_all(dir).expect("暂存目录可建");
    }
    std::fs::write(dir_a.join("index.html"), b"one").expect("写 a");
    std::fs::write(dir_b.join("index.html"), b"one").expect("写 b");
    let artifact = |path: &Path| {
        polypack_bundle::fsutil::dir_artifact("web", "static-site", path, Vec::new())
            .expect("构造目录产物")
    };
    let (a, b) = (artifact(&dir_a), artifact(&dir_b));

    let digest = compare_artifacts(&a, &b).expect("同输入二跑应一致");
    assert!(digest.starts_with("sha384-"), "{digest}");

    std::fs::write(dir_b.join("index.html"), b"two").expect("改写 b");
    let problems = compare_artifacts(&a, &b).expect_err("内容不同应报不一致");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("摘要不符: index.html"), "{problems:?}");

    std::fs::write(dir_b.join("index.html"), b"one").expect("还原 b");
    std::fs::write(dir_b.join("extra.txt"), b"x").expect("b 多写一件");
    let problems = compare_artifacts(&a, &b).expect_err("清单外新增应报不一致");
    assert!(
        problems[0].contains("b 清单外新增: extra.txt"),
        "{problems:?}"
    );

    std::fs::remove_file(dir_b.join("extra.txt")).expect("清掉多余件");
    std::fs::write(dir_a.join("only-a.txt"), b"y").expect("a 多写一件");
    let problems = compare_artifacts(&a, &b).expect_err("b 缺件应报不一致");
    assert!(problems[0].contains("b 缺失: only-a.txt"), "{problems:?}");

    let _ = std::fs::remove_dir_all(&root);
}

/// 文件产物（apk / ipa / 安装包）比整串 SRI：一致给摘要，不一致两名摘要都要报出。
#[test]
fn file_comparison_reports_both_digests() {
    let root = std::env::temp_dir().join(format!("polypack-verify-file-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("暂存目录可建");
    let (path_a, path_b) = (root.join("a.apk"), root.join("b.apk"));
    std::fs::write(&path_a, b"same").expect("写 a");
    std::fs::write(&path_b, b"same").expect("写 b");
    let artifact = |path: &Path| Artifact {
        target: "android".to_string(),
        format: "apk".to_string(),
        path: path.to_path_buf(),
        bytes: 0,
        kind: ArtifactKind::File,
        notes: Vec::new(),
    };

    assert!(
        compare_artifacts(&artifact(&path_a), &artifact(&path_b))
            .expect("同内容应一致")
            .starts_with("sha384-")
    );
    std::fs::write(&path_b, b"other").expect("改写 b");
    let problems =
        compare_artifacts(&artifact(&path_a), &artifact(&path_b)).expect_err("内容不同应报不一致");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("a.apk"), "{problems:?}");
    assert!(problems[0].contains("b.apk"), "{problems:?}");

    let _ = std::fs::remove_dir_all(&root);
}

/// 同目录的其余产物逐件比（Android 三件套），声明的产物排除、顶层暂存目录排除。
#[test]
fn sibling_files_compare_covers_the_rest_of_the_run_dir() {
    let root = std::env::temp_dir().join(format!("polypack-verify-sib-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (dir_a, dir_b) = (root.join("a"), root.join("b"));
    for dir in [&dir_a, &dir_b] {
        std::fs::create_dir_all(dir.join("app.stage")).expect("暂存目录可建");
        std::fs::write(dir.join("app-0.1.0.aab"), b"declared").expect("写声明产物");
        std::fs::write(dir.join("app-0.1.0-unsigned.apk"), b"apk").expect("写 APK");
        std::fs::write(dir.join("app-0.1.0.apks"), b"apks").expect("写 APKS");
        // 暂存中间物里是落点的绝对路径（两跑必然不同）：不进比对
        std::fs::write(dir.join("app.stage/abs.txt"), dir.display().to_string()).expect("写暂存件");
    }
    // 声明产物两跑不同：已被排除，不影响结论（它由 compare_artifacts 单独比）
    std::fs::write(dir_b.join("app-0.1.0.aab"), b"declared-other").expect("改写声明产物");

    let files = compare_sibling_files(&dir_a, &dir_b, "app-0.1.0.aab").expect("二跑应一致");
    assert_eq!(
        files,
        vec!["app-0.1.0-unsigned.apk", "app-0.1.0.apks"],
        "{files:?}"
    );

    std::fs::write(dir_b.join("app-0.1.0.apks"), b"other").expect("改写 b 的 APKS");
    let problems =
        compare_sibling_files(&dir_a, &dir_b, "app-0.1.0.aab").expect_err("APKS 不同应报不一致");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("摘要不符: app-0.1.0.apks"),
        "{problems:?}"
    );

    std::fs::write(dir_b.join("app-0.1.0.apks"), b"apks").expect("还原 b");
    std::fs::remove_file(dir_b.join("app-0.1.0-unsigned.apk")).expect("b 缺件");
    let problems =
        compare_sibling_files(&dir_a, &dir_b, "app-0.1.0.aab").expect_err("b 缺件应报不一致");
    assert!(
        problems[0].contains("b 缺失: app-0.1.0-unsigned.apk"),
        "{problems:?}"
    );

    let _ = std::fs::remove_dir_all(&root);
}

// ------------------------------------------------------------ 快应用 lint 腿（T-M3-12）

/// 子进程标记（env 注入走子进程：Rust 2024 进程内 `set_var` 是 unsafe，本仓 forbid）。
const LINT_CHILD: &str = "POLYPACK_LINT_CHILD_TEST";

/// 以注入环境变量精确重跑本测试（子进程腿；口径同 polypack-publish/tests/credentials.rs）。
fn rerun_with_env(test_name: &str, envs: &[(&str, &str)]) {
    let exe = std::env::current_exe().expect("测试可执行路径");
    let full = format!("verify::tests::{test_name}");
    let mut command = std::process::Command::new(exe);
    command.args([full.as_str(), "--exact", "--nocapture"]);
    for (key, value) in envs {
        command.env(key, value);
    }
    let status = command.status().expect("子进程可执行");
    assert!(status.success(), "子进程断言失败（见上方输出）");
}

/// 合成 stub hap-toolkit 安装根（真工具缺席时测接线）：`bin/hap` + `package.json` +
/// `lib/gen-webpack-conf/validate.js`（`validateJson` 只认 `package == "com.polypack.good"`）。
fn stub_toolkit(root: &Path) {
    let bin = root.join("bin");
    let conf = root.join("lib/gen-webpack-conf");
    std::fs::create_dir_all(&bin).expect("stub bin 可建");
    std::fs::create_dir_all(&conf).expect("stub conf 可建");
    std::fs::write(bin.join("hap"), b"#!/bin/sh\nexit 0\n").expect("写假 hap");
    std::fs::write(root.join("package.json"), "{}\n").expect("写假 package.json");
    std::fs::write(
            conf.join("validate.js"),
            "exports.validateJson = function (manifest, label) {\n  \
             if (manifest.package === 'com.polypack.good') return [];\n  \
             return [new Error('校验 ' + label + ' 错误（stub toolkit）：package 须为 com.polypack.good')];\n};\n",
        )
        .expect("写 stub validate.js");
}

/// 合成 `.rpk`（zip：条目名 → 内容文本），落 `<dir>/<name>`。
fn synth_rpk(dir: &Path, name: &str, entries: &[(&str, &str)]) -> PathBuf {
    let parts = dir.join("parts");
    std::fs::create_dir_all(&parts).expect("条目源目录可建");
    let mut listed = Vec::new();
    for (entry, body) in entries {
        let path = parts.join(entry.replace('/', "_"));
        std::fs::write(&path, body).expect("写条目源文件");
        listed.push(((*entry).to_string(), path));
    }
    std::fs::create_dir_all(dir).expect("dist 可建");
    let out = dir.join(name);
    polypack_bundle::zipwrite::write_zip(&listed, &out).expect("合成 rpk");
    out
}

/// quickapp 声明的 `hap-toolkit-lint` 已接入（服务归属登记同步移除，测试防回退）。
#[test]
fn quickapp_lint_verifier_is_served() {
    let quickapp = Registry::builtin()
        .get("quickapp")
        .expect("内建 quickapp 目标")
        .clone();
    assert_eq!(quickapp.verify, vec!["hap-toolkit-lint"]);
    assert_eq!(
        verifier_for("hap-toolkit-lint"),
        Some(Verifier::QuickAppLint)
    );
    assert!(
        verifier_owner("hap-toolkit-lint").is_none(),
        "已接入的校验器不得再挂归属登记"
    );
}

/// 产物无 `.rpk`（打包时工具缺席）→ 告警跳过；该判定先于工具链探测，任意环境可跑。
#[test]
fn quickapp_lint_skips_without_rpk_artifact() {
    let (root, project) = fixture("qa-no-rpk");
    let spec = Registry::builtin()
        .get("quickapp")
        .expect("内建 quickapp 目标")
        .clone();
    let mut sink = polypack_core::events::HumanSink {
        out: Vec::<u8>::new(),
    };
    assert!(
        !verify_quickapp_lint(
            &project,
            &spec,
            &["hap-toolkit-lint".to_string()],
            &mut sink
        )
        .expect("无产物不该失败"),
        "无 .rpk → 未校验"
    );
    let text = String::from_utf8_lossy(&sink.out).into_owned();
    assert!(text.contains("dist/*.rpk"), "{text}");
    assert!(text.contains("hap-toolkit"), "{text}");
    let _ = std::fs::remove_dir_all(&root);
}

/// lint 腿（stub toolkit 代真工具）：接线（node 驱动 + 判决解析）与三态——
/// schema 命中 / 结构缺条目 = E_VERIFY_0003 硬失败，合规件给 `Verified`。
///
/// 真 hap-toolkit 的 schema 语义（ajv + manifest-schema）在 real 契约腿（工具在场时）断言。
#[test]
fn quickapp_lint_leg_checks_rpk_and_runs_schema_validation() {
    if std::env::var_os(LINT_CHILD).is_some() {
        let (root, project) = fixture("qa-lint-child");
        let spec = Registry::builtin()
            .get("quickapp")
            .expect("内建 quickapp 目标")
            .clone();
        let staged = root.join(".polypack/packages/quickapp/miniapp");
        let src = staged.join("src");
        let dist = staged.join("dist");
        std::fs::create_dir_all(&src).expect("src 可建");
        let ids = vec!["hap-toolkit-lint".to_string()];
        let mut sink = polypack_core::events::HumanSink {
            out: Vec::<u8>::new(),
        };
        let good_manifest = "{\"package\":\"com.polypack.good\",\"versionName\":\"0.1.0\",\
                                 \"versionCode\":100,\"router\":{\"entry\":\"pages/index\"}}";
        let rpk_entries = [
            ("manifest.json", good_manifest),
            ("app.js", "App({})"),
            ("META-INF/CERT", "cert"),
        ];

        // 例 1：合规件 → 通过并给 `hap-toolkit-lint` 的 Verified 判决
        std::fs::write(src.join("manifest.json"), good_manifest).expect("写源清单");
        synth_rpk(&dist, "com.good.debug.0.1.0.rpk", &rpk_entries);
        let ok = verify_quickapp_lint(&project, &spec, &ids, &mut sink).expect("合规件应通过");
        let text = String::from_utf8_lossy(&sink.out).into_owned();
        assert!(ok, "合规件应校验过；告警流：{text}");
        assert!(text.contains("hap-toolkit-lint"), "{text}");
        assert!(text.contains("com.polypack.good"), "{text}");
        assert!(text.contains("→ true"), "{text}");

        // 例 2：schema 命中（stub 拒绝 package）→ E_VERIFY_0003 硬失败
        let bad_manifest = "{\"package\":\"com.polypack.bad\",\"versionName\":\"0.1.0\",\
                                \"versionCode\":100}";
        std::fs::write(src.join("manifest.json"), bad_manifest).expect("改写源清单");
        let _ = std::fs::remove_dir_all(&dist);
        synth_rpk(
            &dist,
            "com.bad.debug.0.1.0.rpk",
            &[
                ("manifest.json", bad_manifest),
                ("app.js", "App({})"),
                ("META-INF/CERT", "cert"),
            ],
        );
        let err = verify_quickapp_lint(&project, &spec, &ids, &mut sink)
            .expect_err("schema 命中必须硬失败");
        assert_eq!(err.diagnostic.code.to_string(), "polypack::E_VERIFY_0003");
        assert!(err.to_string().contains("schema 校验命中"), "{err}");

        // 例 3：rpk 缺必需条目（app.js）→ E_VERIFY_0003 硬失败（结构缺陷不降级）
        std::fs::write(src.join("manifest.json"), good_manifest).expect("源清单回合规");
        let _ = std::fs::remove_dir_all(&dist);
        synth_rpk(
            &dist,
            "com.good2.debug.0.1.0.rpk",
            &[("manifest.json", good_manifest), ("META-INF/CERT", "cert")],
        );
        let err = verify_quickapp_lint(&project, &spec, &ids, &mut sink)
            .expect_err("缺必需条目必须硬失败");
        assert_eq!(err.diagnostic.code.to_string(), "polypack::E_VERIFY_0003");
        assert!(err.to_string().contains("缺必需条目"), "{err}");
        let _ = std::fs::remove_dir_all(&root);
        return;
    }
    // 父进程：造 stub toolkit 后以 POLYPACK_HAP 注入重跑
    let kit = std::env::temp_dir().join(format!("polypack-lint-kit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&kit);
    stub_toolkit(&kit);
    rerun_with_env(
        "quickapp_lint_leg_checks_rpk_and_runs_schema_validation",
        &[
            (LINT_CHILD, "1"),
            (
                "POLYPACK_HAP",
                kit.join("bin/hap").to_str().expect("stub 路径"),
            ),
        ],
    );
    let _ = std::fs::remove_dir_all(&kit);
}

/// 工具链（hap-toolkit）缺席腿：`.rpk` 在场但工具不在 → 告警跳过，不假绿也不硬失败。
#[test]
fn quickapp_lint_skips_when_toolkit_is_absent() {
    if std::env::var_os(LINT_CHILD).is_some() {
        let (root, project) = fixture("qa-lint-nokit");
        let spec = Registry::builtin()
            .get("quickapp")
            .expect("内建 quickapp 目标")
            .clone();
        let dist = root.join(".polypack/packages/quickapp/miniapp/dist");
        let manifest = "{\"package\":\"com.polypack.good\",\"versionName\":\"0.1.0\",\
                            \"versionCode\":100}";
        synth_rpk(
            &dist,
            "com.good.debug.0.1.0.rpk",
            &[
                ("manifest.json", manifest),
                ("app.js", "App({})"),
                ("META-INF/CERT", "cert"),
            ],
        );
        let mut sink = polypack_core::events::HumanSink {
            out: Vec::<u8>::new(),
        };
        assert!(
            !verify_quickapp_lint(
                &project,
                &spec,
                &["hap-toolkit-lint".to_string()],
                &mut sink
            )
            .expect("缺工具不该失败"),
            ".rpk 在场但工具缺席 → 未校验"
        );
        let text = String::from_utf8_lossy(&sink.out).into_owned();
        assert!(text.contains("未校验"), "{text}");
        assert!(text.contains("POLYPACK_HAP"), "{text}");
        let _ = std::fs::remove_dir_all(&root);
        return;
    }
    let missing = std::env::temp_dir()
        .join(format!("polypack-lint-nokit-{}", std::process::id()))
        .join("hap");
    rerun_with_env(
        "quickapp_lint_skips_when_toolkit_is_absent",
        &[
            (LINT_CHILD, "1"),
            ("POLYPACK_HAP", missing.to_str().expect("路径")),
        ],
    );
}

/// 复现比对把 hap-toolkit 盖章的 `.rpk` 排除在逐字节比对之外（其余文件照比、照报差异）。
#[test]
fn stamped_rpk_is_carved_out_of_reproducible_compare() {
    let root = std::env::temp_dir().join(format!("polypack-repro-rpk-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let make = |tag: &str, rpk: &[u8], extra: &str| -> Artifact {
        let miniapp = root.join(tag).join("miniapp");
        std::fs::create_dir_all(miniapp.join("src")).expect("src 可建");
        std::fs::create_dir_all(miniapp.join("dist")).expect("dist 可建");
        std::fs::write(miniapp.join("src/manifest.json"), "{}").expect("写源清单");
        std::fs::write(miniapp.join("src/extra.js"), extra).expect("写对照件");
        std::fs::write(miniapp.join("dist/x.rpk"), rpk).expect("写 rpk");
        Artifact {
            target: "quickapp".to_string(),
            format: "quickapp".to_string(),
            path: miniapp,
            bytes: 0,
            kind: ArtifactKind::Directory,
            notes: Vec::new(),
        }
    };
    let a = make("a", b"rpk-run-a", "same");
    let b = make("b", b"rpk-run-b", "same");
    assert!(
        compare_artifacts(&a, &b).is_ok(),
        ".rpk 差异（盖章时间戳）应被排除出比对"
    );
    assert_eq!(
        stamped_rpk(&root.join("a")),
        Some(root.join("a/miniapp/dist/x.rpk")),
        "盖章件定位"
    );

    // 对照：非 .rpk 文件差异仍如实报出
    std::fs::write(root.join("b/miniapp/src/extra.js"), "changed").expect("改写对照件");
    let problems = compare_artifacts(&a, &b).expect_err("非 rpk 差异必须报出");
    assert!(
        problems.iter().any(|item| item.contains("src/extra.js")),
        "{problems:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// web 系 TV（T-M4-08/09/10）三个校验器 id 都落在已接入实现上。
#[test]
fn web_tv_verifiers_are_served() {
    assert_eq!(verifier_for("wgt-lint"), Some(Verifier::WgtLint));
    assert_eq!(verifier_for("ares-package"), Some(Verifier::AresPackage));
    assert_eq!(
        verifier_for("sandbox-selfcheck"),
        Some(Verifier::SandboxSelfcheck)
    );
    for id in ["tizen-tv", "webos-tv", "vidaa-tv", "smartcast-tv"] {
        let spec = Registry::builtin()
            .get(id)
            .cloned()
            .unwrap_or_else(|| panic!("内建注册表缺少 {id}"));
        assert_eq!(spec.tier, 3, "{id} 应为 L3（tier 3）");
    }
}

/// T-M5-07：portcheck 已接入；合成 ports 骨架过结构检查并发出 `Verified`，
/// PLIST 与载荷漂移的坏件硬失败（portcheck 缺席时内建结构断言即真跑面）。
#[test]
fn portcheck_leg_verifies_synthetic_ports_and_fails_hard_on_defects() {
    assert_eq!(verifier_for("portcheck"), Some(Verifier::Portcheck));
    let (root, project) = fixture("ports-leg");
    let spec = Registry::builtin()
        .get("openbsd")
        .expect("内建 openbsd 目标")
        .clone();
    let port = root.join(".polypack/packages/openbsd/ports/fixture-app-0.0.1");
    std::fs::create_dir_all(port.join("pkg")).expect("建 ports 目录");
    std::fs::write(
        port.join("Makefile"),
        "COMMENT =\tFixture app\nDISTNAME =\tfixture-app-0.0.1\nCATEGORIES =\tx11\n\
             HOMEPAGE =\thttps://example.com\nMAINTAINER =\tFixture <ports@example.com>\n\
             PERMIT_PACKAGE =\tYes\n\nNO_BUILD =\tYes\nNO_TEST =\tYes\n\ndo-install:\n\
             \tcp -R ${FILESDIR}/payload/. ${PREFIX}/\n\n.include <bsd.port.mk>\n",
    )
    .expect("写 Makefile");
    std::fs::write(port.join("pkg/DESCR"), "Fixture app.\n").expect("写 DESCR");
    std::fs::write(
        port.join("pkg/PLIST"),
        "@bin bin/fixture-app\nshare/applications/fixture-app.desktop\n",
    )
    .expect("写 PLIST");
    std::fs::create_dir_all(port.join("files/payload/bin")).expect("建载荷目录");
    std::fs::create_dir_all(port.join("files/payload/share/applications")).expect("建载荷目录");
    std::fs::write(port.join("files/payload/bin/fixture-app"), "#!/bin/sh\n").expect("写载荷");
    std::fs::write(
        port.join("files/payload/share/applications/fixture-app.desktop"),
        "[Desktop Entry]\n",
    )
    .expect("写 desktop");

    let mut sink = polypack_core::events::HumanSink {
        out: Vec::<u8>::new(),
    };
    assert!(
        verify_target(&project, &spec, &mut sink).expect("ports 结构检查应通过"),
        "合成 ports 骨架应过检"
    );
    let text = String::from_utf8_lossy(&sink.out).into_owned();
    assert!(text.contains("ports 结构检查"), "{text}");
    assert!(text.contains("fixture-app-0.0.1"), "{text}");
    assert!(text.contains("portcheck"), "{text}");

    // 载荷缺 PLIST 声明的文件 → 产物缺陷硬失败，不降级成跳过
    std::fs::remove_file(port.join("files/payload/bin/fixture-app")).expect("移除载荷");
    let err = verify_target(&project, &spec, &mut sink).expect_err("PLIST 漂移必须硬失败");
    assert_eq!(err.diagnostic.code.to_string(), "polypack::E_BND_0006");
    let _ = std::fs::remove_dir_all(&root);
}

/// T-M5-06：pkg-check 已接入；合成 pkg 暂存树 + `+MANIFEST` 过结构检查并发出 `Verified`，
/// manifest 与载荷漂移的坏件硬失败（pkg(8) 缺席时内建结构断言即真跑面）。
#[test]
fn pkg_check_leg_verifies_synthetic_stage_and_fails_hard_on_defects() {
    assert_eq!(verifier_for("pkg-check"), Some(Verifier::PkgCheck));
    let (root, project) = fixture("pkg-leg");
    let spec = Registry::builtin()
        .get("freebsd")
        .expect("内建 freebsd 目标")
        .clone();
    let staged = root.join(".polypack/packages/freebsd");
    let stage = staged.join("fixture-app-0.0.1.pkgstage");
    std::fs::create_dir_all(stage.join("usr/local/bin")).expect("建 pkg 前缀目录");
    std::fs::create_dir_all(stage.join("usr/local/share/applications")).expect("建 pkg 目录");
    std::fs::write(
        stage.join("usr/local/bin/fixture-app"),
        "#!/bin/sh\nexit 0\n",
    )
    .expect("写载荷");
    std::fs::write(
        stage.join("usr/local/share/applications/fixture-app.desktop"),
        "[Desktop Entry]\nName=Fixture\n",
    )
    .expect("写 desktop");
    std::fs::write(
        staged.join("fixture-app-0.0.1.manifest"),
        "name: \"fixture-app\"\nversion: \"0.0.1\"\norigin: \"misc/fixture-app\"\n\
             comment: \"Fixture app\"\ndesc: \"Fixture app\"\nwww: \"https://example.com\"\n\
             maintainer: \"Fixture <ports@example.com>\"\nprefix: \"/usr/local\"\n",
    )
    .expect("写 +MANIFEST");

    let mut sink = polypack_core::events::HumanSink {
        out: Vec::<u8>::new(),
    };
    assert!(
        verify_target(&project, &spec, &mut sink).expect("pkg 结构检查应通过"),
        "合成 pkg 暂存树应过检"
    );
    let text = String::from_utf8_lossy(&sink.out).into_owned();
    assert!(text.contains("pkg 结构检查"), "{text}");
    assert!(text.contains("fixture-app-0.0.1"), "{text}");
    assert!(text.contains("pkg check"), "{text}");

    // 载荷缺 manifest name 对应的可执行 → 产物缺陷硬失败，不降级成跳过
    std::fs::remove_file(stage.join("usr/local/bin/fixture-app")).expect("移除载荷");
    let err = verify_target(&project, &spec, &mut sink).expect_err("载荷漂移必须硬失败");
    assert_eq!(err.diagnostic.code.to_string(), "polypack::E_BND_0006");
    let _ = std::fs::remove_dir_all(&root);
}

/// T-M5-08：pkgsrc-check 已接入；合成 pkgsrc 骨架过结构检查并发出 `Verified`，
/// PLIST 与载荷漂移的坏件硬失败（bmake 缺席或树外骨架时内建结构断言即真跑面）。
#[test]
fn pkgsrc_check_leg_verifies_synthetic_skeleton_and_fails_hard_on_defects() {
    assert_eq!(verifier_for("pkgsrc-check"), Some(Verifier::PkgsrcCheck));
    let (root, project) = fixture("pkgsrc-leg");
    let spec = Registry::builtin()
        .get("netbsd")
        .expect("内建 netbsd 目标")
        .clone();
    let port = root.join(".polypack/packages/netbsd/pkgsrc/fixture-app-0.0.1");
    std::fs::create_dir_all(port.join("files/payload/bin")).expect("建载荷目录");
    std::fs::create_dir_all(port.join("files/payload/share/applications")).expect("建载荷目录");
    std::fs::write(port.join("files/payload/bin/fixture-app"), "#!/bin/sh\n").expect("写载荷");
    std::fs::write(
        port.join("files/payload/share/applications/fixture-app.desktop"),
        "[Desktop Entry]\n",
    )
    .expect("写 desktop");
    std::fs::write(
        port.join("Makefile"),
        "DISTNAME=\tfixture-app-0.0.1\nCATEGORIES=\tmisc\n\
             MAINTAINER=\tFixture <ports@example.com>\nCOMMENT=\tFixture app\n\
             LICENSE=\tapache-2.0\nNO_CHECKSUM=\tyes\nNO_CONFIGURE=\tyes\nNO_BUILD=\tyes\n\n\
             do-extract:\n\t${MKDIR} ${WRKSRC}\n\
             \t${CP} -R ${FILESDIR}/payload/. ${WRKSRC}/\n\ndo-install:\n\
             \t${INSTALL_PROGRAM} ${WRKSRC}/bin/fixture-app ${DESTDIR}${PREFIX}/bin/fixture-app\n\n\
             .include \"../../mk/bsd.pkg.mk\"\n",
    )
    .expect("写 Makefile");
    std::fs::write(port.join("DESCR"), "Fixture app.\n").expect("写 DESCR");
    std::fs::write(
        port.join("PLIST"),
        "bin/fixture-app\nshare/applications/fixture-app.desktop\n",
    )
    .expect("写 PLIST");

    let mut sink = polypack_core::events::HumanSink {
        out: Vec::<u8>::new(),
    };
    assert!(
        verify_target(&project, &spec, &mut sink).expect("pkgsrc 结构检查应通过"),
        "合成 pkgsrc 骨架应过检"
    );
    let text = String::from_utf8_lossy(&sink.out).into_owned();
    assert!(text.contains("pkgsrc 结构检查"), "{text}");
    assert!(text.contains("fixture-app-0.0.1"), "{text}");
    assert!(text.contains("bmake"), "{text}");

    // 载荷缺 PLIST 声明的文件 → 产物缺陷硬失败，不降级成跳过
    std::fs::remove_file(port.join("files/payload/bin/fixture-app")).expect("移除载荷");
    let err = verify_target(&project, &spec, &mut sink).expect_err("PLIST 漂移必须硬失败");
    assert_eq!(err.diagnostic.code.to_string(), "polypack::E_BND_0006");
    let _ = std::fs::remove_dir_all(&root);
}

/// Tizen 腿：真造 `.wgt` → 结构检查过检并发出 `Verified`；缺清单的坏件硬失败（不降级）。
#[test]
fn wgt_leg_verifies_synthetic_package_and_fails_hard_on_defects() {
    let (root, project) = fixture("wgt-leg");
    let spec = Registry::builtin()
        .get("tizen-tv")
        .expect("内建 tizen-tv 目标")
        .clone();
    let staged = root.join(".polypack/packages/tizen-tv");
    std::fs::create_dir_all(&staged).expect("暂存目录可建");
    let index = staged.join("index.html");
    std::fs::write(&index, "<!doctype html><html></html>").expect("写入口");
    let icon = staged.join("icon.png");
    std::fs::write(&icon, b"\x89PNG").expect("写图标");
    let config = staged.join("config.xml");
    std::fs::write(
            &config,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <widget xmlns=\"http://www.w3.org/ns/widgets\" xmlns:tizen=\"http://tizen.org/ns/widgets\" \
             id=\"com.polypack.fixture.fixtureapp\" version=\"0.0.1\" width=\"1920\" height=\"1080\" \
             viewmodes=\"maximized\">\n\
             \x20 <icon src=\"icon.png\"/>\n\
             \x20 <content src=\"index.html\"/>\n\
             \x20 <tizen:application id=\"com.polypack.fixture.fixtureapp\" \
             package=\"com.polypack.fixture\" required_version=\"2.3\"/>\n\
             \x20 <tizen:profile name=\"tv-samsung\"/>\n\
             </widget>\n",
        )
        .expect("写清单");
    let good = staged.join("fixture-app-0.0.1.wgt");
    polypack_bundle::zipwrite::write_zip(
        &[
            ("config.xml".to_string(), config.clone()),
            ("icon.png".to_string(), icon),
            ("index.html".to_string(), index),
        ],
        &good,
    )
    .expect("合成 wgt");

    let mut sink = polypack_core::events::HumanSink {
        out: Vec::<u8>::new(),
    };
    assert!(
        verify_target(&project, &spec, &mut sink).expect("结构检查应通过"),
        "合成 .wgt 应过检"
    );
    let text = String::from_utf8_lossy(&sink.out).into_owned();
    assert!(text.contains(".wgt 结构检查"), "{text}");
    assert!(text.contains("com.polypack.fixture.fixtureapp"), "{text}");
    assert!(text.contains("wgt-lint"), "{text}");

    // 坏件（缺 config.xml）→ 硬失败，不降级成跳过
    std::fs::remove_file(&good).expect("清掉合格件");
    let bad_index = staged.join("index.html");
    let bad = staged.join("other-0.0.1.wgt");
    polypack_bundle::zipwrite::write_zip(&[("index.html".to_string(), bad_index)], &bad)
        .expect("合成缺清单 wgt");
    let err = verify_target(&project, &spec, &mut sink).expect_err("缺清单必须硬失败");
    assert_eq!(err.diagnostic.code.to_string(), "polypack::E_BND_0006");
    let _ = std::fs::remove_dir_all(&root);
}

/// VIDAA / Vizio 沙箱自检腿：过检发 `Verified`；体积超 `[budget].size` 且 `fail` 策略硬失败。
#[test]
fn sandbox_leg_enforces_entry_manifest_and_budget() {
    let (root, project) = fixture("sandbox-leg");
    let spec = Registry::builtin()
        .get("vidaa-tv")
        .expect("内建 vidaa-tv 目标")
        .clone();
    let staged = root.join(".polypack/packages/vidaa-tv");
    std::fs::create_dir_all(&staged).expect("暂存目录可建");
    let index = staged.join("index.html");
    std::fs::write(&index, "<!doctype html><html></html>").expect("写入口");
    let manifest = staged.join("manifest.json");
    std::fs::write(
        &manifest,
        "{\"pkgname\":\"com.polypack.fixture\",\"appname\":\"Fixture\",\
             \"version\":\"0.0.1\",\"page\":{\"index\":\"index.html\"}}",
    )
    .expect("写清单");
    let package = staged.join("fixture-app-0.0.1.zip");
    polypack_bundle::zipwrite::write_zip(
        &[
            ("index.html".to_string(), index.clone()),
            ("manifest.json".to_string(), manifest.clone()),
        ],
        &package,
    )
    .expect("合成应用包");

    let mut sink = polypack_core::events::HumanSink {
        out: Vec::<u8>::new(),
    };
    assert!(
        verify_target(&project, &spec, &mut sink).expect("沙箱自检应通过"),
        "合成应用包应过检"
    );
    let text = String::from_utf8_lossy(&sink.out).into_owned();
    assert!(text.contains("沙箱自检"), "{text}");
    assert!(text.contains("不设门禁"), "未设预算须如实说明：{text}");

    // 预算 fail：size 调到 1 字节 → E_BUDGET_0001 硬失败（体积规则接进 verify）
    let (root2, project2) = fixture_with(
        "sandbox-budget",
        "[package]\nname = \"fixture-app\"\nversion = \"0.0.1\"\n[ui]\nframework = \"react\"\n\
             entry = \"index.html\"\n[core]\ncrate = \"core\"\n[budget]\nsize = 1\npolicy = \"fail\"\n",
    );
    let staged2 = root2.join(".polypack/packages/vidaa-tv");
    std::fs::create_dir_all(&staged2).expect("暂存目录可建");
    std::fs::write(staged2.join("index.html"), "<html></html>").expect("写入口");
    std::fs::write(
        staged2.join("manifest.json"),
        "{\"pkgname\":\"com.polypack.fixture\",\"appname\":\"Fixture\",\
             \"version\":\"0.0.1\",\"page\":{\"index\":\"index.html\"}}",
    )
    .expect("写清单");
    let package2 = staged2.join("fixture-app-0.0.1.zip");
    polypack_bundle::zipwrite::write_zip(
        &[
            ("index.html".to_string(), staged2.join("index.html")),
            ("manifest.json".to_string(), staged2.join("manifest.json")),
        ],
        &package2,
    )
    .expect("合成应用包");
    let err = verify_target(&project2, &spec, &mut sink).expect_err("超预算必须硬失败");
    assert_eq!(err.diagnostic.code.to_string(), "polypack::E_BUDGET_0001");
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&root2);
}

/// Roku 侧载结构自检三态：合规过检发 `Verified`（含设备腿 SKIP-with-print）/
/// 缺条目 E_BND_0006 硬失败 / 缺产物告警跳过并说明原因。
#[test]
fn roku_sideload_leg_covers_pass_fail_and_skip() {
    let (root, project) = fixture("roku-sideload");
    let spec = Registry::builtin()
        .get("roku")
        .expect("内建 roku 目标")
        .clone();
    let staged = root.join(".polypack/packages/roku");
    let mut sink = polypack_core::events::HumanSink {
        out: Vec::<u8>::new(),
    };

    // 三态 ①：缺产物 → 跳过并点名落点，不硬失败
    assert!(!verify_target(&project, &spec, &mut sink).expect("缺产物不该失败"));
    let text = String::from_utf8_lossy(&sink.out).replace('\\', "/");
    assert!(text.contains("没有 *.zip"), "{text}");
    assert!(text.contains(".polypack/packages/roku"), "{text}");

    // 合规五件（与 polypack-bundle 结构检查的口径一致）
    let files = staged.join("files");
    std::fs::create_dir_all(&files).expect("暂存目录可建");
    let write = |name: &str, body: &str| {
        let path = files.join(name);
        std::fs::write(&path, body).expect("写频道件");
        path
    };
    let manifest = write(
        "manifest",
        "title=Fixture Channel\nmajor_version=1\nminor_version=2\nbuild_version=3\n\
             ui_resolutions=fhd\n",
    );
    let main = write(
        "main.brs",
        "sub Main()\n    screen = CreateObject(\"roSGScreen\")\n    \
             scene = screen.CreateScene(\"PolypackScene\")\nend sub\n",
    );
    let focus = write(
        "focusgraph.brs",
        "function ppFocusGraph() as Object\n    return \
             {\"order\":[\"counter\",\"reset\"],\"edges\":{\"counter\":{\"up\":\"counter\"},\
             \"reset\":{\"down\":\"reset\"}},\"initial\":\"counter\"}\nend function\n",
    );
    let xml = write(
        "scene.xml",
        "<?xml version=\"1.0\" encoding=\"utf-8\" ?>\n\
             <component name=\"PolypackScene\" extends=\"Scene\" initialFocus=\"node_counter\">\n  \
             <children>\n    <Group id=\"node_counter\" translation=\"[0,0]\" focusable=\"true\" />\
             \n  </children>\n</component>\n",
    );
    let scene = write(
        "scene.brs",
        "sub init()\nend sub\nfunction onKeyEvent(key as String, press as Boolean) as \
             Boolean\n    m.top.findNode(\"node_counter\").setFocus(true)\n    return true\n\
             end function\n",
    );
    let good = staged.join("fixture-app-0.0.1.zip");
    polypack_bundle::zipwrite::write_zip(
        &[
            ("manifest".to_string(), manifest),
            ("source/main.brs".to_string(), main),
            ("source/focusgraph.brs".to_string(), focus),
            ("components/PolypackScene.xml".to_string(), xml),
            ("components/PolypackScene.brs".to_string(), scene),
        ],
        &good,
    )
    .expect("合成合规频道包");

    // 三态 ②：合规件 → 过检，结构摘要 + 设备腿 SKIP 句都进事件流
    sink.out.clear();
    assert!(
        verify_target(&project, &spec, &mut sink).expect("合规频道包应过检"),
        "合规件必须给出 Verified 判决"
    );
    let text = String::from_utf8_lossy(&sink.out).into_owned();
    assert!(text.contains("侧载结构自检"), "{text}");
    assert!(text.contains("Fixture Channel"), "{text}");
    assert!(text.contains("焦点表 2 节点"), "{text}");
    assert!(text.contains("SKIP-with-print"), "{text}");
    assert!(text.contains("T-M4-12"), "{text}");
    assert!(text.contains("sideload-structure-check"), "{text}");

    // 三态 ③：坏件（缺 source/focusgraph.brs）→ E_BND_0006 硬失败，不降级成跳过
    std::fs::remove_file(&good).expect("清掉合格件");
    let bad = staged.join("broken-0.0.1.zip");
    polypack_bundle::zipwrite::write_zip(&[("manifest".to_string(), files.join("manifest"))], &bad)
        .expect("合成坏频道包");
    let err = verify_target(&project, &spec, &mut sink).expect_err("缺必需条目必须硬失败");
    assert_eq!(err.diagnostic.code.to_string(), "polypack::E_BND_0006");
    let _ = std::fs::remove_dir_all(&root);
}

/// KaiOS 包结构自检三态：合规过检发 `Verified`（含设备 / 商店腿 SKIP-with-print）/
/// 清单缺字段 E_BND_0006 硬失败 / 缺产物告警跳过并说明原因。
#[test]
fn kaios_structure_leg_covers_pass_fail_and_skip() {
    let (root, project) = fixture("kaios-structure");
    let spec = Registry::builtin()
        .get("kaios")
        .expect("内建 kaios 目标")
        .clone();
    let staged = root.join(".polypack/packages/kaios");
    let mut sink = polypack_core::events::HumanSink {
        out: Vec::<u8>::new(),
    };

    // 三态 ①：缺产物 → 跳过并点名落点，不硬失败
    assert!(!verify_target(&project, &spec, &mut sink).expect("缺产物不该失败"));
    let text = String::from_utf8_lossy(&sink.out).replace('\\', "/");
    assert!(text.contains("没有 *.zip"), "{text}");
    assert!(text.contains(".polypack/packages/kaios"), "{text}");

    std::fs::create_dir_all(&staged).expect("暂存目录可建");
    let manifest = staged.join("manifest.webapp");
    std::fs::write(
        &manifest,
        r#"{"name":"Fixture App","version":"1.0.0","launch_path":"/index.html"}"#,
    )
    .expect("写清单");
    let index = staged.join("index.html");
    std::fs::write(&index, "<!doctype html><title>fixture</title>").expect("写入口");
    let good = staged.join("fixture-app-0.0.1.zip");
    polypack_bundle::zipwrite::write_zip(
        &[
            ("manifest.webapp".to_string(), manifest),
            ("index.html".to_string(), index.clone()),
        ],
        &good,
    )
    .expect("合成合规包");

    // 三态 ②：合规件 → 过检，结构摘要 + 设备 / 商店腿 SKIP 句都进事件流
    sink.out.clear();
    assert!(
        verify_target(&project, &spec, &mut sink).expect("合规包应过检"),
        "合规件必须给出 Verified 判决"
    );
    let text = String::from_utf8_lossy(&sink.out).into_owned();
    assert!(text.contains("包结构自检"), "{text}");
    assert!(text.contains("Fixture App"), "{text}");
    assert!(text.contains("launch_path=/index.html"), "{text}");
    assert!(text.contains("SKIP-with-print"), "{text}");
    assert!(text.contains("KaiStore"), "{text}");
    assert!(text.contains("kaios-structure-check"), "{text}");

    // 三态 ③：坏件（清单缺 launch_path）→ E_BND_0006 硬失败，不降级成跳过
    std::fs::remove_file(&good).expect("清掉合格件");
    let bad_manifest = staged.join("bad.webapp");
    std::fs::write(&bad_manifest, r#"{"name":"Broken","version":"1.0.0"}"#).expect("写坏清单");
    let bad = staged.join("broken-0.0.1.zip");
    polypack_bundle::zipwrite::write_zip(
        &[
            ("manifest.webapp".to_string(), bad_manifest),
            ("index.html".to_string(), index),
        ],
        &bad,
    )
    .expect("合成坏包");
    let err = verify_target(&project, &spec, &mut sink).expect_err("缺必填字段必须硬失败");
    assert_eq!(err.diagnostic.code.to_string(), "polypack::E_BND_0006");
    let _ = std::fs::remove_dir_all(&root);
}

/// HTML5 L2 平台结构自检三态：合规过检发 `Verified`（含平台侧 SKIP-with-print）/
/// 平台配置坏件 E_BND_0006 硬失败 / 缺产物告警跳过并说明原因。
#[test]
fn html5_structure_legs_cover_pass_fail_and_skip() {
    let cases = [
        (
            "tiktok-minis",
            "tiktok-minis-structure-check",
            "<!doctype html><html><body><script>TTMinis.init({});</script></body></html>",
            "minis.config.json",
            r#"{"build":{"htmlEntry":"index.html","outputDir":"."}}"#,
            Some((
                "minis.manifest.json",
                r#"{"name":"minis.manifest.json","resource_list":[{"type":"file","name":"index.html"}]}"#,
            )),
            r#"{"dev":{"clientKey":"x"},"build":{"htmlEntry":"index.html","outputDir":"."}}"#,
        ),
        (
            "facebook-instant-games",
            "facebook-instant-games-structure-check",
            "<!doctype html><html><body><script src=\"https://connect.facebook.net/en_US/fbinstant.latest.js\"></script></body></html>",
            "fbapp-config.json",
            r#"{"instant_games":{"platform_version":"RICH_GAMEPLAY","orientation":"LANDSCAPE","navigation_menu_version":"NAV_FLOATING"}}"#,
            None,
            r#"{"instant_games":{"platform_version":"RICH_GAMEPLAY","orientation":"SIDEWAYS","navigation_menu_version":"NAV_FLOATING"}}"#,
        ),
    ];
    for (target, checker, index_text, config_name, config_text, manifest, bad_config) in cases {
        let (root, project) = fixture(&format!("html5-{target}"));
        let spec = Registry::builtin()
            .get(target)
            .unwrap_or_else(|| panic!("内建 {target} 目标"))
            .clone();
        let staged = root.join(format!(".polypack/packages/{target}"));
        let mut sink = polypack_core::events::HumanSink {
            out: Vec::<u8>::new(),
        };

        // 三态 ①：缺产物 → 跳过并点名落点，不硬失败。
        assert!(!verify_target(&project, &spec, &mut sink).expect("缺产物不该失败"));
        let text = String::from_utf8_lossy(&sink.out).replace('\\', "/");
        assert!(text.contains("没有 *.zip"), "{target}: {text}");
        assert!(
            text.contains(&format!(".polypack/packages/{target}")),
            "{target}: {text}"
        );

        std::fs::create_dir_all(&staged).expect("暂存目录可建");
        let index = staged.join("index.html");
        std::fs::write(&index, index_text).expect("写入口");
        let config = staged.join(config_name);
        std::fs::write(&config, config_text).expect("写平台配置");
        let mut entries = vec![
            ("index.html".to_string(), index.clone()),
            (config_name.to_string(), config),
        ];
        if let Some((name, text)) = manifest {
            let path = staged.join(name);
            std::fs::write(&path, text).expect("写资源清单");
            entries.push((name.to_string(), path));
        }
        let good = staged.join("fixture-0.0.1.zip");
        polypack_bundle::zipwrite::write_zip(&entries, &good).expect("合成合规包");

        // 三态 ②：合规件 → 过检，结构摘要 + 平台侧 SKIP 句都进事件流。
        sink.out.clear();
        assert!(
            verify_target(&project, &spec, &mut sink).expect("合规包应过检"),
            "{target}: 合规件必须给出 Verified 判决"
        );
        let text = String::from_utf8_lossy(&sink.out).into_owned();
        assert!(text.contains("包结构自检"), "{target}: {text}");
        assert!(text.contains("SKIP-with-print"), "{target}: {text}");
        assert!(text.contains(checker), "{target}: {text}");
        if target == "tiktok-minis" {
            assert!(text.contains("htmlEntry=index.html"), "{target}: {text}");
            assert!(text.contains("resource_list 1 项"), "{target}: {text}");
        } else {
            assert!(text.contains("RICH_GAMEPLAY"), "{target}: {text}");
            assert!(text.contains("Meta"), "{target}: {text}");
        }

        // 三态 ③：平台配置坏件 → E_BND_0006 硬失败，不降级成跳过。
        std::fs::remove_file(&good).expect("清掉合格件");
        let bad_config_path = staged.join("bad-config.json");
        std::fs::write(&bad_config_path, bad_config).expect("写坏配置");
        let bad = staged.join("broken-0.0.1.zip");
        let bad_entries = vec![
            ("index.html".to_string(), index),
            (config_name.to_string(), bad_config_path),
        ];
        polypack_bundle::zipwrite::write_zip(&bad_entries, &bad).expect("合成坏包");
        let err = verify_target(&project, &spec, &mut sink).expect_err("坏配置必须硬失败");
        assert_eq!(err.diagnostic.code.to_string(), "polypack::E_BND_0006");
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// webOS 腿：暂存目录没有 `.ipk`（打包未就绪）→ 告警跳过，不硬失败。
#[test]
fn ares_leg_skips_when_no_ipk_is_staged() {
    let (root, project) = fixture("ares-leg");
    let spec = Registry::builtin()
        .get("webos-tv")
        .expect("内建 webos-tv 目标")
        .clone();
    let mut sink = polypack_core::events::HumanSink {
        out: Vec::<u8>::new(),
    };
    assert!(
        !verify_target(&project, &spec, &mut sink).expect("缺产物不该失败"),
        "无 .ipk 应如实跳过"
    );
    let text = String::from_utf8_lossy(&sink.out).into_owned();
    assert!(text.contains("没有 *.ipk"), "{text}");
    let _ = std::fs::remove_dir_all(&root);
}

// ---------------------------------------------------------------- 工作区选择器

/// 临时树：Drop 时整树删除。
struct SelectorTree(PathBuf);

impl SelectorTree {
    fn new(tag: &str) -> Self {
        static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "polypack-verify-selector-{tag}-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("创建临时目录");
        Self(path)
    }
}

impl Drop for SelectorTree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 两成员工作区（声明序 a、b）。
fn selector_workspace(tag: &str) -> SelectorTree {
    let tree = SelectorTree::new(tag);
    let root = &tree.0;
    std::fs::write(
        root.join("polypack.toml"),
        "schema = 1\n\n[workspace]\nmembers = [\"apps/a\", \"apps/b\"]\n",
    )
    .expect("写工作区根配置");
    for app in ["a", "b"] {
        let dir = root.join("apps").join(app);
        std::fs::create_dir_all(&dir).expect("建成员目录");
        std::fs::write(
            dir.join("polypack.toml"),
            format!(
                "schema = 1\n\n[package]\nname = \"verify-{app}\"\nversion = \"0.1.0\"\n\n\
                     [ui]\nframework = \"vanilla\"\nentry = \"index.html\"\n\n\
                     [core]\ncrate = \"../../core\"\n"
            ),
        )
        .expect("写成员配置");
    }
    tree
}

fn selector_args(config: PathBuf) -> Args {
    Args {
        config,
        workspace: false,
        app: None,
        reproducible: false,
        targets: vec!["web".to_string()],
        allow_skipped: false,
        sbom: false,
    }
}

fn canonical_root(tree: &SelectorTree) -> PathBuf {
    tree.0.canonicalize().expect("工作区根可规范化")
}

/// `--app` 只校验一个成员：root = 成员目录，状态根 = 工作区根 + app id。
#[test]
fn app_selector_resolves_member_root_and_state_scope() {
    let tree = selector_workspace("app");
    let root = canonical_root(&tree);
    let mut args = selector_args(root.join("polypack.toml"));
    args.app = Some("b".to_string());
    let projects = selected_projects(&args).expect("成员 b 应可选");
    assert_eq!(projects.len(), 1, "--app 只选一个成员");
    assert_eq!(projects[0].root, root.join("apps/b"), "root = 成员目录");
    assert_eq!(projects[0].app_id.as_deref(), Some("b"));
    assert_eq!(
        projects[0].workspace_root.as_deref(),
        Some(root.as_path()),
        "保留工作区根（状态目录不落到成员根）"
    );
    assert_eq!(
        project::app_packages_root(&projects[0]),
        root.join(".polypack/packages/b"),
        "产物暂存根按工作区根 + app id 隔离"
    );
}

/// `--workspace` 按声明序作用于全部成员，各自保留成员根。
#[test]
fn workspace_selector_keeps_declaration_order_and_member_roots() {
    let tree = selector_workspace("all");
    let root = canonical_root(&tree);
    let mut args = selector_args(root.join("polypack.toml"));
    args.workspace = true;
    let projects = selected_projects(&args).expect("工作区应可发现");
    let ids: Vec<_> = projects
        .iter()
        .map(|project| project.app_id.as_deref())
        .collect();
    assert_eq!(ids, vec![Some("a"), Some("b")], "声明顺序");
    assert_eq!(projects[0].root, root.join("apps/a"));
    assert_eq!(projects[1].root, root.join("apps/b"));
    assert!(
        projects
            .iter()
            .all(|project| project.workspace_root.as_deref() == Some(root.as_path()))
    );
}

/// 未知成员是 `E_WS_0004`，绝不静默退化成工作区根上的单应用。
#[test]
fn unknown_app_is_a_stable_workspace_error_not_a_root_fallback() {
    let tree = selector_workspace("unknown");
    let root = canonical_root(&tree);
    let mut args = selector_args(root.join("polypack.toml"));
    args.app = Some("missing".to_string());
    let err = selected_projects(&args).err().expect("未知成员必须报错");
    assert_eq!(err.code, codes::E_WS_0004);
    assert!(err.message.contains("missing"), "{}", err.message);
    assert!(
        err.hint.unwrap_or_default().contains("a, b"),
        "提示应列出可用成员"
    );
}
