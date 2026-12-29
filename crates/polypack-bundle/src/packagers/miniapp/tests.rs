//! 模块单元测试（从原文件拆出）。

use super::*;
use crate::webapp::BRIDGE_REL;
use polypack_targets::{Bridge, Host, PackageSpec, Runtime};

fn spec(id: &str, format: &str) -> TargetSpec {
    let mut spec = TargetSpec::new_stub(id, 2, &[Host::Linux]);
    spec.runtime = Runtime::Wasm;
    spec.bridge = Bridge::WasmBindgen;
    spec.ui = vec!["taro".to_string()];
    spec.package = PackageSpec {
        format: format.to_string(),
        builder: format!("taro-{id}"),
    };
    spec
}

fn inputs(dir: &Path) -> BundleInputs {
    let mut inputs = BundleInputs::new(
        crate::inputs::ProductInfo {
            name: "Pax Notes".to_string(),
            version: "1.2.3".to_string(),
            identifier: "com.polypack.paxnotes".to_string(),
            manufacturer: "PolyPack".to_string(),
            description: "契约测试合成输入".to_string(),
            homepage: None,
        },
        dir,
    );
    inputs.miniapp_host = Some(dir.to_path_buf());
    inputs
}

#[test]
fn format_guard_rejects_other_formats() {
    let dir = std::env::temp_dir().join(format!("polypack-miniapp-fmt-{}", std::process::id()));
    let bundle = inputs(&dir);
    let err = WechatMini
        .plan(&bundle, &spec("wechat", "alipay"))
        .expect_err("格式不符必须报错");
    assert_eq!(err.code(), crate::error::codes::E_BND_0003);
    assert_eq!(WechatMini.id(), "wechat");
    assert_eq!(WechatMini.format(), "weapp");
    assert_eq!(QuickApp.id(), "quickapp");
    assert_eq!(QuickApp.format(), "rpk");
}

#[test]
fn host_and_toolchain_gaps_are_environment_slots() {
    let dir = std::env::temp_dir().join(format!("polypack-miniapp-host-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("临时目录可建");

    // 缺宿主：MissingInput（CLI 侧跳过，不产出半成品包）
    let mut bundle = inputs(&dir);
    bundle.miniapp_host = None;
    let err = WechatMini
        .plan(&bundle, &spec("wechat", "weapp"))
        .expect_err("缺宿主必须报错");
    assert_eq!(err.code(), crate::error::codes::E_BND_0002);

    // 宿主在场但无 Taro 工程形态（候选链全落空）：同样 MissingInput
    let err = AlipayMini
        .plan(&inputs(&dir), &spec("alipay", "alipay"))
        .expect_err("无 Taro 工程形态必须报错");
    assert_eq!(err.code(), crate::error::codes::E_BND_0002);

    // 候选链第二跳：宿主根自身即 Taro 工程（`ui` 子目录缺席）
    std::fs::create_dir_all(dir.join("config")).expect("建 config");
    std::fs::create_dir_all(dir.join("src")).expect("建 src");
    fsutil::write_text(&dir.join("config/index.js"), "x").expect("写 config");
    fsutil::write_text(&dir.join("src/app.config.js"), "x").expect("写 app.config");
    let err = WechatMini
        .plan(&inputs(&dir), &spec("wechat", "weapp"))
        .expect_err("缺 taro CLI 必须报错");
    match err {
        BundleError::ToolMissing { tool, hint, .. } => {
            assert_eq!(tool, "taro");
            assert!(hint.contains("npm install"), "提示须给安装动作：{hint}");
        }
        other => panic!("期望 ToolMissing，实得 {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn quickapp_plan_records_the_skipped_taro_leg() {
    let dir = std::env::temp_dir().join(format!("polypack-quickapp-plan-{}", std::process::id()));
    let bundle = inputs(&dir);
    let plan = QuickApp
        .plan(&bundle, &spec("quickapp", "rpk"))
        .expect("计划必须生成");
    assert!(plan.commands.is_empty(), "快应用无外部编译命令");
    assert_eq!(plan.skipped.len(), 1, "Taro 编译腿须如实记入 skipped");
    assert!(
        plan.skipped[0].reason.contains("plugin-platform-quickapp"),
        "跳过原因须点名缺的平台插件：{}",
        plan.skipped[0].reason
    );
}

#[test]
fn quickapp_package_builds_the_engineering_project() {
    let dir = std::env::temp_dir().join(format!("polypack-quickapp-pkg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let artifact = QuickApp
        .package(&inputs(&dir), &spec("quickapp", "rpk"))
        .expect("快应用工程必须产出");
    assert_eq!(artifact.format, "rpk");
    assert_eq!(artifact.path, dir.join("miniapp"));
    let src = artifact.path.join("src");
    for rel in [
        "manifest.json",
        "app.ux",
        "pages/index/index.ux",
        "logo.png",
        "config-phone.json",
    ] {
        assert!(src.join(rel).is_file(), "编译工程缺 src/{rel}");
    }
    assert!(
        artifact.path.join("package.json").is_file(),
        "缺工程 package.json"
    );
    let manifest: serde_json::Value =
        serde_json::from_str(&read_text(&src.join("manifest.json")).expect("读 manifest"))
            .expect("manifest 须为合法 JSON");
    assert_eq!(manifest["package"], "com.polypack.paxnotes");
    assert_eq!(
        manifest["router"]["pages"]["pages/index"]["component"],
        "index"
    );
    // hap-toolkit 2.1.1 schema 的必填面（真跑 `hap build` 实证缺失即报 schema 错误）
    assert_eq!(manifest["icon"], "logo.png");
    assert_eq!(manifest["router"]["entry"], "pages/index");
    assert_eq!(manifest["config"]["designWidth"], 750);
    assert_eq!(
        manifest["versionCode"], 10203,
        "versionCode 派生应与 Android 同源（1.2.3 → 1*10000+2*100+3）"
    );
    assert!(
        artifact
            .notes
            .iter()
            .any(|note| note.contains("hap-toolkit")),
        "notes 须点明 hap-toolkit：{:?}",
        artifact.notes
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 合成 wasm 出口四文件（打包器只做整目录拷贝分发，打包期不解析内容）。
fn seed_bridge(dir: &Path) {
    std::fs::create_dir_all(dir).expect("建 wasm 出口目录");
    for (name, bytes) in [
        ("manifest.json", &b"{\"schema\":\"wasm-sandbox/v1\"}\n"[..]),
        ("polypack-loader.js", &b"// loader\n"[..]),
        ("pax_core_wasm.js", &b"// glue\n"[..]),
        ("pax_core_wasm_bg.wasm", &[0x00, 0x61, 0x73, 0x6d][..]),
    ] {
        std::fs::write(dir.join(name), bytes).expect("写出口文件");
    }
}

#[test]
fn wasm_bridge_is_carried_into_the_code_package() {
    let dir = std::env::temp_dir().join(format!("polypack-quickapp-bridge-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let bridge = dir.join(BRIDGE_REL);
    seed_bridge(&bridge);
    let mut bundle = inputs(&dir);
    bundle.miniapp_bridge = Some(bridge);
    let artifact = QuickApp
        .package(&bundle, &spec("quickapp", "rpk"))
        .expect("wasm 出口在场必须随包");
    for rel in [
        "manifest.json",
        "polypack-loader.js",
        "pax_core_wasm.js",
        "pax_core_wasm_bg.wasm",
    ] {
        assert!(
            artifact
                .path
                .join("src")
                .join(BRIDGE_REL)
                .join(rel)
                .is_file(),
            "随包缺 src/{BRIDGE_REL}/{rel}"
        );
    }
    assert!(
        artifact
            .notes
            .iter()
            .any(|note| note.contains("wasm 沙箱出口随包")),
        "notes 须记随包出口：{:?}",
        artifact.notes
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn half_written_bridge_dir_is_rejected() {
    let dir = std::env::temp_dir().join(format!(
        "polypack-quickapp-bridge-half-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let bridge = dir.join(BRIDGE_REL);
    std::fs::create_dir_all(&bridge).expect("建 wasm 出口目录");
    fsutil::write_text(&bridge.join("manifest.json"), "{}\n").expect("写 manifest");
    let mut bundle = inputs(&dir);
    bundle.miniapp_bridge = Some(bridge);
    let err = QuickApp
        .package(&bundle, &spec("quickapp", "rpk"))
        .expect_err("缺 loader 的半成品出口目录必须拒绝");
    assert_eq!(err.code(), crate::error::codes::E_BND_0003);
    assert!(
        err.to_string().contains("polypack-loader.js"),
        "报文须点名缺的文件：{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 子进程标记（区分父 / 子两条腿；env 注入走子进程，见 [`rerun_with_env`]）。
const HAP_CHILD: &str = "POLYPACK_HAP_CHILD_TEST";

/// 以注入环境变量精确重跑本测试（子进程腿）。
///
/// Rust 2024 进程内 `set_var` 是 unsafe（本仓 forbid unsafe），且并行测试共享进程
/// 环境——口径同 polypack-publish/tests/credentials.rs 的 env 注入腿。
fn rerun_with_env(test_name: &str, envs: &[(&str, &str)]) {
    let exe = std::env::current_exe().expect("测试可执行路径");
    let full = format!("packagers::miniapp::tests::{test_name}");
    let mut command = std::process::Command::new(exe);
    command.args([full.as_str(), "--exact", "--nocapture"]);
    for (key, value) in envs {
        command.env(key, value);
    }
    let status = command.status().expect("子进程可执行");
    assert!(status.success(), "子进程断言失败（见上方输出）");
}

/// hap-toolkit 在场腿（stub 脚本代真工具）：`hap build` 收口 `.rpk` + 中间物清理 + notes。
///
/// stub 只证「定位 → 执行 → 收 rpk → 清中间物 → 注记」的接线；真 hap-toolkit 2.1.1 的
/// 产出（`.rpk` 内部结构）与 lint 语义在 polypack-cli 的 verify 腿 / real 契约腿断言。
#[cfg(unix)]
#[test]
fn quickapp_hap_build_leg_runs_the_located_toolkit() {
    if std::env::var_os(HAP_CHILD).is_some() {
        let dir = std::env::temp_dir().join(format!(
            "polypack-quickapp-hap-child-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let artifact = QuickApp
            .package(&inputs(&dir), &spec("quickapp", "rpk"))
            .expect("工具在场打包必须成功");
        let dist = artifact.path.join("dist");
        let rpks: Vec<String> = std::fs::read_dir(&dist)
            .expect("dist 可读（stub 应已建）")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".rpk"))
            .collect();
        assert_eq!(rpks.len(), 1, "应恰好收一份 .rpk：{rpks:?}");
        assert!(
            artifact
                .notes
                .iter()
                .any(|note| note.contains(".rpk：dist/") && note.contains("hap build 真跑")),
            "notes 须记 .rpk 收口：{:?}",
            artifact.notes
        );
        assert!(
            !artifact.path.join("node_modules").exists() && !artifact.path.join("build").exists(),
            "中间物（node_modules / build）须清掉"
        );
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    // 父进程：造 stub toolkit（可执行脚本）后以 POLYPACK_HAP 注入重跑
    let root =
        std::env::temp_dir().join(format!("polypack-quickapp-hap-stub-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("stub 目录可建");
    let stub = root.join("hap");
    fsutil::write_text(
        &stub,
        "#!/bin/sh\nset -e\nmkdir -p dist node_modules/.cache build/intermediates\n\
             printf 'PK\\003\\004stub-rpk' > dist/pax-notes.debug.1.2.3.rpk\n",
    )
    .expect("写 stub 脚本");
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).expect("stub 可执行位");
    rerun_with_env(
        "quickapp_hap_build_leg_runs_the_located_toolkit",
        &[
            (HAP_CHILD, "1"),
            ("POLYPACK_HAP", stub.to_str().expect("stub 路径")),
        ],
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// hap-toolkit 缺席腿：`POLYPACK_HAP` 指了不存在的路径 = 跳过（编译工程照常交付 + 注记）。
#[test]
fn quickapp_hap_absent_is_a_skip_note_not_a_failure() {
    if std::env::var_os(HAP_CHILD).is_some() {
        let dir = std::env::temp_dir().join(format!(
            "polypack-quickapp-hap-absent-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let artifact = QuickApp
            .package(&inputs(&dir), &spec("quickapp", "rpk"))
            .expect("缺工具不得失败（环境槽语义）");
        assert!(
            !artifact.path.join("dist").exists(),
            "缺工具不得产出 dist（不许伪造 .rpk）"
        );
        assert!(
            artifact
                .notes
                .iter()
                .any(|note| note.contains("跳过：hap-toolkit") && note.contains("POLYPACK_HAP")),
            "notes 须点名跳过原因与修复动作：{:?}",
            artifact.notes
        );
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let missing = std::env::temp_dir()
        .join(format!("polypack-hap-missing-{}", std::process::id()))
        .join("hap");
    rerun_with_env(
        "quickapp_hap_absent_is_a_skip_note_not_a_failure",
        &[
            (HAP_CHILD, "1"),
            ("POLYPACK_HAP", missing.to_str().expect("路径")),
        ],
    );
}
