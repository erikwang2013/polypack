//! 设备预览（仅计划）：设备表达式校验、`preview --dry-run` 参数与计划解析。

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::sidecar::{Sidecar, SidecarOutput};

pub const DEFAULT_TIMEOUT: u64 = 900;
pub const DEFAULT_AT: u64 = 0;

/// provider 别名 → 规范名（与 CLI `Provider::parse` 一致）。
const PROVIDERS: &[(&str, &str)] = &[
    ("firebase-test-lab", "firebase-test-lab"),
    ("firebase", "firebase-test-lab"),
    ("browserstack-app-automate", "browserstack-app-automate"),
    ("browserstack", "browserstack-app-automate"),
    ("aws-device-farm", "aws-device-farm"),
    ("aws", "aws-device-farm"),
    ("self-hosted", "self-hosted"),
    ("self", "self-hosted"),
];

fn canonical_provider(raw: &str) -> Option<&'static str> {
    PROVIDERS
        .iter()
        .find(|(alias, _)| *alias == raw)
        .map(|(_, canonical)| *canonical)
}

fn valid_component(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && !value.contains('/')
        && !value.contains('\\')
        && !value.chars().any(char::is_control)
}

/// 校验单条设备表达式 `<provider>/<device-id>/<os>[/<target>]`，返回去空白后的原文。
pub fn validate_device_expr(raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("请填写设备表达式 <provider>/<device-id>/<os>[/<target>]".to_string());
    }
    let parts: Vec<&str> = raw.split('/').collect();
    let (provider, device_id, os, target) = match parts.as_slice() {
        [provider, device_id, os] => (*provider, *device_id, *os, *os),
        [provider, device_id, os, target] => (*provider, *device_id, *os, *target),
        _ => {
            return Err(format!(
                "设备表达式非法：{raw}（需要 <provider>/<device-id>/<os>[/<target>]）"
            ));
        }
    };
    let Some(provider) = canonical_provider(provider) else {
        return Err(format!(
            "未知设备 provider：{provider}（可用：firebase-test-lab、browserstack-app-automate、aws-device-farm、self-hosted）"
        ));
    };
    for (kind, value) in [("device-id", device_id), ("os", os), ("target", target)] {
        if !valid_component(value) {
            return Err(format!("{kind} 非法：{value:?}"));
        }
    }
    let _ = provider;
    Ok(raw.to_string())
}

/// 解析超时 / 起点输入框（`at` 留空按 0）。
pub fn parse_preview_inputs(
    devices: &[String],
    timeout: &str,
    at: &str,
) -> Result<PreviewQuery, String> {
    let timeout_raw = timeout.trim();
    if timeout_raw.is_empty() {
        return Err("租约时长不能为空".to_string());
    }
    let timeout = parse_seconds(timeout_raw, "租约时长")?;
    if timeout == 0 {
        return Err("租约时长必须大于 0 秒".to_string());
    }
    let at_raw = at.trim();
    let at = if at_raw.is_empty() {
        DEFAULT_AT
    } else {
        parse_seconds(at_raw, "计划起点")?
    };
    let trimmed: Vec<String> = devices
        .iter()
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
        .collect();
    Ok(PreviewQuery {
        devices: trimmed,
        timeout,
        at,
    })
}

fn parse_seconds(raw: &str, label: &str) -> Result<u64, String> {
    if !raw.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(format!("{label}需为非负整数秒：{raw}"));
    }
    raw.parse::<u64>()
        .map_err(|_| format!("{label}超出范围：{raw}"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewQuery {
    pub devices: Vec<String>,
    pub timeout: u64,
    pub at: u64,
}

pub fn build_preview_args(query: &PreviewQuery) -> Result<Vec<String>, String> {
    if query.devices.is_empty() {
        return Err(
            "设备列表为空：至少添加一条 --device <provider>/<device-id>/<os>[/<target>]"
                .to_string(),
        );
    }
    if query.timeout == 0 {
        return Err("租约时长必须大于 0 秒".to_string());
    }
    if query.at.checked_add(query.timeout).is_none() {
        return Err("租约到期时间溢出 u64（请减小 --at / --timeout）".to_string());
    }
    let mut args = vec!["preview".to_string(), "--dry-run".to_string()];
    let mut seen: Vec<(String, String)> = Vec::new();
    for raw in &query.devices {
        let expr = validate_device_expr(raw)?;
        let (provider, device_id) = {
            let parts: Vec<&str> = expr.split('/').collect();
            let provider = canonical_provider(parts[0]).unwrap_or(parts[0]);
            (provider.to_string(), parts[1].to_string())
        };
        let key = (provider.clone(), device_id.clone());
        if seen.contains(&key) {
            return Err(format!(
                "设备重复租用：{provider}/{device_id}（同池内每台设备只能出现一次）"
            ));
        }
        seen.push(key);
        args.push("--device".to_string());
        args.push(expr);
    }
    args.push("--timeout".to_string());
    args.push(query.timeout.to_string());
    args.push("--at".to_string());
    args.push(query.at.to_string());
    Ok(args)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
struct RawLease {
    #[serde(default)]
    lease_id: String,
    #[serde(default)]
    provider: String,
    #[serde(default)]
    device_id: String,
    #[serde(default)]
    os: String,
    #[serde(default)]
    target: String,
    #[serde(default)]
    acquired_at: u64,
    #[serde(default)]
    expires_at: u64,
    #[serde(default)]
    timeout_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeaseSummary {
    pub lease_id: String,
    pub provider: String,
    pub device_id: String,
    pub os: String,
    pub target: String,
    pub acquired_at: u64,
    pub expires_at: u64,
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanView {
    pub pretty: String,
    pub lease_count: usize,
    pub dry_run: bool,
    pub protocol: String,
    pub farm_protocol: String,
    pub job_kind: String,
    pub leases: Vec<LeaseSummary>,
}

/// 从事件流提取预览计划：接受带 `event:"preview-plan"` 标签与旧版无标签对象。
pub fn extract_plan(events: &[Value]) -> Option<PlanView> {
    for event in events.iter().rev() {
        let tagged = event.get("event").and_then(Value::as_str) == Some("preview-plan");
        let legacy = event.get("event").is_none()
            && event.get("protocol").is_some()
            && event.get("leases").is_some();
        if !(tagged || legacy) {
            continue;
        }
        if let Some(view) = parse_plan(event) {
            return Some(view);
        }
    }
    None
}

fn parse_plan(event: &Value) -> Option<PlanView> {
    let protocol = event.get("protocol")?.as_str()?.to_string();
    let farm_protocol = event.get("farm_protocol")?.as_str()?.to_string();
    let job_kind = event.get("job_kind")?.as_str()?.to_string();
    let dry_run = event.get("dry_run")?.as_bool()?;
    let raw: Vec<RawLease> = serde_json::from_value(event.get("leases")?.clone()).ok()?;
    let leases: Vec<LeaseSummary> = raw
        .into_iter()
        .map(|lease| LeaseSummary {
            lease_id: lease.lease_id,
            provider: lease.provider,
            device_id: lease.device_id,
            os: lease.os,
            target: lease.target,
            acquired_at: lease.acquired_at,
            expires_at: lease.expires_at,
            timeout_secs: lease.timeout_secs,
        })
        .collect();
    let lease_count = leases.len();
    let pretty = serde_json::to_string_pretty(event).ok()?;
    Some(PlanView {
        pretty,
        lease_count,
        dry_run,
        protocol,
        farm_protocol,
        job_kind,
        leases,
    })
}

/// 设备预览错误码的本地化说明（CLI 复用 E_FARM_0002 / E_FARM_0005，通用标题易误导）。
pub fn localize_code(code: &str, lang: &str) -> Option<&'static str> {
    let bare = code.strip_prefix("polypack::").unwrap_or(code);
    match bare {
        "E_FARM_0002" => Some(if lang == "zh" {
            "设备表达式 / 设备池非法（CLI 设备池复用农场码 E_FARM_0002）"
        } else {
            "Invalid device expression or pool (CLI reuses farm code E_FARM_0002)"
        }),
        "E_FARM_0005" => Some(if lang == "zh" {
            "真实设备预览尚未接线，仅支持 dry-run（E_FARM_0005）"
        } else {
            "Real device preview is not wired yet; only dry-run is supported (E_FARM_0005)"
        }),
        _ => None,
    }
}

pub fn run_plan(
    sidecar: &Sidecar,
    query: &PreviewQuery,
    cwd: Option<&Path>,
    env: &BTreeMap<String, String>,
    extra_path: &[String],
) -> Result<SidecarOutput, String> {
    let args = build_preview_args(query)?;
    sidecar.run_json(&args, cwd, env, extra_path)
}
