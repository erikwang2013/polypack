//! 桥接页服务层：`bridge generate / aar / ohos / wasm` 参数构造、事件解析与工具探测状态。
//!
//! 与 CLI 标志逐字对齐；工具探测只报告 doctor 真实预检项，未预检的工具如实标注。

pub mod args;
pub mod events;

pub use args::*;
pub use events::*;

use crate::doctor::DoctorReport;

/// doctor 对某个工具的预检状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolProbe {
    /// doctor 已找到：路径与版本。
    Ready { path: String, version: String },
    /// doctor 明确报告缺失（运行时会如实告警或报错，不产假产物）。
    Missing { note: Option<String> },
    /// doctor 尚未完成或没有该探测项（不能声称已预检）。
    Unprobed,
}

/// 从 doctor 报告读取指定探测项；只做纯查询，不触发新的探测。
pub fn doctor_probe(doctor: Option<&DoctorReport>, id: &str) -> ToolProbe {
    let Some(doctor) = doctor else {
        return ToolProbe::Unprobed;
    };
    let Some(item) = doctor.probes.iter().find(|probe| probe.id == id) else {
        return ToolProbe::Unprobed;
    };
    match &item.found {
        Some(found) => ToolProbe::Ready {
            path: found.path.clone(),
            version: found.version.clone(),
        },
        None => ToolProbe::Missing {
            note: item.note.clone(),
        },
    }
}
