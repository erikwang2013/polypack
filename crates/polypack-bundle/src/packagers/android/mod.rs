//! Android 打包器（T-M2-06 / T-M2-07）：AAPT2 免 Gradle 直出未签名 AAB 与 APK。
//!
//! 链路：`aapt2 compile`（每个 res 目录一条）→ `aapt2 link`（二进制 APK）与 `aapt2 link
//! --proto-format`（AAB 模块源）→ 补 `lib/<abi>` / `assets` / `classes.dex` → `zipalign`
//! → 模块 zip → bundletool `build-bundle` / `validate` / `build-apks`。全程不依赖 Gradle。
//!
//! TV 变体（T-M4-04，`android-tv` / `fire-tv`，format `apk`）复用同一条链：差异只有生成清单
//! 的 Leanback 三行（`android.software.leanback` / `android.hardware.touchscreen` / banner，
//! 见 `generated_manifest`）与产物落点（未签名 APK）——不另起第二套 Android 打包。
//!
//! AAOS 变体（T-M6-11，`android-automotive`，format `apk`）同链复用：清单只加
//! `android.hardware.type.automotive` 一行，产物落点同 TV（未签名 APK）——车厂渠道的占位
//! 只发生在发布侧（polypack-publish `oem-channel`），打包链保持与 Android 完全同源。
//!
//! Wear 变体（T-M7-02，`wearos`，format `apk`）同链复用：清单加
//! `android.hardware.type.watch` required=true，并把 minSdkVersion 抬到 [`WEAR_MIN_API`]
//! 下限；生成 / 输入清单都过 [`validate_wear_manifest`]（Wear 特性 + 最小 API 级别）。
//!
//! GrapheneOS（`grapheneos`，format `apk`）复用**普通** APK 口径（无 TV / 车机 / Wear
//! 清单注入）：产物是标准未签名 APK，签名与校验同 Android；无独立无 GMS 档——GMS 剔除
//! 是应用侧约束，本链不注入也不校验。
//!
//! 签名不在本任务范围内（T-M2-09 接入），产物一律是**未签名**件；bundletool 缺席时如实降级
//! （模块 zip + 未签名 APK，notes 写明未做 bundletool 步骤），绝不伪造 bundletool 结果。

use std::path::{Path, PathBuf};

use polypack_targets::TargetSpec;

use crate::error::{BundleError, io_err};
use crate::exec;
use crate::fsutil;
use crate::inputs::{AndroidInputs, BundleInputs, IconKind, ProductInfo};
use crate::packager::{Artifact, BundlePlan, Command, Packager, ScriptFile};
use crate::tools::{self, AndroidTools};
use crate::zipwrite;

mod artifacts;
mod manifest;
mod stage;

#[cfg(test)]
mod tests;

pub use artifacts::derive_version_code;
pub(crate) use artifacts::*;
pub use manifest::validate_wear_manifest;
pub(crate) use manifest::*;
pub(crate) use stage::*;

/// AAB 打包器（`TargetSpec.package.format = "aab"`，builder `android-aapt2`）。
pub struct AndroidAab;

/// TV 变体打包器（`android-tv` / `fire-tv`；format `apk`，builder `android-aapt2`）。
///
/// 复用 [`AndroidAab`] 的整条内部链（T-M4-04）：差异只有生成清单的 Leanback 三行与最终
/// 产物落点（未签名 APK；AAB / APK 集作为链中间产物照常落盘并进 notes）。字段即目标 id。
pub struct AndroidTv(pub &'static str);

/// AAOS 变体打包器（`android-automotive`；format `apk`，builder `android-aapt2`）。
///
/// 复用 [`AndroidAab`] 的整条内部链（T-M6-11）：差异只有生成清单的
/// `android.hardware.type.automotive` 行与产物落点（未签名 APK，同 TV）。
pub struct AndroidAutomotive;

/// Wear 变体打包器（`wearos`；format `apk`，builder `android-aapt2`）。
///
/// 复用 [`AndroidAab`] 的整条内部链（T-M7-02）：差异只有生成清单的
/// `android.hardware.type.watch` 行、minSdk 下限与产物落点（未签名 APK，同 TV）。
pub struct AndroidWear;

/// GrapheneOS 打包器（`grapheneos`；format `apk`，builder `android-aapt2`）。
///
/// 复用 [`AndroidAab`] 的普通 APK 口径：无 TV / 车机 / Wear 清单注入，产物 target 为
/// `grapheneos`。无独立无 GMS 档（见模块文档）。
pub struct GrapheneOs;

/// 打包口径：AAB 目标与 TV / AAOS / Wear / GrapheneOS 变体共用全部内部步骤，差异集中在此。
#[derive(Clone, Copy)]
pub(crate) struct Flavor {
    /// 事件 / 产物 / 错误归属（`Packager::id()`）。
    id: &'static str,
    /// 打包格式（`aab` / `apk`）。
    format: &'static str,
    /// TV 清单（Leanback 三行 + TV banner 引用）。
    tv: bool,
    /// AAOS 清单（`android.hardware.type.automotive`）。
    automotive: bool,
    /// Wear 清单（`android.hardware.type.watch` + minSdk 下限）。
    wear: bool,
}

/// AAB 口径。
const AAB_FLAVOR: Flavor = Flavor {
    id: ANDROID,
    format: AAB,
    tv: false,
    automotive: false,
    wear: false,
};

/// TV 口径（两目标的差异只有 id）。
const fn tv_flavor(id: &'static str) -> Flavor {
    Flavor {
        id,
        format: APK,
        tv: true,
        automotive: false,
        wear: false,
    }
}

/// AAOS 口径（T-M6-11）。
const AUTOMOTIVE_FLAVOR: Flavor = Flavor {
    id: ANDROID_AUTOMOTIVE,
    format: APK,
    tv: false,
    automotive: true,
    wear: false,
};

/// Wear 口径（T-M7-02）。
const WEAR_FLAVOR: Flavor = Flavor {
    id: WEAROS,
    format: APK,
    tv: false,
    automotive: false,
    wear: true,
};

/// GrapheneOS 口径：普通 APK（无任何设备专属清单注入）。
const GRAPHENEOS_FLAVOR: Flavor = Flavor {
    id: GRAPHENEOS,
    format: APK,
    tv: false,
    automotive: false,
    wear: false,
};

/// Wear OS 应用的最低 API 级别（Wear OS 2.0 / Android 8.0；Google Play 另要求 targetSdk
/// 按年抬升，那是 targetSdk 策略，不改变这里的 minSdk 下限）。
pub const WEAR_MIN_API: u32 = 26;

const ANDROID: &str = "android";
const ANDROID_AUTOMOTIVE: &str = "android-automotive";
const WEAROS: &str = "wearos";
const GRAPHENEOS: &str = "grapheneos";
const AAB: &str = "aab";
const APK: &str = "apk";
/// AAB 模块 zip 里清单的落点（bundletool 契约：根级 `manifest/AndroidManifest.xml`）。
const MODULE_MANIFEST: &str = "manifest/AndroidManifest.xml";
/// ABI 的固定呈现顺序（未显式指定 `abi_filters` 时的裁剪基准）。
const ABI_ORDER: &[&str] = &["arm64-v8a", "armeabi-v7a", "x86_64", "x86"];
/// bundletool 缺位时的如实降级说明。
const BUNDLETOOL_HINT: &str = "AAB 校验与 APK 集需要 bundletool-all.jar 与 java\
     （AndroidInputs.bundletool / $POLYPACK_BUNDLETOOL / PATH / ~/.cache/polypack/tools/）";
/// bundletool 的 `BundleConfig.json`：ABI / 密度 / 语言三条 split 维度。
const BUNDLE_CONFIG: &str = concat!(
    "{\"optimizations\":{\"splitsConfig\":{\"splitDimension\":[",
    "{\"value\":\"ABI\",\"negate\":false},",
    "{\"value\":\"SCREEN_DENSITY\",\"negate\":false},",
    "{\"value\":\"LANGUAGE\",\"negate\":false}]}},",
    "\"compression\":{\"uncompressedGlob\":[]}}\n",
);

impl Packager for AndroidAab {
    fn id(&self) -> &'static str {
        ANDROID
    }

    fn format(&self) -> &'static str {
        AAB
    }

    fn plan(&self, inputs: &BundleInputs, spec: &TargetSpec) -> Result<BundlePlan, BundleError> {
        AndroidAab::chain_plan(inputs, spec, AAB_FLAVOR)
    }

    fn package(&self, inputs: &BundleInputs, spec: &TargetSpec) -> Result<Artifact, BundleError> {
        AndroidAab::chain_package(inputs, spec, AAB_FLAVOR)
    }
}

impl Packager for AndroidTv {
    fn id(&self) -> &'static str {
        self.0
    }

    fn format(&self) -> &'static str {
        APK
    }

    fn plan(&self, inputs: &BundleInputs, spec: &TargetSpec) -> Result<BundlePlan, BundleError> {
        AndroidAab::chain_plan(inputs, spec, tv_flavor(self.0))
    }

    fn package(&self, inputs: &BundleInputs, spec: &TargetSpec) -> Result<Artifact, BundleError> {
        AndroidAab::chain_package(inputs, spec, tv_flavor(self.0))
    }
}

impl Packager for AndroidAutomotive {
    fn id(&self) -> &'static str {
        ANDROID_AUTOMOTIVE
    }

    fn format(&self) -> &'static str {
        APK
    }

    fn plan(&self, inputs: &BundleInputs, spec: &TargetSpec) -> Result<BundlePlan, BundleError> {
        AndroidAab::chain_plan(inputs, spec, AUTOMOTIVE_FLAVOR)
    }

    fn package(&self, inputs: &BundleInputs, spec: &TargetSpec) -> Result<Artifact, BundleError> {
        AndroidAab::chain_package(inputs, spec, AUTOMOTIVE_FLAVOR)
    }
}

impl Packager for AndroidWear {
    fn id(&self) -> &'static str {
        WEAROS
    }

    fn format(&self) -> &'static str {
        APK
    }

    fn plan(&self, inputs: &BundleInputs, spec: &TargetSpec) -> Result<BundlePlan, BundleError> {
        AndroidAab::chain_plan(inputs, spec, WEAR_FLAVOR)
    }

    fn package(&self, inputs: &BundleInputs, spec: &TargetSpec) -> Result<Artifact, BundleError> {
        AndroidAab::chain_package(inputs, spec, WEAR_FLAVOR)
    }
}

impl Packager for GrapheneOs {
    fn id(&self) -> &'static str {
        GRAPHENEOS
    }

    fn format(&self) -> &'static str {
        APK
    }

    fn plan(&self, inputs: &BundleInputs, spec: &TargetSpec) -> Result<BundlePlan, BundleError> {
        AndroidAab::chain_plan(inputs, spec, GRAPHENEOS_FLAVOR)
    }

    fn package(&self, inputs: &BundleInputs, spec: &TargetSpec) -> Result<Artifact, BundleError> {
        AndroidAab::chain_package(inputs, spec, GRAPHENEOS_FLAVOR)
    }
}

impl AndroidAab {
    /// 口径参数化的计划体：`Packager::plan` 与 TV 变体（[`AndroidTv`]）共用同一实现。
    fn chain_plan(
        inputs: &BundleInputs,
        spec: &TargetSpec,
        flavor: Flavor,
    ) -> Result<BundlePlan, BundleError> {
        check_format(spec, flavor.format)?;
        // 生成的清单与 res 直接内插产品元数据：先过白名单校验（无 XML / 路径元字符）。
        inputs.product.validate(flavor.id)?;
        let android = android_for(inputs, flavor);
        let tools = tools::resolve(&android)?;
        let stage = stage(inputs, &android, &tools);
        if requires_d8(&android) && tools.d8.is_none() {
            return Err(missing_d8());
        }

        let mut plan = BundlePlan::new();
        let generated = if android.manifest.is_none() {
            let has_icon = icon_mipmap(inputs, &android).is_some();
            let package = android_package(&inputs.product.identifier)?;
            Some(generated_manifest(
                &inputs.product,
                &package,
                &android,
                &stage,
                has_icon,
                flavor,
            ))
        } else {
            None
        };
        if flavor.wear {
            // 清单校验器（T-M7-02 验收）：生成件 / 输入件都必须声明 Wear 特性与最小 API。
            let manifest = match (&generated, &android.manifest) {
                (Some(text), _) => text.clone(),
                (None, Some(path)) => std::fs::read_to_string(path).map_err(io_err(path))?,
                (None, None) => unreachable!("清单必有生成件或输入件"),
            };
            validate_wear_manifest(&manifest).map_err(|reason| BundleError::InvalidInput {
                packager: flavor.id,
                field: "AndroidManifest.xml",
                value: android.manifest.as_ref().map_or_else(
                    || "<generated>".to_string(),
                    |path| path.display().to_string(),
                ),
                reason,
            })?;
        }
        if let Some(manifest) = generated {
            plan = plan.with_script(stage.manifest.clone(), manifest);
        }
        for script in generated_res(&inputs.product, &android, &stage) {
            plan = plan.with_script(script.path, script.contents);
        }
        plan = plan.with_script(stage.config.clone(), BUNDLE_CONFIG);
        for command in aapt2_commands(&stage, &android, &tools) {
            plan = plan.with_command(command);
        }
        match (&tools.bundletool, &tools.java) {
            (Some(jar), Some(java)) => {
                for command in bundletool_commands(java, jar, &stage) {
                    plan = plan.with_command(command);
                }
            }
            _ => plan = plan.skipping("bundletool", BUNDLETOOL_HINT),
        }
        Ok(plan)
    }

    /// 口径参数化的打包体：落盘脚本 → 执行命令 → 汇总产物（与 `chain_plan` 同口径）。
    fn chain_package(
        inputs: &BundleInputs,
        spec: &TargetSpec,
        flavor: Flavor,
    ) -> Result<Artifact, BundleError> {
        let plan = AndroidAab::chain_plan(inputs, spec, flavor)?;
        let android = android_for(inputs, flavor);
        let tools = tools::resolve(&android)?;
        let stage = stage(inputs, &android, &tools);

        // 落盘：生成的清单 / res 与 BundleConfig（图标 PNG 是二进制，走拷贝而非脚本）。
        let _ = std::fs::remove_dir_all(&stage.root);
        fsutil::write_scripts(&plan)?;
        if let Some((bucket, icon)) = icon_mipmap(inputs, &android) {
            let target = stage
                .generated_res
                .join(format!("mipmap-{bucket}/ic_launcher.png"));
            fsutil::copy_file(&icon, &target, false)?;
        }

        // 1) aapt2：compile（每个 res 目录一条）+ 二进制 link + proto link（AAB 模块源）。
        //    逐条检查 stderr：aapt2 的告警不进退出码（实测前缀是 `warn:`，不是 `warning:`），
        //    却可能悄悄丢资源（如 `warn: removing resource …:string/x without required default
        //    value`）——如实记进产物说明，不靠「不看就没错」。
        let mut notes = Vec::new();
        if flavor.automotive {
            notes.push(match android.manifest.is_some() {
                true => {
                    "AAOS 清单：使用输入清单，未注入 android.hardware.type.automotive".to_string()
                }
                false => "AAOS 清单：android.hardware.type.automotive required=true".to_string(),
            });
        }
        if flavor.wear {
            notes.push(match android.manifest.is_some() {
                true => format!(
                    "Wear 清单：使用输入清单（校验通过：android.hardware.type.watch + \
                     minSdkVersion={}）",
                    android.min_sdk
                ),
                false => format!(
                    "Wear 清单：android.hardware.type.watch required=true；\
                     minSdkVersion={}（Wear 下限 {WEAR_MIN_API}）",
                    android.min_sdk
                ),
            });
        }
        if flavor.tv {
            match (android.manifest.is_some(), has_tv_banner(&android)) {
                (true, _) => notes.push(
                    "TV 清单：使用输入清单，未注入 Leanback uses-feature / banner".to_string(),
                ),
                (false, true) => notes.push(
                    "TV 清单：Leanback uses-feature + android:banner=\"@drawable/tv_banner\""
                        .to_string(),
                ),
                (false, false) => notes.push(
                    "TV 清单：Leanback uses-feature；未提供 drawable*/tv_banner.*，\
                     android:banner 不写（不伪造资源）"
                        .to_string(),
                ),
            }
        }
        for command in aapt2_commands(&stage, &android, &tools) {
            let output = exec::run(&command)?;
            for line in String::from_utf8_lossy(&output.stderr).lines() {
                if line.contains("warn") {
                    notes.push(format!("aapt2 告警：{}", line.trim()));
                }
            }
        }

        // 2) dex：无 Java 侧时不产 dex（正常）；`.jar` 交给 d8。
        let dex = dex_entries(&android, &stage, &tools)?;
        let (apk_added, module_added) = added_entries(inputs, &android, &dex)?;

        // 3) 未签名 APK：aapt2 的二进制 APK 补 lib / assets / dex，再 zipalign。
        notes.push(format!("未签名 APK：{}", stage.apk.display()));
        let package = android_package(&inputs.product.identifier)?;
        if package != inputs.product.identifier {
            notes.push(format!(
                "应用 id：{} → {package}（Android 要求合法 Java 包名，非法字符已折叠为 `_`）",
                inputs.product.identifier
            ));
        }
        zipwrite::extend_zip(
            &stage.linked,
            &[],
            &["META-INF/"],
            &apk_added,
            &stage.assembled,
        )?;
        if let Some(zipalign) = &tools.zipalign {
            // 参数顺序：`<align>` 之前必须是全部选项（`zipalign [-f] [-p] <align> in out`）。
            // 把 `-f` 写在 `<align>` 之后，Linux 的 glibc getopt 会重排、侥幸通过，而
            // macOS/BSD getopt 在首个非选项处停止解析 → usage + exit 2（实测：
            // `POSIXLY_CORRECT=1 zipalign -p 4 -f …` 在本机可复现同一条 usage）。
            exec::run(&with_source_date(Command::new(
                path_arg(zipalign),
                [
                    "-p".to_string(),
                    "-f".to_string(),
                    "4".to_string(),
                    path_arg(&stage.assembled),
                    path_arg(&stage.apk),
                ],
            )))?;
        } else {
            fsutil::copy_file(&stage.assembled, &stage.apk, false)?;
            notes.push("未 zipalign（build-tools 内缺 zipalign）：APK 未对齐".to_string());
        }
        notes.extend(apk_notes(&stage.apk, &tools));

        // 4) AAB：proto APK → 模块 zip → bundletool 组装 / 校验 / APK 集。
        build_module(&stage, &module_added)?;
        let mut artifact_path = stage.module.clone();
        match (&tools.bundletool, &tools.java) {
            (Some(jar), Some(java)) => {
                let [build, validate, apks] = bundletool_commands(java, jar, &stage);
                exec::run(&build)?;
                let validated = exec::run(&validate)?;
                let stdout = String::from_utf8_lossy(&validated.stdout);
                let line = stdout
                    .lines()
                    .find(|line| line.contains("App Bundle information"))
                    .unwrap_or("（stdout 无 `App Bundle information` 行）");
                notes.push(format!("bundletool validate：{}", line.trim()));
                exec::run(&apks)?;
                notes.push(format!("未签名 APK 集：{}", stage.apks.display()));
                artifact_path = stage.aab.clone();
            }
            _ => notes.push(format!(
                "未执行 bundletool：降级产物为 AAB 模块 zip（{}）——{BUNDLETOOL_HINT}",
                stage.module.display()
            )),
        }
        if flavor.format == APK {
            // TV / AAOS 产物 = 未签名 APK（签名阶段按 `<kebab>-<version>-unsigned.apk` 定位）；
            // AAB / APK 集留在盘上作链证据，notes 已逐条列出。
            artifact_path = stage.apk.clone();
        }
        fsutil::file_artifact(flavor.id, flavor.format, &artifact_path, notes)
    }
}
