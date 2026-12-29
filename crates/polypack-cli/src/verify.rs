//! `polypack verify`：产物校验。两条通路共用一个命令——
//!
//! - **声明校验器**（缺省）：按 [`TargetSpec::verify`] 注册表逐目标跑已接入的校验器
//!   （`polypack build` 的 `verify` 阶段同源，[`VerifyStage`]）。M2 接入 ios 的
//!   `codesign-verify` + `spctl`（同一份 [`polypack_sign::ios::plan_verify`]：`codesign --verify
//!   --deep --strict` + `spctl --assess`）；T-M3-04 接入 harmonyos 的 `hap-sign-verify`
//!   （[`polypack_sign::harmony::verify`] 的 hap-sign-tool `verify-app`）与 `hap-structure-check`
//!   （[`polypack_bundle::check_hap_structure`]，与打包器同一实现）；未接入的 id 如实点名归属，
//!   绝不静默假绿。
//! - **`--reproducible`**：同输入二跑的可复现比对（T-M2-06 验收口径），一个「校验器」的
//!   实现，不进 DAG（比一次要两跑，太贵，只在显式要求时跑）。
//!
//! 口径（最懒且够用）：只比对**本机宿主可达**的目标（`spec.hosts` 含 `current_host()`）；
//! 同一份输入组装两次、落到两个不同的绝对目录
//! （`<root>/.polypack/repro/<target>/{a,b}`），各自 `package()` 后比产物摘要：
//! 文件产物的 `sha384-<base64>`（SRI），目录产物逐文件比（`sri::manifest_of`）；
//! 打包器把一次构建拆成多件落盘时（Android：未签名 APK + AAB + .apks），同目录的其余
//! 顶层文件也逐件比——T-M2-06 的验收字面要求「AAB 与 APK」都字节一致。
//!
//! 跳过语义与 `package` 阶段一致（宿主缺打包工具 / 输入未就绪 → 告警跳过并说明，不硬失败）；
//! 但**全部目标都跳过**时以 `polypack::E_VERIFY_0002` 报错——「一个都没比却报绿」是假绿。
//! 已签名的 zip 产物在比对前如实说明并跳过该件（签名会改写 zip 字节，比了也不是「输入决定
//! 产物」的复现性）；`SOURCE_DATE_EPOCH` 未设置时先告警：含时间戳的产物二跑可能不一致。
//!
//! 输入组装与 `polypack build` 的 package 阶段共用同一份实现（`crate::package::assemble_inputs`），
//! 「verify 比对的两跑」才和「真实构建的一跑」口径相同；`Ok(None)` = 环境性缺失
//! （该函数已发告警并清掉暂存目录），本命令跳过该目标。

use std::path::{Path, PathBuf};

use polypack_bundle::error::BundleError;
use polypack_bundle::packager::{Artifact, ArtifactKind};
use polypack_core::diagnostics::{Code, Diagnostic};
use polypack_core::events::{BuildEvent, EventSink};
use polypack_core::job::JobSpec;
use polypack_core::plan::{Stage, StageContext, StageError, StageOutcome};
use polypack_core::{Profile, Project, codes};
use polypack_targets::provider::ProviderError;
use polypack_targets::{Host, TargetRequest, TargetSpec, current_host};

use crate::project;

/// 签名块判定：`META-INF/` 下的 `*.SF` / `*.RSA` / `*.DSA` / `*.EC`（zip 签名约定）。
const SIGNATURE_EXTENSIONS: [&str; 4] = [".SF", ".RSA", ".DSA", ".EC"];

/// 小程序族产物目录名（`<packages>/<target>/miniapp/`，与 polypack-bundle 同口径）。
const MINIAPP_DIR: &str = "miniapp";
/// 代码包目录名（`<miniapp>/dist/`，同 polypack-bundle 口径）。
const DIST_DIR: &str = "dist";

mod desktop;
mod entry;
mod mobile;
mod ports;
mod registry;
mod repro;
mod sbom;
mod sideload;
mod stage;
mod staged;
mod tv;
mod wearable;
mod web;

#[cfg(test)]
mod tests;

pub(crate) use desktop::*;
pub(crate) use entry::*;
pub(crate) use mobile::*;
pub(crate) use ports::*;
pub(crate) use registry::*;
pub(crate) use repro::*;
pub(crate) use sbom::*;
pub(crate) use sideload::*;
pub(crate) use stage::*;
pub(crate) use staged::*;
pub(crate) use tv::*;
pub(crate) use wearable::*;
pub(crate) use web::*;

/// 产物形态名（JSON 报告的 `kind` 字段）。
fn kind_name(kind: ArtifactKind) -> &'static str {
    match kind {
        ArtifactKind::File => "file",
        ArtifactKind::Directory => "directory",
    }
}

/// 文件名（报告里比全路径短，且两跑路径必然不同）。
fn file_label(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// `BundleError` → 诊断（错误码原样透传，`polypack::E_BND_*`）。
pub(crate) fn bundle_diagnostic(spec: &TargetSpec, err: &BundleError) -> Diagnostic {
    let mut diagnostic = Diagnostic::error(
        Code::new(err.code()),
        format!("目标 {} 打包失败：{err}", spec.id),
    );
    if let Some(hint) = err.hint() {
        diagnostic = diagnostic.with_hint(hint);
    }
    diagnostic
}

/// 告警（跳过原因如实进事件流）。
pub(crate) fn warning(events: &mut dyn EventSink, message: &str) {
    events.emit(&BuildEvent::Warning {
        stage: "verify".to_string(),
        message: message.to_string(),
    });
}
