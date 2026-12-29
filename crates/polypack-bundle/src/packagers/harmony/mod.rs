//! HarmonyOS 打包器（T-M3-03）：工程配置生成 + `hvigorw assembleHap` 调用 + 未签名 HAP 收集。
//!
//! 工程来源两态（判定同 iOS 的复用 / 骨架）：
//! - **复用**：`<工程根>/harmony/build-profile.json5`（T-M3-01 宿主模板实例）存在即用；应用
//!   元数据（bundleName / versionCode / label）仍由 `polypack.toml` 生成 `AppScope/app.json5`，
//!   与 Android 由产品元数据生成清单同口径。
//! - **骨架**：缺失时在 `<工程根>/harmony/` 生成最小工程（与探针实证可构建的 17 文件工程同构；
//!   纯 ArkTS 占位页、无 ohpm 依赖，不需要 `ohpm install`）——`polypack build --target harmonyos`
//!   开箱直出 HAP。
//!
//! 工程落点恒在 out_dir **之外**：CLI 的 package 阶段每次构建清空 out_dir，而 hvigor 增量缓存
//! （`entry/build/` 与 `.hvigor/`）必须跨构建留存——这是验收「二跑缓存命中」的硬条件。
//! 脚本落盘走 `write_text_if_changed`：同内容不重写，免得 mtime 抖动白白击穿缓存。
//!
//! 产物收集：hvigor 的 `entry-default-unsigned.hap` 复制为 `<kebab>-<version>-unsigned.hap`
//! （命名对齐 Android 未签名件，供签名阶段按同一约定查找），并做 HAP 结构检查
//! （[`check_hap_structure`]，同时供 `polypack verify` 的 `hap-structure-check` 校验器复用）。
//! 签名不在本任务范围内（T-M3-04 接入），产物一律是**未签名**件。

use std::path::{Path, PathBuf};

use polypack_targets::TargetSpec;

use crate::error::BundleError;
use crate::exec;
use crate::fsutil;
use crate::inputs::{BundleInputs, HarmonyInputs, IconKind, ProductInfo};
use crate::packager::{Artifact, BundlePlan, Command, Packager, ScriptFile};
use crate::packagers::android::derive_version_code;
use crate::tools::{self, HarmonyTools};
use crate::zipwrite;

mod skeleton;

#[cfg(test)]
mod tests;

pub(crate) use skeleton::*;

/// HAP 打包器（`TargetSpec.package.format = "hap"`，builder `harmonyos-hvigor`）。
pub struct HarmonyHap;

const HARMONY: &str = "harmonyos";
const HAP: &str = "hap";
/// 宿主工程标志文件（两态判定：`<工程根>/harmony/` 或工程根自身含它即复用）。
pub const PROJECT_MARKER: &str = "build-profile.json5";
/// hvigor 未签名产物的工程内相对路径（模块 `entry`、产品 `default`、debug 模式）。
const HVIGOR_OUTPUT: &str = "entry/build/default/outputs/default/entry-default-unsigned.hap";
/// HAP 结构检查必须命中的条目：清单（module.json）/ 资源索引 / 打包元信息。
pub const HAP_REQUIRED_ENTRIES: &[&str] = &["module.json", "resources.index", "pack.info"];
/// SDK 版本读取失败时回退的 `compatibleSdkVersion` 平台段 / API 段（本机 command-line-tools
/// 5.1.1(19) 实证；读到 `sdk-pkg.json` 时用真实值）。
const DEFAULT_SDK_PLATFORM: &str = "5.1.1";
const DEFAULT_SDK_API: &str = "19";
/// 1×1 透明 PNG（70B）：骨架工程的图标占位（工程无图标输入时；hvigor 资源编译要求文件存在且是合法 PNG）。
/// web 系 TV 目标（T-M4-08/09/10）的图标占位同用这份字节（`crate::webapp`）。
pub(crate) const PLACEHOLDER_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0xfc, 0xcf, 0xc0, 0x50,
    0x0f, 0x00, 0x04, 0x85, 0x01, 0x80, 0x84, 0xa9, 0x8c, 0x21, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

impl Packager for HarmonyHap {
    fn id(&self) -> &'static str {
        HARMONY
    }

    fn format(&self) -> &'static str {
        HAP
    }

    /// TV 形态复用同一条 HAP 链（T-M4-14）；产物 target 仍取 `spec.id`。
    fn serves(&self, target_id: &str) -> bool {
        target_id == self.id() || target_id == "harmonyos-tv"
    }

    fn plan(&self, inputs: &BundleInputs, spec: &TargetSpec) -> Result<BundlePlan, BundleError> {
        check_format(spec, HAP)?;
        // 生成的工程配置直接内插产品元数据：先过白名单校验（无 JSON / 路径元字符）。
        inputs.product.validate(HAP)?;
        let harmony = harmony_inputs(inputs);
        let tools = tools::resolve_harmony(&harmony)?;
        let stage = stage(inputs, &harmony, &tools);

        let mut plan = BundlePlan::new();
        for script in metadata_scripts(inputs, &stage) {
            plan = plan.with_script(script.path, script.contents);
        }
        if stage.skeleton {
            for script in skeleton_scripts(inputs, &stage, spec) {
                plan = plan.with_script(script.path, script.contents);
            }
        } else if !stage.project.join("oh_modules").is_dir() {
            // 复用工程（模板实例）带 ohpm 依赖（RNOH 的 har）：先装依赖，否则 hvigor 解析失败。
            let ohpm = tools.ohpm.clone().ok_or_else(missing_ohpm)?;
            plan = plan
                .with_command(Command::new(path_arg(&ohpm), ["install"]).in_dir(&stage.project));
        }
        // `--no-daemon`：构建走一次性进程（CI 与本地同形态，不留后台 daemon）。
        plan = plan.with_command(
            Command::new(path_arg(&tools.hvigorw), ["assembleHap", "--no-daemon"])
                .in_dir(&stage.project),
        );
        Ok(plan)
    }

    fn package(&self, inputs: &BundleInputs, spec: &TargetSpec) -> Result<Artifact, BundleError> {
        let plan = self.plan(inputs, spec)?;
        let harmony = harmony_inputs(inputs);
        let tools = tools::resolve_harmony(&harmony)?;
        let stage = stage(inputs, &harmony, &tools);

        // 落盘：同内容不重写（保 mtime → hvigor 二跑命中缓存）；图标 PNG 是二进制，走拷贝。
        for script in &plan.scripts {
            fsutil::write_text_if_changed(&script.path, &script.contents)?;
        }
        if stage.skeleton {
            write_icons(inputs, &stage)?;
        }

        // 原生库注入：`polypack bridge ohos` 的 `.so` → `entry/libs/<abi>/`。
        let mut notes = Vec::new();
        notes.extend(inject_native_libs(&harmony, &stage)?);
        let bundle = bundle_name(&inputs.product.identifier);
        if bundle != inputs.product.identifier {
            notes.push(format!(
                "bundleName 折叠：{} → {}（HarmonyOS 段内只允许字母数字与下划线）",
                inputs.product.identifier, bundle
            ));
        }

        // 构建：ohpm install（复用工程）+ hvigorw assembleHap；日志要点进事件流。
        for command in &plan.commands {
            let output = exec::run(command)?;
            let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
            let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
            notes.extend(hvigor_notes(&format!("{stdout}{stderr}")));
        }

        // 产物收集：hvigor 输出复制为 `<kebab>-<version>-unsigned.hap`。
        let (built, signed_by_hvigor) =
            locate_hap(&stage.project).ok_or_else(|| missing_hap(&stage.project))?;
        if signed_by_hvigor {
            notes.push(
                "工程自带 signingConfigs：hvigor 产物已签名（未产出 -unsigned 件），签名阶段将再次签名"
                    .to_string(),
            );
        }
        let artifact_path = inputs.out_dir.join(format!("{}-unsigned.hap", stage.base));
        fsutil::copy_file(&built, &artifact_path, false)?;
        notes.push(format!("未签名 HAP：{}", artifact_path.display()));

        // 结构检查：不过即硬失败（后半链（签名 / 安装）对坏归档的所有操作都是白跑）。
        let structure = check_hap_structure(&artifact_path)?;
        notes.push(format!(
            "HAP 结构检查通过：{} 个条目；bundleName {} / versionCode {} / module {}",
            structure.entries.len(),
            structure.bundle_name,
            structure.version_code,
            structure.module_name
        ));
        fsutil::file_artifact(&spec.id, HAP, &artifact_path, notes)
    }
}

/// 骨架图标：工程无图标输入时用 1×1 占位 PNG；有 PNG 图标输入则用真实图标（两处同上）。
fn write_icons(inputs: &BundleInputs, stage: &Stage) -> Result<(), BundleError> {
    let icon = inputs
        .icon(IconKind::Png)
        .filter(|icon| icon.path.is_file());
    for relative in [
        "AppScope/resources/base/media/app_icon.png",
        "entry/src/main/resources/base/media/icon.png",
    ] {
        let target = stage.project.join(relative);
        match icon {
            Some(icon) => fsutil::copy_file(&icon.path, &target, false)?,
            None => {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).map_err(crate::error::io_err(parent))?;
                }
                // 占位图内容固定：已存在即不动（保 mtime，理由同 write_text_if_changed）。
                if !target.is_file() {
                    std::fs::write(&target, PLACEHOLDER_PNG)
                        .map_err(crate::error::io_err(&target))?;
                }
            }
        }
    }
    Ok(())
}

/// 原生库注入：`entry/libs/<abi>/<name>.so`（HAP 内 `libs/<abi>/` 同域）；返回产物说明。
fn inject_native_libs(harmony: &HarmonyInputs, stage: &Stage) -> Result<Vec<String>, BundleError> {
    if harmony.native_libs.is_empty() {
        return Ok(vec![
            "无原生库注入（bridge/harmonyos/ 无 .so——纯 ArkTS / 资源产物）".to_string(),
        ]);
    }
    let mut abis: Vec<String> = Vec::new();
    for lib in &harmony.native_libs {
        // ABI 目录名进产物路径：只允许 [a-z0-9_-]（防路径穿越进 HAP）。
        if lib.abi.is_empty()
            || !lib
                .abi
                .chars()
                .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_')
        {
            return Err(BundleError::InvalidInput {
                packager: HARMONY,
                field: "harmony.native_libs",
                value: lib.abi.clone(),
                reason: "ABI 目录名只允许 [a-z0-9_-]（如 arm64-v8a）".to_string(),
            });
        }
        let name = lib
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .ok_or_else(|| BundleError::InvalidInput {
                packager: HARMONY,
                field: "harmony.native_libs",
                value: lib.path.display().to_string(),
                reason: "路径缺少文件名".to_string(),
            })?;
        fsutil::copy_file(
            &lib.path,
            &stage.project.join("entry/libs").join(&lib.abi).join(name),
            false,
        )?;
        if !abis.contains(&lib.abi) {
            abis.push(lib.abi.clone());
        }
    }
    Ok(vec![format!(
        "注入原生库 {} 枚（ABI：{}）",
        harmony.native_libs.len(),
        abis.join(", ")
    )])
}

/// 在工程内定位 hvigor 产物：标准落点优先，再扫模块目录（模块名不一定是 `entry`）；
/// 返回（路径, 是否为工程自带签名配置产出的已签名件）。
fn locate_hap(project: &Path) -> Option<(PathBuf, bool)> {
    let standard = project.join(HVIGOR_OUTPUT);
    if standard.is_file() {
        return Some((standard, false));
    }
    let mut found: Vec<PathBuf> = Vec::new();
    for entry in std::fs::read_dir(project).ok()?.flatten() {
        let out = entry.path().join("build/default/outputs/default");
        let Ok(files) = std::fs::read_dir(&out) else {
            continue;
        };
        for file in files.flatten() {
            let path = file.path();
            if path.extension().is_some_and(|ext| ext == "hap") {
                found.push(path);
            }
        }
    }
    found.sort();
    let unsigned = found
        .iter()
        .find(|path| path.to_string_lossy().contains("-unsigned"))
        .cloned();
    match unsigned {
        Some(path) => Some((path, false)),
        // 工程自带 signingConfigs：只有已签名件——照收并如实注记（签名阶段会再次签名）。
        None => found.into_iter().next().map(|path| (path, true)),
    }
}

/// 缺 HAP 产物时的错误（hvigorw 零退出但约定落点无文件：多为模块名 / 产品名非常规）。
fn missing_hap(project: &Path) -> BundleError {
    BundleError::Archive {
        path: project.to_path_buf(),
        reason: format!(
            "hvigor 构建完成但未找到 HAP（查找 {HVIGOR_OUTPUT} 及各模块 outputs/default/*.hap）"
        ),
    }
}

/// 打包格式与打包器声明必须一致（防「按 ipa 目标产出 hap」）。
fn check_format(spec: &TargetSpec, want: &str) -> Result<(), BundleError> {
    if spec.package.format == want {
        return Ok(());
    }
    Err(BundleError::InvalidInput {
        packager: HARMONY,
        field: "spec.package.format",
        value: spec.package.format.clone(),
        reason: format!("打包器要求格式 `{want}`（polypack.toml 的 [targets.*].package.format）"),
    })
}

/// HarmonyOS 打包输入（`None` → 按产品元数据在其宿主根下落骨架工程）。
fn harmony_inputs(inputs: &BundleInputs) -> HarmonyInputs {
    inputs.harmony.clone().unwrap_or_default()
}

/// 缺 ohpm 时的错误（复用工程带 ohpm 依赖，没它 hvigor 解析不了 har）。
fn missing_ohpm() -> BundleError {
    BundleError::ToolMissing {
        packager: HARMONY,
        tool: "ohpm".to_string(),
        hint: "复用工程带 ohpm 依赖（如 RNOH 的 har）：装 command-line-tools（含 bin/ohpm）\
               并设 $HARMONYOS_TOOLS，或用 HarmonyInputs.ohpm 显式指定"
            .to_string(),
    }
}

/// 从 hvigor / ohpm 输出提取要点（构建结果、缓存命中、告警行）——构建日志进事件流的口径。
///
/// 纯文本扫描：hvigor 输出格式随版本漂移，命中不了就少几条注记，不影响构建判定。
fn hvigor_notes(text: &str) -> Vec<String> {
    let mut notes = Vec::new();
    let mut up_to_date = 0usize;
    let mut warns: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if line.contains("BUILD SUCCESSFUL") {
            notes.push("hvigor：BUILD SUCCESSFUL".to_string());
        } else if line.contains("UP-TO-DATE") {
            up_to_date += 1;
        } else if line.contains("WARN") && warns.len() < 5 {
            warns.push(format!("hvigor 告警：{line}"));
        }
    }
    if up_to_date > 0 {
        notes.push(format!(
            "hvigor：{up_to_date} 处 UP-TO-DATE（增量缓存命中）"
        ));
    }
    notes.extend(warns);
    notes
}

/// 参数形态（路径一律显式传参，避免拼接成 shell 串）。
fn path_arg(path: &Path) -> String {
    path.display().to_string()
}

/// HAP 结构检查结果（T-M3-03 验收「清单 / 模块 / 资源清单项」；`polypack verify` 的
/// `hap-structure-check` 校验器复用同一实现）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HapStructure {
    /// zip 内条目名（zip 内序）。
    pub entries: Vec<String>,
    /// `module.json` 的 `app.bundleName`。
    pub bundle_name: String,
    /// `module.json` 的 `app.versionCode`。
    pub version_code: u64,
    /// `module.json` 的 `app.versionName`。
    pub version_name: String,
    /// `module.json` 的 `module.name`（模块名，如 `entry`）。
    pub module_name: String,
}

/// 校验 HAP 归档结构：必需条目（[`HAP_REQUIRED_ENTRIES`]）在场 + `module.json` 可解析且
/// 清单字段齐全；任何一项缺即 [`BundleError::Archive`]（不猜、不降级）。
pub fn check_hap_structure(hap: &Path) -> Result<HapStructure, BundleError> {
    let entries = zipwrite::entry_names(hap)?;
    let missing: Vec<&str> = HAP_REQUIRED_ENTRIES
        .iter()
        .filter(|required| !entries.iter().any(|entry| entry == *required))
        .copied()
        .collect();
    if !missing.is_empty() {
        return Err(BundleError::Archive {
            path: hap.to_path_buf(),
            reason: format!(
                "缺必需条目：{}（HAP 须含 module.json / resources.index / pack.info）",
                missing.join("、")
            ),
        });
    }
    let text = zipwrite::entry_text(hap, "module.json")?
        .ok_or_else(|| archive_err(hap, "module.json 条目读取为空"))?;
    let manifest: serde_json::Value = serde_json::from_str(&text)
        .map_err(|err| archive_err(hap, &format!("module.json 不可解析：{err}")))?;
    let text_field = |pointer: &str| -> Result<String, BundleError> {
        manifest
            .pointer(pointer)
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| archive_err(hap, &format!("module.json 缺字段 {pointer}（或非字符串）")))
    };
    let version_code = manifest
        .pointer("/app/versionCode")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| archive_err(hap, "module.json 缺字段 /app/versionCode（或非整数）"))?;
    Ok(HapStructure {
        entries,
        bundle_name: text_field("/app/bundleName")?,
        version_code,
        version_name: text_field("/app/versionName")?,
        module_name: text_field("/module/name")?,
    })
}

/// 结构检查失败的错误（归档域 E_BND_0006）。
fn archive_err(hap: &Path, reason: &str) -> BundleError {
    BundleError::Archive {
        path: hap.to_path_buf(),
        reason: reason.to_string(),
    }
}
