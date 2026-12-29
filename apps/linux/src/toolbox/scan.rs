//! 密钥扫描：参数构建、`scan` / `scan-hook` 事件解析与 pre-commit 钩子状态。

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::sidecar::{Sidecar, SidecarOutput};

/// 扫描输入。CLI 只有 `--dir` / `--history` / `--install-hook`（没有 workspace 开关）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScanQuery {
    pub dir: String,
    pub history: bool,
}

pub fn build_scan_args(query: &ScanQuery) -> Result<Vec<String>, String> {
    let dir = query.dir.trim();
    if dir.is_empty() {
        return Err("请填写扫描目录".to_string());
    }
    let mut args = vec!["scan".to_string(), "--dir".to_string(), dir.to_string()];
    if query.history {
        args.push("--history".to_string());
    }
    Ok(args)
}

pub fn build_install_hook_args(dir: &str) -> Result<Vec<String>, String> {
    let dir = dir.trim();
    if dir.is_empty() {
        return Err("请填写扫描目录".to_string());
    }
    Ok(vec![
        "scan".to_string(),
        "--dir".to_string(),
        dir.to_string(),
        "--install-hook".to_string(),
    ])
}

/// 扫描结果里的钩子状态（来自 `scan` 事件的 `hook` 字段）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct HookStatus {
    #[serde(default)]
    pub installed: bool,
    #[serde(default)]
    pub managed: bool,
    #[serde(default)]
    pub path: String,
}

/// 一条命中（excerpt 已由 CLI 脱敏，不含命中内容）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ScanHit {
    #[serde(default)]
    pub rule: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub line: usize,
    #[serde(default)]
    pub excerpt: String,
    #[serde(default)]
    pub hint: String,
}

/// `scan --json` 的 `event:"scan"` 事件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ScanReport {
    #[serde(default)]
    pub dir: String,
    #[serde(default)]
    pub history: bool,
    #[serde(default)]
    pub scanned: u64,
    #[serde(default)]
    pub hits: Vec<ScanHit>,
    #[serde(default)]
    pub skipped: Vec<String>,
    #[serde(default)]
    pub hook: HookStatus,
}

/// 取出最后一条 `event:"scan"` 报告（命中时进程退出码 1 但仍会输出该事件）。
pub fn parse_scan_report(events: &[Value]) -> Option<ScanReport> {
    events
        .iter()
        .rev()
        .find(|event| event.get("event").and_then(Value::as_str) == Some("scan"))
        .and_then(|event| serde_json::from_value::<ScanReport>(event.clone()).ok())
}

/// 取出 `scan --install-hook` 输出里的已安装路径。
pub fn parse_hook_installed(events: &[Value]) -> Option<String> {
    events
        .iter()
        .rev()
        .find(|event| event.get("event").and_then(Value::as_str) == Some("scan-hook"))
        .and_then(|event| event.get("installed").and_then(Value::as_str))
        .map(str::to_string)
}

/// 钩子状态判定：与 CLI 一致，`.git/hooks` 不存在即视为非 git 仓库。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookState {
    NoRepo,
    NotInstalled,
    Managed,
    External,
}

pub fn hook_state(root: &Path, hook: &HookStatus) -> HookState {
    if !root.join(".git").join("hooks").is_dir() {
        return HookState::NoRepo;
    }
    if !hook.installed {
        HookState::NotInstalled
    } else if hook.managed {
        HookState::Managed
    } else {
        HookState::External
    }
}

/// 复制到剪贴板的扫描报告文本（脱敏绝对宿主路径）。
pub fn format_report(report: &ScanReport) -> String {
    let mut lines = Vec::new();
    let dir = crate::applog::scrub_text(&report.dir, None);
    lines.push(format!(
        "polypack scan — {dir}（扫描 {}{}）",
        report.scanned,
        if report.history { " + 历史" } else { "" }
    ));
    for hit in &report.hits {
        lines.push(format!(
            "{}:{} [{}] {}",
            hit.path, hit.line, hit.rule, hit.excerpt
        ));
        if !hit.hint.trim().is_empty() {
            lines.push(format!("  修复提示：{}", hit.hint));
        }
    }
    for skipped in &report.skipped {
        lines.push(format!("跳过：{skipped}"));
    }
    if report.hits.is_empty() {
        lines.push("未检出密钥材料。".to_string());
    }
    lines.push(format!(
        "提交钩子：{}（{}）",
        match hook_state_from_report(&report.hook) {
            "managed" => "已安装（polypack 管理）",
            "external" => "已安装（外部钩子）",
            _ => "未安装",
        },
        hook_relative_path(&report.hook.path)
    ));
    lines.join("\n")
}

fn hook_state_from_report(hook: &HookStatus) -> &'static str {
    if !hook.installed {
        "none"
    } else if hook.managed {
        "managed"
    } else {
        "external"
    }
}

pub fn hook_relative_path(path: &str) -> String {
    match path.find(".git/") {
        Some(index) => path[index..].to_string(),
        None if path.is_empty() => ".git/hooks/pre-commit".to_string(),
        None => ".git/hooks/pre-commit".to_string(),
    }
}

/// 一次扫描的原始结果：报告（若有）与 sidecar 输出（用于失败诊断）。
#[derive(Debug, Clone)]
pub struct ScanRun {
    pub report: Option<ScanReport>,
    pub output: SidecarOutput,
}

pub fn run_scan(
    sidecar: &Sidecar,
    query: &ScanQuery,
    env: &BTreeMap<String, String>,
    extra_path: &[String],
) -> Result<ScanRun, String> {
    let args = build_scan_args(query)?;
    let output = sidecar.run_json(&args, None, env, extra_path)?;
    let report = parse_scan_report(&output.events);
    Ok(ScanRun { report, output })
}

/// 一次钩子安装结果。
#[derive(Debug, Clone)]
pub struct HookInstall {
    pub installed: Option<String>,
    pub output: SidecarOutput,
}

pub fn run_install_hook(
    sidecar: &Sidecar,
    dir: &str,
    env: &BTreeMap<String, String>,
    extra_path: &[String],
) -> Result<HookInstall, String> {
    let args = build_install_hook_args(dir)?;
    let output = sidecar.run_json(&args, None, env, extra_path)?;
    let installed = parse_hook_installed(&output.events);
    Ok(HookInstall { installed, output })
}
