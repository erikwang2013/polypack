//! 校验器 id ↔ 已接入实现登记表（`Verifier` / `verifier_for` / `verifier_owner`）。
// ---------------------------------------------------------------- 声明校验器（verify 阶段）

/// 已接入的校验器实现。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verifier {
    /// `codesign --verify --deep --strict` + `spctl --assess`（[`polypack_sign::ios::plan_verify`]，
    /// 一次执行同时给出 `TargetSpec.verify` 里 `codesign-verify` 与 `spctl` 两个 id 的判决）。
    IosCodesign,
    /// hap-sign-tool `verify-app`（[`polypack_sign::harmony::verify`]，T-M3-04）。
    HapSign,
    /// HAP 结构检查（[`polypack_bundle::check_hap_structure`]，与 HAP 打包器同一实现）。
    HapStructure,
    /// 快应用 `.rpk` 的 hap-toolkit lint（validate.js 的 `validateJson` + rpk 结构 /
    /// 源清单交叉检查，T-M3-12；注意与上面的 HarmonyOS `Hap*` 两个变体不同链）。
    QuickAppLint,
    /// Tizen `.wgt` 校验（[`polypack_bundle::check_wgt_structure`] 的内建结构断言 + 在场时的
    /// 官方 `wgt-lint`，T-M4-08）。
    WgtLint,
    /// webOS `.ipk` 校验（[`polypack_bundle::check_ipk_structure`] 的内建结构断言 + 在场时的
    /// 官方 `ares-package` 对暂存载荷真跑一遍，T-M4-09）。
    AresPackage,
    /// VIDAA / Vizio 应用包的沙箱自检（[`polypack_bundle::check_web_app_structure`] 三条规则：
    /// 入口文件 / 清单字段 / 体积，T-M4-10；体积上限走 `[budget].size` 同一门禁）。
    SandboxSelfcheck,
    /// OpenBSD ports 骨架校验（[`polypack_bundle::check_ports_structure`] 的内建结构断言 +
    /// 在场时的官方 `portcheck -N`，T-M5-07）。
    Portcheck,
    /// FreeBSD pkg 校验（[`polypack_bundle::check_pkg_structure`] 的内建结构断言 + 在场时的
    /// 官方 `pkg info -F` / 已安装时的 `pkg check`，T-M5-06）。
    PkgCheck,
    /// NetBSD / DragonFly pkgsrc 骨架校验（[`polypack_bundle::check_pkgsrc_structure`] 的内建
    /// 结构断言 + 在场时的 `bmake package`，T-M5-08）。
    PkgsrcCheck,
    /// Roku 频道 zip 的侧载结构自检（[`polypack_bundle::check_roku_structure`]，与打包器同一实现；
    /// 真机侧载腿本机不可得，按 T-M4-12 决策 SKIP-with-print，T-M4-15）。
    RokuSideload,
    /// KaiOS 包 zip 结构自检（[`polypack_bundle::check_kaios_structure`]：`manifest.webapp`
    /// 必填字段 + 入口存在，与打包器同一实现；设备 / KaiStore 腿本机不可得，SKIP-with-print）。
    KaiosStructure,
    /// TikTok Minis zip 结构自检（[`polypack_bundle::check_tiktok_minis_structure`]：
    /// `minis.config.json` / `minis.manifest.json`；平台沙箱腿 SKIP-with-print）。
    TiktokMinisStructure,
    /// Facebook Instant Games zip 结构自检
    /// （[`polypack_bundle::check_facebook_instant_games_structure`]：`fbapp-config.json`；
    /// Meta 沙箱腿 SKIP-with-print）。
    FacebookInstantGamesStructure,
    /// Fitbit `.fba` 三层结构自检（[`polypack_bundle::check_fitbit_structure`]）+ 在场时的
    /// `fitbit-build --help` 自检；CLI 缺席 SKIP-with-print，T-M7-07。
    FitbitStructure,
    /// Zepp `.zab` 结构自检（[`polypack_bundle::check_zepp_structure`]：外层清单 / zpk md5 /
    /// device.zip）+ 在场时的 `zeus --version`；模拟器安装腿不可得，SKIP-with-print，T-M7-08。
    ZeppStructure,
    /// Garmin Connect IQ `.iq` 结构自检（[`polypack_bundle::check_garmin_iq_structure`]：包根
    /// `manifest.xml` + ≥1 个按设备 `.prg`，与打包器同一实现，T-M7-09）；编译器 / SDK /
    /// 开发者密钥是打包环境槽，缺席时 verify 只校验已产出的 `.iq`。
    GarminIqStructure,
    /// deb 结构检查 + 在场时的官方 lintian（`--fail-on error`），T-M5-01。
    DebLint,
    /// rpm 结构检查 + 在场时的官方 rpmlint，T-M5-01。
    RpmLint,
    /// AppImage / AppDir 结构检查（[`polypack_bundle::check_appdir_structure`]），T-M5-04。
    AppimageStructure,
    /// Flatpak manifest + 载荷 + 最小权限集检查，T-M5-02。
    FlatpakLint,
    /// Snap snapcraft.yaml + 接口声明 + 载荷检查，T-M5-03。
    SnapLint,
    /// AppStream 元数据（内建结构检查 + 在场时的 appstreamcli），T-M5-01/04。
    AppstreamValidate,
    /// PWA 三腿审计（manifest / 离线能力 / 安装性；[`polypack_bundle::audit_pwa`]），T-M5-10。
    /// 真浏览器腿（Chrome `Page.getInstallabilityErrors` + 断网重载）由
    /// `ui/smoke/pwa/audit.mjs` 另跑，Chrome 缺席时 SKIP-with-print。
    PwaAudit,
    /// QNX 镜像载荷结构检查（[`polypack_bundle::check_qnx_structure`]，与打包器同一实现；
    /// 无 SDP 时打包按环境槽跳过，校验侧如实点名无产物），T-M6-03。
    QnxImageStructure,
    /// AUTOSAR ARXML 清单：结构断言 + 服务 / 端口与 C ABI 一一对应 + 在场时的
    /// `xmllint --schema` 真跑（缺席打印 SKIP），T-M6-04。
    ArxmlSchema,
    /// 静态库归档的 `polypack_engine_*` 导出符号与 C ABI 清单对照（`nm -g --defined-only`；
    /// nm 缺席时退化为声明侧结构断言并打印 SKIP）。QNX/AUTOSAR 与 VxWorks/Zephyr 共用
    /// 同一 id，按目标分发到对应实现，T-M6-03/04/05/06。
    CAbiSymbols,
    /// VxWorks kit 结构断言 + 在场时 `wr-cc` 真链（T-M6-05；工具链缺席 SKIP-with-print）。
    VxWorksLd,
    /// Zephyr west 模板结构 + 在场时两板 `west build`（T-M6-06；环境缺席 SKIP-with-print）。
    ZephyrWestBuild,
    /// FreeRTOS mps2-an385 板级包结构 + 在场时 QEMU 冒烟（T-M6-07；工具链 / 网络缺席
    /// SKIP-with-print）。
    FreeRtosQemuSmoke,
    /// QNX 镜像 QEMU 冒烟（T-M6-09）：SDP / mkifs / QEMU 齐备时编译自检程序、出 `.ifs`
    /// 并启动；缺席 SKIP-with-print。判定与日志归档与 Zephyr 腿共用 `smoke` 模块。
    QnxQemuSmoke,
    /// Zephyr `west build -t run` 冒烟（T-M6-10）：两板退出码断言 + 具名步骤；
    /// west / ZEPHYR_BASE / SDK 缺席 SKIP-with-print。
    ZephyrQemuSmoke,
}

/// 校验器 id → 已接入实现（`None` = 未接入，归属查 [`verifier_owner`]）。
pub(crate) fn verifier_for(id: &str) -> Option<Verifier> {
    match id {
        "codesign-verify" | "spctl" => Some(Verifier::IosCodesign),
        "hap-sign-verify" => Some(Verifier::HapSign),
        "hap-structure-check" => Some(Verifier::HapStructure),
        "hap-toolkit-lint" => Some(Verifier::QuickAppLint),
        "wgt-lint" => Some(Verifier::WgtLint),
        "ares-package" => Some(Verifier::AresPackage),
        "sandbox-selfcheck" => Some(Verifier::SandboxSelfcheck),
        "portcheck" => Some(Verifier::Portcheck),
        "pkg-check" => Some(Verifier::PkgCheck),
        "pkgsrc-check" => Some(Verifier::PkgsrcCheck),
        "sideload-structure-check" => Some(Verifier::RokuSideload),
        "kaios-structure-check" => Some(Verifier::KaiosStructure),
        "tiktok-minis-structure-check" => Some(Verifier::TiktokMinisStructure),
        "facebook-instant-games-structure-check" => Some(Verifier::FacebookInstantGamesStructure),
        "fitbit-structure-check" => Some(Verifier::FitbitStructure),
        "zepp-structure-check" => Some(Verifier::ZeppStructure),
        "iq-structure-check" => Some(Verifier::GarminIqStructure),
        "lintian" => Some(Verifier::DebLint),
        "rpmlint" => Some(Verifier::RpmLint),
        "appimage-structure" => Some(Verifier::AppimageStructure),
        "flatpak-lint" => Some(Verifier::FlatpakLint),
        "snap-lint" => Some(Verifier::SnapLint),
        "appstream-validate" => Some(Verifier::AppstreamValidate),
        "pwa-audit" => Some(Verifier::PwaAudit),
        "qnx-image-structure" => Some(Verifier::QnxImageStructure),
        "arxml-schema" => Some(Verifier::ArxmlSchema),
        "c-abi-symbols" => Some(Verifier::CAbiSymbols),
        "vxworks-ld-check" => Some(Verifier::VxWorksLd),
        "zephyr-west-build" => Some(Verifier::ZephyrWestBuild),
        "freertos-qemu-smoke" => Some(Verifier::FreeRtosQemuSmoke),
        "qnx-qemu-smoke" => Some(Verifier::QnxQemuSmoke),
        "zephyr-qemu-smoke" => Some(Verifier::ZephyrQemuSmoke),
        _ => None,
    }
}

/// 未接入校验器的归属与替代路径；`None` = 注册表里出现了没人认领的 id（如新增目标忘了接线）。
pub(crate) fn verifier_owner(id: &str) -> Option<&'static str> {
    match id {
        "apksigner-verify" => Some(
            "polypack-sign 的 `AndroidSigner::sign` 已在签名后内联 `apksigner verify --print-certs` \
             证据（T-M2-09）；独立校验器入 DAG 归 M2 之后",
        ),
        "bundletool-validate" => {
            Some("bundletool validate 归 T-M2-07（打包器侧已跑，入 DAG 未接线）")
        }
        "stapler-validate" => {
            Some("polypack-sign 有 `plan_staple` 的 validate 半步（T-M2-10）；独立校验器未接线")
        }
        "signtool-verify" => Some("Windows 链（M2 之后）"),
        "html-validate" | "sri-check" => Some("Web 链（M2 之后；SRI 清单已由打包器产出）"),
        "wechat-devtools-cli" | "alipay-devtools-cli" | "douyin-devtools-cli" => {
            Some("小程序开发者工具 CLI 校验（T-M3-11；本机无 devtools 时 SKIP-with-print）")
        }
        _ => None,
    }
}
