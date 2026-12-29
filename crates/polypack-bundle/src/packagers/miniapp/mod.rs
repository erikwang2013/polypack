//! 小程序族打包器（T-M3-06）＋快应用 `.rpk` 收口（T-M3-12）：微信 / 支付宝 / 抖音走 Taro
//! 编译（`taro build --type`），快应用组装 hap-toolkit 就绪的编译工程并真跑 `hap build`
//! 出 `.rpk`（Taro 4 无 quickapp 平台插件；hap-toolkit 缺席时编译工程照常交付，`.rpk` 腿
//! 如实跳过并注记）。
//!
//! 产物为目录 `<out_dir>/miniapp/`：`dist/`（Taro 编译出的代码包本体）+ devtools 描述符
//! （`miniprogramRoot` 归一到 `./dist/`）——即「开发者工具打开该目录即可预览」的形态。
//! 编译前先跑宿主 API 白名单预检（T-M3-05 的 `bin/check-api.mjs`，越界调用构建期拒绝）；
//! 体积 / 预算门禁（T-M3-08）挂在同一条命令链上。
//!
//! wasm 沙箱出口（T-M3-07 的 `<工程根>/bridge/wasm-bindgen/` 四文件）在场即整目录拷进
//! 随包根（Taro 目标 `dist/`、快应用 `src/`），加载契约见出口内的 `polypack-loader.js`；
//! 缺席不报错（无 wasm 出口的工程照常打包）。实现落在 [`crate::webapp::stage_bridge`]
//! （T-M4 起 web 系 TV 目标复用同一份，口径唯一）。
//!
//! 宿主（Taro 工程）解析：`<host_project>/ui`（polypack 工程的 ui/ 即 Taro 工程）→ `<host_project>`
//! 自身 → `<host_project>/ui/adapters/taro/host`（本仓适配器布局：宿主骨架落包内 `host/`）。
//! Taro 工程判据 = `config/index.js` + `src/app.config.js` 齐备；缺宿主 / 缺工具链一律
//! [`BundleError::MissingInput`] / [`BundleError::ToolMissing`]（CLI 侧按环境性缺失跳过，
//! 不产出半成品包——devtools 本机大概率缺席，编译产物齐备 + 结构断言是本地真跑的重点）。

use std::path::{Path, PathBuf};

use polypack_targets::TargetSpec;

use crate::error::{BundleError, io_err};
use crate::exec;
use crate::fsutil;
use crate::inputs::{BundleInputs, version_parts};
use crate::packager::{Artifact, BundlePlan, Command, Packager};
use crate::webapp::stage_bridge;

mod quickapp;
mod taro;

#[cfg(test)]
mod tests;

pub use quickapp::quickapp_hap_root;
pub(crate) use quickapp::*;
pub(crate) use taro::*;

/// 产物目录名（`<out_dir>/miniapp/`）。
const MINIAPP_DIR: &str = "miniapp";

/// 代码包目录名（Taro `outputRoot` 落点）。
const DIST_DIR: &str = "dist";

/// 页面路径（app.config 的 pages 清单与结构断言的锚点）。
const PAGE: &str = "pages/index/index";

/// 快应用图标占位（32×32 纯色 PNG，`#f8fafc` 与 tokens 背景同色）。
///
/// 内联字节（非外部资源）：manifest 的 `icon` 须有实体文件，工程在任意宿主生成都自包含。
/// 品牌图标（真实素材与商店提审规格）归 T-M3-12（可复用 T-M1-14 的图标派生管线出图）。
const QUICKAPP_LOGO_PNG: [u8; 98] = [
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 32, 0, 0, 0, 32, 8, 2,
    0, 0, 0, 252, 24, 237, 163, 0, 0, 0, 41, 73, 68, 65, 84, 120, 218, 237, 205, 177, 9, 0, 0, 8,
    3, 176, 254, 127, 177, 136, 131, 87, 56, 8, 129, 236, 73, 245, 156, 138, 64, 32, 16, 8, 4, 2,
    129, 64, 32, 248, 18, 44, 166, 1, 184, 166, 242, 169, 218, 246, 0, 0, 0, 0, 73, 69, 78, 68,
    174, 66, 96, 130,
];

/// 宿主工程候选（相对 `miniapp_host`；空串 = 宿主根自身）。
const HOST_CANDIDATES: [&str; 3] = ["ui", "", "ui/adapters/taro/host"];

/// 页面 bundle 里必须出现的装配标记（T-M3-05 示例页的语义锚点）。
///
/// 只取 ASCII 标记：Taro / terser 把非 ASCII 字面量转义成 `\uXXXX` 序列
/// （真跑实证：示例页的中文按钮文案在产物里只剩转义序列，原文匹配为零），中文标记不可断言。
/// `polypack build --target` 是示例页版本行的前缀（目标名在运行时拼接）。
const PAGE_MARKERS: [&str; 4] = [
    "PolyPack App",
    "counter",
    "reset",
    "polypack build --target",
];

/// 应用 bundle 里必须出现的装配自检标记（host/src/app.js）。
const APP_MARKER: &str = "POLYPACK_TARO";

/// 单目标差异表——与 `crates/polypack-targets/src/builtin.rs` 的 L2 小程序族声明逐一对照。
pub(crate) struct MiniSpec {
    /// 目标 id（`TargetSpec.id`）。
    id: &'static str,
    /// 产物格式（`TargetSpec.package.format`）。
    format: &'static str,
    /// `taro build --type` 值（快应用无 Taro 平台插件 → `None`）。
    taro_type: Option<&'static str>,
    /// 宿主侧 devtools 描述符源文件名（读出来做 `miniprogramRoot` 归一；快应用 `None`）。
    descriptor_source: Option<&'static str>,
    /// 产物根落地的 devtools 描述符文件名（工具实际读的名字；快应用 `None`）。
    descriptor_target: Option<&'static str>,
    /// 开发者工具名（notes 里的预览指引）。
    devtools: &'static str,
    /// 页面标记语言扩展名（Taro 编译产物结构断言的必需文件面）。
    markup: &'static str,
    /// 页面样式扩展名（应用级样式文件 `app.<style>`，Taro 把页面样式上提到这一层）。
    style: &'static str,
}

impl MiniSpec {
    /// `taro build --type` 值（仅 Taro 承载三目标调用）。
    fn taro_type(&self) -> &'static str {
        self.taro_type
            .unwrap_or_else(|| panic!("目标 {} 无 Taro 编译腿", self.id))
    }
}

const WECHAT: MiniSpec = MiniSpec {
    id: "wechat",
    format: "weapp",
    taro_type: Some("weapp"),
    descriptor_source: Some("project.config.json"),
    descriptor_target: Some("project.config.json"),
    devtools: "微信开发者工具",
    markup: "wxml",
    style: "wxss",
};

const ALIPAY: MiniSpec = MiniSpec {
    id: "alipay",
    format: "alipay",
    taro_type: Some("alipay"),
    descriptor_source: Some("mini.project.json"),
    descriptor_target: Some("mini.project.json"),
    devtools: "支付宝小程序开发者工具",
    markup: "axml",
    style: "acss",
};

// 抖音：Taro 的 tt 平台约定源名是 `project.tt.json`（宿主侧），但会把它重写为
// `dist/project.config.json` 落进产物——devtools 实际读的名字因此是后者（真跑实证）。
const DOUYIN: MiniSpec = MiniSpec {
    id: "douyin",
    format: "tt",
    taro_type: Some("tt"),
    descriptor_source: Some("project.tt.json"),
    descriptor_target: Some("project.config.json"),
    devtools: "抖音开发者工具",
    markup: "ttml",
    style: "ttss",
};

const QUICKAPP: MiniSpec = MiniSpec {
    id: "quickapp",
    // T-M3-12 收口：产物格式翻到 `rpk`（hap-toolkit 构建出 `.rpk`；产物顶形态仍是
    // `miniapp/` 目录，`.rpk` 落在 `dist/` 内——与 polypack-targets 的 L2 声明逐字对齐）。
    format: "rpk",
    taro_type: None,
    descriptor_source: None,
    descriptor_target: None,
    devtools: "快应用调试器（hap-toolkit）",
    markup: "ux",
    style: "",
};

/// 微信小程序代码包（`weapp`）。
pub struct WechatMini;
/// 支付宝小程序代码包（`alipay`）。
pub struct AlipayMini;
/// 抖音小程序代码包（`tt`）。
pub struct DouyinMini;
/// 快应用（`rpk`；组装编译工程 + `hap build` 出 `.rpk`，T-M3-12）。
pub struct QuickApp;

impl Packager for WechatMini {
    fn id(&self) -> &'static str {
        WECHAT.id
    }

    fn format(&self) -> &'static str {
        WECHAT.format
    }

    fn plan(&self, inputs: &BundleInputs, spec: &TargetSpec) -> Result<BundlePlan, BundleError> {
        plan_taro(inputs, spec, &WECHAT)
    }

    fn package(&self, inputs: &BundleInputs, spec: &TargetSpec) -> Result<Artifact, BundleError> {
        package_taro(inputs, spec, &WECHAT)
    }
}

impl Packager for AlipayMini {
    fn id(&self) -> &'static str {
        ALIPAY.id
    }

    fn format(&self) -> &'static str {
        ALIPAY.format
    }

    fn plan(&self, inputs: &BundleInputs, spec: &TargetSpec) -> Result<BundlePlan, BundleError> {
        plan_taro(inputs, spec, &ALIPAY)
    }

    fn package(&self, inputs: &BundleInputs, spec: &TargetSpec) -> Result<Artifact, BundleError> {
        package_taro(inputs, spec, &ALIPAY)
    }
}

impl Packager for DouyinMini {
    fn id(&self) -> &'static str {
        DOUYIN.id
    }

    fn format(&self) -> &'static str {
        DOUYIN.format
    }

    fn plan(&self, inputs: &BundleInputs, spec: &TargetSpec) -> Result<BundlePlan, BundleError> {
        plan_taro(inputs, spec, &DOUYIN)
    }

    fn package(&self, inputs: &BundleInputs, spec: &TargetSpec) -> Result<Artifact, BundleError> {
        package_taro(inputs, spec, &DOUYIN)
    }
}

impl Packager for QuickApp {
    fn id(&self) -> &'static str {
        QUICKAPP.id
    }

    fn format(&self) -> &'static str {
        QUICKAPP.format
    }

    fn plan(&self, inputs: &BundleInputs, spec: &TargetSpec) -> Result<BundlePlan, BundleError> {
        check_format(spec, &QUICKAPP)?;
        inputs.product.validate(QUICKAPP.id)?;
        // SKIP-with-print：计划里如实记，不伪装成编译过
        Ok(BundlePlan::new().skipping(
            "taro",
            "Taro 4 无 quickapp 平台插件（npm 未发布 @tarojs/plugin-platform-quickapp）：\
             快应用编译腿跳过，本目标直接组装 hap-toolkit 就绪的编译工程（`.rpk`：package 腿跑 \
             `hap build`，T-M3-12；工具缺席时跳过并注记）",
        ))
    }

    fn package(&self, inputs: &BundleInputs, spec: &TargetSpec) -> Result<Artifact, BundleError> {
        package_quickapp(inputs, spec)
    }
}

// ---------------------------------------------------------------- 共用

/// 打包格式与打包器声明必须一致（防「按 weapp 目标产出 alipay 包」）。
fn check_format(spec: &TargetSpec, mini: &MiniSpec) -> Result<(), BundleError> {
    if spec.package.format == mini.format {
        return Ok(());
    }
    Err(BundleError::InvalidInput {
        packager: mini.id,
        field: "spec.package.format",
        value: spec.package.format.clone(),
        reason: format!(
            "打包器要求格式 `{}`（polypack.toml 的 [targets.*].package.format）",
            mini.format
        ),
    })
}

/// 宿主工程解析：候选序见 [`HOST_CANDIDATES`]。
fn resolve_host(inputs: &BundleInputs, mini: &MiniSpec) -> Result<PathBuf, BundleError> {
    let root = inputs
        .miniapp_host
        .as_deref()
        .ok_or(BundleError::MissingInput {
            packager: mini.id,
            field: "miniapp_host",
        })?;
    for rel in HOST_CANDIDATES {
        let dir = if rel.is_empty() {
            root.to_path_buf()
        } else {
            root.join(rel)
        };
        if is_taro_project(&dir) {
            return Ok(dir);
        }
    }
    Err(BundleError::MissingInput {
        packager: mini.id,
        field: "miniapp_host",
    })
}

/// Taro 工程判据（Taro 4）：编译配置 + 应用配置齐备。
///
/// shortcut: v0 只认 JS 形态的 `config/index.js` / `src/app.config.js`；TS 工程后续放宽。
fn is_taro_project(dir: &Path) -> bool {
    dir.join("config/index.js").is_file() && dir.join("src/app.config.js").is_file()
}

/// Taro CLI（宿主依赖树内 `node_modules/.bin/taro`；缺席即缺工具链，不静默降级）。
fn taro_cli(host: &Path, mini: &MiniSpec) -> Result<PathBuf, BundleError> {
    let cli = host.join("node_modules").join(".bin").join("taro");
    if cli.is_file() {
        return Ok(cli);
    }
    Err(BundleError::ToolMissing {
        packager: mini.id,
        tool: "taro".to_string(),
        hint: format!(
            "在 {} 执行 npm install（Taro 4.3 工具链含 @tarojs/cli 与三平台插件）",
            host.display()
        ),
    })
}

/// 白名单预检 CLI：宿主依赖树里的 @polypack/adapter-taro，或宿主在适配器包内时的同级 `bin/`。
fn apiguard_cli(host: &Path, mini: &MiniSpec) -> Result<PathBuf, BundleError> {
    let candidates = [
        host.join("node_modules")
            .join("@polypack")
            .join("adapter-taro")
            .join("bin")
            .join("check-api.mjs"),
        host.join("..").join("bin").join("check-api.mjs"),
    ];
    candidates
        .iter()
        .find(|path| path.is_file())
        .cloned()
        .ok_or_else(|| BundleError::ToolMissing {
            packager: mini.id,
            tool: "check-api.mjs".to_string(),
            hint: "宿主依赖须含 @polypack/adapter-taro（npm install）——白名单预检缺席即不打包"
                .to_string(),
        })
}

/// 产物目录（`<out_dir>/miniapp/`）。
fn miniapp_dir(inputs: &BundleInputs) -> PathBuf {
    inputs.out_dir.join(MINIAPP_DIR)
}

/// 代码包目录（Taro `outputRoot` 的注入值）。
fn dist_dir(inputs: &BundleInputs) -> PathBuf {
    miniapp_dir(inputs).join(DIST_DIR)
}

/// 读文本（错误带路径）。
fn read_text(path: &Path) -> Result<String, BundleError> {
    std::fs::read_to_string(path).map_err(io_err(path))
}
