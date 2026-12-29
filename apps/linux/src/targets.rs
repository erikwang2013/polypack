//! `polypack targets --json` 解析：目标目录与筛选。

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::doctor::DoctorReport;
use crate::sidecar::Sidecar;

/// 单个目标的元信息。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetInfo {
    pub id: String,
    #[serde(default)]
    pub tier: u32,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub runtime: String,
    #[serde(default)]
    pub hosts: Vec<String>,
    #[serde(default)]
    pub verify: Vec<String>,
    #[serde(default)]
    pub publish: Vec<String>,
    #[serde(default)]
    pub required_probes: Vec<String>,
    #[serde(default)]
    pub bridge: Option<String>,
    #[serde(default)]
    pub builder: Option<String>,
    #[serde(default)]
    pub experimental: bool,
    #[serde(default)]
    pub ui: Vec<String>,
}

/// 目标目录（头部汇总 + 目标行）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TargetsCatalog {
    pub count: usize,
    pub headless: bool,
    pub tier: Option<u32>,
    pub targets: Vec<TargetInfo>,
}

impl TargetsCatalog {
    /// 解析事件流：`event:"targets"` 头行 + `event:"target"` 目标行。
    pub fn from_events(events: &[Value]) -> Option<Self> {
        let mut catalog = Self::default();
        let mut saw_header = false;
        for event in events {
            match event.get("event").and_then(Value::as_str) {
                Some("targets") => {
                    catalog.count =
                        event.get("count").and_then(Value::as_u64).unwrap_or(0) as usize;
                    catalog.headless = event
                        .get("headless")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    catalog.tier = event
                        .get("tier")
                        .and_then(Value::as_u64)
                        .map(|value| value as u32);
                    saw_header = true;
                }
                Some("target") => {
                    if let Ok(info) = serde_json::from_value::<TargetInfo>(event.clone()) {
                        catalog.targets.push(info);
                    }
                }
                _ => {}
            }
        }
        if saw_header || !catalog.targets.is_empty() {
            if !saw_header {
                catalog.count = catalog.targets.len();
            }
            Some(catalog)
        } else {
            None
        }
    }

    /// 从 stdout 原文解析（忽略非 JSON 行）。
    pub fn parse_stdout(stdout: &str) -> Option<Self> {
        let events: Vec<Value> = stdout
            .lines()
            .filter_map(|line| serde_json::from_str(line.trim()).ok())
            .collect();
        Self::from_events(&events)
    }

    /// 运行 `polypack targets --json [--tier N] [--headless]`。
    pub fn run(
        sidecar: &Sidecar,
        tier: Option<u32>,
        headless: bool,
        extra_env: &BTreeMap<String, String>,
        extra_path: &[String],
    ) -> Result<Self, String> {
        let mut args = vec!["targets".to_string()];
        if let Some(tier) = tier {
            args.push("--tier".to_string());
            args.push(tier.to_string());
        }
        if headless {
            args.push("--headless".to_string());
        }
        let output = sidecar.run_json(&args, None, extra_env, extra_path)?;
        if let Some(catalog) = Self::from_events(&output.events) {
            return Ok(catalog);
        }
        let tail = output.stderr.trim();
        Err(if tail.is_empty() {
            format!("targets 未返回可解析结果（退出码 {:?}）", output.code)
        } else {
            format!("targets 失败：{tail}")
        })
    }
}

/// 目标不可用原因（纯数据，UI 负责本地化文案）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnavailableReason {
    /// 仅列出的宿主可构建（catalog hosts 记法：`win` / `linux` / `macos` / `bsd`）。
    Host(Vec<String>),
    /// 本机缺少的探测（doctor 缺口）。
    MissingProbes(Vec<String>),
}

/// 构建页目标选择项：推荐/更多分组与禁用原因。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetChoice {
    pub id: String,
    pub format: String,
    pub supported_formats: Vec<String>,
    pub hosts: Vec<String>,
    pub available: bool,
    pub reason: Option<UnavailableReason>,
    pub recommended: bool,
    pub plugin: bool,
}

/// 目标就绪度（由 doctor 缺口与探测行 `required_for` 反查）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetReadiness {
    Ready,
    NotReady(Vec<String>),
    Unknown,
}

impl TargetReadiness {
    pub fn missing(&self) -> &[String] {
        match self {
            TargetReadiness::NotReady(missing) => missing,
            _ => &[],
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReadinessFilter {
    #[default]
    Any,
    Ready,
    NotReady,
}

/// 目标浏览器筛选条件（纯数据）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TargetFilters {
    pub search: String,
    pub tier: Option<u32>,
    pub host_compatible_only: bool,
    pub readiness: ReadinessFilter,
    pub has_verify: bool,
    pub has_publish: bool,
    pub experimental_only: bool,
    pub plugin_only: bool,
}

/// 当前宿主能否构建该目标。
pub fn host_compatible(target: &TargetInfo, host_token: &str) -> bool {
    target.hosts.iter().any(|host| host == host_token)
}

/// 目标的缺失探测：优先 doctor 缺口行，其次探测 `required_for` 反查；无数据返回 `None`。
pub fn target_missing_probes(id: &str, doctor: &DoctorReport) -> Option<Vec<String>> {
    if let Some(gap) = doctor.targets.iter().find(|gap| gap.id == id) {
        return Some(gap.missing.clone());
    }
    let mut matched = false;
    let mut missing = Vec::new();
    for probe in &doctor.probes {
        if probe.required_for.iter().any(|target| target == id) {
            matched = true;
            if probe.found.is_none() {
                missing.push(probe.id.clone());
            }
        }
    }
    matched.then_some(missing)
}

/// 目标就绪度：无 doctor 数据或无法关联时返回 `Unknown`。
pub fn target_readiness(target: &TargetInfo, doctor: Option<&DoctorReport>) -> TargetReadiness {
    let Some(doctor) = doctor else {
        return TargetReadiness::Unknown;
    };
    if let Some(gap) = doctor.targets.iter().find(|gap| gap.id == target.id) {
        if !gap.missing.is_empty() {
            return TargetReadiness::NotReady(gap.missing.clone());
        }
        if gap.ready {
            return TargetReadiness::Ready;
        }
        return if target.required_probes.is_empty() {
            TargetReadiness::NotReady(Vec::new())
        } else {
            TargetReadiness::Unknown
        };
    }
    let mut matched = false;
    let mut missing = Vec::new();
    for probe in &doctor.probes {
        if probe.required_for.iter().any(|id| id == &target.id)
            || target.required_probes.iter().any(|id| id == &probe.id)
        {
            matched = true;
            if probe.found.is_none() {
                missing.push(probe.id.clone());
            }
        }
    }
    if matched {
        if missing.is_empty() {
            TargetReadiness::Ready
        } else {
            TargetReadiness::NotReady(missing)
        }
    } else {
        TargetReadiness::Unknown
    }
}

/// 是否满足目标浏览器筛选条件。
pub fn matches_filters(
    target: &TargetInfo,
    filters: &TargetFilters,
    readiness: &TargetReadiness,
    is_plugin: bool,
    host_token: &str,
) -> bool {
    if let Some(tier) = filters.tier
        && target.tier != tier
    {
        return false;
    }
    if filters.host_compatible_only && !host_compatible(target, host_token) {
        return false;
    }
    if filters.has_verify && target.verify.is_empty() {
        return false;
    }
    if filters.has_publish && target.publish.is_empty() {
        return false;
    }
    if filters.experimental_only && !target.experimental {
        return false;
    }
    if filters.plugin_only && !is_plugin {
        return false;
    }
    match filters.readiness {
        ReadinessFilter::Any => {}
        ReadinessFilter::Ready if !matches!(readiness, TargetReadiness::Ready) => return false,
        ReadinessFilter::NotReady if !matches!(readiness, TargetReadiness::NotReady(_)) => {
            return false;
        }
        _ => {}
    }
    let query = filters.search.trim().to_lowercase();
    if !query.is_empty() {
        let haystack = [
            target.id.as_str(),
            target.format.as_str(),
            target.runtime.as_str(),
            target.builder.as_deref().unwrap_or(""),
            target.bridge.as_deref().unwrap_or(""),
        ]
        .into_iter()
        .chain(target.hosts.iter().map(String::as_str))
        .chain(target.verify.iter().map(String::as_str))
        .chain(target.publish.iter().map(String::as_str))
        .chain(target.required_probes.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
        if !query.split_whitespace().all(|term| haystack.contains(term)) {
            return false;
        }
    }
    true
}

/// 「复制 JSON」文本：内建目标按目录字段 pretty JSON；插件目标只给已知字段。
pub fn copied_target_json(target: &TargetInfo, is_plugin: bool) -> String {
    if is_plugin {
        return serde_json::to_string_pretty(&serde_json::json!({
            "id": target.id,
            "source": "plugin",
        }))
        .unwrap_or_else(|_| "{}".to_string());
    }
    serde_json::to_string_pretty(target).unwrap_or_else(|_| "{}".to_string())
}

/// 从工程配置读取声明的 `[[plugins]].id`（缺失/损坏返回空）。
pub fn plugin_ids_from_config(config_path: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(config_path) else {
        return Vec::new();
    };
    let Ok(value) = toml::from_str::<toml::Value>(&text) else {
        return Vec::new();
    };
    value
        .get("plugins")
        .and_then(toml::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("id").and_then(toml::Value::as_str))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// 插件目标（目录无元数据，不臆造字段）。
pub fn plugin_target_info(id: &str) -> TargetInfo {
    TargetInfo {
        id: id.to_string(),
        ..Default::default()
    }
}

/// 构建页候选目标：已声明目标（或目录里本机可构建的 tier 1）+ 配置声明的插件目标，
/// 附可用性 / 禁用原因与推荐分组。
pub fn target_choices(
    declared: &[String],
    catalog: Option<&TargetsCatalog>,
    doctor: Option<&DoctorReport>,
    plugin_ids: &[String],
    host_os: &str,
) -> Vec<TargetChoice> {
    let token = crate::onboarding::catalog_host_token(host_os);
    let mut ids: Vec<String> = Vec::new();
    if !declared.is_empty() {
        ids.extend(declared.iter().cloned());
    } else if let Some(catalog) = catalog {
        for target in &catalog.targets {
            if target.tier <= 1 && host_compatible(target, token) {
                ids.push(target.id.clone());
            }
        }
    }
    for id in plugin_ids {
        if !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    ids.into_iter()
        .map(|id| {
            let builtin = catalog.and_then(|catalog| catalog.targets.iter().find(|t| t.id == id));
            let gap_source = doctor
                .and_then(|doctor| doctor.targets.iter().find(|gap| gap.id == id))
                .and_then(|gap| gap.source.as_deref());
            let plugin = plugin_ids.contains(&id) || gap_source == Some("plugin");
            let (format, supported_formats, hosts) = match builtin {
                Some(target) => (
                    target.format.clone(),
                    crate::project_edit::supported_formats(target),
                    target.hosts.clone(),
                ),
                None => (String::new(), Vec::new(), Vec::new()),
            };
            let missing = doctor
                .and_then(|doctor| target_missing_probes(&id, doctor))
                .unwrap_or_default();
            let reason = if !hosts.is_empty() && !hosts.iter().any(|host| host == token) {
                Some(UnavailableReason::Host(hosts.clone()))
            } else if !missing.is_empty() {
                Some(UnavailableReason::MissingProbes(missing))
            } else {
                None
            };
            let available = reason.is_none();
            TargetChoice {
                id,
                format,
                supported_formats,
                hosts,
                available,
                reason,
                recommended: available,
                plugin,
            }
        })
        .collect()
}

/// 候选目标的默认勾选：已声明目标选中全部可用项；目录模式下只选第一个可用项。
pub fn default_selected(choices: &[TargetChoice], from_declared: bool) -> Vec<String> {
    let mut available: Vec<&TargetChoice> = choices.iter().filter(|c| c.available).collect();
    if from_declared {
        return available.into_iter().map(|c| c.id.clone()).collect();
    }
    if available.is_empty() {
        available = choices.iter().collect();
    }
    available
        .first()
        .map(|choice| vec![choice.id.clone()])
        .unwrap_or_default()
}

/// 引导 / 目标浏览器交接的选择：只保留候选里存在的目标（保持候选顺序）。
pub fn apply_pending_selection(ids: &[String], pending: &[String]) -> Vec<String> {
    ids.iter()
        .filter(|id| pending.iter().any(|wanted| wanted == *id))
        .cloned()
        .collect()
}

/// 目标格式的默认值（目录优先，其次插件/未知为空）。
pub fn target_default_format(id: &str, catalog: Option<&TargetsCatalog>) -> String {
    catalog
        .and_then(|catalog| catalog.targets.iter().find(|target| target.id == id))
        .map(|target| target.format.clone())
        .unwrap_or_default()
}

/// 目标浏览器行：目录内建目标 + 配置声明的插件目标，附就绪度与第三方标记。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserTarget {
    pub target: TargetInfo,
    pub plugin: bool,
    pub readiness: TargetReadiness,
}

/// 汇总目标浏览器行：目录目标 + 配置插件 id（以及 doctor 标注为 plugin 的缺口）。
pub fn browser_targets(
    catalog: Option<&TargetsCatalog>,
    doctor: Option<&DoctorReport>,
    config_plugin_ids: &[String],
) -> Vec<BrowserTarget> {
    let mut plugin_ids: Vec<String> = config_plugin_ids.to_vec();
    if let Some(doctor) = doctor {
        for gap in &doctor.targets {
            if gap.source.as_deref() == Some("plugin") && !plugin_ids.contains(&gap.id) {
                plugin_ids.push(gap.id.clone());
            }
        }
    }
    let mut out: Vec<BrowserTarget> = Vec::new();
    if let Some(catalog) = catalog {
        for target in &catalog.targets {
            let plugin = plugin_ids.contains(&target.id);
            out.push(BrowserTarget {
                plugin,
                readiness: target_readiness(target, doctor),
                target: target.clone(),
            });
        }
    }
    for id in &plugin_ids {
        if !out.iter().any(|item| &item.target.id == id) {
            let target = plugin_target_info(id);
            out.push(BrowserTarget {
                plugin: true,
                readiness: target_readiness(&target, doctor),
                target,
            });
        }
    }
    out
}

#[cfg(test)]
#[path = "targets_tests.rs"]
mod tests;
